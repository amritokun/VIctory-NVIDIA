//! HDR10 output. With `VICTORY_HDR=1` and HDR on for the primary display in
//! Windows, the title is told HDR is enabled and the swap chain presents
//! HDR10.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::core::Interface;

static ON: AtomicBool = AtomicBool::new(false);

/// The DXGI colour spaces the title gave its scene and interface planes at
/// its last Present.
pub(crate) static PLANE_SPACES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// Turns HDR output on and returns the primary display's minimum, peak and
/// full-frame luminance in nits, while `VICTORY_HDR=1` and the display shows
/// HDR10.
pub fn enable() -> Option<[f32; 3]> {
    static DISPLAY: OnceLock<Option<[f32; 3]>> = OnceLock::new();
    let display = *DISPLAY.get_or_init(|| {
        if std::env::var_os("VICTORY_HDR").is_none_or(|v| v != "1") {
            return None;
        }
        // SAFETY: plain queries of the system's displays.
        let desc = unsafe {
            let primary = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            (0..)
                .map_while(|a| factory.EnumAdapters1(a).ok())
                .flat_map(|adapter| (0..).map_while(move |o| adapter.EnumOutputs(o).ok()))
                .filter_map(|output| output.cast::<IDXGIOutput6>().ok()?.GetDesc1().ok())
                .find(|d| d.Monitor == primary)?
        };
        tracing::info!(
            colour_space = desc.ColorSpace.0,
            min = desc.MinLuminance,
            max = desc.MaxLuminance,
            full_frame = desc.MaxFullFrameLuminance,
            "VICTORY_HDR=1: the primary display (colour space 12: HDR10)"
        );
        (desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020).then_some([
            desc.MinLuminance,
            desc.MaxLuminance,
            desc.MaxFullFrameLuminance,
        ])
    });
    ON.store(display.is_some(), Ordering::Relaxed);
    display
}

/// Whether the title was told HDR is enabled.
pub(crate) fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The nits of SDR white in HDR: `VICTORY_HDR_PAPER_WHITE`, BT.2408's 203 by
/// default.
pub(crate) fn paper_white() -> f32 {
    std::env::var("VICTORY_HDR_PAPER_WHITE")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(203.0)
        .clamp(80.0, 1000.0)
}
