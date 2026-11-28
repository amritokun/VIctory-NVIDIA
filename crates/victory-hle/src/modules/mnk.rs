use super::{
    A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER,
    RIGHT_STICK, UP, VIEW, X, Y,
};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::Input::{
        GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE,
        RAWINPUTHEADER, RID_INPUT, RIM_TYPEMOUSE, RegisterRawInputDevices,
    },
    UI::{Input::KeyboardAndMouse::GetAsyncKeyState, WindowsAndMessaging as wm},
};

struct RawMouse {
    window: usize,
    delta: [i32; 2],
}

static RAW_MOUSE: Mutex<RawMouse> = Mutex::new(RawMouse { window: 0, delta: [0; 2] });

pub(crate) fn register_mouse(hwnd: HWND) {
    if !owns_cursor() {
        return;
    }
    let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: 0, hwndTarget: hwnd };
    // SAFETY: `device` contains the live title window and the generic desktop mouse usage.
    if unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) } != 0 {
        *RAW_MOUSE.lock().unwrap_or_else(|e| e.into_inner()) = RawMouse { window: hwnd as usize, delta: [0; 2] };
    } else {
        tracing::warn!("raw mouse registration failed; using cursor displacement for mouse look");
    }
}

pub(crate) fn raw_motion(hwnd: HWND, handle: HRAWINPUT) -> bool {
    let mut raw = RAW_MOUSE.lock().unwrap_or_else(|e| e.into_inner());
    if raw.window != hwnd as usize {
        return false;
    }
    let mut packet = RAWINPUT::default();
    let mut len = size_of::<RAWINPUT>() as u32;
    // SAFETY: the buffers are valid and the handle comes from this WM_INPUT message.
    let read = unsafe {
        GetRawInputData(handle, RID_INPUT, (&raw mut packet).cast(), &mut len, size_of::<RAWINPUTHEADER>() as u32)
    };
    if read != size_of::<RAWINPUT>() as u32 || packet.header.dwType != RIM_TYPEMOUSE {
        return false;
    }
    // SAFETY: the packet has identified its union member as a mouse.
    let mouse = unsafe { packet.data.mouse };
    if mouse.usFlags & MOUSE_MOVE_ABSOLUTE == 0 && !victory_gpu::SETTINGS_MENU_OPEN.load(Relaxed) {
        if mouse.lLastX != 0 || mouse.lLastY != 0 {
            static FIRST_MOTION: std::sync::Once = std::sync::Once::new();
            FIRST_MOTION.call_once(|| tracing::debug!("received relative raw mouse motion"));
        }
        raw.delta[0] = raw.delta[0].saturating_add(mouse.lLastX);
        raw.delta[1] = raw.delta[1].saturating_add(mouse.lLastY);
    }
    true
}

pub(crate) fn clear_mouse(hwnd: HWND) {
    let mut raw = RAW_MOUSE.lock().unwrap_or_else(|e| e.into_inner());
    if raw.window == hwnd as usize {
        raw.delta = [0; 2];
    }
}

fn take_motion(hwnd: HWND) -> Option<[i32; 2]> {
    let mut raw = RAW_MOUSE.lock().unwrap_or_else(|e| e.into_inner());
    (raw.window == hwnd as usize).then(|| std::mem::take(&mut raw.delta))
}

const BUTTONS: &[(&str, u32)] = &[
    ("A", A),
    ("B", B),
    ("X", X),
    ("Y", Y),
    ("LB", LEFT_SHOULDER),
    ("RB", RIGHT_SHOULDER),
    ("LS", LEFT_STICK),
    ("RS", RIGHT_STICK),
    ("Menu", MENU),
    ("View", VIEW),
    ("DpadUp", UP),
    ("DpadDown", DOWN),
    ("DpadLeft", LEFT),
    ("DpadRight", RIGHT),
];
const AXES: [&str; 6] = ["LT", "RT", "MoveLeft", "MoveRight", "MoveDown", "MoveUp"];

struct Bindings {
    buttons: Vec<(u8, u32)>,
    axes: [Vec<u8>; 6],
    sensitivity: f32,
}

fn key(name: &str) -> Option<u8> {
    let name = name.trim().to_ascii_uppercase();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(name.as_bytes()[0]);
    }
    if let Some(hex) = name.strip_prefix("0X") {
        return u8::from_str_radix(hex, 16)
            .ok()
            .filter(|v| *v > 0 && *v < 255);
    }
    Some(match name.as_str() {
        "MOUSE1" => 1,
        "MOUSE2" => 2,
        "MOUSE3" => 4,
        "MOUSE4" => 5,
        "MOUSE5" => 6,
        "BACKSPACE" => 8,
        "TAB" => 9,
        "ENTER" => 13,
        "SHIFT" => 16,
        "CTRL" => 17,
        "ALT" => 18,
        "ESC" => 27,
        "SPACE" => 32,
        "LEFT" => 37,
        "UP" => 38,
        "RIGHT" => 39,
        "DOWN" => 40,
        _ => return None,
    })
}

fn parse(file: &str) -> Result<Bindings, String> {
    let mut b = Bindings {
        buttons: Vec::new(),
        axes: Default::default(),
        sensitivity: 0.045,
    };
    for (i, line) in file.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let err = || format!("Invalid binding on line {}: {}", i + 1, line);
        let (out, input) = line.split_once('=').ok_or_else(err)?;
        let out = out.trim();
        if out.eq_ignore_ascii_case("Sensitivity") {
            b.sensitivity = input
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|s| s.is_finite() && *s > 0.0)
                .ok_or_else(err)?;
            continue;
        }
        let keys = input
            .split(',')
            .map(|k| key(k).ok_or_else(err))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some((_, bit)) = BUTTONS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(out))
        {
            b.buttons.extend(keys.into_iter().map(|k| (k, *bit)));
        } else {
            let index = AXES
                .iter()
                .position(|s| s.eq_ignore_ascii_case(out))
                .ok_or_else(err)?;
            b.axes[index].extend(keys);
        }
    }
    Ok(b)
}

fn load() -> Option<Bindings> {
    let file = std::env::var_os("VICTORY_MNK_BINDINGS")?;
    match std::fs::read_to_string(file)
        .map_err(|e| e.to_string())
        .and_then(|s| parse(&s))
    {
        Ok(b) => Some(b),
        Err(e) => {
            eprintln!("Mouse and keyboard disabled: {e}");
            None
        }
    }
}

/// The bindings, read again each time F1's KEY BINDINGS wrote the file
/// (`victory_gpu::MNK_BINDINGS_CHANGED`); a file that no longer reads keeps the last ones.
fn config() -> Option<Arc<Bindings>> {
    static CONFIG: Mutex<(u32, Option<Option<Arc<Bindings>>>)> = Mutex::new((0, None));
    let changed = victory_gpu::MNK_BINDINGS_CHANGED.load(Relaxed);
    let mut c = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    match &c.1 {
        None => *c = (changed, Some(load().map(Arc::new))),
        Some(Some(_)) if c.0 != changed => {
            c.0 = changed;
            if let Some(b) = load() {
                c.1 = Some(Some(Arc::new(b)));
            }
        }
        _ => {}
    }
    c.1.clone().flatten()
}

pub(crate) fn enabled() -> bool {
    config().is_some()
}

pub(crate) fn owns_cursor() -> bool {
    victory_core::pad::stock_mouse_look() || enabled()
}

const STOCK_SENSITIVITY: f32 = 0.12;

pub(super) fn stock_sensitivity() -> f32 {
    static SENSITIVITY: OnceLock<f32> = OnceLock::new();
    *SENSITIVITY.get_or_init(|| {
        std::env::var("VICTORY_MOUSE_SENSITIVITY")
            .ok()
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| (0.001..=2.0).contains(value))
            .unwrap_or(STOCK_SENSITIVITY)
    })
}

#[derive(Default)]
struct Mouse {
    window: usize,
    velocity: [f32; 2],
    stick: [f32; 2],
    last: Option<Instant>,
    last_motion: Option<Instant>,
    centered: bool,
}
fn mouse() -> std::sync::MutexGuard<'static, Mouse> {
    static STATE: OnceLock<Mutex<Mouse>> = OnceLock::new();
    STATE.get_or_init(Default::default).lock().unwrap()
}

// Sample cursor displacement on the input polling thread, independently of frame delivery.
fn recenter(hwnd: HWND, only_at_edge: bool) -> Option<[i32; 2]> {
    let mut rect = RECT::default();
    let mut cursor = POINT::default();
    unsafe {
        if wm::GetClientRect(hwnd, &mut rect) == 0 || rect.right <= 0 || rect.bottom <= 0 {
            return None;
        }
        let mut center = POINT {
            x: rect.right / 2,
            y: rect.bottom / 2,
        };
        if windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut center) == 0
            || wm::GetCursorPos(&mut cursor) == 0
            || wm::GetForegroundWindow() != hwnd
        {
            return None;
        }
        let delta = [cursor.x - center.x, cursor.y - center.y];
        if only_at_edge && delta[0].abs() < rect.right / 2 - 16 && delta[1].abs() < rect.bottom / 2 - 16 {
            return Some(delta);
        }
        if delta != [0, 0] && wm::SetCursorPos(center.x, center.y) == 0 {
            return None;
        }
        Some(delta)
    }
}

impl Mouse {
    fn update_look(&mut self, delta: [i32; 2], now: Instant, elapsed: Duration, sensitivity: f32) {
        let seconds = elapsed.as_secs_f32();
        let mut sample_seconds = seconds;
        if delta != [0, 0] {
            if let Some(previous) = self.last_motion {
                // The window can dispatch several packets together on a slow frame.
                let interval = now.duration_since(previous).as_secs_f32();
                if interval < 0.040 {
                    sample_seconds = sample_seconds.max(interval.min(0.032));
                }
            }
            self.last_motion = Some(now);
        }
        if self
            .last_motion
            .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(40))
        {
            self.velocity = [0.0; 2];
            self.stick = [0.0; 2];
            return;
        }
        let weight = -(-seconds / 0.014).exp_m1();
        // Filter velocity before limiting it. Clamping bursts first loses motion at low FPS.
        for (v, d) in self
            .velocity
            .iter_mut()
            .zip([delta[0] as f32, -(delta[1] as f32)])
        {
            let target = d * sensitivity * 0.008 / sample_seconds;
            *v += weight * (target - *v);
        }
        let length = self.velocity[0].hypot(self.velocity[1]);
        if length <= 0.001 {
            self.stick = [0.0; 2];
        } else {
            // Ease through the stick dead zone and into the maximum turn rate.
            let speed = -(-length).exp_m1();
            let dead_zone = 0.20 * -(-length / 0.04).exp_m1();
            let gain = (speed + (1.0 - speed) * dead_zone) / length;
            self.stick = self.velocity.map(|v| v * gain);
        }
    }
}
pub(super) fn look(sensitivity: f32) -> Option<[f32; 2]> {
    let mut m = mouse();
    // F1 open: the mouse is left free and no key reaches the game.
    if victory_gpu::SETTINGS_MENU_OPEN.load(Relaxed) {
        *m = Mouse::default();
        return None;
    }
    let hwnd = unsafe { wm::GetForegroundWindow() };
    let mut pid = 0;
    unsafe { wm::GetWindowThreadProcessId(hwnd, &mut pid) };
    if hwnd.is_null() || pid != std::process::id() {
        *m = Mouse::default();
        return None;
    }
    if m.window != hwnd as usize {
        *m = Mouse {
            window: hwnd as usize,
            ..Default::default()
        };
    }
    let now = Instant::now();
    let elapsed = m
        .last
        .map_or(Duration::from_millis(8), |last| now.duration_since(last));
    if elapsed >= Duration::from_millis(8) {
        let raw = take_motion(hwnd);
        let displacement = recenter(hwnd, raw.is_some());
        // Keep the cursor in the window. The warp itself never contributes to raw motion.
        let delta = raw.unwrap_or_else(|| {
            if m.centered { displacement.unwrap_or_default() } else { [0, 0] }
        });
        m.centered = displacement.is_some();
        m.update_look(delta, now, elapsed, sensitivity);
        m.last = Some(now);
    }
    Some(m.stick)
}

pub(super) fn sample() -> Option<PadState> {
    let b = config()?;
    let Some([right_x, right_y]) = look(b.sensitivity) else {
        return Some(PadState::default());
    };
    let held = |vk: u8| (unsafe { GetAsyncKeyState(vk.into()) }) < 0;
    let axes = b
        .axes
        .each_ref()
        .map(|keys| u8::from(keys.iter().copied().any(held)) as f32);
    Some(PadState {
        buttons: b
            .buttons
            .iter()
            .filter(|(vk, _)| held(*vk))
            .fold(0, |v, (_, bit)| v | bit),
        left_trigger: axes[0],
        right_trigger: axes[1],
        left_x: axes[3] - axes[2],
        left_y: axes[5] - axes[4],
        right_x,
        right_y,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_motion_and_release() {
        let mut m = Mouse::default();
        let start = Instant::now();
        let dt = Duration::from_millis(8);
        m.update_look([1, 0], start, dt, 0.135);
        assert!(m.stick[0] > 0.0 && m.stick[0] < 0.3);
        for i in 1..12 {
            m.update_look([20, -20], start + dt * i, dt, 0.135);
        }
        assert!((m.stick[0] - m.stick[1]).abs() < 0.001);
        assert!(m.stick[0].hypot(m.stick[1]) > 0.9);
        m.update_look([0, 0], start + dt * 12, dt, 0.135);
        assert!(m.stick[0] > 0.0);
        m.update_look([0, 0], start + dt * 17, dt, 0.135);
        assert_eq!(m.stick, [0.0; 2]);
    }

    #[test]
    fn stock_look_responds_to_a_small_movement() {
        let mut mouse = Mouse::default();
        let now = Instant::now();
        let tick = Duration::from_millis(8);
        mouse.update_look([1, 0], now, tick, STOCK_SENSITIVITY);
        let first = mouse.stick[0];
        assert!((0.18..0.30).contains(&first));
        mouse.update_look([3, 0], now + tick, tick, STOCK_SENSITIVITY);
        assert!(mouse.stick[0] > first);
        assert_eq!(mouse.stick[1], 0.0);
    }

    #[test]
    fn shipped_profile_maps_triggers_and_vehicle() {
        let b = parse(include_str!("../../../../bindings.ini")).unwrap();
        assert_eq!(b.axes[1], [1]);
        assert_eq!(b.axes[0], [2]);
        assert!(b.buttons.contains(&(b'F', Y)));
        assert!(parse("RT=NotAKey").is_err());
    }
}
