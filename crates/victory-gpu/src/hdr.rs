//! HDR10 output. With HDR on for the primary display in Windows (and not
//! `VICTORY_HDR=0`)//! Windows, the title is told HDR is enabled and the swap chain presents
//! HDR10.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFOEXW, MonitorFromPoint,
};
use windows::core::Interface;

static ON: AtomicBool = AtomicBool::new(false);
/// The title was told HDR is enabled once in this run: from then on it
/// presents its HDR planes, until it starts again.
static EVER: AtomicBool = AtomicBool::new(false);
/// Makes the title ask for HDR again: `victory_hle` gives it a suspend and a
/// resume.
static ASK_AGAIN: OnceLock<fn()> = OnceLock::new();

/// The DXGI colour spaces the title gave its scene and interface planes at
/// its last Present.
pub(crate) static PLANE_SPACES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// What the composer writes: the title's planes as they are, the title's HDR
/// planes as SDR (HDR off after it was on), or HDR10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Output {
    Sdr,
    SdrFromHdr,
    Hdr10,
}

pub(crate) fn output() -> Output {
    if on() {
        Output::Hdr10
    } else if EVER.load(Ordering::Relaxed) {
        Output::SdrFromHdr
    } else {
        Output::Sdr
    }
}

/// Whether HDR is asked for: unless `VICTORY_HDR=0` at the start, then the F1
/// menu.
fn wanted() -> &'static AtomicBool {
    static WANTED: OnceLock<AtomicBool> = OnceLock::new();
    WANTED.get_or_init(|| AtomicBool::new(std::env::var_os("VICTORY_HDR").is_none_or(|v| v != "0")))
}

pub fn on_ask_again(ask: fn()) {
    let _ = ASK_AGAIN.set(ask);
}

/// Asks for HDR on or off, and makes the title ask for it again at once.
pub(crate) fn set_wanted(on: bool) {
    if wanted().swap(on, Ordering::Relaxed) == on {
        return;
    }
    tracing::info!(on, "HDR asked for: the title asks again");
    if let Some(&ask) = ASK_AGAIN.get() {
        std::thread::spawn(ask);
    }
}

/// Turns HDR output on and returns the primary display's minimum, peak and
/// full-frame luminance in nits, while HDR is asked for and the display shows
/// HDR10. Turns it off otherwise.
pub fn enable() -> Option<[f32; 3]> {
    static DISPLAY: OnceLock<Option<[f32; 3]>> = OnceLock::new();
    let display = wanted()
        .load(Ordering::Relaxed)
        .then(|| {
            *DISPLAY.get_or_init(|| {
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
                    "HDR: the primary display (colour space 12: HDR10)"
                );
                (desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020).then_some([
                    desc.MinLuminance,
                    desc.MaxLuminance,
                    desc.MaxFullFrameLuminance,
                ])
            })
        })
        .flatten();
    ON.store(display.is_some(), Ordering::Relaxed);
    EVER.fetch_or(display.is_some(), Ordering::Relaxed);
    display
}

/// Whether the title was told HDR is enabled.
pub(crate) fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The nits of SDR white in HDR: `VICTORY_HDR_PAPER_WHITE`, else the SDR
/// content brightness that Windows has for the primary display, else
/// BT.2408's 203. Read once.
pub(crate) fn paper_white() -> f32 {
    static NITS: OnceLock<f32> = OnceLock::new();
    *NITS.get_or_init(|| {
        let asked = std::env::var("VICTORY_HDR_PAPER_WHITE")
            .ok()
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|v| v.is_finite());
        // SAFETY: plain queries of the system's displays, into our own buffers.
        let windows = || unsafe {
            let mut monitor = MONITORINFOEXW::default();
            monitor.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let primary = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            GetMonitorInfoW(primary, &mut monitor.monitorInfo)
                .as_bool()
                .then_some(())?;
            let (mut paths, mut modes) = (0, 0);
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes)
                .ok()
                .ok()?;
            let mut path = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
            let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut paths,
                path.as_mut_ptr(),
                &mut modes,
                mode.as_mut_ptr(),
                None,
            )
            .ok()
            .ok()?;
            path[..paths as usize].iter().find_map(|p| {
                let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                        size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                        adapterId: p.sourceInfo.adapterId,
                        id: p.sourceInfo.id,
                    },
                    ..Default::default()
                };
                (DisplayConfigGetDeviceInfo(&mut source.header) == 0
                    && source.viewGdiDeviceName == monitor.szDevice)
                    .then_some(())?;
                // In thousandths of 80 nits.
                let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                        size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
                        adapterId: p.targetInfo.adapterId,
                        id: p.targetInfo.id,
                    },
                    SDRWhiteLevel: 0,
                };
                (DisplayConfigGetDeviceInfo(&mut white.header) == 0)
                    .then_some(white.SDRWhiteLevel as f32 * 0.08)
            })
        };
        let (nits, from) = match asked {
            Some(nits) => (nits, "VICTORY_HDR_PAPER_WHITE"),
            None => windows().map_or((203.0, "BT.2408"), |nits| {
                (nits, "the SDR content brightness in Windows")
            }),
        };
        let nits = nits.clamp(80.0, 1000.0);
        tracing::info!(nits, from, "HDR: paper white");
        nits
    })
}
