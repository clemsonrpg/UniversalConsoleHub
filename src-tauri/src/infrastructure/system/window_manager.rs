use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::domain::error::DomainError;

/// Coordinates Hub desktop window focus and seamless full-screen handoff transitions
/// when launching and exiting real emulators.
pub trait WindowLifecycleHook: Send + Sync {
    fn on_emulator_launched(&self) -> Result<(), DomainError>;
    fn on_emulator_window_ready(
        &self,
        _pid: u32,
        _promote_fullscreen: bool,
        _allow_small_fallback: bool,
    ) -> bool {
        false
    }
    /// Brings a visible OS modal dialog (e.g. Xenia Canary's first-run disclaimer `#32770`
    /// MessageBox) cleanly above the Hub's fullscreen Boot Curtain WITHOUT resizing it or
    /// stripping its chrome, returning the dialog HWND so the watcher keeps waiting for the
    /// actual render viewport after the user dismisses the prompt.
    fn surface_blocking_dialog(
        &self,
        _pid: u32,
        _already_surfaced_hwnd: Option<isize>,
    ) -> Option<isize> {
        None
    }
    fn focus_emulator_window(&self, _pid: u32) -> bool {
        false
    }
    /// Reports whether the emulator's primary render window already covers the target monitor
    /// (e.g., native `--fullscreen=true` swapchain has finished expanding).
    fn is_emulator_window_fullscreen(&self, _pid: u32) -> bool {
        false
    }
    /// Ensures the Hub boot curtain is no longer pinned always-on-top (safety release on handoff
    /// timeout or unexpected early abort).
    fn release_boot_curtain_topmost(&self) {}
    /// Raises the dark Hub Return Curtain cleanly above a running emulator right BEFORE sending
    /// `WM_CLOSE`, hiding emulator window teardown and preventing desktop/chrome flashes.
    fn prepare_seamless_return(&self) -> Result<(), DomainError> {
        self.focus_hub_overlay()
    }
    /// Surfaces the Hub fullscreen window cleanly above a running emulator without closing it
    /// (used when the player presses the physical Xbox Guide button to open the Session Overlay).
    fn focus_hub_overlay(&self) -> Result<(), DomainError> {
        Ok(())
    }
    fn on_emulator_exited(&self) -> Result<(), DomainError>;
}

#[derive(Debug, Default, Clone)]
pub struct NoopWindowHook;

impl WindowLifecycleHook for NoopWindowHook {
    fn on_emulator_launched(&self) -> Result<(), DomainError> {
        Ok(())
    }

    fn on_emulator_exited(&self) -> Result<(), DomainError> {
        Ok(())
    }
}

#[derive(Debug, Default, Clone)]
pub struct RecordingWindowHook {
    launched: Arc<AtomicUsize>,
    window_ready: Arc<AtomicUsize>,
    seamless_return: Arc<AtomicUsize>,
    exited: Arc<AtomicUsize>,
}

impl RecordingWindowHook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn launched_count(&self) -> usize {
        self.launched.load(Ordering::SeqCst)
    }

    pub fn window_ready_count(&self) -> usize {
        self.window_ready.load(Ordering::SeqCst)
    }

    pub fn seamless_return_count(&self) -> usize {
        self.seamless_return.load(Ordering::SeqCst)
    }

    pub fn exited_count(&self) -> usize {
        self.exited.load(Ordering::SeqCst)
    }
}

impl WindowLifecycleHook for RecordingWindowHook {
    fn on_emulator_launched(&self) -> Result<(), DomainError> {
        self.launched.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn on_emulator_window_ready(
        &self,
        _pid: u32,
        _promote_fullscreen: bool,
        _allow_small_fallback: bool,
    ) -> bool {
        self.window_ready.fetch_add(1, Ordering::SeqCst);
        true
    }

    fn prepare_seamless_return(&self) -> Result<(), DomainError> {
        self.seamless_return.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn on_emulator_exited(&self) -> Result<(), DomainError> {
        self.exited.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// Filters out transient emulator initialization/progress windows (such as RPCS3's
/// "Compiling PPU modules..." Qt dialog or Xenia's "(Preloading shaders…)" startup state)
/// so the Hub's seamless boot curtain stays up until the actual render viewport is ready.
pub fn is_transient_progress_title(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    lower.contains("compiling")
        || lower.contains("building")
        || lower.contains("loading modules")
        || lower.contains("ppu modules")
        || lower.contains("spu cache")
        || lower.contains("preloading shaders")
        || lower.contains("initializing")
}

/// Identifies standard Win32 modal MessageBox/dialog windows (`#32770`, such as Xenia Canary's
/// first-run disclaimer) so they are surfaced intact above the Boot Curtain instead of being
/// hidden behind it or stretched into borderless fullscreen.
pub fn is_system_dialog_class(class_name: &str) -> bool {
    class_name == "#32770"
}

/// Real Windows Tauri 2 seamless console window manager:
/// - Keeps the Hub full-screen with its dark Boot Curtain covering the Windows desktop while the
///   emulator initializes (zero desktop/taskbar flash).
/// - Once the emulator's primary render window appears, promotes it cleanly to borderless
///   fullscreen (when enabled) and transfers foreground focus straight onto the console.
/// - On exit, the dark Hub return curtain is already covering the display underneath, restores
///   foreground focus immediately, and returns smoothly to the user's prior window state.
#[derive(Clone)]
pub struct TauriWindowManager {
    app_handle: AppHandle,
    window_label: String,
    was_fullscreen: Arc<AtomicBool>,
    in_session_fullscreen_override: Arc<AtomicBool>,
    boot_curtain_topmost: Arc<AtomicBool>,
    session_generation: Arc<AtomicU64>,
}

impl TauriWindowManager {
    pub fn new(app_handle: AppHandle) -> Self {
        Self {
            app_handle,
            window_label: "main".to_string(),
            was_fullscreen: Arc::new(AtomicBool::new(false)),
            in_session_fullscreen_override: Arc::new(AtomicBool::new(false)),
            boot_curtain_topmost: Arc::new(AtomicBool::new(false)),
            session_generation: Arc::new(AtomicU64::new(0)),
        }
    }

    fn set_curtain_topmost(&self, enabled: bool) {
        self.boot_curtain_topmost.store(enabled, Ordering::SeqCst);
        if let Some(window) = self.app_handle.get_webview_window(&self.window_label) {
            let _ = window.set_always_on_top(enabled);
        }
    }
}

impl WindowLifecycleHook for TauriWindowManager {
    fn on_emulator_launched(&self) -> Result<(), DomainError> {
        self.session_generation.fetch_add(1, Ordering::SeqCst);
        if let Some(window) = self.app_handle.get_webview_window(&self.window_label) {
            let currently_fs = window.is_fullscreen().unwrap_or(false);
            // Preserve the original user Desktop/Fullscreen preference across back-to-back
            // Game <-> Dashboard transitions when the previous session hasn't restored yet.
            if !self.in_session_fullscreen_override.load(Ordering::SeqCst) {
                self.was_fullscreen.store(currently_fs, Ordering::SeqCst);
            }
            // Keep Hub covering the entire monitor with our dark Console Boot Curtain pinned
            // topmost during initialization so transient emulator startup windows, Win32 menu
            // bars, and shader-preload black frames never flash on top of the curtain.
            if !currently_fs {
                self.in_session_fullscreen_override
                    .store(true, Ordering::SeqCst);
                let _ = window.set_fullscreen(true);
            }
            let _ = window.unminimize();
            let _ = window.show();
            self.set_curtain_topmost(true);
            #[cfg(windows)]
            if let Ok(hwnd) = window.hwnd() {
                force_focus_hwnd(hwnd.0 as isize);
            }
        }
        Ok(())
    }

    fn on_emulator_window_ready(
        &self,
        pid: u32,
        promote_fullscreen: bool,
        allow_small_fallback: bool,
    ) -> bool {
        let Some(hwnd) = find_primary_render_window(pid, allow_small_fallback, false) else {
            return false;
        };
        // 1. Prepare emulator window geometry/borderless style while STILL hidden behind the
        //    opaque topmost Hub curtain so resize/menu-bar teardown is completely invisible.
        prepare_window_geometry_seamless(hwnd, promote_fullscreen);
        // 2. Immediately drop topmost on the Hub curtain and transfer foreground focus straight
        //    onto the live console viewport for a single-frame zero-flicker cut.
        self.set_curtain_topmost(false);
        transfer_foreground_to_window(hwnd, pid)
    }

    fn is_emulator_window_fullscreen(&self, pid: u32) -> bool {
        let Some(hwnd) = find_primary_render_window(pid, false, false) else {
            return false;
        };
        is_window_covering_monitor(hwnd)
    }

    fn release_boot_curtain_topmost(&self) {
        if self.boot_curtain_topmost.load(Ordering::SeqCst) {
            self.set_curtain_topmost(false);
        }
    }

    fn surface_blocking_dialog(
        &self,
        pid: u32,
        already_surfaced_hwnd: Option<isize>,
    ) -> Option<isize> {
        let dialog_hwnd = find_visible_dialog_window(pid)?;
        if already_surfaced_hwnd != Some(dialog_hwnd) {
            // Drop curtain topmost first so real OS modal dialogs are never obscured.
            self.set_curtain_topmost(false);
            surface_dialog_window(dialog_hwnd, pid);
        }
        Some(dialog_hwnd)
    }

    fn focus_emulator_window(&self, pid: u32) -> bool {
        let Some(hwnd) = find_primary_render_window(pid, true, true) else {
            return false;
        };
        self.set_curtain_topmost(false);
        promote_window_seamless(hwnd, pid, false)
    }

    fn prepare_seamless_return(&self) -> Result<(), DomainError> {
        if let Some(window) = self.app_handle.get_webview_window(&self.window_label) {
            let _ = window.unminimize();
            let _ = window.show();
            self.set_curtain_topmost(true);
            #[cfg(windows)]
            if let Ok(hwnd) = window.hwnd() {
                force_focus_hwnd(hwnd.0 as isize);
            }
            let _ = window.set_focus();
        }
        Ok(())
    }

    fn focus_hub_overlay(&self) -> Result<(), DomainError> {
        self.set_curtain_topmost(false);
        if let Some(window) = self.app_handle.get_webview_window(&self.window_label) {
            let _ = window.unminimize();
            let _ = window.show();
            #[cfg(windows)]
            if let Ok(hwnd) = window.hwnd() {
                force_focus_hwnd(hwnd.0 as isize);
            }
            let _ = window.set_focus();
        }
        Ok(())
    }

    fn on_emulator_exited(&self) -> Result<(), DomainError> {
        let restore_desktop = !self.was_fullscreen.load(Ordering::SeqCst);
        let expected_gen = self.session_generation.load(Ordering::SeqCst);
        // Unconditionally release topmost so the Hub window can NEVER remain stuck above other apps.
        self.set_curtain_topmost(false);
        if let Some(window) = self.app_handle.get_webview_window(&self.window_label) {
            let _ = window.unminimize();
            let _ = window.show();
            #[cfg(windows)]
            if let Ok(hwnd) = window.hwnd() {
                force_focus_hwnd(hwnd.0 as isize);
            }
            window.set_focus().map_err(|e| {
                DomainError::Process(format!("failed to restore Hub window focus on exit: {e}"))
            })?;

            // If user started in Desktop windowed mode, keep the dark return curtain full-screen
            // briefly while the UI settles, then cleanly restore windowed Desktop mode ONLY if no
            // new session (e.g. Game <-> Dashboard switch) has started in the meantime.
            if restore_desktop {
                let app_handle = self.app_handle.clone();
                let label = self.window_label.clone();
                let gen_counter = self.session_generation.clone();
                let fs_override = self.in_session_fullscreen_override.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(420));
                    if gen_counter.load(Ordering::SeqCst) != expected_gen {
                        return;
                    }
                    fs_override.store(false, Ordering::SeqCst);
                    if let Some(win) = app_handle.get_webview_window(&label) {
                        let _ = win.set_always_on_top(false);
                        let _ = win.set_fullscreen(false);
                        let _ = win.set_focus();
                    }
                });
            } else {
                self.in_session_fullscreen_override
                    .store(false, Ordering::SeqCst);
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(windows)]
#[repr(C)]
struct WinMonitorInfo {
    cb_size: u32,
    rc_monitor: WinRect,
    rc_work: WinRect,
    dw_flags: u32,
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn EnumWindows(lp_enum_func: extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn GetWindow(hwnd: isize, u_cmd: u32) -> isize;
    fn GetWindowRect(hwnd: isize, lp_rect: *mut WinRect) -> i32;
    fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
    fn GetClassNameW(hwnd: isize, lp_class_name: *mut u16, n_max_count: i32) -> i32;
    fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
    fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
    fn GetMonitorInfoW(h_monitor: isize, lpmi: *mut WinMonitorInfo) -> i32;
    fn SetWindowPos(
        hwnd: isize,
        hwnd_insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> i32;
    fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    fn BringWindowToTop(hwnd: isize) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
    fn GetForegroundWindow() -> isize;
    fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
    fn GetMenu(hwnd: isize) -> isize;
    fn SetMenu(hwnd: isize, hmenu: isize) -> i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}

#[cfg(windows)]
struct EnumSearchContext {
    target_pid: u32,
    allow_small_fallback: bool,
    include_transient_dialogs: bool,
    best_hwnd: isize,
    best_area: i64,
}

#[cfg(windows)]
extern "system" fn find_render_window_cb(hwnd: isize, lparam: isize) -> i32 {
    const GW_OWNER: u32 = 4;
    // SAFETY: `lparam` points to stack-allocated `EnumSearchContext` alive for the entire `EnumWindows` call.
    let ctx = unsafe { &mut *(lparam as *mut EnumSearchContext) };

    let mut pid: u32 = 0;
    // SAFETY: Standard Win32 window queries on `hwnd` provided by `EnumWindows`.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != ctx.target_pid {
            return 1;
        }
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return 1;
        }
        // Never treat Win32 `#32770` modal MessageBoxes as the main rendering viewport
        let mut class_buf = [0u16; 128];
        let class_len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if class_len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
            if is_system_dialog_class(&class_name) {
                return 1;
            }
        }
        // Ignore child/owned modal dialogs when looking for the main rendering frame
        if !ctx.allow_small_fallback && GetWindow(hwnd, GW_OWNER) != 0 {
            return 1;
        }

        let mut rect = WinRect::default();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return 1;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let (min_w, min_h) = if ctx.allow_small_fallback {
            (280, 160)
        } else {
            (480, 280)
        };
        if width < min_w || height < min_h {
            return 1;
        }

        if !ctx.include_transient_dialogs {
            let mut title_buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
            if len > 0 {
                let title = String::from_utf16_lossy(&title_buf[..len as usize]);
                if is_transient_progress_title(&title) {
                    return 1;
                }
            }
        }

        let area = i64::from(width) * i64::from(height);
        if area > ctx.best_area {
            ctx.best_area = area;
            ctx.best_hwnd = hwnd;
        }
    }
    1
}

/// Locates the primary visible rendering viewport window belonging to `target_pid`.
#[cfg(windows)]
pub fn find_primary_render_window(
    target_pid: u32,
    allow_small_fallback: bool,
    include_transient_dialogs: bool,
) -> Option<isize> {
    let mut ctx = EnumSearchContext {
        target_pid,
        allow_small_fallback,
        include_transient_dialogs,
        best_hwnd: 0,
        best_area: 0,
    };
    // SAFETY: Passing valid pointer to stack `ctx` for synchronous `EnumWindows` callback.
    unsafe {
        let _ = EnumWindows(
            find_render_window_cb,
            (&mut ctx as *mut EnumSearchContext) as isize,
        );
    }
    if ctx.best_hwnd != 0 {
        Some(ctx.best_hwnd)
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn find_primary_render_window(
    _target_pid: u32,
    _allow_small_fallback: bool,
    _include_transient_dialogs: bool,
) -> Option<isize> {
    None
}

#[cfg(windows)]
struct DialogSearchContext {
    target_pid: u32,
    dialog_hwnd: isize,
}

#[cfg(windows)]
extern "system" fn find_dialog_window_cb(hwnd: isize, lparam: isize) -> i32 {
    // SAFETY: `lparam` points to stack-allocated `DialogSearchContext` alive during `EnumWindows`.
    let ctx = unsafe { &mut *(lparam as *mut DialogSearchContext) };
    let mut pid: u32 = 0;
    // SAFETY: Standard Win32 queries on `hwnd` provided by `EnumWindows`.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != ctx.target_pid || IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut class_buf = [0u16; 128];
        let class_len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if class_len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
            if is_system_dialog_class(&class_name) {
                ctx.dialog_hwnd = hwnd;
                return 0;
            }
        }
    }
    1
}

/// Locates a visible Win32 `#32770` modal dialog belonging to `target_pid`.
#[cfg(windows)]
pub fn find_visible_dialog_window(target_pid: u32) -> Option<isize> {
    let mut ctx = DialogSearchContext {
        target_pid,
        dialog_hwnd: 0,
    };
    // SAFETY: Passing valid pointer to stack `ctx` for synchronous `EnumWindows` callback.
    unsafe {
        let _ = EnumWindows(
            find_dialog_window_cb,
            (&mut ctx as *mut DialogSearchContext) as isize,
        );
    }
    if ctx.dialog_hwnd != 0 {
        Some(ctx.dialog_hwnd)
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn find_visible_dialog_window(_target_pid: u32) -> Option<isize> {
    None
}

/// Brings a Win32 `#32770` dialog cleanly above the fullscreen Boot Curtain without altering
/// its window style or dimensions so the user can see and click its buttons immediately.
#[cfg(windows)]
pub fn surface_dialog_window(hwnd: isize, target_pid: u32) -> bool {
    const HWND_TOPMOST: isize = -1;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SW_SHOW: i32 = 5;

    if hwnd == 0 {
        return false;
    }
    // SAFETY: Standard Win32 Z-order & focus calls on verified visible dialog `hwnd`.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let _ = AllowSetForegroundWindow(target_pid);
        force_focus_hwnd(hwnd);
    }
    true
}

#[cfg(not(windows))]
pub fn surface_dialog_window(_hwnd: isize, _target_pid: u32) -> bool {
    false
}

/// Checks whether `hwnd` already spans its monitor bounds (native/exclusive or borderless fullscreen).
#[cfg(windows)]
pub fn is_window_covering_monitor(hwnd: isize) -> bool {
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    if hwnd == 0 {
        return false;
    }
    // SAFETY: Standard Win32 monitor & window bounds queries on verified `hwnd`.
    unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = WinMonitorInfo {
            cb_size: std::mem::size_of::<WinMonitorInfo>() as u32,
            rc_monitor: WinRect::default(),
            rc_work: WinRect::default(),
            dw_flags: 0,
        };
        let mut win_rect = WinRect::default();
        if hmon == 0
            || GetMonitorInfoW(hmon, &mut mi) == 0
            || GetWindowRect(hwnd, &mut win_rect) == 0
        {
            return false;
        }
        let mon_w = mi.rc_monitor.right - mi.rc_monitor.left;
        let mon_h = mi.rc_monitor.bottom - mi.rc_monitor.top;
        let cur_w = win_rect.right - win_rect.left;
        let cur_h = win_rect.bottom - win_rect.top;
        mon_w > 0 && mon_h > 0 && cur_w >= mon_w - 4 && cur_h >= mon_h - 4
    }
}

#[cfg(not(windows))]
pub fn is_window_covering_monitor(_hwnd: isize) -> bool {
    false
}

/// Strips emulator window chrome and any Win32 top menu bar into borderless fullscreen (if
/// requested and not already covering the display) WITHOUT forcing foreground yet, so geometry
/// changes settle invisibly behind the topmost Hub Boot Curtain.
#[cfg(windows)]
pub fn prepare_window_geometry_seamless(hwnd: isize, borderless_fullscreen: bool) {
    const GWL_STYLE: i32 = -16;
    const GWL_EXSTYLE: i32 = -20;
    const WS_CAPTION: isize = 0x00C0_0000;
    const WS_THICKFRAME: isize = 0x0004_0000;
    const WS_MINIMIZEBOX: isize = 0x0002_0000;
    const WS_MAXIMIZEBOX: isize = 0x0001_0000;
    const WS_SYSMENU: isize = 0x0008_0000;
    const WS_EX_DLGMODALFRAME: isize = 0x0000_0001;
    const WS_EX_WINDOWEDGE: isize = 0x0000_0100;
    const WS_EX_CLIENTEDGE: isize = 0x0000_0200;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const HWND_TOP: isize = 0;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SWP_NOOWNERZORDER: u32 = 0x0200;
    const SW_RESTORE: i32 = 9;
    const SW_SHOWNA: i32 = 8;

    if hwnd == 0 {
        return;
    }

    // SAFETY: Standard Win32 window styling calls on verified visible `hwnd`.
    unsafe {
        if IsIconic(hwnd) != 0 {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }

        if borderless_fullscreen && !is_window_covering_monitor(hwnd) {
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = WinMonitorInfo {
                cb_size: std::mem::size_of::<WinMonitorInfo>() as u32,
                rc_monitor: WinRect::default(),
                rc_work: WinRect::default(),
                dw_flags: 0,
            };
            if hmon != 0 && GetMonitorInfoW(hmon, &mut mi) != 0 {
                let mon_w = mi.rc_monitor.right - mi.rc_monitor.left;
                let mon_h = mi.rc_monitor.bottom - mi.rc_monitor.top;
                if mon_w > 0 && mon_h > 0 {
                    if GetMenu(hwnd) != 0 {
                        let _ = SetMenu(hwnd, 0);
                    }
                    let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                    let borderless_style = style
                        & !(WS_CAPTION
                            | WS_THICKFRAME
                            | WS_MINIMIZEBOX
                            | WS_MAXIMIZEBOX
                            | WS_SYSMENU);
                    let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, borderless_style);

                    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                    let clean_ex =
                        ex_style & !(WS_EX_DLGMODALFRAME | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE);
                    let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, clean_ex);

                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOP,
                        mi.rc_monitor.left,
                        mi.rc_monitor.top,
                        mon_w,
                        mon_h,
                        SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn prepare_window_geometry_seamless(_hwnd: isize, _borderless_fullscreen: bool) {}

/// Transfers foreground activation cleanly to `hwnd` belonging to `target_pid`.
#[cfg(windows)]
pub fn transfer_foreground_to_window(hwnd: isize, target_pid: u32) -> bool {
    const SW_SHOW: i32 = 5;
    if hwnd == 0 {
        return false;
    }
    // SAFETY: Standard Win32 foreground transfer on verified `hwnd`.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = AllowSetForegroundWindow(target_pid);
        force_focus_hwnd(hwnd);
    }
    true
}

#[cfg(not(windows))]
pub fn transfer_foreground_to_window(_hwnd: isize, _target_pid: u32) -> bool {
    false
}

/// Strips emulator window chrome into borderless fullscreen (if requested and not already
/// covering the display) and transfers foreground focus cleanly to `hwnd`.
#[cfg(windows)]
pub fn promote_window_seamless(hwnd: isize, target_pid: u32, borderless_fullscreen: bool) -> bool {
    if hwnd == 0 {
        return false;
    }
    prepare_window_geometry_seamless(hwnd, borderless_fullscreen);
    transfer_foreground_to_window(hwnd, target_pid)
}

#[cfg(not(windows))]
pub fn promote_window_seamless(
    _hwnd: isize,
    _target_pid: u32,
    _borderless_fullscreen: bool,
) -> bool {
    false
}

/// Transfers Win32 foreground focus reliably to `hwnd` using `AttachThreadInput` fallback
/// when another process owns the foreground thread.
#[cfg(windows)]
pub fn force_focus_hwnd(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    // SAFETY: Standard Win32 foreground transfer on a valid `hwnd`.
    unsafe {
        let fg = GetForegroundWindow();
        let current_tid = GetCurrentThreadId();
        let fg_tid = if fg != 0 {
            GetWindowThreadProcessId(fg, std::ptr::null_mut())
        } else {
            0
        };
        let target_tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());

        let attached_fg = fg_tid != 0 && fg_tid != current_tid;
        let attached_target = target_tid != 0 && target_tid != current_tid;
        if attached_fg {
            let _ = AttachThreadInput(current_tid, fg_tid, 1);
        }
        if attached_target {
            let _ = AttachThreadInput(current_tid, target_tid, 1);
        }

        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);

        if attached_target {
            let _ = AttachThreadInput(current_tid, target_tid, 0);
        }
        if attached_fg {
            let _ = AttachThreadInput(current_tid, fg_tid, 0);
        }
    }
}

#[cfg(not(windows))]
pub fn force_focus_hwnd(_hwnd: isize) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_win32_modal_dialogs_and_transient_progress_titles() {
        assert!(is_system_dialog_class("#32770"));
        assert!(!is_system_dialog_class("XeniaWindowClass"));
        assert!(!is_system_dialog_class("Qt662QWindowIcon"));
        assert!(is_transient_progress_title("Compiling PPU modules..."));
        assert!(is_transient_progress_title(
            "Xenia-canary (Preloading shaders…)"
        ));
        assert!(is_transient_progress_title(
            "Xenia-canary | Initializing..."
        ));
        assert!(!is_transient_progress_title(
            "Xenia-canary | Xbox Dashboard"
        ));
    }
}
