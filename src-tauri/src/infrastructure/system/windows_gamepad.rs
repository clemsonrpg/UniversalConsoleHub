use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamepadGlyphFamily {
    Xbox,
    PlayStation,
    Nintendo,
    Generic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedGamepadInfo {
    pub slot: u32,
    pub name: String,
    pub backend: String,
    pub glyph_family: GamepadGlyphFamily,
    pub connected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamepadNavAction {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    Secondary,
    ContextMenu,
    PrevTab,
    NextTab,
    PagePrev,
    PageNext,
    QuickMenu,
    ToggleMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamepadActionEvent {
    pub slot: u32,
    pub action: GamepadNavAction,
    pub glyph_family: GamepadGlyphFamily,
    pub repeated: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartialGamepadConfigJson {
    deadzone: Option<f32>,
    repeat_delay_ms: Option<u64>,
    repeat_interval_ms: Option<u64>,
    button_map: Option<HashMap<String, GamepadNavAction>>,
}

#[derive(Debug, Clone)]
pub struct GamepadRuntimeConfig {
    pub deadzone: f32,
    pub repeat_delay: Duration,
    pub repeat_interval: Duration,
    pub south: GamepadNavAction,
    pub east: GamepadNavAction,
    pub west: GamepadNavAction,
    pub north: GamepadNavAction,
    pub lb: GamepadNavAction,
    pub rb: GamepadNavAction,
    pub lt: GamepadNavAction,
    pub rt: GamepadNavAction,
    pub back: GamepadNavAction,
    pub start: GamepadNavAction,
}

impl Default for GamepadRuntimeConfig {
    fn default() -> Self {
        Self {
            deadzone: 0.24,
            repeat_delay: Duration::from_millis(320),
            repeat_interval: Duration::from_millis(105),
            south: GamepadNavAction::Confirm,
            east: GamepadNavAction::Back,
            west: GamepadNavAction::Secondary,
            north: GamepadNavAction::ContextMenu,
            lb: GamepadNavAction::PrevTab,
            rb: GamepadNavAction::NextTab,
            lt: GamepadNavAction::PagePrev,
            rt: GamepadNavAction::PageNext,
            back: GamepadNavAction::ToggleMode,
            start: GamepadNavAction::QuickMenu,
        }
    }
}

/// Applies a scaled radial deadzone to a normalized analog stick pair `[-1.0, 1.0]`.
/// Values inside `inner_deadzone` return `(0.0, 0.0)` cleanly so stick drift never scrolls UI.
pub fn apply_scaled_radial_deadzone(x: f32, y: f32, inner_deadzone: f32) -> (f32, f32) {
    let dz = inner_deadzone.clamp(0.05, 0.75);
    let mag = (x * x + y * y).sqrt();
    if mag < dz || mag == 0.0 {
        return (0.0, 0.0);
    }
    let scaled = ((mag - dz) / (1.0 - dz)).clamp(0.0, 1.0);
    let nx = (x / mag) * scaled;
    let ny = (y / mag) * scaled;
    (nx.clamp(-1.0, 1.0), ny.clamp(-1.0, 1.0))
}

/// Resolves a scaled Left Analog Stick vector to at most ONE dominant cardinal direction
/// with hysteresis so diagonal tilting never zig-zags across two axes simultaneously.
/// Note: in XInput coordinates, `+y` is UP and `-y` is DOWN.
pub fn resolve_cardinal_stick_xinput(
    sx: f32,
    sy: f32,
    previous: Option<GamepadNavAction>,
) -> Option<GamepadNavAction> {
    let actuate = 0.42_f32;
    let release = 0.26_f32;
    let mag = sx.hypot(sy);

    if mag < release {
        return None;
    }

    if let Some(prev) = previous {
        let still_held = match prev {
            GamepadNavAction::Up => sy > release && sy.abs() >= sx.abs() * 0.85,
            GamepadNavAction::Down => sy < -release && sy.abs() >= sx.abs() * 0.85,
            GamepadNavAction::Left => sx < -release && sx.abs() >= sy.abs() * 0.85,
            GamepadNavAction::Right => sx > release && sx.abs() >= sy.abs() * 0.85,
            _ => false,
        };
        if still_held {
            return Some(prev);
        }
    }

    if mag < actuate {
        return None;
    }

    if sx.abs() >= sy.abs() {
        if sx > 0.0 {
            Some(GamepadNavAction::Right)
        } else {
            Some(GamepadNavAction::Left)
        }
    } else if sy > 0.0 {
        Some(GamepadNavAction::Up)
    } else {
        Some(GamepadNavAction::Down)
    }
}

fn is_action_repeatable(action: GamepadNavAction) -> bool {
    matches!(
        action,
        GamepadNavAction::Up
            | GamepadNavAction::Down
            | GamepadNavAction::Left
            | GamepadNavAction::Right
            | GamepadNavAction::PrevTab
            | GamepadNavAction::NextTab
            | GamepadNavAction::PagePrev
            | GamepadNavAction::PageNext
    )
}

#[derive(Debug, Clone)]
pub struct RepeatGate {
    initial_delay: Duration,
    repeat_interval: Duration,
    states: HashMap<GamepadNavAction, (Instant, Instant)>,
}

impl RepeatGate {
    pub fn new(initial_delay: Duration, repeat_interval: Duration) -> Self {
        Self {
            initial_delay,
            repeat_interval,
            states: HashMap::new(),
        }
    }

    pub fn set_timings(&mut self, initial_delay: Duration, repeat_interval: Duration) {
        self.initial_delay = initial_delay;
        self.repeat_interval = repeat_interval;
    }

    /// Evaluates whether a held action should fire right now (`Some(repeated)` or `None`).
    /// Non-repeatable actions (`repeatable = false`) fire strictly once per press (rising edge).
    pub fn update(
        &mut self,
        action: GamepadNavAction,
        pressed: bool,
        repeatable: bool,
        now: Instant,
    ) -> Option<bool> {
        if !pressed {
            self.states.remove(&action);
            return None;
        }
        match self.states.get_mut(&action) {
            None => {
                self.states.insert(action, (now, now));
                Some(false)
            }
            Some((first_at, last_fired_at)) => {
                if !repeatable {
                    return None;
                }
                if now.duration_since(*first_at) >= self.initial_delay
                    && now.duration_since(*last_fired_at) >= self.repeat_interval
                {
                    *last_fired_at = now;
                    Some(true)
                } else {
                    None
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.states.clear();
    }
}

/// Tracks a deliberate simultaneous hold of `Back/View + Start/Menu` (1.8s) while a console
/// session is active, enabling mouse-free couch return to Universal Console Hub without
/// interfering with normal single-button presses in gameplay.
#[derive(Debug, Clone)]
pub struct ExitChordTracker {
    hold_duration: Duration,
    held_since: Option<Instant>,
    fired: bool,
}

impl ExitChordTracker {
    pub fn new(hold_duration: Duration) -> Self {
        Self {
            hold_duration,
            held_since: None,
            fired: false,
        }
    }

    pub fn update(&mut self, chord_pressed: bool, now: Instant) -> bool {
        if !chord_pressed {
            self.held_since = None;
            self.fired = false;
            return false;
        }
        let start = *self.held_since.get_or_insert(now);
        if !self.fired && now.duration_since(start) >= self.hold_duration {
            self.fired = true;
            return true;
        }
        false
    }

    pub fn reset(&mut self) {
        self.held_since = None;
        self.fired = false;
    }
}

type ExitChordCallback = Arc<dyn Fn() + Send + Sync>;

/// Non-exclusive Windows XInput poller with graceful emulator handoff (`pause` / `resume_with_drain`),
/// foreground window guard, dominant cardinal stick lock, live user config, right-stick scroll,
/// and couch-friendly Back+Start hold exit chord.
pub struct WindowsGamepadMonitor {
    paused: AtomicBool,
    drain_until: Mutex<Option<Instant>>,
    connected: Mutex<Vec<ConnectedGamepadInfo>>,
    config: Mutex<GamepadRuntimeConfig>,
    exit_chord_callback: Mutex<Option<ExitChordCallback>>,
    running: AtomicBool,
}

impl Default for WindowsGamepadMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsGamepadMonitor {
    pub fn new() -> Self {
        Self {
            paused: AtomicBool::new(false),
            drain_until: Mutex::new(None),
            connected: Mutex::new(Vec::new()),
            config: Mutex::new(GamepadRuntimeConfig::default()),
            exit_chord_callback: Mutex::new(None),
            running: AtomicBool::new(false),
        }
    }

    /// Registers a callback triggered when the player holds `Back/View + Start/Menu` together
    /// for 1.8s during an active emulator session to gracefully return to the Hub.
    pub fn set_exit_chord_callback(&self, cb: ExitChordCallback) {
        if let Ok(mut guard) = self.exit_chord_callback.lock() {
            *guard = Some(cb);
        }
    }

    /// Live-updates XInput deadzone, repeat timings, and button remappings from `gamepad.config_json`.
    pub fn apply_config_json(&self, raw_json: &str) {
        let Ok(parsed) = serde_json::from_str::<PartialGamepadConfigJson>(raw_json) else {
            return;
        };
        let Ok(mut cfg) = self.config.lock() else {
            return;
        };
        if let Some(dz) = parsed.deadzone {
            cfg.deadzone = dz.clamp(0.10, 0.55);
        }
        if let Some(delay) = parsed.repeat_delay_ms {
            cfg.repeat_delay = Duration::from_millis(delay.clamp(180, 700));
        }
        if let Some(interval) = parsed.repeat_interval_ms {
            cfg.repeat_interval = Duration::from_millis(interval.clamp(60, 300));
        }
        if let Some(map) = parsed.button_map {
            if let Some(&v) = map.get("south") {
                cfg.south = v;
            }
            if let Some(&v) = map.get("east") {
                cfg.east = v;
            }
            if let Some(&v) = map.get("west") {
                cfg.west = v;
            }
            if let Some(&v) = map.get("north") {
                cfg.north = v;
            }
            if let Some(&v) = map.get("lb") {
                cfg.lb = v;
            }
            if let Some(&v) = map.get("rb") {
                cfg.rb = v;
            }
            if let Some(&v) = map.get("lt") {
                cfg.lt = v;
            }
            if let Some(&v) = map.get("rt") {
                cfg.rt = v;
            }
            if let Some(&v) = map.get("back") {
                cfg.back = v;
            }
            if let Some(&v) = map.get("start") {
                cfg.start = v;
            }
        }
    }

    /// Suspends hub gamepad processing immediately before launching an emulator (zero ghost input).
    pub fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }

    /// Resumes hub gamepad processing after an emulator exits with an input-drain cooldown so
    /// trailing presses inside the game never trigger accidental Hub confirmations.
    pub fn resume_with_drain(&self, cooldown: Duration) {
        if let Ok(mut guard) = self.drain_until.lock() {
            *guard = Some(Instant::now() + cooldown);
        }
        self.paused.store(false, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn list_connected_gamepads(&self) -> Vec<ConnectedGamepadInfo> {
        self.connected.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn start_with_tauri(self: &Arc<Self>, app_handle: AppHandle) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let monitor = Arc::clone(self);
        std::thread::Builder::new()
            .name("uch-xinput-poller".to_string())
            .spawn(move || {
                monitor.poll_loop(app_handle);
            })
            .ok();
    }

    #[cfg(target_os = "windows")]
    fn poll_loop(&self, app_handle: AppHandle) {
        let Some(xinput_fn) = load_xinput_get_state() else {
            return;
        };
        let mut gates: [RepeatGate; 4] = std::array::from_fn(|_| {
            RepeatGate::new(Duration::from_millis(320), Duration::from_millis(105))
        });
        let mut exit_chords: [ExitChordTracker; 4] =
            std::array::from_fn(|_| ExitChordTracker::new(Duration::from_millis(1800)));
        let mut stick_dirs: [Option<GamepadNavAction>; 4] = [None; 4];
        let mut last_devices: Vec<ConnectedGamepadInfo> = Vec::new();
        let mut focus_check_tick: u8 = 0;
        let mut window_focused = true;

        loop {
            std::thread::sleep(Duration::from_millis(16));
            let now = Instant::now();

            // Refresh foreground window focus check every ~64ms so background Hub never steals gamepad
            focus_check_tick = focus_check_tick.wrapping_add(1);
            if focus_check_tick % 4 == 0 {
                window_focused = app_handle
                    .get_webview_window("main")
                    .and_then(|w| w.is_focused().ok())
                    .unwrap_or(true);
            }

            let draining = self
                .drain_until
                .lock()
                .ok()
                .and_then(|g| *g)
                .is_some_and(|until| now < until);

            let cfg = self.config.lock().map(|c| c.clone()).unwrap_or_default();

            let mut current_devices = Vec::new();
            for slot in 0..4u32 {
                let mut state = XInputState::default();
                // SAFETY: `xinput_fn` was resolved from a loaded system XInput DLL with matching ABI.
                let code = unsafe { xinput_fn(slot, &mut state as *mut XInputState) };
                if code == 0 {
                    current_devices.push(ConnectedGamepadInfo {
                        slot,
                        name: format!("XInput Controller #{}", slot + 1),
                        backend: "xinput".to_string(),
                        glyph_family: GamepadGlyphFamily::Xbox,
                        connected: true,
                    });

                    let is_paused = self.paused.load(Ordering::SeqCst);
                    if is_paused {
                        gates[slot as usize].clear();
                        stick_dirs[slot as usize] = None;
                        // While an emulator owns the gamepad, watch strictly for deliberate 1.8s
                        // simultaneous Back (0x0020) + Start (0x0010) hold to return cleanly to Hub.
                        let chord_down = (state.gamepad.buttons & 0x0030) == 0x0030;
                        if exit_chords[slot as usize].update(chord_down, now) {
                            let _ = app_handle.emit("session:exit-chord", slot);
                            if let Ok(guard) = self.exit_chord_callback.lock() {
                                if let Some(cb) = guard.as_ref() {
                                    cb();
                                }
                            }
                        }
                        continue;
                    }
                    exit_chords[slot as usize].reset();

                    if draining || !window_focused {
                        gates[slot as usize].clear();
                        stick_dirs[slot as usize] = None;
                        continue;
                    }

                    let pad = &state.gamepad;
                    let lx = f32::from(pad.thumb_lx) / 32767.0;
                    let ly = f32::from(pad.thumb_ly) / 32767.0;
                    let (sx, sy) = apply_scaled_radial_deadzone(lx, ly, cfg.deadzone);
                    let stick_dir =
                        resolve_cardinal_stick_xinput(sx, sy, stick_dirs[slot as usize]);
                    stick_dirs[slot as usize] = stick_dir;

                    // Right analog stick smooth scrolling
                    let rx = f32::from(pad.thumb_rx) / 32767.0;
                    let ry = f32::from(pad.thumb_ry) / 32767.0;
                    let (_rsx, rsy) = apply_scaled_radial_deadzone(rx, ry, 0.28);
                    if rsy.abs() > 0.15 {
                        // In XInput +ry is UP -> negative scroll delta; -ry is DOWN -> positive scroll delta
                        let delta_y = (-rsy * 22.0).round() as i32;
                        if delta_y != 0 {
                            let _ = app_handle.emit("gamepad:scroll", delta_y);
                        }
                    }

                    let buttons = pad.buttons;
                    let mut pressed_map: HashMap<GamepadNavAction, bool> = HashMap::new();
                    let mut mark = |act: GamepadNavAction, is_down: bool| {
                        let entry = pressed_map.entry(act).or_insert(false);
                        if is_down {
                            *entry = true;
                        }
                    };

                    // D-Pad + dominant cardinal Left Stick
                    mark(
                        GamepadNavAction::Up,
                        (buttons & 0x0001) != 0 || stick_dir == Some(GamepadNavAction::Up),
                    );
                    mark(
                        GamepadNavAction::Down,
                        (buttons & 0x0002) != 0 || stick_dir == Some(GamepadNavAction::Down),
                    );
                    mark(
                        GamepadNavAction::Left,
                        (buttons & 0x0004) != 0 || stick_dir == Some(GamepadNavAction::Left),
                    );
                    mark(
                        GamepadNavAction::Right,
                        (buttons & 0x0008) != 0 || stick_dir == Some(GamepadNavAction::Right),
                    );

                    // Configurable buttons
                    mark(cfg.start, (buttons & 0x0010) != 0);
                    mark(cfg.back, (buttons & 0x0020) != 0);
                    mark(cfg.lb, (buttons & 0x0100) != 0);
                    mark(cfg.rb, (buttons & 0x0200) != 0);
                    mark(cfg.south, (buttons & 0x1000) != 0);
                    mark(cfg.east, (buttons & 0x2000) != 0);
                    mark(cfg.west, (buttons & 0x4000) != 0);
                    mark(cfg.north, (buttons & 0x8000) != 0);
                    mark(cfg.lt, pad.left_trigger > 120);
                    mark(cfg.rt, pad.right_trigger > 120);

                    let gate = &mut gates[slot as usize];
                    gate.set_timings(cfg.repeat_delay, cfg.repeat_interval);

                    const ALL_ACTIONS: &[GamepadNavAction] = &[
                        GamepadNavAction::Up,
                        GamepadNavAction::Down,
                        GamepadNavAction::Left,
                        GamepadNavAction::Right,
                        GamepadNavAction::Confirm,
                        GamepadNavAction::Back,
                        GamepadNavAction::Secondary,
                        GamepadNavAction::ContextMenu,
                        GamepadNavAction::PrevTab,
                        GamepadNavAction::NextTab,
                        GamepadNavAction::PagePrev,
                        GamepadNavAction::PageNext,
                        GamepadNavAction::QuickMenu,
                        GamepadNavAction::ToggleMode,
                    ];

                    for &action in ALL_ACTIONS {
                        let is_pressed = pressed_map.get(&action).copied().unwrap_or(false);
                        if let Some(repeated) =
                            gate.update(action, is_pressed, is_action_repeatable(action), now)
                        {
                            let _ = app_handle.emit(
                                "gamepad:action",
                                GamepadActionEvent {
                                    slot,
                                    action,
                                    glyph_family: GamepadGlyphFamily::Xbox,
                                    repeated,
                                },
                            );
                        }
                    }
                } else {
                    gates[slot as usize].clear();
                    exit_chords[slot as usize].reset();
                    stick_dirs[slot as usize] = None;
                }
            }

            if current_devices != last_devices {
                if let Ok(mut guard) = self.connected.lock() {
                    *guard = current_devices.clone();
                }
                let _ = app_handle.emit("gamepad:devices", &current_devices);
                last_devices = current_devices;
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn poll_loop(&self, _app_handle: AppHandle) {}
}

#[cfg(target_os = "windows")]
#[repr(C)]
#[derive(Default)]
struct XInputGamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}

#[cfg(target_os = "windows")]
#[repr(C)]
#[derive(Default)]
struct XInputState {
    packet_number: u32,
    gamepad: XInputGamepad,
}

#[cfg(target_os = "windows")]
type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

#[cfg(target_os = "windows")]
fn load_xinput_get_state() -> Option<XInputGetStateFn> {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    }

    for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
        let wide: Vec<u16> = dll.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: Null-terminated UTF-16 DLL name passed to Win32 `LoadLibraryW`.
        let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
        if handle.is_null() {
            continue;
        }
        // SAFETY: Null-terminated ASCII symbol name on valid HMODULE returned by `LoadLibraryW`.
        let proc = unsafe { GetProcAddress(handle, c"XInputGetState".as_ptr().cast::<u8>()) };
        if !proc.is_null() {
            // SAFETY: Symbol `XInputGetState` has exact Win32 ABI `extern "system" fn(u32, *mut XInputState) -> u32`.
            let f: XInputGetStateFn = unsafe { std::mem::transmute(proc) };
            return Some(f);
        }
    }
    None
}
