//! The Window Mode row of the game's Settings > DISPLAY page, applied to
//! the title's window: 0 Windowed (an overlapped window, as the title made
//! it), 1 Borderless (a popup at the game's output size, centred on its
//! monitor) and 2 Fullscreen (a popup covering the monitor; the picture is
//! scaled to it — there is no exclusive mode, see docs/pc-settings.md).
//!
//! The game cannot do this itself (it has no window-mode code at all). The
//! layer reads the committed value on the present thread
//! ([`crate::display_settings::poll`]) and posts a change to the window's
//! own thread; the window procedure there — ours, in front of the title's,
//! or the fallback window's — hands it to [`handle`], which restyles. A
//! window's style and place are only ever changed on the thread that owns
//! it: `SetWindowPos` from another thread sends that thread messages and
//! waits for them, which would hold the present thread on a busy title
//! thread.
//!
//! The swap chain's buffers keep the game's output size whatever the
//! window's: Windows scales the picture to the window, so a mode change
//! makes no new buffers, and frame generation runs on across it.
//!
//! Only with the PC settings feature on; with `VICTORY_FULLSCREEN=1` the
//! window keeps that switch's popup and the row is not followed.

use std::sync::OnceLock;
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

/// The row's value as a mode: anything but Borderless or Fullscreen is
/// Windowed.
fn mode_of(value: u32) -> u32 {
    if matches!(value, BORDERLESS | FULLSCREEN) { value } else { WINDOWED }
}

/// A top-level window the title just made, on the thread that made it:
/// when the game's settings are there already, a borderless or fullscreen
/// row is taken at once. Later changes come from the present thread's
/// poll ([`set`]). Nothing with the feature off.
pub fn created(hwnd: usize) {
    let Some(mode) = crate::display_settings::window_mode().map(mode_of) else {
        return;
    };
    TARGET.store(hwnd, Ordering::Relaxed);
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

/// The row's committed value, from the present thread's poll: a change is
/// posted to the window's thread.
pub fn set(value: u32) {
    let mode = mode_of(value);
    if REQUESTED.swap(mode, Ordering::Relaxed) != mode {
        tracing::info!(
            mode = crate::display_settings::WINDOW_MODE_NAMES[mode as usize],
            "window mode: the game's row changed"
        );
        post(TARGET.load(Ordering::Relaxed), mode);
    }
}

/// The size the swap chain presents at, from the present thread at each
/// present: Borderless follows it (asked again when it changes).
pub fn set_presented_size(width: u32, height: u32) {
    let packed = u64::from(width) | (u64::from(height) << 32);
    if OUTPUT.load(Ordering::Relaxed) == packed {
        return;
    }
    OUTPUT.store(packed, Ordering::Relaxed);
    if REQUESTED.load(Ordering::Relaxed) == BORDERLESS {
        post(TARGET.load(Ordering::Relaxed), BORDERLESS);
    }
}

/// The window-procedure half, on the window's own thread: true when
/// `message` was a change of ours (applied, and not for the title).
pub fn handle(hwnd: usize, message: u32, wparam: usize) -> bool {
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
/// made).
fn apply(hwnd: usize, mode: u32) {
    let mode = mode_of(mode);
    let hwnd = hwnd as HWND;
    if hwnd.is_null() {
        return;
    }
    // SAFETY: window management of a window this thread owns.
    unsafe {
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
        // The window's monitor (the nearest) and its work area.
        let monitor = gdi::MonitorFromWindow(hwnd, gdi::MONITOR_DEFAULTTONEAREST);
        let mut info = gdi::MONITORINFO {
            cbSize: size_of::<gdi::MONITORINFO>() as u32,
            ..Default::default()
        };
        let (screen, work) = if gdi::GetMonitorInfoW(monitor, &mut info) != 0 {
            (info.rcMonitor, info.rcWork)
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
    }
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
}
