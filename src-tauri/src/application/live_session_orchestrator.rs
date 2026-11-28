use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

use crate::adapters::registry::AdapterRegistry;
use crate::adapters::xenia_canary::XeniaCanaryAdapter;
use crate::domain::console_profile::{ConsoleSyncReport, SyncTrigger};
use crate::domain::environment::{
    RuntimeVerificationFeature, RuntimeVerificationRecord, RuntimeVerificationStatus,
};
use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::session::{
    compute_elapsed_seconds_utc, ActiveSessionPhase, ActiveSessionSnapshot, LaunchTarget,
    EXIT_STATUS_CLEAN, EXIT_STATUS_NON_ZERO, EXIT_STATUS_USER_STOPPED,
};
use crate::domain::trophy::{NewlyUnlockedTrophy, TrophySyncReport};
use crate::infrastructure::db::console_env_repo::{ConsoleEnvRepository, GameDetailsRepository};
use crate::infrastructure::db::console_profile_repo::ConsoleProfileRepository;
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::repositories::SqliteRepositories;
use crate::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;
use crate::infrastructure::db::xbox_live_repo::XboxLiveRepository;
use crate::infrastructure::system::live_runner::{LiveEmulatorRunner, LiveProcessStopHandle};
use crate::infrastructure::system::window_manager::{NoopWindowHook, WindowLifecycleHook};
use crate::infrastructure::system::windows_gamepad::WindowsGamepadMonitor;

use super::console_profile_sync_service::ConsoleProfileSyncService;
use super::session_service::SessionService;
use super::trophy_sync_service::TrophySyncService;
use super::xbox_live_service::XboxLiveService;

pub const DEFAULT_HEARTBEAT_INTERVAL_SECS: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionExitedPayload {
    pub session_id: Option<String>,
    pub console_slug: String,
    pub game_id: Option<String>,
    pub game_title: Option<String>,
    pub emulator_slug: String,
    pub exit_code: Option<i32>,
    pub exit_status: String,
    pub duration_seconds: i64,
    pub diagnostic: String,
    pub ended_at: String,
}

pub trait SessionEventSink: Send + Sync {
    fn on_session_started(&self, snapshot: &ActiveSessionSnapshot);
    fn on_session_window_ready(&self, _pid: u32) {}
    fn on_session_guide_overlay(&self, _open: bool) {}
    fn on_session_exiting(&self, _snapshot: &ActiveSessionSnapshot) {}
    fn on_session_heartbeat(&self, snapshot: &ActiveSessionSnapshot);
    fn on_session_exited(&self, payload: &SessionExitedPayload);
    fn on_profile_synced(&self, report: &ConsoleSyncReport);
    fn on_trophies_synced(&self, _report: &TrophySyncReport) {}
    fn on_trophies_unlocked(&self, _unlocked: &[NewlyUnlockedTrophy]) {}
    fn on_xbox_live_updated(&self) {}
}

#[derive(Debug, Default, Clone)]
pub struct NoopSessionEventSink;

impl SessionEventSink for NoopSessionEventSink {
    fn on_session_started(&self, _snapshot: &ActiveSessionSnapshot) {}
    fn on_session_heartbeat(&self, _snapshot: &ActiveSessionSnapshot) {}
    fn on_session_exited(&self, _payload: &SessionExitedPayload) {}
    fn on_profile_synced(&self, _report: &ConsoleSyncReport) {}
}

#[derive(Clone)]
pub struct TauriSessionEventSink {
    app_handle: AppHandle,
}

impl TauriSessionEventSink {
    pub fn new(app_handle: AppHandle) -> Self {
        Self { app_handle }
    }
}

impl SessionEventSink for TauriSessionEventSink {
    fn on_session_started(&self, snapshot: &ActiveSessionSnapshot) {
        let _ = self.app_handle.emit("session:started", snapshot);
    }

    fn on_session_window_ready(&self, pid: u32) {
        let _ = self.app_handle.emit("session:handoff-complete", pid);
    }

    fn on_session_guide_overlay(&self, open: bool) {
        let _ = self.app_handle.emit("session:guide-overlay", open);
    }

    fn on_session_exiting(&self, snapshot: &ActiveSessionSnapshot) {
        let _ = self.app_handle.emit("session:exiting", snapshot);
    }

    fn on_session_heartbeat(&self, snapshot: &ActiveSessionSnapshot) {
        let _ = self.app_handle.emit("session:heartbeat", snapshot);
    }

    fn on_session_exited(&self, payload: &SessionExitedPayload) {
        let _ = self.app_handle.emit("session:exited", payload);
    }

    fn on_profile_synced(&self, report: &ConsoleSyncReport) {
        let _ = self.app_handle.emit("profile:synced", report);
    }

    fn on_trophies_synced(&self, report: &TrophySyncReport) {
        let _ = self.app_handle.emit("trophies:synced", report);
    }

    fn on_trophies_unlocked(&self, unlocked: &[NewlyUnlockedTrophy]) {
        if !unlocked.is_empty() {
            let _ = self.app_handle.emit("trophies:unlocked", unlocked);
        }
    }

    fn on_xbox_live_updated(&self) {
        let _ = self.app_handle.emit("xbox-live:updated", true);
    }
}

struct WatchedXeniaLog {
    path: PathBuf,
    pre_len: u64,
    pre_modified: Option<SystemTime>,
    offset: u64,
    attached_to_current_run: bool,
}

impl WatchedXeniaLog {
    fn snapshot_pre_launch(paths: Vec<PathBuf>) -> Vec<Self> {
        paths
            .into_iter()
            .map(|path| match fs::metadata(&path) {
                Ok(meta) => {
                    let len = meta.len();
                    let modified = meta.modified().ok();
                    Self {
                        path,
                        pre_len: len,
                        pre_modified: modified,
                        offset: len,
                        attached_to_current_run: len == 0,
                    }
                }
                Err(_) => Self {
                    path,
                    pre_len: 0,
                    pre_modified: None,
                    offset: 0,
                    attached_to_current_run: true,
                },
            })
            .collect()
    }

    /// Reads strictly newly appended complete lines written after process launch.
    /// Automatically detects Xenia's startup truncation (`O_TRUNC`) and resets offset to 0.
    fn read_new_chunk(&mut self) -> Option<String> {
        const MAX_LIVE_CHUNK_BYTES: usize = 524_288;
        let meta = fs::metadata(&self.path).ok()?;
        let len = meta.len();
        let modified = meta.modified().ok();

        if len < self.offset {
            // Xenia truncated & reopened `xenia.log` for the new session.
            self.offset = 0;
            self.attached_to_current_run = true;
        } else if !self.attached_to_current_run {
            let mtime_advanced = match (modified, self.pre_modified) {
                (Some(cur), Some(prev)) => cur > prev,
                (Some(_), None) => true,
                _ => false,
            };
            if len > self.pre_len || mtime_advanced {
                self.attached_to_current_run = true;
                if len < self.pre_len {
                    self.offset = 0;
                }
            } else {
                return None;
            }
        }

        if len <= self.offset {
            return None;
        }

        let mut file = File::open(&self.path).ok()?;
        file.seek(SeekFrom::Start(self.offset)).ok()?;
        let to_read = ((len - self.offset) as usize).min(MAX_LIVE_CHUNK_BYTES);
        let mut buf = vec![0u8; to_read];
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        buf.truncate(n);

        // Keep trailing incomplete line for the next poll tick so shutdown/frame tokens are
        // never split across buffer boundaries.
        let consume_len = if let Some(last_nl) = buf.iter().rposition(|&b| b == b'\n') {
            last_nl + 1
        } else if n >= 4096 {
            n
        } else {
            return None;
        };

        self.offset += consume_len as u64;
        Some(String::from_utf8_lossy(&buf[..consume_len]).into_owned())
    }
}

struct LiveSessionRuntime {
    snapshot: ActiveSessionSnapshot,
    stop_handle: Option<LiveProcessStopHandle>,
}

#[derive(Clone)]
struct RuntimeHooks {
    window_hook: Arc<dyn WindowLifecycleHook>,
    event_sink: Arc<dyn SessionEventSink>,
    gamepad_monitor: Option<Arc<WindowsGamepadMonitor>>,
    xbox_live_api_base_url: Option<String>,
    xbox_lan_system_link_port: Option<u16>,
}

#[derive(Clone)]
pub struct LiveSessionOrchestrator {
    repos: SqliteRepositories,
    env_repo: ConsoleEnvRepository,
    details_repo: GameDetailsRepository,
    profile_repo: ConsoleProfileRepository,
    session_service: SessionService,
    profile_sync: ConsoleProfileSyncService,
    trophy_sync: TrophySyncService,
    xbox_live: XboxLiveService,
    xbox_live_repo: XboxLiveRepository,
    xbox_connected_repo: XboxConnectedRepository,
    adapters: AdapterRegistry,
    heartbeat_interval: Duration,
    runtime: Arc<Mutex<LiveSessionRuntime>>,
    hooks: Arc<Mutex<RuntimeHooks>>,
    idle_notify: Arc<Notify>,
}

impl LiveSessionOrchestrator {
    pub fn new(db: DatabaseManager, adapters: AdapterRegistry, cover_cache_dir: PathBuf) -> Self {
        Self::with_hooks(
            db,
            adapters,
            cover_cache_dir,
            Duration::from_secs(DEFAULT_HEARTBEAT_INTERVAL_SECS),
            Arc::new(NoopWindowHook),
            Arc::new(NoopSessionEventSink),
        )
    }

    pub fn with_hooks(
        db: DatabaseManager,
        adapters: AdapterRegistry,
        cover_cache_dir: PathBuf,
        heartbeat_interval: Duration,
        window_hook: Arc<dyn WindowLifecycleHook>,
        event_sink: Arc<dyn SessionEventSink>,
    ) -> Self {
        let backup_dir = cover_cache_dir
            .parent()
            .and_then(Path::parent)
            .unwrap_or(&cover_cache_dir)
            .join("backups");
        Self {
            repos: SqliteRepositories::new(db.clone()),
            env_repo: ConsoleEnvRepository::new(db.clone()),
            details_repo: GameDetailsRepository::new(db.clone()),
            profile_repo: ConsoleProfileRepository::new(db.clone()),
            session_service: SessionService::new(db.clone()),
            profile_sync: ConsoleProfileSyncService::new(db.clone(), cover_cache_dir.clone()),
            trophy_sync: TrophySyncService::new(db.clone(), cover_cache_dir.clone()),
            xbox_live: XboxLiveService::new(db.clone(), cover_cache_dir, backup_dir),
            xbox_live_repo: XboxLiveRepository::new(db.clone()),
            xbox_connected_repo: XboxConnectedRepository::new(db),
            adapters,
            heartbeat_interval,
            runtime: Arc::new(Mutex::new(LiveSessionRuntime {
                snapshot: ActiveSessionSnapshot::idle(),
                stop_handle: None,
            })),
            hooks: Arc::new(Mutex::new(RuntimeHooks {
                window_hook,
                event_sink,
                gamepad_monitor: None,
                xbox_live_api_base_url: None,
                xbox_lan_system_link_port: None,
            })),
            idle_notify: Arc::new(Notify::new()),
        }
    }

    /// Attaches live desktop hooks (TauriWindowManager + TauriSessionEventSink) in `lib.rs` `setup()`.
    pub fn attach_runtime_hooks(
        &self,
        window_hook: Arc<dyn WindowLifecycleHook>,
        event_sink: Arc<dyn SessionEventSink>,
    ) {
        if let Ok(mut guard) = self.hooks.lock() {
            guard.window_hook = window_hook;
            guard.event_sink = event_sink;
        }
    }

    pub fn attach_gamepad_monitor(&self, monitor: Arc<WindowsGamepadMonitor>) {
        if let Ok(mut guard) = self.hooks.lock() {
            guard.gamepad_monitor = Some(monitor);
        }
    }

    pub fn set_xbox_live_api_base_url(&self, base_url: Option<String>) {
        if let Ok(mut guard) = self.hooks.lock() {
            guard.xbox_live_api_base_url = base_url;
        }
    }

    pub fn set_xbox_lan_system_link_port(&self, port: Option<u16>) {
        if let Ok(mut guard) = self.hooks.lock() {
            guard.xbox_lan_system_link_port = port;
        }
    }

    fn append_uch_live_bridge_args(
        &self,
        cmd: &mut crate::domain::emulator::LaunchCommand,
        exe_path: &Path,
        active_xuid: Option<&str>,
    ) {
        if !XeniaCanaryAdapter::detect_uch_live_bridge_support(Some(exe_path)) {
            return;
        }
        let hooks = self.current_hooks();
        let api_url = hooks
            .xbox_live_api_base_url
            .filter(|s| !s.trim().is_empty());
        let Some(url) = api_url else {
            return;
        };
        let mut extra_args = vec![
            "--uch_live_enabled=true".to_string(),
            "--uch_live_guide_online_mode=true".to_string(),
            "--uch_live_dash_online_mode=true".to_string(),
            "--uch_console_locale=pt-BR".to_string(),
            format!("--uch_live_api_url={url}"),
        ];
        if let Some(sl_port) = hooks.xbox_lan_system_link_port {
            extra_args.push("--uch_xnet_lan_enabled=true".to_string());
            extra_args.push(format!("--uch_xnet_system_link_port={sl_port}"));
        }
        for arg in extra_args {
            if !cmd.args.contains(&arg) {
                cmd.args.push(arg);
            }
        }
        if let Some(xuid) = active_xuid.filter(|s| !s.trim().is_empty()) {
            let xuid_arg = format!("--uch_live_profile_xuid={xuid}");
            if !cmd.args.contains(&xuid_arg) {
                cmd.args.push(xuid_arg);
            }
        }
        // Issue a short-lived local session Bearer token (SHA-256 hashed in SQLite) and pass it
        // ONLY through a child-process environment variable so credentials never appear in CLI args.
        let target_profile = active_xuid
            .filter(|s| !s.trim().is_empty())
            .and_then(|x| self.xbox_live_repo.get_profile_by_xuid(x).ok().flatten())
            .or_else(|| self.xbox_live_repo.get_active_profile().ok().flatten());
        if let Some(profile) = target_profile {
            let raw_token = format!(
                "uch_xl_{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            );
            if self
                .xbox_connected_repo
                .create_auth_session(&profile.id, &raw_token, "Xenia Guide HUD Console Bridge", 1)
                .is_ok()
            {
                cmd.set_env("UCH_LIVE_BRIDGE_TOKEN", raw_token);
            }
        }
    }

    fn current_hooks(&self) -> RuntimeHooks {
        if let Ok(guard) = self.hooks.lock() {
            guard.clone()
        } else {
            RuntimeHooks {
                window_hook: Arc::new(NoopWindowHook),
                event_sink: Arc::new(NoopSessionEventSink),
                gamepad_monitor: None,
                xbox_live_api_base_url: None,
                xbox_lan_system_link_port: None,
            }
        }
    }

    pub fn get_active_session(&self) -> ActiveSessionSnapshot {
        let mut snap = self
            .runtime
            .lock()
            .map(|r| r.snapshot.clone())
            .unwrap_or_else(|_| ActiveSessionSnapshot::idle());
        if snap.phase == ActiveSessionPhase::Running {
            if let Some(started) = snap.started_at.as_deref() {
                let now = now_utc_rfc3339();
                if let Ok(elapsed) = compute_elapsed_seconds_utc(started, &now) {
                    snap.elapsed_seconds = elapsed;
                }
            }
        }
        snap
    }

    pub fn stop_active_session(&self) -> Result<bool, DomainError> {
        let (handle, exiting_snap) = {
            let mut guard = self
                .runtime
                .lock()
                .map_err(|_| DomainError::Process("session runtime mutex poisoned".to_string()))?;
            let h = guard.stop_handle.clone();
            let snap = if h.is_some() && guard.snapshot.phase == ActiveSessionPhase::Running {
                guard.snapshot.phase = ActiveSessionPhase::Exiting;
                Some(guard.snapshot.clone())
            } else {
                None
            };
            (h, snap)
        };
        let hooks = self.current_hooks();
        if let Some(snap) = exiting_snap.as_ref() {
            hooks.event_sink.on_session_exiting(snap);
            let _ = hooks.window_hook.prepare_seamless_return();
        }
        let requested = handle.is_some_and(|h| h.request_stop(Duration::from_secs(3)));
        if !requested && exiting_snap.is_some() {
            hooks.window_hook.release_boot_curtain_topmost();
        }
        Ok(requested)
    }

    /// Re-focuses the running emulator's window (e.g., when user clicks "Retomar Console" after Alt+Tab
    /// or closes the Session Guide Overlay).
    pub fn focus_active_session_window(&self) -> bool {
        let pid = self
            .runtime
            .lock()
            .ok()
            .filter(|r| r.snapshot.phase == ActiveSessionPhase::Running)
            .and_then(|r| r.snapshot.pid);
        let Some(pid) = pid else {
            return false;
        };
        let hooks = self.current_hooks();
        if let Some(gp) = hooks.gamepad_monitor.as_ref() {
            gp.set_overlay_active(false);
        }
        hooks.event_sink.on_session_guide_overlay(false);
        hooks.window_hook.focus_emulator_window(pid)
    }

    /// Toggles the controller-driven Hub Session Guide Overlay above a running console session
    /// (invoked by pressing the physical Xbox Guide button `0x0400` or UI action).
    pub fn toggle_session_guide_overlay(&self) -> bool {
        let is_running = self
            .runtime
            .lock()
            .ok()
            .is_some_and(|r| r.snapshot.phase == ActiveSessionPhase::Running);
        if !is_running {
            return false;
        }
        let hooks = self.current_hooks();
        let currently_open = hooks
            .gamepad_monitor
            .as_ref()
            .is_some_and(|gp| gp.is_overlay_active());
        if currently_open {
            let _ = self.focus_active_session_window();
            false
        } else {
            let _ = hooks.window_hook.focus_hub_overlay();
            if let Some(gp) = hooks.gamepad_monitor.as_ref() {
                gp.set_overlay_active(true);
            }
            hooks.event_sink.on_session_guide_overlay(true);
            true
        }
    }

    /// Cleanly transitions an active console session (e.g. Xbox 360 `dash.xex`) directly into a
    /// discovered game title without returning to the Windows desktop.
    pub async fn switch_session_to_game(
        &self,
        game_id: &str,
    ) -> Result<ActiveSessionSnapshot, DomainError> {
        if self.get_active_session().phase != ActiveSessionPhase::Idle {
            let _ = self.stop_active_session();
            self.wait_until_idle(Duration::from_secs(6)).await?;
        }
        self.launch_game(game_id, None).await
    }

    /// Cleanly transitions an active game session straight back to the console's dashboard/system
    /// software (e.g. Xbox 360 `dash.xex` or PS3 XMB) without mouse or keyboard.
    pub async fn switch_session_to_system(
        &self,
        console_slug: &str,
    ) -> Result<ActiveSessionSnapshot, DomainError> {
        if self.get_active_session().phase != ActiveSessionPhase::Idle {
            let _ = self.stop_active_session();
            self.wait_until_idle(Duration::from_secs(6)).await?;
        }
        self.launch_console_system(console_slug).await
    }

    /// Launches the user's legally supplied native Xbox 360 `AvatarEditor.xex` directly in Xenia
    /// Canary with the active Xbox Live profile bound to slot 0.
    pub async fn launch_xbox360_avatar_editor(&self) -> Result<ActiveSessionSnapshot, DomainError> {
        let target = LaunchTarget::SystemBoot {
            console_slug: "xbox360".to_string(),
        };
        self.acquire_launching_slot(target.clone())?;
        match self.prepare_and_spawn_xbox_avatar_editor(target) {
            Ok(snapshot) => Ok(snapshot),
            Err(err) => {
                self.reset_to_idle();
                Err(err)
            }
        }
    }

    fn prepare_and_spawn_xbox_avatar_editor(
        &self,
        target: LaunchTarget,
    ) -> Result<ActiveSessionSnapshot, DomainError> {
        let emu = self
            .repos
            .list_emulators()?
            .into_iter()
            .find(|e| e.slug == "xenia-canary")
            .ok_or_else(|| {
                DomainError::NotFound("emulador 'xenia-canary' não encontrado".to_string())
            })?;
        let adapter = self.adapters.get("xenia-canary").ok_or_else(|| {
            DomainError::Validation("adaptador Xenia Canary indisponível".to_string())
        })?;
        let exe_path = emu.executable_path.as_deref().ok_or_else(|| {
            DomainError::Validation(
                "configure o executável xenia_canary.exe antes de abrir o Editor de Avatar nativo"
                    .to_string(),
            )
        })?;
        let install = adapter.detect_installation(Some(Path::new(exe_path)))?;
        let avatar_editor_xex = XeniaCanaryAdapter::find_native_avatar_editor(&install.root_dir)
            .ok_or_else(|| {
                DomainError::NotFound(
                    "AvatarEditor.xex legal não encontrado na pasta systems/<build>/ do Xenia Canary. Use o Editor de Avatar do Hub ou forneça seu dump legal do sistema Xbox 360."
                        .to_string(),
                )
            })?;
        let emu_version = install
            .detected_version
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        let wants_fs = self.wants_fullscreen_promotion("xbox360");
        let mut cmd =
            adapter.build_game_boot_command_with_options(&install, &avatar_editor_xex, wants_fs)?;
        let mut active_xuid_for_bridge: Option<String> = None;
        if let Ok(Some(binding)) = self
            .xbox_live
            .prepare_xenia_launch_profile(&install.root_dir)
        {
            active_xuid_for_bridge = Some(binding.xuid);
            for arg in binding.cli_args {
                if !cmd.args.contains(&arg) {
                    cmd.args.push(arg);
                }
            }
        }
        self.append_uch_live_bridge_args(
            &mut cmd,
            &install.executable_path,
            active_xuid_for_bridge.as_deref(),
        );

        let xenia_watched_logs =
            WatchedXeniaLog::snapshot_pre_launch(XeniaCanaryAdapter::resolve_candidate_log_paths(
                &install.executable_path,
                &install.root_dir,
            ));
        let console_shutdown_reason: Arc<Mutex<Option<&'static str>>> = Arc::new(Mutex::new(None));
        let intercept_guide = self.should_intercept_guide_button("xbox360");
        let RuntimeHooks {
            window_hook,
            event_sink,
            gamepad_monitor,
            ..
        } = self.current_hooks();
        if let Some(gp) = gamepad_monitor.as_ref() {
            gp.set_intercept_guide_button(intercept_guide);
            gp.pause();
        }
        let _ = window_hook.on_emulator_launched();

        let handle = match LiveEmulatorRunner::spawn(&cmd) {
            Ok(h) => h,
            Err(err) => {
                let _ = window_hook.on_emulator_exited();
                if let Some(gp) = gamepad_monitor.as_ref() {
                    gp.resume_with_drain(Duration::from_millis(350));
                }
                return Err(err);
            }
        };

        let pid = handle.pid();
        let stop_handle = handle.stop_handle();
        let started_at = now_utc_rfc3339();
        let boot_title = "Xbox 360 — Editor de Avatar Nativo (AvatarEditor.xex)".to_string();

        let snapshot = ActiveSessionSnapshot {
            phase: ActiveSessionPhase::Running,
            session_id: None,
            target: Some(target),
            console_slug: Some("xbox360".to_string()),
            game_id: None,
            game_title: Some(boot_title.clone()),
            emulator_slug: Some(emu.slug.clone()),
            pid,
            started_at: Some(started_at.clone()),
            last_heartbeat_at: Some(started_at.clone()),
            elapsed_seconds: 0,
        };

        {
            let mut guard = self
                .runtime
                .lock()
                .map_err(|_| DomainError::Process("session runtime mutex poisoned".to_string()))?;
            guard.snapshot = snapshot.clone();
            guard.stop_handle = Some(stop_handle);
        }

        self.xbox_live.on_xbox360_session_started(
            &LaunchTarget::SystemBoot {
                console_slug: "xbox360".to_string(),
            },
            Some("Editor de Avatar Nativo"),
        );
        event_sink.on_xbox_live_updated();
        event_sink.on_session_started(&snapshot);
        if !xenia_watched_logs.is_empty() {
            self.spawn_xenia_live_log_watcher(
                pid,
                xenia_watched_logs,
                None,
                console_shutdown_reason.clone(),
            );
        }
        self.spawn_window_handoff_watcher(pid, wants_fs, None);

        let orchestrator = self.clone();
        tokio::spawn(async move {
            orchestrator
                .monitor_live_process(
                    handle,
                    None,
                    "xbox360".to_string(),
                    None,
                    Some(boot_title),
                    emu.slug,
                    emu_version,
                    started_at,
                    false,
                    console_shutdown_reason,
                )
                .await;
        });

        Ok(snapshot)
    }

    fn wants_fullscreen_promotion(&self, console_slug: &str) -> bool {
        let settings = self
            .env_repo
            .list_console_settings(console_slug)
            .unwrap_or_default();
        !settings
            .iter()
            .any(|s| s.key == "fullscreen" && s.value.eq_ignore_ascii_case("false"))
    }

    /// Determines whether the Hub intercepts the physical Xbox Guide button (`0x0400`) during an
    /// active session (`true` = open Hub Session Overlay; `false` = native passthrough so the
    /// console's own Guide/system menu receives the Xbox button directly).
    /// Defaults to native passthrough (`false`) for Xbox 360 so pressing the Xbox button opens
    /// the authentic Xbox 360 Guide (`hud.xex`) inside the console.
    pub fn should_intercept_guide_button(&self, console_slug: &str) -> bool {
        let settings = self
            .env_repo
            .list_console_settings(console_slug)
            .unwrap_or_default();
        if let Some(mode) = settings.iter().find(|s| s.key == "guide_button_mode") {
            if mode.value.eq_ignore_ascii_case("native_console") {
                return false;
            }
            if mode.value.eq_ignore_ascii_case("hub_overlay") {
                return true;
            }
        }
        !matches!(console_slug, "xbox360")
    }

    fn spawn_xenia_live_log_watcher(
        &self,
        pid: Option<u32>,
        mut watched_logs: Vec<WatchedXeniaLog>,
        first_frame_ready: Option<Arc<AtomicBool>>,
        console_shutdown_reason: Arc<Mutex<Option<&'static str>>>,
    ) {
        let Some(target_pid) = pid else {
            return;
        };
        if watched_logs.is_empty() {
            return;
        }
        let orchestrator = self.clone();
        tokio::spawn(async move {
            loop {
                let still_running = orchestrator
                    .runtime
                    .lock()
                    .map(|r| {
                        r.snapshot.phase == ActiveSessionPhase::Running
                            && r.snapshot.pid == Some(target_pid)
                    })
                    .unwrap_or(false);
                if !still_running {
                    break;
                }

                let mut shutdown_detected: Option<&'static str> = None;
                for watched in &mut watched_logs {
                    if let Some(chunk) = watched.read_new_chunk() {
                        if let Some(flag) = first_frame_ready.as_ref() {
                            if !flag.load(Ordering::Acquire)
                                && XeniaCanaryAdapter::detect_xenia_first_frame_ready(&chunk)
                            {
                                flag.store(true, Ordering::Release);
                            }
                        }
                        if shutdown_detected.is_none() {
                            shutdown_detected =
                                XeniaCanaryAdapter::detect_xenia_shutdown_signal(&chunk);
                        }
                    }
                }

                if let Some(reason) = shutdown_detected {
                    if let Ok(mut guard) = console_shutdown_reason.lock() {
                        *guard = Some(reason);
                    }
                    // Transition to Exiting and snap the dark Hub Return Curtain cleanly ABOVE
                    // Xenia BEFORE dispatching WM_CLOSE so teardown is 100% seamless.
                    let exiting_snap = if let Ok(mut guard) = orchestrator.runtime.lock() {
                        if guard.snapshot.phase == ActiveSessionPhase::Running
                            && guard.snapshot.pid == Some(target_pid)
                        {
                            guard.snapshot.phase = ActiveSessionPhase::Exiting;
                            Some(guard.snapshot.clone())
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(snap) = exiting_snap.as_ref() {
                        let hooks = orchestrator.current_hooks();
                        hooks.event_sink.on_session_exiting(snap);
                        let _ = hooks.window_hook.prepare_seamless_return();
                        // Allow the Hub WebView to paint the dark Return Curtain over Xenia
                        // before sending graceful WM_CLOSE.
                        tokio::time::sleep(Duration::from_millis(90)).await;
                    }
                    let _ = orchestrator.stop_active_session();
                    break;
                }

                tokio::time::sleep(Duration::from_millis(120)).await;
            }
        });
    }

    fn spawn_window_handoff_watcher(
        &self,
        pid: Option<u32>,
        promote_fullscreen: bool,
        wait_for_first_frame: Option<Arc<AtomicBool>>,
    ) {
        let Some(target_pid) = pid else {
            return;
        };
        let orchestrator = self.clone();
        tokio::spawn(async move {
            let started = tokio::time::Instant::now();
            // Keep watching long enough for first-time PPU/SPU shader compilation or an initial
            // emulator disclaimer prompt without prematurely promoting a transient dialog.
            let mut max_wait = Duration::from_secs(90);
            let fallback_after = Duration::from_secs(30);
            let first_frame_fallback_after = Duration::from_secs(20);
            let mut surfaced_dialog: Option<isize> = None;
            let mut extended_for_dialog = false;
            let mut first_frame_seen_at: Option<tokio::time::Instant> = None;
            let mut handed_off = false;

            loop {
                let still_running = orchestrator
                    .runtime
                    .lock()
                    .map(|r| {
                        r.snapshot.phase == ActiveSessionPhase::Running
                            && r.snapshot.pid == Some(target_pid)
                    })
                    .unwrap_or(false);
                if !still_running || started.elapsed() >= max_wait {
                    break;
                }

                let hooks = orchestrator.current_hooks();
                let dialog_hwnd = hooks
                    .window_hook
                    .surface_blocking_dialog(target_pid, surfaced_dialog);
                if dialog_hwnd.is_some() && !extended_for_dialog {
                    max_wait = Duration::from_secs(180);
                    extended_for_dialog = true;
                }
                surfaced_dialog = dialog_hwnd;
                if dialog_hwnd.is_some() {
                    tokio::time::sleep(Duration::from_millis(75)).await;
                    continue;
                }

                // When tracking real first GPU frame presentation (e.g. Xenia Guide LLE), keep
                // Hub's opaque topmost Boot Curtain covering Xenia's shader-preload window until
                // frame #0 has begun presenting AND Xenia's native `--fullscreen=true` transition
                // has settled (bounded safely by short timeouts).
                if let Some(frame_flag) = wait_for_first_frame.as_ref() {
                    let frame_ready = frame_flag.load(Ordering::Acquire)
                        || started.elapsed() >= first_frame_fallback_after;
                    if !frame_ready {
                        tokio::time::sleep(Duration::from_millis(75)).await;
                        continue;
                    }
                    let seen_at =
                        *first_frame_seen_at.get_or_insert_with(tokio::time::Instant::now);
                    if promote_fullscreen
                        && !hooks.window_hook.is_emulator_window_fullscreen(target_pid)
                        && seen_at.elapsed() < Duration::from_millis(1500)
                    {
                        tokio::time::sleep(Duration::from_millis(60)).await;
                        continue;
                    }
                    // Give the D3D12 flip swapchain a brief settle moment behind the curtain so
                    // lifting the curtain cuts straight to live 60 FPS console video.
                    if seen_at.elapsed() < Duration::from_millis(120) {
                        tokio::time::sleep(Duration::from_millis(60)).await;
                        continue;
                    }
                }

                let allow_fallback = started.elapsed() >= fallback_after;
                if hooks.window_hook.on_emulator_window_ready(
                    target_pid,
                    promote_fullscreen,
                    allow_fallback,
                ) {
                    hooks.event_sink.on_session_window_ready(target_pid);
                    handed_off = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(75)).await;
            }

            // Post-handoff safeguard: if an async DXGI/Vulkan fullscreen transition or queued
            // WebView2 focus event briefly pulls the Hub back in front of the emulator during
            // the first second after handoff, re-sink the Hub behind the console immediately.
            if handed_off {
                for settle_ms in [220u64, 480u64] {
                    tokio::time::sleep(Duration::from_millis(settle_ms)).await;
                    let still_running = orchestrator
                        .runtime
                        .lock()
                        .map(|r| {
                            r.snapshot.phase == ActiveSessionPhase::Running
                                && r.snapshot.pid == Some(target_pid)
                        })
                        .unwrap_or(false);
                    if !still_running {
                        break;
                    }
                    let hooks = orchestrator.current_hooks();
                    let overlay_open = hooks
                        .gamepad_monitor
                        .as_ref()
                        .is_some_and(|gp| gp.is_overlay_active());
                    if !overlay_open {
                        hooks.window_hook.ensure_emulator_above_hub(target_pid);
                    }
                }
            }

            // Safety guarantee: never leave the Hub window pinned always-on-top if handoff timed out.
            if !handed_off {
                let still_running = orchestrator
                    .runtime
                    .lock()
                    .map(|r| {
                        r.snapshot.phase == ActiveSessionPhase::Running
                            && r.snapshot.pid == Some(target_pid)
                    })
                    .unwrap_or(false);
                if still_running {
                    orchestrator
                        .current_hooks()
                        .window_hook
                        .release_boot_curtain_topmost();
                }
            }
        });
    }

    pub async fn wait_until_idle(&self, timeout: Duration) -> Result<(), DomainError> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if self.get_active_session().phase == ActiveSessionPhase::Idle {
                return Ok(());
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(DomainError::Process(
                    "timed out waiting for live session to return to Idle".to_string(),
                ));
            }
            let _ = tokio::time::timeout(remaining, self.idle_notify.notified()).await;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_runtime_verification(
        &self,
        console_slug: &str,
        emulator_slug: &str,
        game_id: Option<&str>,
        feature_key: RuntimeVerificationFeature,
        emulator_version: &str,
        status: RuntimeVerificationStatus,
        evidence_notes: &str,
    ) -> Result<RuntimeVerificationRecord, DomainError> {
        self.env_repo.upsert_runtime_verification(
            console_slug,
            emulator_slug,
            game_id,
            feature_key,
            emulator_version,
            status,
            evidence_notes,
        )
    }

    fn acquire_launching_slot(&self, target: LaunchTarget) -> Result<(), DomainError> {
        let mut guard = self
            .runtime
            .lock()
            .map_err(|_| DomainError::Process("session runtime mutex poisoned".to_string()))?;
        if !guard
            .snapshot
            .phase
            .can_transition_to(ActiveSessionPhase::Launching)
        {
            return Err(DomainError::Conflict(format!(
                "já existe uma sessão ativa em andamento ({:?}); encerre-a antes de iniciar outra",
                guard.snapshot.phase
            )));
        }
        guard.snapshot = ActiveSessionSnapshot {
            phase: ActiveSessionPhase::Launching,
            target: Some(target),
            ..ActiveSessionSnapshot::idle()
        };
        guard.stop_handle = None;
        Ok(())
    }

    fn reset_to_idle(&self) {
        if let Ok(mut guard) = self.runtime.lock() {
            guard.snapshot = ActiveSessionSnapshot::idle();
            guard.stop_handle = None;
        }
        self.idle_notify.notify_waiters();
    }

    fn resolve_active_local_user_id(&self, console_slug: &str) -> Option<String> {
        let users = self.profile_repo.list_local_users(console_slug).ok()?;
        let available: Vec<_> = users
            .into_iter()
            .filter(|u| u.availability_status == "available")
            .collect();
        if available.len() == 1 {
            return Some(available[0].id.clone());
        }
        if let Ok(active_profile) = self.repos.get_active_profile() {
            if let Some(linked) = available
                .into_iter()
                .find(|u| u.linked_profile_id.as_deref() == Some(active_profile.id.as_str()))
            {
                return Some(linked.id);
            }
        }
        None
    }

    pub async fn launch_console_system(
        &self,
        console_slug: &str,
    ) -> Result<ActiveSessionSnapshot, DomainError> {
        let target = LaunchTarget::SystemBoot {
            console_slug: console_slug.to_string(),
        };
        self.acquire_launching_slot(target.clone())?;

        let launch_result = self.prepare_and_spawn_system(console_slug, target);
        match launch_result {
            Ok(snapshot) => Ok(snapshot),
            Err(err) => {
                self.reset_to_idle();
                Err(err)
            }
        }
    }

    fn prepare_and_spawn_system(
        &self,
        console_slug: &str,
        target: LaunchTarget,
    ) -> Result<ActiveSessionSnapshot, DomainError> {
        let _ = self
            .profile_sync
            .sync_console_profile(console_slug, SyncTrigger::PreLaunch);

        let emu = self
            .repos
            .list_emulators()?
            .into_iter()
            .find(|e| e.console_slug == console_slug)
            .ok_or_else(|| {
                DomainError::NotFound(format!(
                    "nenhum emulador registrado para o console '{console_slug}'"
                ))
            })?;

        let adapter = self.adapters.get(&emu.slug).ok_or_else(|| {
            DomainError::Validation(format!(
                "execução ao vivo para '{}' ({}) ainda não está implementada (planejada para a Fase 5)",
                emu.name, console_slug
            ))
        })?;

        let exe_path = emu.executable_path.as_deref().ok_or_else(|| {
            DomainError::Validation(format!(
                "configure o executável de '{}' antes de iniciar o sistema original",
                emu.name
            ))
        })?;

        let install = adapter.detect_installation(Some(Path::new(exe_path)))?;
        let emu_version = install
            .detected_version
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        let registered_system_file = self
            .repos
            .list_firmware_records()
            .ok()
            .and_then(|list| {
                list.into_iter().find(|f| {
                    f.console_slug == console_slug
                        && f.emulator_slug == emu.slug
                        && matches!(
                            f.validation_status.as_str(),
                            "package_header_and_hash_validated" | "xex2_header_and_hash_validated"
                        )
                })
            })
            .map(|f| PathBuf::from(f.file_path))
            .filter(|p| p.is_file());
        let wants_fs = self.wants_fullscreen_promotion(console_slug);
        let mut cmd = adapter.build_system_boot_command_with_options(
            &install,
            registered_system_file.as_deref(),
            wants_fs,
        )?;
        if emu.slug == "xenia-canary" {
            let mut active_xuid_for_bridge: Option<String> = None;
            if let Ok(Some(binding)) = self
                .xbox_live
                .prepare_xenia_launch_profile(&install.root_dir)
            {
                active_xuid_for_bridge = Some(binding.xuid);
                for arg in binding.cli_args {
                    if !cmd.args.contains(&arg) {
                        cmd.args.push(arg);
                    }
                }
            }
            self.append_uch_live_bridge_args(
                &mut cmd,
                &install.executable_path,
                active_xuid_for_bridge.as_deref(),
            );
        }
        let boot_title = adapter.system_boot_display_title().to_string();

        // Snapshot Xenia log offsets BEFORE spawning so the live shutdown & first-frame watcher
        // strictly observes bytes emitted by this run (never stale lines from earlier sessions).
        let (xenia_watched_logs, wait_for_first_frame) = if emu.slug == "xenia-canary" {
            let layout = XeniaCanaryAdapter::resolve_storage_layout(&install.root_dir);
            let raw_toml = layout
                .config_path
                .as_deref()
                .and_then(|p| XeniaCanaryAdapter::read_bounded_utf8(p, 262_144));
            let is_guide_lle = XeniaCanaryAdapter::is_guide_lle_installation(
                &install.root_dir,
                raw_toml.as_deref(),
            );
            let flush_log_enabled = raw_toml
                .as_deref()
                .and_then(|r| XeniaCanaryAdapter::parse_toml_bool_key(r, "flush_log"))
                .unwrap_or(true);
            let watched = WatchedXeniaLog::snapshot_pre_launch(
                XeniaCanaryAdapter::resolve_candidate_log_paths(
                    &install.executable_path,
                    &install.root_dir,
                ),
            );
            let frame_flag = if is_guide_lle && flush_log_enabled {
                Some(Arc::new(AtomicBool::new(false)))
            } else {
                None
            };
            (watched, frame_flag)
        } else {
            (Vec::new(), None)
        };
        let console_shutdown_reason: Arc<Mutex<Option<&'static str>>> = Arc::new(Mutex::new(None));

        let intercept_guide = self.should_intercept_guide_button(console_slug);
        let RuntimeHooks {
            window_hook,
            event_sink,
            gamepad_monitor,
            ..
        } = self.current_hooks();
        if let Some(gp) = gamepad_monitor.as_ref() {
            gp.set_intercept_guide_button(intercept_guide);
            gp.pause();
        }
        let _ = window_hook.on_emulator_launched();

        let handle = match LiveEmulatorRunner::spawn(&cmd) {
            Ok(h) => h,
            Err(err) => {
                let _ = window_hook.on_emulator_exited();
                if let Some(gp) = gamepad_monitor.as_ref() {
                    gp.resume_with_drain(Duration::from_millis(350));
                }
                return Err(err);
            }
        };

        let pid = handle.pid();
        let stop_handle = handle.stop_handle();
        let started_at = now_utc_rfc3339();

        // Record independent stage: OS process spawned (`emulator_launch`), NOT `original_dashboard`!
        let _ = self.env_repo.upsert_runtime_verification(
            console_slug,
            &emu.slug,
            None,
            RuntimeVerificationFeature::EmulatorLaunch,
            &emu_version,
            RuntimeVerificationStatus::RuntimeConfirmed,
            &format!(
                "Processo {} iniciado diretamente sem shell (PID {:?}).",
                emu.name, pid
            ),
        );

        let snapshot = ActiveSessionSnapshot {
            phase: ActiveSessionPhase::Running,
            session_id: None,
            target: Some(target),
            console_slug: Some(console_slug.to_string()),
            game_id: None,
            game_title: Some(boot_title.clone()),
            emulator_slug: Some(emu.slug.clone()),
            pid,
            started_at: Some(started_at.clone()),
            last_heartbeat_at: Some(started_at.clone()),
            elapsed_seconds: 0,
        };

        {
            let mut guard = self
                .runtime
                .lock()
                .map_err(|_| DomainError::Process("session runtime mutex poisoned".to_string()))?;
            guard.snapshot = snapshot.clone();
            guard.stop_handle = Some(stop_handle);
        }

        if console_slug == "xbox360" {
            self.xbox_live.on_xbox360_session_started(
                &LaunchTarget::SystemBoot {
                    console_slug: console_slug.to_string(),
                },
                None,
            );
            event_sink.on_xbox_live_updated();
        }
        event_sink.on_session_started(&snapshot);
        if !xenia_watched_logs.is_empty() {
            self.spawn_xenia_live_log_watcher(
                pid,
                xenia_watched_logs,
                wait_for_first_frame.clone(),
                console_shutdown_reason.clone(),
            );
        }
        self.spawn_window_handoff_watcher(pid, wants_fs, wait_for_first_frame);

        // Spawn background Tokio watcher
        let orchestrator = self.clone();
        let console_slug_owned = console_slug.to_string();
        let emu_slug_owned = emu.slug.clone();
        tokio::spawn(async move {
            orchestrator
                .monitor_live_process(
                    handle,
                    None,
                    console_slug_owned,
                    None,
                    Some(boot_title),
                    emu_slug_owned,
                    emu_version,
                    started_at,
                    false,
                    console_shutdown_reason,
                )
                .await;
        });

        Ok(snapshot)
    }

    pub async fn launch_game(
        &self,
        game_id: &str,
        game_version_id: Option<&str>,
    ) -> Result<ActiveSessionSnapshot, DomainError> {
        let active_profile = self.repos.get_active_profile()?;
        let game = self
            .details_repo
            .get_game_record(&active_profile.id, game_id, None)?;
        let target = LaunchTarget::DirectGameBoot {
            console_slug: game.console_slug.clone(),
            game_id: game.id.clone(),
            game_version_id: game_version_id.map(str::to_string),
        };
        self.acquire_launching_slot(target.clone())?;

        match self.prepare_and_spawn_game(
            &game.console_slug,
            &game.id,
            &game.title,
            game_version_id,
            target,
        ) {
            Ok(snapshot) => Ok(snapshot),
            Err(err) => {
                self.reset_to_idle();
                Err(err)
            }
        }
    }

    fn prepare_and_spawn_game(
        &self,
        console_slug: &str,
        game_id: &str,
        game_title: &str,
        requested_version_id: Option<&str>,
        target: LaunchTarget,
    ) -> Result<ActiveSessionSnapshot, DomainError> {
        let versions = self.details_repo.list_game_versions(game_id)?;
        let selected_version = if let Some(vid) = requested_version_id {
            versions.into_iter().find(|v| v.id == vid).ok_or_else(|| {
                DomainError::NotFound(format!("versão '{vid}' não encontrada para '{game_title}'"))
            })?
        } else {
            versions
                .into_iter()
                .find(|v| Path::new(&v.file_path).is_file())
                .ok_or_else(|| {
                    DomainError::NotFound(format!(
                        "nenhum arquivo disponível no disco para '{game_title}'"
                    ))
                })?
        };

        let target_file = Path::new(&selected_version.file_path);
        if !target_file.is_file() {
            return Err(DomainError::NotFound(format!(
                "arquivo do jogo ausente no disco: '{}'",
                selected_version.file_path
            )));
        }

        let emu = self
            .repos
            .list_emulators()?
            .into_iter()
            .find(|e| e.console_slug == console_slug)
            .ok_or_else(|| {
                DomainError::NotFound(format!(
                    "nenhum emulador registrado para o console '{console_slug}'"
                ))
            })?;

        let adapter = self.adapters.get(&emu.slug).ok_or_else(|| {
            DomainError::Validation(format!(
                "execução ao vivo para '{}' ({}) ainda não está implementada (planejada para a Fase 5)",
                emu.name, console_slug
            ))
        })?;

        let exe_path = emu.executable_path.as_deref().ok_or_else(|| {
            DomainError::Validation(format!(
                "configure o executável de '{}' antes de iniciar '{}'",
                emu.name, game_title
            ))
        })?;

        let install = adapter.detect_installation(Some(Path::new(exe_path)))?;
        let emu_version = install
            .detected_version
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        let wants_fs = self.wants_fullscreen_promotion(console_slug);
        let mut cmd =
            adapter.build_game_boot_command_with_options(&install, target_file, wants_fs)?;
        if emu.slug == "xenia-canary" {
            let mut active_xuid_for_bridge: Option<String> = None;
            if let Ok(Some(binding)) = self
                .xbox_live
                .prepare_xenia_launch_profile(&install.root_dir)
            {
                active_xuid_for_bridge = Some(binding.xuid);
                for arg in binding.cli_args {
                    if !cmd.args.contains(&arg) {
                        cmd.args.push(arg);
                    }
                }
            }
            self.append_uch_live_bridge_args(
                &mut cmd,
                &install.executable_path,
                active_xuid_for_bridge.as_deref(),
            );
        }

        let (xenia_watched_logs, wait_for_first_frame) = if emu.slug == "xenia-canary" {
            let layout = XeniaCanaryAdapter::resolve_storage_layout(&install.root_dir);
            let raw_toml = layout
                .config_path
                .as_deref()
                .and_then(|p| XeniaCanaryAdapter::read_bounded_utf8(p, 262_144));
            let is_guide_lle = XeniaCanaryAdapter::is_guide_lle_installation(
                &install.root_dir,
                raw_toml.as_deref(),
            );
            let flush_log_enabled = raw_toml
                .as_deref()
                .and_then(|r| XeniaCanaryAdapter::parse_toml_bool_key(r, "flush_log"))
                .unwrap_or(true);
            let watched = WatchedXeniaLog::snapshot_pre_launch(
                XeniaCanaryAdapter::resolve_candidate_log_paths(
                    &install.executable_path,
                    &install.root_dir,
                ),
            );
            let frame_flag = if is_guide_lle && flush_log_enabled {
                Some(Arc::new(AtomicBool::new(false)))
            } else {
                None
            };
            (watched, frame_flag)
        } else {
            (Vec::new(), None)
        };
        let console_shutdown_reason: Arc<Mutex<Option<&'static str>>> = Arc::new(Mutex::new(None));

        let local_user_id = self.resolve_active_local_user_id(console_slug);
        let started_at = now_utc_rfc3339();
        let session = self.session_service.start_recorded_session_for_local_user(
            game_id,
            Some(&selected_version.id),
            &emu.id,
            local_user_id.as_deref(),
            Some(&started_at),
        )?;

        let intercept_guide = self.should_intercept_guide_button(console_slug);
        let RuntimeHooks {
            window_hook,
            event_sink,
            gamepad_monitor,
            ..
        } = self.current_hooks();
        if let Some(gp) = gamepad_monitor.as_ref() {
            gp.set_intercept_guide_button(intercept_guide);
            gp.pause();
        }
        let _ = window_hook.on_emulator_launched();

        let handle = match LiveEmulatorRunner::spawn(&cmd) {
            Ok(h) => h,
            Err(err) => {
                let _ = window_hook.on_emulator_exited();
                if let Some(gp) = gamepad_monitor.as_ref() {
                    gp.resume_with_drain(Duration::from_millis(350));
                }
                let _ = self
                    .session_service
                    .finish_session(&session.id, None, "launch_failed");
                return Err(err);
            }
        };

        let pid = handle.pid();
        let stop_handle = handle.stop_handle();

        // Record independent runtime stages: emulator_launch + game_boot ONLY (never original_dashboard!)
        let _ = self.env_repo.upsert_runtime_verification(
            console_slug,
            &emu.slug,
            None,
            RuntimeVerificationFeature::EmulatorLaunch,
            &emu_version,
            RuntimeVerificationStatus::RuntimeConfirmed,
            &format!(
                "Processo {} iniciado diretamente sem shell (PID {:?}).",
                emu.name, pid
            ),
        );
        let _ = self.env_repo.upsert_runtime_verification(
            console_slug,
            &emu.slug,
            None,
            RuntimeVerificationFeature::GameBoot,
            &emu_version,
            RuntimeVerificationStatus::RuntimeConfirmed,
            &format!(
                "Inicialização direta de '{}' (PID {:?}) iniciada sem shell.",
                game_title, pid
            ),
        );

        let snapshot = ActiveSessionSnapshot {
            phase: ActiveSessionPhase::Running,
            session_id: Some(session.id.clone()),
            target: Some(target),
            console_slug: Some(console_slug.to_string()),
            game_id: Some(game_id.to_string()),
            game_title: Some(game_title.to_string()),
            emulator_slug: Some(emu.slug.clone()),
            pid,
            started_at: Some(started_at.clone()),
            last_heartbeat_at: Some(started_at.clone()),
            elapsed_seconds: 0,
        };

        {
            let mut guard = self
                .runtime
                .lock()
                .map_err(|_| DomainError::Process("session runtime mutex poisoned".to_string()))?;
            guard.snapshot = snapshot.clone();
            guard.stop_handle = Some(stop_handle);
        }

        if console_slug == "xbox360" {
            self.xbox_live.on_xbox360_session_started(
                &LaunchTarget::DirectGameBoot {
                    console_slug: console_slug.to_string(),
                    game_id: game_id.to_string(),
                    game_version_id: Some(selected_version.id.clone()),
                },
                Some(game_title),
            );
            event_sink.on_xbox_live_updated();
        }
        event_sink.on_session_started(&snapshot);
        if !xenia_watched_logs.is_empty() {
            self.spawn_xenia_live_log_watcher(
                pid,
                xenia_watched_logs,
                wait_for_first_frame.clone(),
                console_shutdown_reason.clone(),
            );
        }
        self.spawn_window_handoff_watcher(pid, wants_fs, wait_for_first_frame);

        let orchestrator = self.clone();
        let console_slug_owned = console_slug.to_string();
        let game_id_owned = game_id.to_string();
        let game_title_owned = game_title.to_string();
        let emu_slug_owned = emu.slug.clone();
        tokio::spawn(async move {
            orchestrator
                .monitor_live_process(
                    handle,
                    Some(session.id),
                    console_slug_owned,
                    Some(game_id_owned),
                    Some(game_title_owned),
                    emu_slug_owned,
                    emu_version,
                    started_at,
                    true,
                    console_shutdown_reason,
                )
                .await;
        });

        Ok(snapshot)
    }

    #[allow(clippy::too_many_arguments)]
    async fn monitor_live_process(
        self,
        handle: crate::infrastructure::system::live_runner::LiveProcessHandle,
        session_id: Option<String>,
        console_slug: String,
        game_id: Option<String>,
        game_title: Option<String>,
        emulator_slug: String,
        emulator_version: String,
        started_at: String,
        is_game_session: bool,
        console_shutdown_reason: Arc<Mutex<Option<&'static str>>>,
    ) {
        let mut wait_fut = Box::pin(handle.wait());
        let mut heartbeat_tick = tokio::time::interval(self.heartbeat_interval);
        // Consume immediate first tick
        heartbeat_tick.tick().await;

        // Live read-only in-session Xenia `.gpd` watcher (polls every 5s during active Xbox 360
        // gameplay/dashboard runs so newly unlocked native achievements sync immediately).
        let xenia_root_for_gpd = if console_slug == "xbox360" && emulator_slug == "xenia-canary" {
            self.repos
                .list_emulators()
                .ok()
                .and_then(|list| list.into_iter().find(|e| e.slug == "xenia-canary"))
                .and_then(|e| e.executable_path)
                .and_then(|p| PathBuf::from(p).parent().map(Path::to_path_buf))
        } else {
            None
        };
        let mut last_gpd_fingerprint = xenia_root_for_gpd
            .as_deref()
            .map(XeniaCanaryAdapter::discover_gpd_fingerprint)
            .unwrap_or_default();
        let mut gpd_poll_tick = tokio::time::interval(Duration::from_secs(5));
        gpd_poll_tick.tick().await;

        let exit_result = loop {
            tokio::select! {
                res = &mut wait_fut => break res,
                _ = heartbeat_tick.tick() => {
                    let hb_ts = now_utc_rfc3339();
                    if let Some(sid) = session_id.as_deref() {
                        let _ = self.session_service.heartbeat_session(sid, Some(&hb_ts));
                    }
                    let updated_snap = if let Ok(mut guard) = self.runtime.lock() {
                        guard.snapshot.last_heartbeat_at = Some(hb_ts.clone());
                        if let Ok(elapsed) = compute_elapsed_seconds_utc(&started_at, &hb_ts) {
                            guard.snapshot.elapsed_seconds = elapsed;
                        }
                        Some(guard.snapshot.clone())
                    } else {
                        None
                    };
                    if let Some(snap) = updated_snap {
                        let hooks = self.current_hooks();
                        hooks.event_sink.on_session_heartbeat(&snap);
                    }
                }
                _ = gpd_poll_tick.tick(), if xenia_root_for_gpd.is_some() => {
                    if let Some(root) = xenia_root_for_gpd.as_deref() {
                        let current_fp = XeniaCanaryAdapter::discover_gpd_fingerprint(root);
                        if current_fp != last_gpd_fingerprint {
                            last_gpd_fingerprint = current_fp;
                            let _ = self.xbox_live.sync_from_xenia();
                            let hooks = self.current_hooks();
                            hooks.event_sink.on_xbox_live_updated();
                            if let Ok(trophy_report) = self.trophy_sync.sync_console_trophies("xbox360") {
                                hooks.event_sink.on_trophies_synced(&trophy_report);
                                if !trophy_report.newly_unlocked.is_empty() {
                                    hooks.event_sink.on_trophies_unlocked(&trophy_report.newly_unlocked);
                                }
                            }
                        }
                    }
                }
            }
        };

        // Transition Running -> Exiting and immediately notify Hub to show the dark Return Curtain
        // (skip duplicate emission if graceful shutdown already raised the curtain before WM_CLOSE).
        let exiting_snap = if let Ok(mut guard) = self.runtime.lock() {
            let already_exiting = guard.snapshot.phase == ActiveSessionPhase::Exiting;
            guard.snapshot.phase = ActiveSessionPhase::Exiting;
            guard.stop_handle = None;
            if already_exiting {
                None
            } else {
                Some(guard.snapshot.clone())
            }
        } else {
            None
        };
        if let Some(snap) = exiting_snap.as_ref() {
            self.current_hooks().event_sink.on_session_exiting(snap);
        }

        let ended_at = now_utc_rfc3339();
        let detected_console_shutdown = console_shutdown_reason.lock().ok().and_then(|g| *g);
        let xenia_log_analysis = if emulator_slug == "xenia-canary" {
            self.repos
                .list_emulators()
                .ok()
                .and_then(|list| list.into_iter().find(|e| e.slug == "xenia-canary"))
                .and_then(|e| e.executable_path)
                .and_then(|p| PathBuf::from(p).parent().map(Path::to_path_buf))
                .map(|root| XeniaCanaryAdapter::inspect_xenia_log_analysis(&root))
        } else {
            None
        };

        let (exit_code, exit_status, diagnostic, stopped_by_user_flag) = match exit_result {
            Ok(exit) => {
                if let Some(reason) = detected_console_shutdown {
                    let status = if exit.exit_code == Some(0) {
                        EXIT_STATUS_CLEAN.to_string()
                    } else {
                        EXIT_STATUS_USER_STOPPED.to_string()
                    };
                    let diag = format!(
                        "Console Xbox 360 desligado pelo menu nativo do console ({reason}) e encerrado com segurança — retorno ao Universal Console Hub concluído."
                    );
                    (exit.exit_code, status, diag, true)
                } else {
                    let status = if exit.stopped_by_user {
                        EXIT_STATUS_USER_STOPPED.to_string()
                    } else if exit.exit_code == Some(0) {
                        EXIT_STATUS_CLEAN.to_string()
                    } else {
                        EXIT_STATUS_NON_ZERO.to_string()
                    };
                    let stderr_summary = exit.stderr_tail.join(" | ");
                    let mut diag = if let Some(adapter) = self.adapters.get(&emulator_slug) {
                        adapter
                            .parse_exit_status(exit.exit_code, &stderr_summary)
                            .diagnostic
                    } else {
                        format!(
                            "Processo encerrado ({status}, código {:?}).",
                            exit.exit_code
                        )
                    };
                    if !exit.stopped_by_user {
                        if let Some(crash) = xenia_log_analysis
                            .as_ref()
                            .and_then(|a| a.last_crash_summary.as_deref())
                        {
                            diag = format!("{diag} — xenia.log: {crash}");
                        }
                    }
                    (exit.exit_code, status, diag, exit.stopped_by_user)
                }
            }
            Err(err) => (
                None,
                EXIT_STATUS_NON_ZERO.to_string(),
                format!("Erro ao monitorar processo do emulador: {err}"),
                false,
            ),
        };

        let duration_seconds = if let Some(sid) = session_id.as_deref() {
            match self
                .session_service
                .finish_session(sid, Some(&ended_at), &exit_status)
            {
                Ok(rec) => rec.duration_seconds,
                Err(_) => compute_elapsed_seconds_utc(&started_at, &ended_at).unwrap_or(0),
            }
        } else {
            compute_elapsed_seconds_utc(&started_at, &ended_at).unwrap_or(0)
        };

        let RuntimeHooks {
            window_hook,
            event_sink,
            gamepad_monitor,
            ..
        } = self.current_hooks();
        let hub_return_ok = window_hook.on_emulator_exited().is_ok();
        if let Some(gp) = gamepad_monitor.as_ref() {
            gp.resume_with_drain(Duration::from_millis(350));
        }

        // Record independent monitoring & hub return stages truthfully
        if is_game_session {
            let _ = self.env_repo.upsert_runtime_verification(
                &console_slug,
                &emulator_slug,
                None,
                RuntimeVerificationFeature::SessionMonitoring,
                &emulator_version,
                RuntimeVerificationStatus::RuntimeConfirmed,
                &format!(
                    "Sessão monitorada do início ao fim ({duration_seconds}s, status: {exit_status})."
                ),
            );
        }
        if hub_return_ok {
            let _ = self.env_repo.upsert_runtime_verification(
                &console_slug,
                &emulator_slug,
                None,
                RuntimeVerificationFeature::HubReturn,
                &emulator_version,
                RuntimeVerificationStatus::RuntimeConfirmed,
                "Retorno ao Universal Console Hub concluído após encerramento do processo.",
            );
        }

        // Automatically re-synchronize console profile, Universal Xbox Live, and local emulator trophies after session end
        let post_sync = self
            .profile_sync
            .sync_console_profile(&console_slug, SyncTrigger::SessionEnded);
        let post_trophies = if matches!(console_slug.as_str(), "ps3" | "xbox360") {
            self.trophy_sync.sync_console_trophies(&console_slug).ok()
        } else {
            None
        };
        if console_slug == "xbox360" {
            self.xbox_live.on_xbox360_session_exited();
        }

        self.reset_to_idle();
        event_sink.on_session_guide_overlay(false);

        let should_return_to_xbox_dash = !stopped_by_user_flag
            && is_game_session
            && console_slug == "xbox360"
            && xenia_log_analysis
                .as_ref()
                .and_then(|a| a.last_exit_intent.as_deref())
                == Some("exit_to_dashboard")
            && !self
                .env_repo
                .list_console_settings("xbox360")
                .unwrap_or_default()
                .iter()
                .any(|s| {
                    s.key == "return_to_dashboard_on_game_exit"
                        && s.value.eq_ignore_ascii_case("false")
                });

        event_sink.on_session_exited(&SessionExitedPayload {
            session_id,
            console_slug: console_slug.clone(),
            game_id,
            game_title,
            emulator_slug,
            exit_code,
            exit_status,
            duration_seconds,
            diagnostic,
            ended_at,
        });

        if let Ok(report) = post_sync {
            event_sink.on_profile_synced(&report);
        }
        if console_slug == "xbox360" {
            event_sink.on_xbox_live_updated();
        }
        if let Some(trophy_report) = post_trophies {
            event_sink.on_trophies_synced(&trophy_report);
            if !trophy_report.newly_unlocked.is_empty() {
                event_sink.on_trophies_unlocked(&trophy_report.newly_unlocked);
            }
        }

        if should_return_to_xbox_dash {
            let orchestrator_dash = self.clone();
            tokio::spawn(async move {
                let _ = orchestrator_dash.launch_console_system("xbox360").await;
            });
        }
    }
}
