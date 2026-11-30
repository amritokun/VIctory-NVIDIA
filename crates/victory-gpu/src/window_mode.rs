//! The Window Mode row of the game's Settings > DISPLAY page, applied to
//! the title's window: 0 Windowed (an overlapped window, as the title made
//! it), 1 Borderless (a popup at the game's output size, centred on its
//! monitor) and 2 Fullscreen (a popup covering the monitor; the picture is
//! scaled to it — there is no exclusive mode, see docs/pc-settings.md).
//!
//! The game cannot do this itself (it has no window-mode code at all). The
//! row is VIctory's own (`crate::pc_rows`), its choice never written to the
//! game's settings: the layer reads it on the present thread
//! ([`crate::display_settings::poll`]) and posts a change to the window's
//! own thread; the window procedure there — ours, in front of the title's,
//! or the fallback window's — hands it to [`handle`], which restyles. A
//! window's style and place are only ever changed on the thread that owns
//! it: `SetWindowPos` from another thread sends that thread messages and
//! waits for them, which would hold the present thread on a busy title
//! thread.
//!
//! Fullscreen also takes the Refresh Rate row's rate: its monitor is
//! switched to it at the monitor's current resolution ([`refresh_rate`]),
//! on the window's thread too (a mode change holds its caller for about a
//! second), and the monitor's own mode is put back when the window leaves
//! Fullscreen, when it is destroyed and when the title ends
//! ([`restore_refresh_rate`]).
//!
//! The swap chain's buffers keep the game's output size whatever the
//! window's: Windows scales the picture to the window, so a mode change
//! makes no new buffers, and frame generation runs on across it.
//!
//! Only with the PC settings feature on; with `VICTORY_FULLSCREEN=1` the
//! window keeps that switch's popup and the row is not followed.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, TryLockError};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

const WINDOWED: u32 = 0;
const BORDERLESS: u32 = 1;
const FULLSCREEN: u32 = 2;

/// The extended styles a popup loses: the window's edges.
const EDGES: u32 = wm::WS_EX_CLIENTEDGE | wm::WS_EX_WINDOWEDGE | wm::WS_EX_DLGMODALFRAME | wm::WS_EX_STATICEDGE;

/// The mode the window was last asked to take. Every window starts
/// windowed (as the title, or the fallback, made it).
static REQUESTED: AtomicU32 = AtomicU32::new(WINDOWED);
/// The window changes are posted to (0: none yet).
static TARGET: AtomicUsize = AtomicUsize::new(0);
/// The presented output's size, packed `w | h << 32` (0 before the first
/// present).
static OUTPUT: AtomicU64 = AtomicU64::new(0);
/// The window's own style and extended style from before it was first a
/// popup, packed `style | ex << 32` (0: it never was one): what Windowed
/// puts back.
static OWN_STYLE: AtomicU64 = AtomicU64::new(0);
/// The message a change is posted as (`wparam`: the mode): a registered
/// one, so none the title's own procedure uses. Registered at the first
/// post; until then no message is ours (0: the registration failed).
static MESSAGE: OnceLock<u32> = OnceLock::new();
/// The Refresh Rate row's rate, packed `num | den << 32`: what Fullscreen
/// makes its monitor's rate of ([`fullscreen_rate`]) — a chosen rate, else
/// the committed refreshRate where the row was never chosen. Set before a
/// change is posted, read where it is applied.
static REFRESH: AtomicU64 = AtomicU64::new(0);
/// What Fullscreen did to a monitor's refresh rate ([`refresh_rate`]).
static RATE: Mutex<Rate> = Mutex::new(Rate { changed: None, refused: None });

/// What Fullscreen did to a monitor's refresh rate.
struct Rate {
    /// The monitor whose rate it changed, with that monitor's own mode from
    /// before the first change: what [`Rate::restore`] puts back.
    changed: Option<Changed>,
    /// The last rate it could not take, as `(hz, width, height)`: each
    /// refusal is logged once.
    refused: Option<(u32, u32, u32)>,
}

/// A monitor whose refresh rate Fullscreen changed.
struct Changed {
    /// Its display device's name (`\\.\DISPLAY1`), NUL-terminated.
    device: [u16; 32],
    /// The mode it was in before the first change.
    own: gdi::DEVMODEW,
}

/// The row's value as a mode: anything but Borderless or Fullscreen is
/// Windowed.
fn mode_of(value: u32) -> u32 {
    if matches!(value, BORDERLESS | FULLSCREEN) { value } else { WINDOWED }
}

/// A top-level window the title just made, on the thread that made it:
/// when the game's settings collection is there already, a borderless or
/// fullscreen row is taken at once (Fullscreen with its refresh rate). Later
/// changes come from the present thread's poll ([`set`]). Nothing with the
/// feature off.
pub fn created(hwnd: usize) {
    let Some(window) = crate::display_settings::window() else {
        return;
    };
    let mode = mode_of(window.mode);
    TARGET.store(hwnd, Ordering::Relaxed);
    REFRESH.store(packed(window.refresh), Ordering::Relaxed);
    if mode != WINDOWED {
        REQUESTED.store(mode, Ordering::Relaxed);
        apply(hwnd, mode);
    }
}

/// The window the presenter shows in (the title's, or the fallback one),
/// from the present thread: changes are posted to it. A window other than
/// the last one is sent the mode asked for so far.
pub fn set_target(hwnd: usize) {
    if TARGET.swap(hwnd, Ordering::Relaxed) != hwnd {
        let mode = REQUESTED.load(Ordering::Relaxed);
        if mode != WINDOWED {
            post(hwnd, mode);
        }
    }
}

/// The display the game's window is on (the nearest to it), by device
/// name: the one whose refresh rate Fullscreen changes ([`refresh_rate`])
/// and whose modes and rates the Resolution and Refresh Rate rows offer
/// (`display_settings::modes`). None before the window is there.
pub fn display() -> Option<[u16; 32]> {
    let hwnd = TARGET.load(Ordering::Relaxed);
    if hwnd == 0 {
        return None;
    }
    // SAFETY: a window handle (a stale one makes MonitorFromWindow fall
    // back to the nearest monitor, or fail with null).
    let monitor = unsafe { gdi::MonitorFromWindow(hwnd as HWND, gdi::MONITOR_DEFAULTTONEAREST) };
    if monitor.is_null() {
        return None;
    }
    let mut last = DISPLAY.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, device)) = *last
        && at == monitor as usize
    {
        return Some(device);
    }
    let mut info = gdi::MONITORINFOEXW {
        monitorInfo: gdi::MONITORINFO {
            cbSize: size_of::<gdi::MONITORINFOEXW>() as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: a monitor handle and a MONITORINFOEXW of the size given.
    if unsafe { gdi::GetMonitorInfoW(monitor, (&raw mut info).cast()) } == 0 {
        return None;
    }
    *last = Some((monitor as usize, info.szDevice));
    Some(info.szDevice)
}

/// The monitor [`display`] last found the window on, and its device name:
/// the name is asked again only when the window is on another monitor.
static DISPLAY: Mutex<Option<(usize, [u16; 32])>> = Mutex::new(None);

/// What the rows ask of the window ([`crate::display_settings::window`]),
/// from the present thread's poll: a change of mode, or of the refresh rate
/// while Fullscreen, is posted to the window's thread.
pub fn set(window: crate::display_settings::Window) {
    let mode = mode_of(window.mode);
    let refresh = packed(window.refresh);
    let refresh_changed = REFRESH.swap(refresh, Ordering::Relaxed) != refresh;
    if REQUESTED.swap(mode, Ordering::Relaxed) != mode {
        tracing::info!(
            mode = crate::display_settings::WINDOW_MODE_NAMES[mode as usize],
            "window mode: the Window Mode row's value changed"
        );
        post(TARGET.load(Ordering::Relaxed), mode);
    } else if refresh_changed && mode == FULLSCREEN {
        post(TARGET.load(Ordering::Relaxed), mode);
    }
}

/// A refreshRate `{num, den}`, packed `num | den << 32`.
fn packed((num, den): (u32, u32)) -> u64 {
    u64::from(num) | (u64::from(den) << 32)
}

/// The size the swap chain presents at, from the present thread at each
/// present: Borderless follows it (asked again when it changes), and so
/// does Windowed — the output its client area — when it changes from one
/// present to a later one (the Resolution row changes the output live),
/// while the row is followed.
pub fn set_presented_size(width: u32, height: u32) {
    let packed = u64::from(width) | (u64::from(height) << 32);
    let before = OUTPUT.load(Ordering::Relaxed);
    if before == packed {
        return;
    }
    OUTPUT.store(packed, Ordering::Relaxed);
    match REQUESTED.load(Ordering::Relaxed) {
        BORDERLESS => post(TARGET.load(Ordering::Relaxed), BORDERLESS),
        WINDOWED if before != 0 && crate::display_settings::window().is_some() => {
            post(TARGET.load(Ordering::Relaxed), WINDOWED);
        }
        _ => {}
    }
}

/// The window-procedure half, on the window's own thread: true when
/// `message` was a change of ours (applied, and not for the title). The
/// presented window's `WM_DESTROY` puts back a refresh rate its Fullscreen
/// took, and goes on to the title.
pub fn handle(hwnd: usize, message: u32, wparam: usize) -> bool {
    if message == wm::WM_DESTROY {
        if hwnd == TARGET.load(Ordering::Relaxed)
            && let Some(mut rate) = rate_now()
        {
            rate.restore();
        }
        return false;
    }
    if MESSAGE.get().is_none_or(|&ours| ours == 0 || message != ours) {
        return false;
    }
    apply(hwnd, wparam as u32);
    true
}

/// Posts `mode` to `hwnd`'s thread (nothing before there is a window).
fn post(hwnd: usize, mode: u32) {
    let message = *MESSAGE.get_or_init(|| {
        // SAFETY: registers a constant name.
        unsafe { wm::RegisterWindowMessageW(windows_sys::core::w!("victory.window_mode")) }
    });
    if hwnd == 0 || message == 0 {
        return;
    }
    // SAFETY: a post to a window of this process; its own thread restyles it.
    unsafe { wm::PostMessageW(hwnd as HWND, message, mode as usize, 0) };
}

/// The presented output's size; before the first present, the display
/// size reported to the title (what it sizes its output to).
fn output() -> (u32, u32) {
    match OUTPUT.load(Ordering::Relaxed) {
        0 => crate::dxgi::display_size(),
        packed => (packed as u32, (packed >> 32) as u32),
    }
}

/// Restyles and places `hwnd` for `mode`, on the thread that owns it
/// ([`handle`] runs in its procedure, [`created`] right after it was
/// made), then sets its monitor's refresh rate for the mode
/// ([`refresh_rate`]).
fn apply(hwnd: usize, mode: u32) {
    let mode = mode_of(mode);
    let hwnd = hwnd as HWND;
    if hwnd.is_null() {
        return;
    }
    // SAFETY: window management of a window this thread owns.
    let device = unsafe {
        if mode != WINDOWED && wm::IsZoomed(hwnd) != 0 {
            // A maximised window is restored first: a popup is placed by
            // its rectangle alone.
            wm::ShowWindow(hwnd, wm::SW_RESTORE);
        }
        let style = wm::GetWindowLongW(hwnd, wm::GWL_STYLE) as u32;
        let ex = wm::GetWindowLongW(hwnd, wm::GWL_EXSTYLE) as u32;
        if mode != WINDOWED && style & wm::WS_POPUP == 0 {
            OWN_STYLE.store(u64::from(style) | (u64::from(ex) << 32), Ordering::Relaxed);
        }
        let own = match OWN_STYLE.load(Ordering::Relaxed) {
            0 => None,
            packed => Some((packed as u32, (packed >> 32) as u32)),
        };
        let (style, ex) = style_for(mode, style, ex, own);
        wm::SetWindowLongW(hwnd, wm::GWL_STYLE, style as i32);
        wm::SetWindowLongW(hwnd, wm::GWL_EXSTYLE, ex as i32);
        // The window's monitor (the nearest), its work area and its display
        // device.
        let monitor = gdi::MonitorFromWindow(hwnd, gdi::MONITOR_DEFAULTTONEAREST);
        let mut info = gdi::MONITORINFOEXW {
            monitorInfo: gdi::MONITORINFO {
                cbSize: size_of::<gdi::MONITORINFOEXW>() as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        let known = gdi::GetMonitorInfoW(monitor, (&raw mut info).cast()) != 0;
        let (screen, work) = if known {
            (info.monitorInfo.rcMonitor, info.monitorInfo.rcWork)
        } else {
            let screen = RECT {
                left: 0,
                top: 0,
                right: wm::GetSystemMetrics(wm::SM_CXSCREEN),
                bottom: wm::GetSystemMetrics(wm::SM_CYSCREEN),
            };
            (screen, screen)
        };
        // The frame the new style puts around the client area.
        let mut frame = RECT::default();
        wm::AdjustWindowRectEx(&mut frame, style, 0, ex);
        let rect = rect_for(mode, output(), screen, work, frame);
        wm::SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            wm::SWP_FRAMECHANGED | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE,
        );
        known.then_some(info.szDevice)
    };
    refresh_rate(mode, device.as_ref());
}

/// The refresh rate of the window's monitor for `mode`, on the window's
/// thread (a mode change holds its caller for about a second), after the
/// window was placed. Fullscreen takes the rate the Refresh Rate row shows
/// ([`fullscreen_rate`]) at the monitor's current resolution, in a mode the
/// monitor lists ([`pick_mode`]), as a temporary change (`CDS_FULLSCREEN`);
/// the monitor's own mode is saved before the first change. Any other mode,
/// 60 Hz, or another monitor (the window moved) puts that mode back first.
/// A rate the monitor cannot take is logged once, and Fullscreen goes on at
/// the rate it has. `device`: the monitor's display device name, if known.
fn refresh_rate(mode: u32, device: Option<&[u16; 32]>) {
    let hz = if mode == FULLSCREEN {
        let refresh = REFRESH.load(Ordering::Relaxed);
        fullscreen_rate(&crate::display_settings::refresh_rates(), (refresh as u32, (refresh >> 32) as u32))
    } else {
        None
    };
    let Some(mut rate) = rate_now() else {
        return;
    };
    if rate.changed.as_ref().is_some_and(|c| hz.is_none() || device != Some(&c.device)) {
        rate.restore();
    }
    let (Some(hz), Some(device)) = (hz, device) else {
        return;
    };
    let Some(current) = display_mode(device, gdi::ENUM_CURRENT_SETTINGS) else {
        return;
    };
    let (width, height, own_hz) = (current.dmPelsWidth, current.dmPelsHeight, current.dmDisplayFrequency);
    if own_hz == hz {
        return;
    }
    let picked = pick_mode((0..).map_while(|i| display_mode(device, i)), &current, hz);
    // SAFETY: a NUL-terminated device name and a mode the device lists.
    let code = picked.map(|listed| unsafe {
        gdi::ChangeDisplaySettingsExW(
            device.as_ptr(),
            &for_change(listed),
            std::ptr::null_mut(),
            gdi::CDS_FULLSCREEN,
            std::ptr::null(),
        )
    });
    if code == Some(gdi::DISP_CHANGE_SUCCESSFUL) {
        rate.changed.get_or_insert(Changed { device: *device, own: current });
        rate.refused = None;
        tracing::info!(display = %name(device), width, height, "display settings: Fullscreen refresh rate {hz} Hz");
    } else if rate.refused.replace((hz, width, height)) != Some((hz, width, height)) {
        match code {
            None => tracing::warn!(
                display = %name(device),
                "display settings: the monitor lists no {hz} Hz mode at {width}x{height}; Fullscreen stays at {own_hz} Hz"
            ),
            Some(code) => tracing::warn!(
                code,
                display = %name(device),
                "display settings: the monitor refused {hz} Hz at {width}x{height}; Fullscreen stays at {own_hz} Hz"
            ),
        }
    }
}

/// [`RATE`] when no one holds it. It is held only while a monitor's mode is
/// changed: on the window's thread, where a message sent to the window
/// during the change (its destruction, say) would wait for it forever, or at
/// the title's end, which puts the monitor's own mode back itself.
fn rate_now() -> Option<MutexGuard<'static, Rate>> {
    match RATE.try_lock() {
        Ok(rate) => Some(rate),
        Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

/// Puts back a monitor's own refresh rate if Fullscreen changed it, at the
/// title's end (`victory_hle`'s lifecycle), from the thread that ends it:
/// the window's thread may no longer run its messages then. A change being
/// made is waited for.
pub fn restore_refresh_rate() {
    RATE.lock().unwrap_or_else(PoisonError::into_inner).restore();
}

impl Rate {
    /// Puts the changed monitor's own mode back, if Fullscreen changed one.
    fn restore(&mut self) {
        let Some(Changed { device, own }) = self.changed.take() else {
            return;
        };
        let hz = own.dmDisplayFrequency;
        // SAFETY: a NUL-terminated device name and the mode the device was in.
        let code = unsafe {
            gdi::ChangeDisplaySettingsExW(device.as_ptr(), &for_change(own), std::ptr::null_mut(), 0, std::ptr::null())
        };
        if code == gdi::DISP_CHANGE_SUCCESSFUL {
            tracing::info!(display = %name(&device), "display settings: the monitor's own refresh rate {hz} Hz is back");
        } else {
            tracing::warn!(code, display = %name(&device), "display settings: the monitor's own refresh rate {hz} Hz was not put back");
        }
    }
}

/// The rate (Hz) Fullscreen switches its monitor to for the Refresh Rate
/// row's `{num, den}`: the rate of `rates` (what the row offers) the row
/// shows for it, the one nearest it (`crate::pc_rows`) — a chosen rate is
/// `{hz, 1}`; where the row was never chosen, the committed refreshRate.
/// None for 60 Hz, the rate every offer starts with and the game's default:
/// it keeps the desktop's rate, so Fullscreen changes nothing for whoever
/// never picks one.
fn fullscreen_rate(rates: &[u32], (num, den): (u32, u32)) -> Option<u32> {
    let hz = *rates.get(crate::pc_rows::refresh_index(rates, num, den))?;
    (hz != 60).then_some(hz)
}

/// The mode of `modes`, a monitor's list in its order, that takes it from
/// its `current` mode to `hz`: the first at the current size, bit depth and
/// scan (interlaced or not) whose frequency is `hz`. The rates the row
/// offers are such lists' own frequencies — 119 for a 119.88 Hz mode, not
/// the 120 its exact rate rounds to — so an offered rate matches as it is.
/// None: the monitor lists no such mode.
fn pick_mode(
    modes: impl IntoIterator<Item = gdi::DEVMODEW>,
    current: &gdi::DEVMODEW,
    hz: u32,
) -> Option<gdi::DEVMODEW> {
    let (width, height, bits, interlaced, _) = key(current);
    modes.into_iter().find(|mode| key(mode) == (width, height, bits, interlaced, hz))
}

/// What a mode is matched on: width, height, bits per pixel, interlaced,
/// frequency.
fn key(mode: &gdi::DEVMODEW) -> (u32, u32, u32, bool, u32) {
    // SAFETY: a display mode's flags (the union's other member is a
    // printer's), a plain u32 either way.
    let flags = unsafe { mode.Anonymous2.dmDisplayFlags };
    (mode.dmPelsWidth, mode.dmPelsHeight, mode.dmBitsPerPel, flags & gdi::DM_INTERLACED != 0, mode.dmDisplayFrequency)
}

/// The mode at `index` of display device `device`'s list
/// (`ENUM_CURRENT_SETTINGS`: the one it is in), None past its end.
fn display_mode(device: &[u16; 32], index: u32) -> Option<gdi::DEVMODEW> {
    let mut mode = gdi::DEVMODEW {
        dmSize: size_of::<gdi::DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: a NUL-terminated device name and a DEVMODEW of the size given,
    // with room for no driver data.
    (unsafe { gdi::EnumDisplaySettingsW(device.as_ptr(), index, &mut mode) } != 0).then_some(mode)
}

/// `mode` to change a monitor to: its size, bit depth, scan and frequency
/// only — not the monitor's place on the desktop, orientation or scaling,
/// which a listed mode may carry too — with no driver data after it.
fn for_change(mut mode: gdi::DEVMODEW) -> gdi::DEVMODEW {
    mode.dmFields =
        gdi::DM_PELSWIDTH | gdi::DM_PELSHEIGHT | gdi::DM_BITSPERPEL | gdi::DM_DISPLAYFLAGS | gdi::DM_DISPLAYFREQUENCY;
    mode.dmDriverExtra = 0;
    mode
}

/// A display device's name, for the log.
fn name(device: &[u16; 32]) -> String {
    let len = device.iter().position(|&c| c == 0).unwrap_or(device.len());
    String::from_utf16_lossy(&device[..len])
}

/// The style and extended style `mode` gives a window whose are `style`
/// and `ex` now; `own`: its own from before it was first a popup. Whether
/// it is shown is kept either way.
fn style_for(mode: u32, style: u32, ex: u32, own: Option<(u32, u32)>) -> (u32, u32) {
    match (mode, own) {
        (WINDOWED, Some((own, own_ex))) => ((own & !wm::WS_VISIBLE) | (style & wm::WS_VISIBLE), own_ex),
        (WINDOWED, None) => ((style & !wm::WS_POPUP) | wm::WS_OVERLAPPEDWINDOW, ex),
        _ => ((style & !(wm::WS_OVERLAPPEDWINDOW | wm::WS_POPUP)) | wm::WS_POPUP, ex & !EDGES),
    }
}

/// The window rectangle `mode` gives a window: Fullscreen the monitor's;
/// Borderless the `output` size (scaled down, proportions kept, where the
/// monitor is smaller), centred on the monitor; Windowed the output as the
/// client area, scaled down so that it fits the work area with the
/// window's `frame` (what `AdjustWindowRectEx` makes of an empty
/// rectangle), centred in the work area.
fn rect_for(mode: u32, output: (u32, u32), monitor: RECT, work: RECT, frame: RECT) -> RECT {
    match mode {
        FULLSCREEN => monitor,
        BORDERLESS => centred(monitor, fit_into(output, size(monitor))),
        _ => {
            let (fw, fh) = size(frame);
            let (aw, ah) = size(work);
            let (cw, ch) = fit_into(output, (aw - fw, ah - fh));
            centred(work, (cw + fw, ch + fh))
        }
    }
}

/// A rectangle's width and height.
fn size(r: RECT) -> (i32, i32) {
    (r.right - r.left, r.bottom - r.top)
}

/// `w` x `h` scaled down to fit `aw` x `ah`, proportions kept, or as it is
/// where it fits.
fn fit_into((w, h): (u32, u32), (aw, ah): (i32, i32)) -> (i32, i32) {
    let (w, h) = (w.min(i32::MAX as u32) as i32, h.min(i32::MAX as u32) as i32);
    if w <= 0 || h <= 0 || aw <= 0 || ah <= 0 || (w <= aw && h <= ah) {
        return (w, h);
    }
    let scale = f64::min(f64::from(aw) / f64::from(w), f64::from(ah) / f64::from(h));
    ((f64::from(w) * scale) as i32, (f64::from(h) * scale) as i32)
}

/// A `w` x `h` rectangle centred in `area`.
fn centred(area: RECT, (w, h): (i32, i32)) -> RECT {
    let (aw, ah) = size(area);
    let left = area.left + (aw - w) / 2;
    let top = area.top + (ah - h) / 2;
    RECT { left, top, right: left + w, bottom: top + h }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    fn sides(r: RECT) -> (i32, i32, i32, i32) {
        (r.left, r.top, r.right, r.bottom)
    }

    #[test]
    fn popups_lose_the_frame_and_edges_and_keep_the_rest() {
        let style = wm::WS_OVERLAPPEDWINDOW | wm::WS_VISIBLE | wm::WS_CLIPCHILDREN;
        let ex = wm::WS_EX_WINDOWEDGE | wm::WS_EX_CLIENTEDGE | wm::WS_EX_APPWINDOW;
        for mode in [BORDERLESS, FULLSCREEN] {
            let (s, e) = style_for(mode, style, ex, None);
            assert_eq!(s, wm::WS_POPUP | wm::WS_VISIBLE | wm::WS_CLIPCHILDREN);
            assert_eq!(e, wm::WS_EX_APPWINDOW);
        }
    }

    #[test]
    fn windowed_puts_back_the_windows_own_style() {
        let own = (wm::WS_OVERLAPPED | wm::WS_CAPTION | wm::WS_SYSMENU | wm::WS_VISIBLE, wm::WS_EX_WINDOWEDGE);
        let popup = wm::WS_POPUP | wm::WS_VISIBLE;
        assert_eq!(style_for(WINDOWED, popup, 0, Some(own)), own);
        // Hidden stays hidden.
        assert_eq!(style_for(WINDOWED, wm::WS_POPUP, 0, Some(own)).0 & wm::WS_VISIBLE, 0);
        // A window that was a popup from the start becomes an overlapped one.
        assert_eq!(style_for(WINDOWED, popup, 0, None), (wm::WS_OVERLAPPEDWINDOW | wm::WS_VISIBLE, 0));
    }

    #[test]
    fn fullscreen_covers_the_monitor() {
        // A second monitor, left of the primary.
        let monitor = rect(-2560, 0, 0, 1440);
        let r = rect_for(FULLSCREEN, (3840, 2160), monitor, rect(-2560, 0, 0, 1400), RECT::default());
        assert_eq!(sides(r), (-2560, 0, 0, 1440));
    }

    #[test]
    fn borderless_is_the_output_centred_on_the_monitor() {
        let monitor = rect(0, 0, 3840, 2160);
        let r = rect_for(BORDERLESS, (2560, 1440), monitor, rect(0, 0, 3840, 2100), RECT::default());
        assert_eq!(sides(r), (640, 360, 3200, 1800));
        // Larger than the monitor: scaled down to it, proportions kept.
        let monitor = rect(0, 0, 1920, 1200);
        let r = rect_for(BORDERLESS, (3840, 2160), monitor, monitor, RECT::default());
        assert_eq!(sides(r), (0, 60, 1920, 1140));
    }

    #[test]
    fn windowed_fits_the_work_area_with_its_frame() {
        let monitor = rect(0, 0, 2560, 1440);
        let work = rect(0, 0, 2560, 1392);
        let frame = rect(-8, -31, 8, 8);
        let r = rect_for(WINDOWED, (2560, 1440), monitor, work, frame);
        let (w, h) = size(r);
        assert!(w <= 2560 && h <= 1392, "{w}x{h}");
        assert!(r.left >= 0 && r.top >= 0);
        // The client area keeps the output's proportions.
        let (cw, ch) = (w - 16, h - 39);
        assert!((cw * 1440 - ch * 2560).abs() <= 2560, "{cw}x{ch}");
        // Smaller than the work area: the output's own size, centred.
        let r = rect_for(WINDOWED, (1280, 720), monitor, work, frame);
        assert_eq!(size(r), (1296, 759));
        assert_eq!((r.left, r.top), ((2560 - 1296) / 2, (1392 - 759) / 2));
    }

    #[test]
    fn only_borderless_and_fullscreen_are_popups() {
        assert_eq!([0, 1, 2, 3, u32::MAX].map(mode_of), [WINDOWED, BORDERLESS, FULLSCREEN, WINDOWED, WINDOWED]);
    }

    /// A listed mode: size, bit depth, frequency and display flags.
    fn mode(width: u32, height: u32, bits: u32, hz: u32, flags: u32) -> gdi::DEVMODEW {
        gdi::DEVMODEW {
            dmPelsWidth: width,
            dmPelsHeight: height,
            dmBitsPerPel: bits,
            dmDisplayFrequency: hz,
            Anonymous2: gdi::DEVMODEW_1 { dmDisplayFlags: flags },
            ..Default::default()
        }
    }

    #[test]
    fn a_rate_is_taken_in_a_listed_mode_at_the_current_size() {
        let current = mode(2560, 1440, 32, 60, 0);
        let list = [
            mode(1920, 1080, 32, 240, 0),
            mode(2560, 1440, 16, 100, 0),
            mode(2560, 1440, 32, 60, 0),
            mode(2560, 1440, 32, 100, gdi::DM_INTERLACED),
            mode(2560, 1440, 32, 119, 0),
            mode(2560, 1440, 32, 120, 0),
        ];
        let picked = |hz| pick_mode(list, &current, hz).map(|m| key(&m));
        // A 119.88 Hz mode is listed as 119, and 120 is a mode of its own.
        assert_eq!(picked(119), Some((2560, 1440, 32, false, 119)));
        assert_eq!(picked(120), Some((2560, 1440, 32, false, 120)));
        assert_eq!(picked(240), None, "only at another size");
        assert_eq!(picked(100), None, "only at another depth, or interlaced");
        assert_eq!(picked(144), None, "not listed");
    }

    #[test]
    fn fullscreen_takes_the_rate_the_row_shows_and_60_keeps_the_desktops() {
        let rates = [60, 75, 100, 119, 120];
        assert_eq!(fullscreen_rate(&rates, (119, 1)), Some(119));
        assert_eq!(fullscreen_rate(&rates, (120, 1)), Some(120));
        assert_eq!(fullscreen_rate(&rates, (144, 1)), Some(120), "the offered rate nearest it");
        assert_eq!(fullscreen_rate(&rates, (60, 1)), None);
        assert_eq!(fullscreen_rate(&rates, (60_000, 1001)), None, "59.94 Hz");
        assert_eq!(fullscreen_rate(&rates, (0, 0)), None, "no rate");
    }
}
