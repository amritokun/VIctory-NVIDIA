//! F3's second panel: the run's numbers in two translucent bars over the picture, top and
//! bottom (F3 cycles hidden, the first panel, this one). Top: frame rate and its lows, the card,
//! the processor, memory and the response; below, the last 30 s of frame times as a graph, and
//! the figures of the whole time the panel is open (only play in the world counts, not menus,
//! loading screens or the settling after a load).
//!
//! Kept off the frame's way: a thread of its own paints it twice a second (Segoe UI through
//! GDI, glyphs cached) straight into an upload buffer, only the rows that changed; another reads
//! the sensors (NVML, the system's counters) every 500 ms. A frame records the copy of those
//! rows and the blend (`overlay.rs`). The shade under the bars follows the brightness of the
//! picture behind them, measured on the card every 400 ms.

use std::collections::VecDeque;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::{Host, HostList};

/// How often the overlay redraws its buffer.
/// Twice a second: steadier to read, half the painting.
const EVERY: Duration = Duration::from_millis(500);

/// How many recent frames the live frame-time graph keeps.
const HISTORY: usize = 172;

// Palette (sRGB 0..255).

/// CPU brand name from CPUID (`0x80000002..=0x80000004`), trimmed.
fn cpu_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        #[cfg(target_arch = "x86_64")]
        {
            let mut raw = [0u8; 48];
            for (i, leaf) in (0x8000_0002u32..=0x8000_0004).enumerate() {
                let r = std::arch::x86_64::__cpuid(leaf);
                raw[i * 16..i * 16 + 4].copy_from_slice(&r.eax.to_le_bytes());
                raw[i * 16 + 4..i * 16 + 8].copy_from_slice(&r.ebx.to_le_bytes());
                raw[i * 16 + 8..i * 16 + 12].copy_from_slice(&r.ecx.to_le_bytes());
                raw[i * 16 + 12..i * 16 + 16].copy_from_slice(&r.edx.to_le_bytes());
            }
            let s = String::from_utf8_lossy(&raw);
            let clean = s
                .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                .replace("8-Core Processor", "")
                .replace("16-Core Processor", "")
                .replace("12-Core Processor", "")
                .replace("6-Core Processor", "")
                .replace("Processor", "");
            clean.split_whitespace().collect::<Vec<_>>().join(" ")
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            "CPU".to_owned()
        }
    })
}

/// The memory modules from the firmware's SMBIOS tables (type 17): brand, kind, speed and modules,
/// e.g. "CRUCIAL DDR5-5600 2X48 GB".
/// The memory's speed in MT/s: (configured, rated), 0 when unknown.
static RAM_SPEED: OnceLock<(u32, u32)> = OnceLock::new();

fn ram_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        use windows_sys::Win32::System::SystemInformation::GetSystemFirmwareTable;
        const RSMB: u32 = u32::from_be_bytes(*b"RSMB");
        // SAFETY: size query, then a fill of a buffer that size.
        let n = unsafe { GetSystemFirmwareTable(RSMB, 0, std::ptr::null_mut(), 0) } as usize;
        if n < 8 {
            return "RAM".to_owned();
        }
        let mut buf = vec![0u8; n];
        // SAFETY: `buf` holds `n` bytes.
        let got =
            unsafe { GetSystemFirmwareTable(RSMB, 0, buf.as_mut_ptr().cast(), n as u32) } as usize;
        let table = &buf[8..got.min(n).max(8)];
        let (mut i, mut mods, mut size_mb, mut kind, mut speed, mut brand) =
            (0usize, 0u32, 0u64, 0u8, 0u16, String::new());
        let mut configured = 0u16;
        while i + 4 <= table.len() {
            let (ty, len) = (table[i], table[i + 1] as usize);
            if len < 4 || i + len > table.len() {
                break;
            }
            let s = &table[i..i + len];
            let mut end = i + len;
            let strings_start = end;
            while end + 1 < table.len() && !(table[end] == 0 && table[end + 1] == 0) {
                end += 1;
            }
            let strs: Vec<String> = table[strings_start..end.min(table.len())]
                .split(|&b| b == 0)
                .map(|b| String::from_utf8_lossy(b).trim().to_owned())
                .collect();
            let get = |idx: u8| {
                if idx == 0 {
                    String::new()
                } else {
                    strs.get(idx as usize - 1).cloned().unwrap_or_default()
                }
            };
            if ty == 17 && len >= 0x1B {
                let sz = u16::from_le_bytes([s[0x0C], s[0x0D]]);
                let mb = if sz == 0x7FFF && len >= 0x20 {
                    u64::from(u32::from_le_bytes([s[0x1C], s[0x1D], s[0x1E], s[0x1F]]))
                } else if sz & 0x8000 != 0 {
                    u64::from(sz & 0x7FFF) / 1024
                } else {
                    u64::from(sz)
                };
                if mb > 0 && sz != 0xFFFF {
                    mods += 1;
                    size_mb = mb;
                    kind = s[0x12];
                    speed = u16::from_le_bytes([s[0x15], s[0x16]]);
                    if len >= 0x22 {
                        configured = u16::from_le_bytes([s[0x20], s[0x21]]);
                    }
                    if brand.is_empty() {
                        let (maker, part) = (get(s[0x17]), get(s[0x1A]));
                        brand = if part.starts_with("CT") || part.starts_with("BL") {
                            "CRUCIAL".into()
                        } else {
                            maker.split_whitespace().next().unwrap_or("").to_owned()
                        };
                    }
                }
            }
            if ty == 127 {
                break;
            }
            i = end + 2;
        }
        let kind = match kind {
            0x1A => "DDR4",
            0x22 => "DDR5",
            0x18 => "DDR3",
            0x1E => "LPDDR4",
            0x23 => "LPDDR5",
            _ => "RAM",
        };
        let _ = RAM_SPEED.set((
            u32::from(if configured > 0 { configured } else { speed }),
            u32::from(speed),
        ));
        if mods == 0 {
            return "RAM".to_owned();
        }
        format!(
            "{} {kind}-{speed} {mods}X{} GB",
            brand.to_ascii_uppercase(),
            size_mb / 1024
        )
        .trim()
        .to_owned()
    })
}

/// Name and dedicated capacity of the adapter used for this sample.
fn gpu_info(host: &Host) -> (String, Option<u64>) {
    let Some(adapter) = host.adapter.as_ref() else {
        return ("GPU".to_owned(), None);
    };
    // SAFETY: plain DXGI descriptor query.
    let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
        return ("GPU".to_owned(), None);
    };
    let end = desc
        .Description
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(desc.Description.len());
    let name = String::from_utf16_lossy(&desc.Description[..end])
        .trim()
        .to_owned();
    (
        if name.is_empty() {
            "GPU".to_owned()
        } else {
            name
        },
        Some(desc.DedicatedVideoMemory as u64),
    )
}

/// System RAM: `(used_phys, total_phys, used_commit, total_commit)` in bytes.
fn system_memory() -> (u64, u64, u64, u64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: plain sized query.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return (0, 0, 0, 0);
    }
    (
        m.ullTotalPhys.saturating_sub(m.ullAvailPhys),
        m.ullTotalPhys,
        m.ullTotalPageFile.saturating_sub(m.ullAvailPageFile),
        m.ullTotalPageFile,
    )
}

/// Per-logical-CPU utilization tracker via `NtQuerySystemInformation(8)`.
#[derive(Default)]
struct CpuMeter {
    prev: Vec<(i64, i64)>,
    total_pct: f32,
    cores_pct: Vec<f32>,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SysProcPerfInfo {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupt_count: u32,
    _pad: u32,
}

impl CpuMeter {
    fn sample(&mut self) {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
        type NtQuery = unsafe extern "system" fn(u32, *mut u8, u32, *mut u32) -> i32;
        static FN: OnceLock<Option<NtQuery>> = OnceLock::new();
        let query = *FN.get_or_init(|| unsafe {
            let ntdll = GetModuleHandleA(c"ntdll.dll".as_ptr().cast());
            if ntdll.is_null() {
                return None;
            }
            let p = GetProcAddress(ntdll, c"NtQuerySystemInformation".as_ptr().cast())?;
            Some(std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                NtQuery,
            >(p))
        });
        let Some(query) = query else { return };
        let n = std::thread::available_parallelism()
            .map_or(8, |n| n.get())
            .min(64);
        let mut buf = vec![SysProcPerfInfo::default(); n];
        let mut ret = 0u32;
        // SystemProcessorPerformanceInformation = 8.
        let status = unsafe {
            query(
                8,
                buf.as_mut_ptr().cast(),
                (buf.len() * size_of::<SysProcPerfInfo>()) as u32,
                &mut ret,
            )
        };
        if status < 0 {
            return;
        }
        let count = (ret as usize / size_of::<SysProcPerfInfo>()).min(buf.len());
        if count == 0 {
            return;
        }
        let now: Vec<(i64, i64)> = buf[..count]
            .iter()
            .map(|p| (p.idle, p.kernel + p.user))
            .collect();
        if self.prev.len() == count {
            self.cores_pct.clear();
            let mut sum = 0.0f32;
            for (&(pi, pt), &(ni, nt)) in self.prev.iter().zip(&now) {
                let busy = busy_pct((pi, pt), (ni, nt));
                self.cores_pct.push(busy);
                sum += busy;
            }
            self.total_pct = sum / count as f32;
        }
        self.prev = now;
    }
}

/// The counters read for it. They grow, and go back to 0 with the frame-rate
/// line (right behind a look of ours).
#[derive(Clone, Copy, Default)]
struct Counters([u64; COUNTERS]);

const COUNTERS: usize = 11;

impl Counters {
    fn now() -> Counters {
        use super::{CARD_CLOCK_US, COPY_BACK, PREPARING};
        let get = |a: &std::sync::atomic::AtomicU64| a.load(Ordering::Relaxed);
        #[cfg(feature = "diagnostics")]
        let record_ns = crate::copystat::peek(crate::copystat::C::RecordNs);
        #[cfg(not(feature = "diagnostics"))]
        let record_ns = 0;
        Counters([
            super::worked(),
            get(&CARD_CLOCK_US[0]),
            get(&CARD_CLOCK_US[1]),
            get(&CARD_CLOCK_US[2]),
            get(&PREPARING[3]),
            get(&COPY_BACK[0]),
            get(&COPY_BACK[1]),
            get(&crate::shadow::CARD_STATS[0]),
            crate::draw::dropped_now(),
            record_ns,
            crate::draw::drawn(),
        ])
    }

    /// What came since `before`, per frame.
    fn since(self, before: Counters, frames: f64) -> [f64; COUNTERS] {
        let mut out = [0.0; COUNTERS];
        for (i, out) in out.iter_mut().enumerate() {
            let (was, is) = (before.0[i], self.0[i]);
            *out = if is >= was { is - was } else { is } as f64 / frames;
        }
        out
    }
}

/// Snapshot of data rendered onto the HUD canvas.
#[derive(Clone)]
struct Snapshot {
    fps: f64,
    frame_ms: f64,
    gpu_ms: f64,
    gpu_pct: u32,
    submit_ms: f64,
    low1_fps: f64,
    draws: u64,
    /// Draws a frame recorded but not run (no host pipeline for their shaders yet).
    skipped: u64,
    width: u32,
    height: u32,
    gpu_name: String,
    // Byte counts. A failed query is distinct from a measured zero.
    vram_local: Option<(u64, u64)>, // process usage, OS budget
    vram_dedicated: Option<u64>,    // adapter capacity
    /// Frame generation: frames shown for each rendered one (0: off), whether
    /// it is AMD's, and the screen's frames a second.
    generation: (u32, bool),
    cpu_name: String,
    ram_name: String,
    cpu_pct: f32,
    sys_ram_used_gb: f64,
    sys_ram_total_gb: f64,
    /// Over the last minute: fps (average, lowest, highest), frame-time percentiles and draws.
    fps_avg: f64,
    p95_ms: f32,
    p99_ms: f32,
    p999_ms: f32,
    /// Frames over 100 ms in the last minute.
    stalls: usize,
    /// The scene's size and the DLSS mode ("" without DLSS).
    dlss: String,
    /// The card's and the processor's sensors.
    hw: sensors::Reading,
    /// Since the panel was opened: the last 30 s of frame times, the share at or under
    /// 33.3 ms, the longest frame, and how long it has been open.
    hist30: Vec<f32>,
    /// For each of those frames, whether it was counted as a severe stutter when it came
    /// (the graph's red is exactly what the counter counted), and the seconds of play they span.
    hist30_red: Vec<bool>,
    hist30_span: f32,
    /// For each graph frame, whether it counts (not the settling after a load), and
    /// whether any frame counts yet (until then the figures show "--").
    hist30_counted: Vec<bool>,
    counted: bool,
    on_target: f32,
    /// The same for 60 fps (the 30 fps one is `on_target`).
    on_target60: f32,
    /// How much the frame times of the 30 s vary (standard deviation, ms), and the target.
    pacing_ms: f32,
    worst_session: f32,
    session_s: u64,
}

fn gib(bytes: u64) -> f64 {
    bytes as f64 / (1u64 << 30) as f64
}

/// The screen's rate from the title's, the frames DLSS Frame
/// Generation says were presented in `seconds` (0 times: it is off), and
/// whether AMD's adds one to each: the frames shown for each rendered one,
/// whether it is AMD's, and frames a second.
fn screen_rate(
    title_frames: u64,
    shown_frames: u64,
    seconds: f64,
    dlss_times: u32,
    amd_on: bool,
) -> ((u32, bool), f64) {
    let title = title_frames as f64 / seconds.max(0.001);
    if amd_on {
        // (AMD's does not say what it presented: one added to each.)
        return ((2, true), 2.0 * title);
    }
    if dlss_times > 1 && shown_frames > 0 {
        return (
            (dlss_times, false),
            shown_frames as f64 / seconds.max(0.001),
        );
    }
    ((0, false), title)
}

// The bars' palette.

/// The reference picture's size: every place below is taken from it and scaled to the
/// buffer's width.
const REF_W: f32 = 1672.0;
/// The bars' rows in the reference: the top one, and the bottom one's first.
const REF_TOP_H: f32 = 182.0;
const REF_BOT_Y: f32 = 668.0;
const REF_BOT_H: f32 = 941.0 - 668.0;

const O_WHITE: [u8; 3] = [255, 255, 255];
const O_SOFT: [u8; 3] = [226, 232, 240];
const O_CYAN: [u8; 3] = [62, 214, 230];
const O_AMBER: [u8; 3] = [242, 181, 64];
const O_RED: [u8; 3] = [232, 70, 58];

/// The heights in buffer rows of the two bars for a buffer `width` wide.
fn overlay_heights(width: u32) -> (u32, u32) {
    let k = width as f32 / REF_W;
    (
        (REF_TOP_H * k).round() as u32,
        (REF_BOT_H * k).round() as u32,
    )
}

fn short_model(name: &str) -> String {
    let mut n = name.to_owned();
    for (cut, with) in [
        ("(R)", ""),
        ("(TM)", ""),
        ("NVIDIA ", ""),
        ("GeForce ", ""),
        (" GPU", ""),
        ("Intel ", ""),
        (" Processor", ""),
    ] {
        n = n.replace(cut, with);
    }
    n.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn title_case(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let mut c = lower.chars();
    c.next()
        .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
        .unwrap_or_default()
}

/// The panel as the user drew it (in English, the names in place of GPU / CPU / MEMORY,
/// RAM above VRAM): a picture `width` wide, the top bar's rows then the bottom bar's.
fn paint_overlay(s: &Snapshot, width: u32) -> super::overlay::Canvas {
    use super::overlay::{Align, Canvas};
    let k = width as f32 / REF_W;
    let (top_h, bot_h) = overlay_heights(width);
    let mut c = Canvas::new(width, top_h + bot_h);
    // Positions in the reference's pixels; `by` is the bottom bar's offset in the picture.
    let x = |v: f32| v * k;
    let y = |v: f32| v * k;
    let by = top_h as f32 - REF_BOT_Y * k;
    let line = 1.0f32.max(k.round());
    // Text: its middle at `mid` (the cell's top is about 0.6 of the size above it).
    let text = |c: &mut Canvas,
                px: f32,
                mid: f32,
                size: f32,
                weight: i32,
                color: [u8; 3],
                align: Align,
                t: &str| {
        c.text(
            x(px),
            mid - size * k * 0.62,
            size * k,
            weight,
            color,
            1.0,
            align,
            t,
        )
    };
    // A name's size: 19 or smaller, so that it stays within `room` (reference pixels).
    let fit = |c: &Canvas, t: &str, room: f32| {
        let mut size = 19.0f32;
        while size > 12.0 && c.measure(size * k, 600, t) / k > room {
            size -= 0.5;
        }
        size
    };

    // The top bar: a translucent shade, darker at the top.

    for sx in [342.0, 612.0, 846.0, 1073.0, 1415.0] {
        c.rect(x(sx), y(22.0), line, y(108.0), O_WHITE, 0.32);
    }
    c.rect(x(40.0), y(143.0), x(1595.0), line, O_WHITE, 0.45);
    let low01 = if s.p999_ms > 0.0 {
        1000.0 / f64::from(s.p999_ms)
    } else {
        s.low1_fps
    };
    // PERFORMANCE
    text(
        &mut c,
        68.0,
        y(31.0),
        19.0,
        600,
        O_WHITE,
        Align::Left,
        "PERFORMANCE",
    );
    text(
        &mut c,
        68.0,
        y(73.0),
        58.0,
        700,
        O_WHITE,
        Align::Left,
        &format!("{:.1} FPS", s.fps),
    );
    let dash = |v: String| if s.counted { v } else { "--".to_owned() };
    text(
        &mut c,
        68.0,
        y(120.0),
        22.0,
        400,
        O_SOFT,
        Align::Left,
        &format!("AVG {}", dash(format!("{:.1}", s.fps_avg))),
    );
    // STABILITY
    text(
        &mut c,
        377.0,
        y(31.0),
        19.0,
        600,
        O_WHITE,
        Align::Left,
        "STABILITY",
    );
    text(
        &mut c,
        377.0,
        y(69.0),
        36.0,
        600,
        O_WHITE,
        Align::Left,
        &format!("1% LOW {}", dash(format!("{:.0}", s.low1_fps))),
    );
    text(
        &mut c,
        377.0,
        y(107.0),
        22.0,
        400,
        O_SOFT,
        Align::Left,
        &format!("0.1% LOW {}", dash(format!("{low01:.0}"))),
    );
    // The card: its name, use, temperature and power, clock.
    let h = &s.hw;
    let name = short_model(&s.gpu_name);
    let size = fit(&c, &name, 846.0 - 651.0 - 16.0);
    text(
        &mut c,
        651.0,
        y(31.0),
        size,
        600,
        O_WHITE,
        Align::Left,
        &name,
    );
    text(
        &mut c,
        651.0,
        y(61.0),
        46.0,
        700,
        O_WHITE,
        Align::Left,
        &format!("{}%", s.gpu_pct),
    );
    let t = h
        .temperature
        .map_or_else(|| "-- °C".to_owned(), |t| format!("{t} °C"));
    let w = h
        .watts
        .map_or_else(|| "-- W".to_owned(), |w| format!("{w} W"));
    text(
        &mut c,
        651.0,
        y(93.0),
        22.0,
        400,
        O_SOFT,
        Align::Left,
        &format!("{t} · {w}"),
    );
    text(
        &mut c,
        651.0,
        y(120.0),
        22.0,
        400,
        O_SOFT,
        Align::Left,
        &h.mhz
            .map_or_else(|| "-- MHz".to_owned(), |m| format!("{m} MHz")),
    );
    // The processor.
    let name = short_model(&s.cpu_name);
    let size = fit(&c, &name, 1073.0 - 889.0 - 16.0);
    text(
        &mut c,
        889.0,
        y(31.0),
        size,
        600,
        O_WHITE,
        Align::Left,
        &name,
    );
    text(
        &mut c,
        889.0,
        y(61.0),
        46.0,
        700,
        O_WHITE,
        Align::Left,
        &format!("{:.0}%", s.cpu_pct),
    );
    text(
        &mut c,
        889.0,
        y(93.0),
        22.0,
        400,
        O_SOFT,
        Align::Left,
        "-- °C · -- W",
    );
    text(
        &mut c,
        889.0,
        y(120.0),
        22.0,
        400,
        O_SOFT,
        Align::Left,
        &h.cpu_ghz
            .map_or_else(|| "-- GHz".to_owned(), |g| format!("{g:.2} GHz")),
    );
    // The memory: the modules' name, RAM, then VRAM.
    let size = fit(&c, &s.ram_name, 1415.0 - 1102.0 - 16.0);
    text(
        &mut c,
        1102.0,
        y(31.0),
        size,
        600,
        O_WHITE,
        Align::Left,
        &s.ram_name,
    );
    let (used, budget) = s.vram_local.unwrap_or((0, 0));
    let cap = s.vram_dedicated.unwrap_or(budget);
    let vp = if cap > 0 {
        used as f64 / cap as f64 * 100.0
    } else {
        0.0
    };
    let rp = if s.sys_ram_total_gb > 0.0 {
        s.sys_ram_used_gb / s.sys_ram_total_gb * 100.0
    } else {
        0.0
    };
    text(
        &mut c,
        1102.0,
        y(64.0),
        22.0,
        600,
        O_CYAN,
        Align::Left,
        "RAM",
    );
    text(
        &mut c,
        1194.0,
        y(64.0),
        22.0,
        600,
        O_WHITE,
        Align::Left,
        &format!("{rp:.0}%"),
    );
    text(
        &mut c,
        1390.0,
        y(64.0),
        22.0,
        400,
        O_SOFT,
        Align::Right,
        &format!("{:.1} / {:.0} GB", s.sys_ram_used_gb, s.sys_ram_total_gb),
    );
    c.rect(x(1100.0), y(85.0), x(290.0), line, O_WHITE, 0.32);
    text(
        &mut c,
        1102.0,
        y(105.0),
        22.0,
        600,
        O_CYAN,
        Align::Left,
        "VRAM",
    );
    text(
        &mut c,
        1194.0,
        y(105.0),
        22.0,
        600,
        O_WHITE,
        Align::Left,
        &format!("{vp:.0}%"),
    );
    text(
        &mut c,
        1390.0,
        y(105.0),
        22.0,
        400,
        O_SOFT,
        Align::Right,
        &format!("{:.1} / {:.0} GB", gib(used), gib(cap)),
    );
    // RESPONSE
    text(
        &mut c,
        1443.0,
        y(31.0),
        19.0,
        600,
        O_WHITE,
        Align::Left,
        "RESPONSE",
    );
    text(
        &mut c,
        1443.0,
        y(61.0),
        36.0,
        600,
        O_WHITE,
        Align::Left,
        &format!("LAT {:.0} ms", s.submit_ms + s.gpu_ms + s.frame_ms / 2.0),
    );
    text(
        &mut c,
        1443.0,
        y(93.0),
        22.0,
        400,
        O_SOFT,
        Align::Left,
        &format!("CPU {:.1} ms", s.submit_ms),
    );
    text(
        &mut c,
        1443.0,
        y(120.0),
        22.0,
        400,
        O_SOFT,
        Align::Left,
        &format!("GPU {:.1} ms", s.gpu_ms),
    );
    // The second row.
    let gpu_limits = s.gpu_pct >= 90;
    text(
        &mut c,
        45.0,
        y(160.0),
        20.0,
        600,
        O_AMBER,
        Align::Left,
        if gpu_limits {
            "LIMITED BY GPU"
        } else {
            "LIMITED BY CPU"
        },
    );
    let mode = if s.dlss.is_empty() {
        "Native".to_owned()
    } else {
        title_case(&s.dlss)
    };
    let fg = if s.generation.0 == 0 {
        "FG OFF".to_owned()
    } else {
        format!("FG {}X", s.generation.0)
    };
    text(
        &mut c,
        833.0,
        y(160.0),
        20.0,
        400,
        O_WHITE,
        Align::Center,
        &format!("{} × {}  ·  {mode}  ·  {fg}", s.width, s.height),
    );
    // The draws, and beside them those skipped (amber when there are any).
    let skipped = format!("DROPPED {}", s.skipped);
    text(
        &mut c,
        1625.0,
        y(160.0),
        20.0,
        400,
        if s.skipped > 0 { O_AMBER } else { O_WHITE },
        Align::Right,
        &skipped,
    );
    let sw = c.measure(20.0 * k, 400, &skipped) / k;
    text(
        &mut c,
        1625.0 - sw,
        y(160.0),
        20.0,
        400,
        O_WHITE,
        Align::Right,
        &format!("DRAW CALLS {}  ·  ", s.draws),
    );

    // The bottom bar: a translucent shade, darker at the bottom.

    let b = |v: f32| by + v * k;
    text(
        &mut c,
        55.0,
        b(690.0),
        21.0,
        700,
        O_WHITE,
        Align::Left,
        "FRAME HISTORY · 30 S",
    );
    let worst30 = s
        .hist30
        .iter()
        .zip(s.hist30_counted.iter().chain(std::iter::repeat(&true)))
        .filter(|p| *p.1)
        .map(|p| *p.0)
        .fold(0.0f32, f32::max);
    let mut right = 1633.0f32;
    // The frame now, apart; then the figures of the whole time open, under "SESSION".
    for (i, (label, value)) in [
        ("CURRENT", format!("{:.1} ms", s.frame_ms)),
        ("MAX", dash(format!("{:.1} ms", s.worst_session))),
        ("P99", dash(format!("{:.1} ms", s.p99_ms))),
        ("P95", dash(format!("{:.1} ms", s.p95_ms))),
        ("PACING", dash(format!("±{:.1} ms", s.pacing_ms))),
    ]
    .into_iter()
    .enumerate()
    {
        let vw = c.measure(21.0 * k, 700, &value) / k;
        text(
            &mut c,
            right,
            b(690.0),
            21.0,
            700,
            O_WHITE,
            Align::Right,
            &value,
        );
        let lw = c.measure(19.0 * k, 400, label) / k;
        text(
            &mut c,
            right - vw - 10.0,
            b(690.0),
            19.0,
            400,
            O_SOFT,
            Align::Right,
            label,
        );
        right -= vw + 10.0 + lw + 30.0;
        if i == 0 {
            c.rect(x(right + 8.0), b(674.0), line, y(22.0), O_WHITE, 0.45);
            right -= 22.0;
        }
    }
    text(
        &mut c,
        right,
        b(690.0),
        21.0,
        700,
        O_WHITE,
        Align::Right,
        "SESSION",
    );
    c.rect(x(37.0), b(712.0), x(1598.0), line, O_WHITE, 0.45);
    // The graph: 0 to 80 ms, from x 117 to 1228.
    // 0 to 80 ms, or higher when a frame of the last 30 s went over 72 ms (its top a round value).
    let scale_top = if worst30 <= 72.0 {
        80.0f32
    } else {
        (worst30 * 1.12 / 10.0).ceil() * 10.0
    };
    let gy = |v: f32| b(887.0) - (v / scale_top).clamp(0.0, 1.0) * (b(887.0) - b(735.0));
    let top_label = format!("{scale_top:.1} ms");
    for (v, label, dashed) in [
        (scale_top, top_label.as_str(), false),
        (66.7, "66.7 ms", false),
        (33.3, "33.3 ms", true),
        (16.7, "16.7 ms", true),
        (0.0, "0.0 ms", false),
    ] {
        let ly = gy(v);
        if dashed {
            c.dashed(x(117.0), ly, x(1111.0), line, x(5.0), O_WHITE, 0.55);
        } else if v > 0.0 {
            c.rect(x(117.0), ly, x(1111.0), line, O_WHITE, 0.22);
        }
        c.text(
            x(105.0),
            ly - 15.0 * k * 0.62,
            15.0 * k,
            400,
            O_SOFT,
            1.0,
            Align::Right,
            label,
        );
    }
    c.rect(x(115.0), b(728.0), line, b(890.0) - b(728.0), O_WHITE, 0.45);
    c.text(
        x(1226.0),
        gy(33.3) - y(14.0) - 15.0 * k * 0.62,
        15.0 * k,
        400,
        O_SOFT,
        1.0,
        Align::Right,
        "33.3 ms (30 FPS)",
    );
    c.text(
        x(1226.0),
        gy(16.7) - y(12.0) - 15.0 * k * 0.62,
        15.0 * k,
        400,
        O_SOFT,
        1.0,
        Align::Right,
        "16.7 ms (60 FPS)",
    );
    // Faint lines at -20 s and -10 s.
    for vx in [466.0, 830.0] {
        c.rect(x(vx), b(735.0), line, gy(0.0) - b(735.0), O_WHITE, 0.14);
    }
    // The legend.
    for (lx, color, label) in [
        (128.0, O_CYAN, "NORMAL"),
        (257.0, O_AMBER, "SLOW"),
        (369.0, O_RED, "STUTTER"),
    ] {
        c.rect(x(lx), b(731.0) - line, x(30.0), line * 2.0, color, 1.0);
        text(
            &mut c,
            lx + 37.0,
            b(731.0),
            15.0,
            600,
            O_WHITE,
            Align::Left,
            label,
        );
    }
    // One smooth line of the frame times (each column the mean of its frames, then averaged
    // with its neighbours), cyan; amber where it rises clearly over the typical frame, with a soft
    // fill down to that level; a single frame over 2.5 times the typical one is a thin red spike
    // to a dot, the highest one's value beside it.
    let n = s.hist30.len();
    if n > 1 {
        // The typical frame from the counted ones (not the settling after a load).
        let mut sorted: Vec<f32> = s
            .hist30
            .iter()
            .zip(s.hist30_counted.iter().chain(std::iter::repeat(&true)))
            .filter(|p| *p.1)
            .map(|p| *p.0)
            .collect();
        if sorted.is_empty() {
            sorted = s.hist30.clone();
        }
        sorted.sort_by(|a, b| a.total_cmp(b));
        let typical = sorted[sorted.len() / 2];
        let (gx0, gx1) = (x(117.0), x(1228.0));
        let cols = (gx1 - gx0).max(1.0) as usize;
        let mut mean = vec![0.0f32; cols];
        let mut most = vec![0.0f32; cols];
        let mut flagged = vec![false; cols];
        let mut loading = vec![false; cols];
        // The frames take the graph's right part as far back as they go (less than 30 s
        // just after opening): its columns before that stay empty.
        let first = (((1.0 - s.hist30_span / 30.0).clamp(0.0, 1.0)) * cols as f32) as usize;
        let first = first.min(cols - 1);
        let used = cols - first;
        for col in first..cols {
            let i = ((col - first) * n / used).min(n - 1);
            let j = ((col - first + 1) * n / used).clamp(i + 1, n);
            let part = &s.hist30[i..j];
            let marks = s.hist30_red.get(i..j).unwrap_or(&[]);
            most[col] = part.iter().copied().fold(0.0f32, f32::max);
            flagged[col] = marks.iter().any(|&m| m);
            loading[col] = s
                .hist30_counted
                .get(i..j)
                .is_some_and(|c| c.iter().any(|&v| !v));
            // The stutters are drawn on their own: not in the line (they made a step at its foot).
            let calm: Vec<f32> = part
                .iter()
                .zip(marks.iter().chain(std::iter::repeat(&false)))
                .filter(|p| !*p.1)
                .map(|p| *p.0)
                .collect();
            mean[col] = if calm.is_empty() {
                typical
            } else {
                calm.iter().sum::<f32>() / calm.len() as f32
            };
        }
        for col in 0..first {
            mean[col] = mean[first];
        }
        let half = ((cols / 900).max(1)) as isize;
        let smooth: Vec<f32> = (0..cols as isize)
            .map(|cix| {
                let (lo, hi) = (
                    (cix - half).max(0) as usize,
                    ((cix + half) as usize).min(cols - 1),
                );
                mean[lo..=hi].iter().sum::<f32>() / (hi - lo + 1) as f32
            })
            .collect();
        let thick = (1.6 * k).max(2.0);
        let base = gy(typical);
        // Slow stretches, and the fill under each: the stretch widened on both sides while the line
        // is still over the typical frame, so the fill follows the hump down to that level.
        let slow: Vec<bool> = smooth
            .iter()
            .enumerate()
            .map(|(col, &v)| col >= first && v > 1.15 * typical)
            .collect();
        let mut filled = slow.clone();
        for col in 0..cols {
            if slow[col] {
                let mut l = col;
                while l > 0 && !filled[l - 1] && smooth[l - 1] > typical {
                    l -= 1;
                    filled[l] = true;
                }
                let mut r = col;
                while r + 1 < cols && !slow[r + 1] && smooth[r + 1] > typical {
                    r += 1;
                    filled[r] = true;
                }
            }
        }
        // A stutter: the line goes straight up to its frame and back down, red, a dot on top.
        // Red where the counter counted a stutter, nowhere else.
        let mut red = flagged.clone();
        // Stutters close together are one ridge: the gaps between them are bridged at the height
        // of the stutters on both sides (not down to the curve and up again), and the ridge's
        // heights are evened out a little.
        let mut high = most.clone();
        let gap = ((cols / n.max(1)) * 6).max(6);
        let mut last: Option<usize> = None;
        for col in 0..cols {
            if red[col] {
                if let Some(l) = last.filter(|&l| col - l > 1 && col - l <= gap) {
                    for g in l + 1..col {
                        let f = (g - l) as f32 / (col - l) as f32;
                        high[g] = most[l] + (most[col] - most[l]) * f;
                        red[g] = true;
                    }
                }
                last = Some(col);
            }
        }
        let even: Vec<f32> = (0..cols)
            .map(|col| {
                if !red[col] {
                    return high[col];
                }
                let (lo, hi) = (col.saturating_sub(2), (col + 2).min(cols - 1));
                let (sum, count) = (lo..=hi)
                    .filter(|&g| red[g])
                    .fold((0.0f32, 0u32), |(s, n), g| (s + high[g], n + 1));
                sum / count as f32
            })
            .collect();
        let mut prev: Option<f32> = None;
        let mut prev_red = false;
        let mut peak: Option<(f32, f32, f32)> = None;
        let mut amber_top: Option<(f32, f32, f32)> = None;
        let mut spikes: Vec<(f32, f32, f32)> = Vec::new();
        for col in first..cols {
            let px = gx0 + col as f32;
            let stutter = red[col];
            // A clear peak that is not a severe stutter goes to its own height, not smoothed
            // away; the rest of the line stays smooth.
            let v = if stutter {
                even[col]
            } else if most[col] > 1.3 * typical {
                most[col]
            } else {
                smooth[col]
            };
            if !stutter
                && !loading[col]
                && most[col] > 1.3 * typical
                && amber_top.is_none_or(|a: (f32, f32, f32)| most[col] > a.2)
            {
                amber_top = Some((px, gy(most[col]), most[col]));
            }
            let yv = gy(v);
            if loading[col] {
                // The settling after a load: shown, not counted, in grey.
            } else if stutter && yv < base {
                c.rect(px, yv, 1.0, base - yv, O_RED, 0.2);
            } else if filled[col] && yv < base {
                c.rect(px, yv, 1.0, base - yv, O_AMBER, 0.2);
            }
            // The run up to or down from a stutter is red too.
            let color = if loading[col] {
                O_SOFT
            } else if stutter || prev_red {
                O_RED
            } else if filled[col] {
                O_AMBER
            } else {
                O_CYAN
            };
            prev_red = stutter;
            let (lo, hi) = match prev {
                Some(p) => (p.min(yv), p.max(yv)),
                None => (yv, yv),
            };
            c.rect(
                px - thick / 2.0,
                lo - thick / 2.0,
                thick,
                hi - lo + thick,
                color,
                1.0,
            );
            prev = Some(yv);
            if stutter {
                spikes.push((px, gy(even[col].max(most[col])), most[col]));
                if peak.is_none_or(|p| most[col] > p.2) {
                    peak = Some((px, gy(most[col]), most[col]));
                }
            }
        }
        // Each spike (neighbouring columns taken as one): a dot on its top. Its value beside it,
        // the slowest first; one whose text would run into another's is left out.
        let r = (4.0 * k).max(3.0);
        let mut tops: Vec<(f32, f32, f32)> = Vec::new();
        let mut i = 0;
        while i < spikes.len() {
            let mut j = i;
            while j + 1 < spikes.len() && spikes[j + 1].0 - spikes[j].0 < r * 2.0 {
                j += 1;
            }
            let top = spikes[i..=j]
                .iter()
                .copied()
                .fold(spikes[i], |acc, s| if s.2 > acc.2 { s } else { acc });
            for dy in -(r as i32)..=(r as i32) {
                let w = ((r * r - (dy * dy) as f32).max(0.0)).sqrt();
                c.rect(top.0 - w, top.1 + dy as f32, w * 2.0 + 1.0, 1.0, O_RED, 1.0);
            }
            tops.push(top);
            i = j + 1;
        }
        // The highest frame of the graph always has its value, red or not.
        if let Some(a) = amber_top.filter(|a| tops.iter().all(|t| a.2 > t.2)) {
            tops.push(a);
        }
        tops.sort_by(|a, b| b.2.total_cmp(&a.2));
        let mut placed: Vec<(f32, f32)> = Vec::new();
        for (px, yv, v) in tops {
            let label = format!("{v:.1} ms");
            let lw = c.measure(15.0 * k, 400, &label);
            // Near the graph's right edge the value goes on the dot's left.
            let left = px + 10.0 * k + lw > gx1;
            let (x0, x1) = if left {
                (px - 10.0 * k - lw - r, px + r * 2.0)
            } else {
                (px - r * 2.0, px + 10.0 * k + lw + r)
            };
            if placed.iter().any(|&(a, b)| x0 < b && x1 > a) {
                continue;
            }
            placed.push((x0, x1));
            if left {
                c.text(
                    px - 10.0 * k,
                    yv - 15.0 * k * 0.62,
                    15.0 * k,
                    400,
                    O_WHITE,
                    1.0,
                    Align::Right,
                    &label,
                );
            } else {
                c.text(
                    px + 10.0 * k,
                    yv - 15.0 * k * 0.62,
                    15.0 * k,
                    400,
                    O_WHITE,
                    1.0,
                    Align::Left,
                    &label,
                );
            }
        }
    }
    text(
        &mut c,
        116.0,
        b(907.0),
        16.0,
        400,
        O_SOFT,
        Align::Left,
        "-30 s",
    );
    text(
        &mut c,
        466.0,
        b(907.0),
        16.0,
        400,
        O_SOFT,
        Align::Center,
        "-20 s",
    );
    text(
        &mut c,
        830.0,
        b(907.0),
        16.0,
        400,
        O_SOFT,
        Align::Center,
        "-10 s",
    );
    text(
        &mut c,
        1228.0,
        b(907.0),
        16.0,
        400,
        O_SOFT,
        Align::Right,
        "NOW",
    );
    c.rect(x(1241.0), b(728.0), line, b(912.0) - b(728.0), O_WHITE, 0.4);
    // Time on target, severe stutters, the longest pause, the session.
    // Two columns: the time at 30 fps or better, and at 60 fps or better.
    for (cx, label, share) in [
        (1272.0f32, "TIME ON 30 FPS", s.on_target),
        (1462.0, "TIME ON 60 FPS", s.on_target60),
    ] {
        text(&mut c, cx, b(735.0), 17.0, 600, O_WHITE, Align::Left, label);
        text(
            &mut c,
            cx,
            b(772.0),
            52.0,
            700,
            O_CYAN,
            Align::Left,
            &dash(format!("{share:.0}%")),
        );
        c.rect(x(cx), b(803.0), x(171.0), line, O_WHITE, 0.7);
        if s.counted {
            c.rect(
                x(cx),
                b(802.0),
                x(171.0) * share / 100.0,
                line * 3.0,
                O_CYAN,
                1.0,
            );
        }
    }
    for (sx, a, bb, value) in [
        (1272.0, "SEVERE", "STUTTERS", format!("{}", s.stalls)),
        (
            1400.0,
            "LONGEST",
            "PAUSE",
            dash(format!("{:.1} ms", s.worst_session)),
        ),
        (
            1556.0,
            "SESSION",
            "",
            format!("{}:{:02}", s.session_s / 60, s.session_s % 60),
        ),
    ] {
        text(&mut c, sx, b(837.0), 15.0, 600, O_WHITE, Align::Left, a);
        if !bb.is_empty() {
            text(&mut c, sx, b(853.0), 15.0, 600, O_WHITE, Align::Left, bb);
        }
        text(
            &mut c,
            sx,
            b(882.0),
            30.0,
            700,
            O_WHITE,
            Align::Left,
            &value,
        );
    }
    for sx in [1373.0, 1527.0] {
        c.rect(x(sx), b(830.0), line, y(65.0), O_WHITE, 0.4);
    }
    c
}

/// Histogram steps for the time open: 0.1 ms each, up to 250 ms.
const SESS_BINS: usize = 2500;
/// After each load into the world, play is not counted until the frame times settle: the
/// typical frame of the last second within 12 % of the second before (and not rising), with no
/// frame over twice it. Then three more seconds are held apart: if the typical frame drops over
/// 15 % in them, that level was still the load's (it is left out and the wait goes on); if not,
/// they are counted. Never longer than ten seconds in all.
const WARM_MS: f64 = 10_000.0;
const PROBATION_MS: f64 = 3_000.0;

/// The typical frame of the last second of `frames` (all of them if under a second).
fn last_second_median(frames: &[f32]) -> f32 {
    let mut sum = 0.0f32;
    let mut last: Vec<f32> = Vec::new();
    for &f in frames.iter().rev() {
        last.push(f);
        sum += f;
        if sum >= 1000.0 {
            break;
        }
    }
    if last.is_empty() {
        return 0.0;
    }
    last.sort_by(|a, b| a.total_cmp(b));
    last[last.len() / 2]
}

/// Whether the frames since a load have settled: the last second's typical frame close
/// to the second before's, not rising, and no frame of the last second over twice it.
fn settled(frames: &[f32]) -> bool {
    let window = |from_end: f32| -> Option<Vec<f32>> {
        let (mut sum, mut out) = (0.0f32, Vec::new());
        let mut skipped = 0.0f32;
        for &f in frames.iter().rev() {
            if skipped < from_end {
                skipped += f;
                continue;
            }
            out.push(f);
            sum += f;
            if sum >= 1000.0 {
                return Some(out);
            }
        }
        None
    };
    let median = |v: &[f32]| {
        let mut s = v.to_vec();
        s.sort_by(|a, b| a.total_cmp(b));
        s[s.len() / 2]
    };
    let (Some(last), Some(before)) = (window(0.0), window(1000.0)) else {
        return false;
    };
    let (a, b) = (median(&last), median(&before));
    let top = last.iter().copied().fold(0.0f32, f32::max);
    (a - b).abs() <= 0.12 * b && a <= 1.05 * b && top <= (2.0 * a).max(25.0)
}

/// Where the sessions' summaries go, off unless asked: `VICTORY_PANEL_LOG=1` writes
/// `panel-sessions.csv` in the working folder; any other value is the file (relative or not).
fn summary_path() -> Option<std::path::PathBuf> {
    match std::env::var_os("VICTORY_PANEL_LOG") {
        None => None,
        Some(v) if v.is_empty() || v == "0" => None,
        Some(v) if v == "1" => Some("panel-sessions.csv".into()),
        Some(v) => Some(v.into()),
    }
}

impl Panel {
    /// A line for the session that just ended (panel closed or the game ending), if it
    /// played at least ten seconds: when, how long, the fps, the lows and percentiles of its last
    /// 30 s, the stutters and the longest pause, the card and the settings.
    fn save_summary(&self) {
        if let Some((path, line)) = self.summary_line() {
            // On a thread of its own: a file write does not hold a frame.
            let _ = std::thread::Builder::new()
                .name("victory-panel-log".into())
                .spawn(move || append_summary(&path, &line));
        }
    }

    /// The summary's file and line, if one is asked for and the session played ten seconds.
    fn summary_line(&self) -> Option<(std::path::PathBuf, String)> {
        let s = self.snap.as_ref()?;
        if self.play_ms < 10_000.0 {
            return None;
        }
        let path = summary_path()?;
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let low01 = if s.p999_ms > 0.0 {
            1000.0 / f64::from(s.p999_ms)
        } else {
            s.low1_fps
        };
        let max30 = s.worst_session;
        let console = std::env::var("VICTORY_MENU_CONSOLE").unwrap_or_default();
        let line = format!(
            "{secs},{:.0},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{},{:.1},{:.0},{},{},{}x{},{},{}",
            self.play_ms / 1000.0,
            s.fps_avg,
            s.low1_fps,
            low01,
            s.p95_ms,
            s.p99_ms,
            max30,
            s.pacing_ms,
            s.stalls,
            s.worst_session,
            s.on_target,
            s.on_target60,
            s.gpu_name.replace(',', " "),
            s.width,
            s.height,
            s.dlss,
            console
        );
        Some((path, line))
    }

    /// Every ten seconds in the log: what the panel took on the frame thread.
    fn note_cost(&mut self, took: Duration) {
        self.cost_sum += took;
        self.cost_n += 1;
        self.cost_max = self.cost_max.max(took);
        if self.cost_said.elapsed() >= Duration::from_secs(10) && self.cost_n > 0 {
            tracing::info!(
                "panel F3 on the frame thread: {:.3} ms a frame on average, {:.2} ms the longest, over {} frames",
                self.cost_sum.as_secs_f64() * 1e3 / f64::from(self.cost_n),
                self.cost_max.as_secs_f64() * 1e3,
                self.cost_n
            );
            (self.cost_sum, self.cost_n, self.cost_max, self.cost_said) =
                (Duration::ZERO, 0, Duration::ZERO, Instant::now());
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        // The game is ending: written here, a thread of its own might not get to it.
        if self.was_visible
            && let Some((path, line)) = self.summary_line()
        {
            append_summary(&path, &line);
        }
    }
}

/// Appends a summary line to `path`, with the header first in a new file.
fn append_summary(path: &std::path::Path, line: &str) {
    use std::io::Write;
    let new = !path.exists();
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return;
    };
    if new {
        let _ = writeln!(
            f,
            "date,played_s,avg_fps,low1_fps,low01_fps,p95_ms,p99_ms,max_ms,pacing_ms,severe_stutters,longest_pause_ms,on_30fps_pct,on_60fps_pct,gpu,size,dlss,console"
        );
    }
    let _ = writeln!(f, "{line}");
}

/// The sensors read on a thread of their own every half second (the card's driver and
/// the system's counters can take a while), the frame thread only taking the last reading.
#[derive(Default)]
struct SensorFeed {
    latest: Option<std::sync::Arc<std::sync::Mutex<sensors::Reading>>>,
}

impl SensorFeed {
    fn latest(&mut self) -> sensors::Reading {
        let shared = self.latest.get_or_insert_with(|| {
            let shared = std::sync::Arc::new(std::sync::Mutex::new(sensors::Reading::default()));
            let feed = shared.clone();
            let _ = std::thread::Builder::new()
                .name("victory-sensors".into())
                .spawn(move || {
                    let mut sensors = sensors::Sensors::default();
                    loop {
                        let reading = sensors.read();
                        *feed.lock().unwrap_or_else(|e| e.into_inner()) = reading;
                        std::thread::sleep(Duration::from_millis(500));
                    }
                });
            shared
        });
        *shared.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The panel's painting thread: snapshots in, pictures out.
struct Painter {
    asks: std::sync::mpsc::Sender<(Snapshot, u32, super::overlay::Slot)>,
    done: std::sync::mpsc::Receiver<Option<(usize, u32, u32)>>,
    busy: bool,
}

impl Painter {
    fn start() -> Painter {
        let (asks, todo) = std::sync::mpsc::channel::<(Snapshot, u32, super::overlay::Slot)>();
        let (made, done) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("victory-panel".into())
            .spawn(move || {
                // The last picture sent: only the rows that differ from it go to the card.
                let mut last = Vec::new();
                while let Ok((snap, width, slot)) = todo.recv() {
                    let rows = slot
                        .fill(paint_overlay(&snap, width), &mut last)
                        .map(|(a, b)| (slot.idx, a, b));
                    if made.send(rows).is_err() {
                        break;
                    }
                }
            });
        Painter {
            asks,
            done,
            busy: false,
        }
    }
}

// SAFETY: free-threaded resources, and memory only written under the presenter's lock.

/// The panel of a presenter.
pub(super) struct Panel {
    since: Instant,
    frames: u32,
    last: Instant,
    worst: f64,
    /// What this took since the last text.
    cost: Duration,
    before: Counters,
    history: VecDeque<f32>,
    cpu: CpuMeter,
    last_size: (u32, u32),
    snap: Option<Snapshot>,
    changed: bool,
    failed: bool,
    /// Since when the frames shown are being counted, the frames
    /// presented since, the count of frames shown then, and the last result.
    screen_since: Instant,
    screen_frames: u64,
    screen_shown: u64,
    screen: ((u32, bool), f64),
    /// The sensors, and when they last went to the log.
    sensors: SensorFeed,
    said: Instant,
    /// The last minute of updates: fps and draws, and frame times for the percentiles.
    recent: VecDeque<(f64, u64)>,
    times: VecDeque<f32>,
    stalls: VecDeque<Instant>,
    /// Whether the last sample was in the world (not a menu or a loading screen).
    in_world: bool,
    /// Play time (ms) still to skip after coming into the world: the stutters of the
    /// first seconds after a load are not play.
    warm_ms: f64,
    /// While warming: the frames so far, and once they seemed settled, where the held
    /// frames start in them, the typical frame then, and the time held.
    warm_frames: Vec<f32>,
    probation: Option<(usize, f32, f64)>,
    /// Frame times of the last 30 s, the longest since opened, when it was opened, and
    /// whether it was shown at the last frame (opening it starts everything again).
    /// Frame times of the last 30 s of play (stamped with the play clock, which stops in
    /// menus and loading screens, so they wait there).
    hist30: VecDeque<(f64, f32, bool, bool)>,
    /// The graph's clock: play time including the frames not counted after a load (the
    /// graph shows them; the figures leave them out).
    graph_ms: f64,
    /// Since opened, in the world only: play time (ms), frames, severe stutters, and the
    /// typical frame of the last 30 s (a stutter is over twice it).
    play_ms: f64,
    play_frames: u64,
    severe: u64,
    typical_ms: f32,
    /// Every frame time in the world since opened, as a histogram of 0.1 ms steps (longer
    /// ones kept as they are), with their sum and sum of squares: the figures under the graph
    /// cover the whole time the panel is open, however long.
    sess_bins: Vec<u32>,
    sess_over: Vec<f32>,
    sess_sum: f64,
    sess_sq: f64,
    /// The translucent layer the panel is blended with.
    layer: Option<super::overlay::Layer>,
    /// The thread that paints it (the frames do not wait for the painting).
    painter: Option<Painter>,
    /// The time the panel takes on the frame thread: sum, count, longest, when last said.
    cost_sum: Duration,
    cost_n: u32,
    cost_max: Duration,
    cost_said: Instant,
    worst_session: f32,
    opened: Instant,
    was_visible: bool,
}

impl Panel {
    pub(super) fn new() -> Panel {
        let now = Instant::now();
        Panel {
            since: now,
            frames: 0,
            last: now,
            worst: 0.0,
            cost: Duration::ZERO,
            before: Counters::default(),
            history: VecDeque::with_capacity(HISTORY),
            cpu: CpuMeter::default(),
            last_size: (0, 0),
            snap: None,
            changed: false,
            failed: false,
            screen_since: now,
            screen_frames: 0,
            screen_shown: 0,
            screen: ((0, false), 0.0),
            sensors: SensorFeed::default(),
            said: now,
            recent: VecDeque::with_capacity(240),
            times: VecDeque::with_capacity(4096),
            stalls: VecDeque::new(),
            in_world: false,
            warm_ms: 0.0,
            warm_frames: Vec::new(),
            probation: None,
            hist30: VecDeque::new(),
            graph_ms: 0.0,
            play_ms: 0.0,
            play_frames: 0,
            severe: 0,
            sess_bins: vec![0; SESS_BINS],
            sess_over: Vec::new(),
            sess_sum: 0.0,
            sess_sq: 0.0,
            typical_ms: 0.0,
            layer: None,
            painter: None,
            cost_sum: Duration::ZERO,
            cost_n: 0,
            cost_max: Duration::ZERO,
            cost_said: now,
            worst_session: 0.0,
            opened: now,
            was_visible: false,
        }
    }

    /// A frame was presented; `line`: the counters go back to 0 right behind
    /// this call. (Not shown it asks for the key's state and no more.)
    pub(super) fn frame(&mut self, line: bool, visible: bool) {
        if !visible {
            self.frames = 0;
            if std::mem::take(&mut self.was_visible) {
                self.save_summary();
            }
            return;
        }
        let now = Instant::now();
        if !std::mem::replace(&mut self.was_visible, true) {
            // Just opened: nothing measured before counts.
            self.history.clear();
            self.recent.clear();
            self.times.clear();
            self.stalls.clear();
            self.hist30.clear();
            self.graph_ms = 0.0;
            (self.play_ms, self.play_frames, self.severe, self.typical_ms) = (0.0, 0, 0, 0.0);
            self.worst_session = 0.0;
            self.sess_bins.iter_mut().for_each(|b| *b = 0);
            self.sess_over.clear();
            (self.sess_sum, self.sess_sq) = (0.0, 0.0);
            self.opened = now;
        }
        self.screen_frames += 1;
        let seconds = (now - self.screen_since).as_secs_f64();
        if seconds >= 1.0 {
            let (times, shown_frames) = crate::streamline::shown_frames();
            let amd = crate::streamline::framegen_kind() == Some("FSR 3")
                && crate::streamline::shown_per_frame() > 1;
            let counted = shown_frames.saturating_sub(self.screen_shown);
            self.screen = screen_rate(self.screen_frames, counted, seconds, times, amd);
            (self.screen_since, self.screen_frames, self.screen_shown) = (now, 0, shown_frames);
        }
        let dt_ms = (now - self.last).as_secs_f64() * 1e3;
        if self.frames == 0 && now - self.last > 2 * EVERY {
            (self.since, self.last, self.worst, self.before) = (now, now, 0.0, Counters::now());
            self.frames = 0;
            self.cpu.sample();
        } else {
            if self.history.len() == HISTORY {
                self.history.pop_front();
            }
            self.history.push_back(dt_ms as f32);
            while self.times.len() >= 4096 {
                self.times.pop_front();
            }
            if self.in_world {
                self.graph_ms += dt_ms.min(1000.0);
                self.hist30
                    .push_back((self.graph_ms, dt_ms as f32, false, false));
            }
            if self.in_world && self.warm_ms > 0.0 {
                self.warm_ms -= dt_ms;
                self.warm_frames.push(dt_ms as f32);
                match self.probation {
                    None => {
                        if settled(&self.warm_frames) {
                            let level = last_second_median(&self.warm_frames);
                            self.probation = Some((self.warm_frames.len(), level, 0.0));
                        }
                    }
                    Some((from, level, held)) => {
                        let held = held + dt_ms;
                        if last_second_median(&self.warm_frames[from..]) < 0.85 * level
                            && held >= 1000.0
                        {
                            // Still the load's: it dropped again. Wait for the next level.
                            self.probation = None;
                        } else if held >= PROBATION_MS {
                            self.warm_ms = 0.0;
                        } else {
                            self.probation = Some((from, level, held));
                        }
                    }
                }
                if self.warm_ms <= 0.0 {
                    // Count the held frames (none if the wait ran out unsettled).
                    let held: Vec<f32> = self
                        .probation
                        .take()
                        .map_or(Vec::new(), |(from, _, _)| self.warm_frames[from..].to_vec());
                    if self.typical_ms <= 0.0 && !held.is_empty() {
                        self.typical_ms = last_second_median(&held);
                    }
                    // (They are the newest frames on the graph: they get their marks there.)
                    let first = self.hist30.len().saturating_sub(held.len());
                    for (i, f) in held.into_iter().enumerate() {
                        self.count_frame(f64::from(f), first + i);
                    }
                }
            } else if self.in_world {
                let newest = self.hist30.len().saturating_sub(1);
                self.count_frame(dt_ms, newest);
            }
            if self.in_world && self.warm_ms <= 0.0 && dt_ms > 100.0 {
                self.stalls.push_back(now);
            }
            self.worst = self.worst.max(dt_ms);
            self.last = now;
        }
        self.frames += 1;
        self.after_frame(now, line);
    }

    /// One frame of play into the figures of the time open.
    fn count_frame(&mut self, dt_ms: f64, on_graph: usize) {
        {
            {
                self.times.push_back(dt_ms as f32);
                // Several at once after a load's held frames: kept to 4096.
                while self.times.len() > 4096 {
                    self.times.pop_front();
                }
                // (A frame longer than a second is a pause of the game, not of play time.)
                self.play_ms += dt_ms.min(1000.0);
                self.play_frames += 1;
                let stutter =
                    self.typical_ms > 0.0 && dt_ms as f32 > 2.0 * self.typical_ms && dt_ms > 25.0;
                if let Some(f) = self.hist30.get_mut(on_graph) {
                    f.2 = stutter;
                    f.3 = true;
                }
                self.worst_session = self.worst_session.max(dt_ms as f32);
                let bin = (dt_ms * 10.0) as usize;
                if bin < SESS_BINS {
                    self.sess_bins[bin] += 1;
                } else {
                    self.sess_over.push(dt_ms as f32);
                }
                self.sess_sum += dt_ms;
                self.sess_sq += dt_ms * dt_ms;
                if stutter {
                    self.severe += 1;
                }
            }
        }
    }

    fn after_frame(&mut self, now: Instant, line: bool) {
        let elapsed = now - self.since;
        if elapsed < EVERY && !(line && elapsed * 2 >= EVERY) {
            return;
        }
        let Some(host) = super::host() else { return };
        self.cpu.sample();
        let frames = f64::from(self.frames);
        let counters = Counters::now();
        let c = counters.since(self.before, frames);
        self.before = counters;

        let ms = elapsed.as_secs_f64() * 1e3 / frames;
        let fps = 1e3 / ms.max(0.001);
        let idle = (c[1] / 1e3).min(ms);
        let gpu_ms = (ms - idle).max(0.0);
        let gpu_pct = ((gpu_ms / ms.max(0.001)) * 100.0).clamp(0.0, 100.0).round() as u32;
        let submit_ms = c[0] / 1e3;

        // 1% low FPS from recent history.
        let low1_fps = if !self.history.is_empty() {
            let mut sorted: Vec<f32> = self.history.iter().copied().collect();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let idx = (sorted.len() * 99 / 100).min(sorted.len() - 1);
            1e3 / f64::from(sorted[idx]).max(0.001)
        } else {
            fps
        };

        let memory = host.video_memory();
        let (sys_used, sys_total, _, _) = system_memory();
        let (gpu_name, dedicated) = gpu_info(host);
        let hw = self.sensors.latest();
        // Every five seconds in the log too, to set slow stretches of
        // a run against the temperatures and clocks.
        if now - self.said >= Duration::from_secs(5) {
            self.said = now;
            tracing::info!(
                "sensors: GPU {} | CPU {} | {fps:.1} fps",
                hw.card_line(),
                hw.cpu_line()
            );
        }

        let draws = c[10].round() as u64;
        if self.recent.len() == 240 {
            self.recent.pop_front();
        }
        // Only the world counts: menus and loading screens draw little and run at hundreds of fps.
        let was_in_world = self.in_world;
        // Into the world at 2000 draws, out of it only under 200: looking at the ground or
        // the sky draws far fewer than a street, but still more than a menu or a loading screen
        // (4 to 40).
        self.in_world = if was_in_world {
            draws >= 200
        } else {
            draws >= 2000
        };
        if self.in_world && !was_in_world {
            self.warm_ms = WARM_MS;
            self.warm_frames.clear();
            self.probation = None;
        }
        if self.in_world {
            self.recent.push_back((fps, draws));
        }
        let (fps_avg, _, _) = if self.recent.is_empty() {
            (fps, fps, fps)
        } else {
            // The average over the time taken (frames / seconds), not the mean of the readings.
            let secs: f64 = self.recent.iter().map(|r| 1.0 / r.0.max(0.001)).sum();
            (
                self.recent.len() as f64 / secs.max(1e-9),
                self.recent.iter().map(|r| r.0).fold(f64::MAX, f64::min),
                self.recent.iter().map(|r| r.0).fold(0.0, f64::max),
            )
        };
        let mut sorted: Vec<f32> = self.times.iter().copied().collect();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let pct = |p: usize| {
            sorted
                .get((sorted.len() * p / 100).min(sorted.len().saturating_sub(1)))
                .copied()
                .unwrap_or(0.0)
        };
        let _ = (pct(95), sorted.len());
        while self
            .hist30
            .front()
            .is_some_and(|f| self.graph_ms - f.0 > 30_000.0)
        {
            self.hist30.pop_front();
        }
        let hist30: Vec<f32> = self.hist30.iter().map(|f| f.1).collect();
        let hist30_red: Vec<bool> = self.hist30.iter().map(|f| f.2).collect();
        let hist30_counted: Vec<bool> = self.hist30.iter().map(|f| f.3).collect();
        let hist30_span = self
            .hist30
            .front()
            .map_or(0.0, |f| ((self.graph_ms - f.0) / 1000.0) as f32);
        // The typical frame of the last 30 s (what a stutter is measured against).
        // (Only the counted frames set the typical one.)
        let mut win: Vec<f32> = self.hist30.iter().filter(|f| f.3).map(|f| f.1).collect();
        win.sort_by(|a, b| a.total_cmp(b));
        if !win.is_empty() {
            self.typical_ms = win[(win.len() / 2).min(win.len() - 1)];
        }
        // The percentiles and lows over the whole time open.
        self.sess_over.sort_by(|a, b| a.total_cmp(b));
        let sess_n = self.play_frames;
        let at = |q: f64| -> f32 {
            if sess_n == 0 {
                return 0.0;
            }
            let rank = ((sess_n as f64 * q) as u64).min(sess_n - 1);
            let mut seen = 0u64;
            for (i, &b) in self.sess_bins.iter().enumerate() {
                seen += u64::from(b);
                if seen > rank {
                    return (i as f32 + 0.5) / 10.0;
                }
            }
            self.sess_over
                .get((rank - seen) as usize)
                .copied()
                .unwrap_or(self.worst_session)
        };
        let (p95_ms, p99_ms, p999_ms) = (at(0.95), at(0.99), at(0.999));
        let low1_fps = if p99_ms > 0.0 {
            1000.0 / f64::from(p99_ms)
        } else {
            low1_fps
        };
        let fps_avg = if self.play_ms > 0.0 {
            self.play_frames as f64 * 1000.0 / self.play_ms
        } else {
            fps_avg
        };
        // The share of frames at 30 fps or better, and at 60 fps or better.
        let share = |fps: f32| -> f32 {
            if sess_n == 0 {
                return 100.0;
            }
            let limit_ms = 1000.0 / fps + 0.1;
            let under: u64 = self
                .sess_bins
                .iter()
                .take(((limit_ms * 10.0) as usize).min(SESS_BINS))
                .map(|&b| u64::from(b))
                .sum();
            under as f32 * 100.0 / sess_n as f32
        };
        let (on_target, on_target60) = (share(30.0), share(60.0));
        let pacing_ms = if sess_n > 1 {
            let mean = self.sess_sum / sess_n as f64;
            (self.sess_sq / sess_n as f64 - mean * mean).max(0.0).sqrt() as f32
        } else {
            0.0
        };
        let dlss = if std::env::var("VICTORY_DLSS").is_ok_and(|v| v == "1") {
            std::env::var("VICTORY_DLSS_MODE")
                .unwrap_or_default()
                .to_ascii_uppercase()
        } else {
            String::new()
        };
        self.snap = Some(Snapshot {
            fps,
            frame_ms: ms,
            gpu_ms,
            gpu_pct,
            submit_ms,
            low1_fps,
            draws: c[10].round() as u64,
            skipped: c[8].round() as u64,
            width: self.last_size.0,
            height: self.last_size.1,
            gpu_name,
            vram_local: memory.map(|[budget, used, _, _]| (used, budget)),
            vram_dedicated: dedicated,
            generation: self.screen.0,
            cpu_name: cpu_name().to_owned(),
            ram_name: ram_name().to_owned(),
            cpu_pct: self.cpu.total_pct,
            sys_ram_used_gb: gib(sys_used),
            sys_ram_total_gb: gib(sys_total),
            fps_avg,
            p95_ms,
            p99_ms,
            p999_ms,
            stalls: self.severe as usize,
            dlss,
            hw,
            hist30,
            hist30_red,
            hist30_span,
            hist30_counted,
            counted: self.play_frames > 0,
            on_target,
            on_target60,
            pacing_ms,
            worst_session: self.worst_session,
            session_s: (self.play_ms / 1000.0) as u64,
        });
        self.changed = true;
        (self.since, self.frames, self.worst) = (now, 0, 0.0);
        self.cost = now.elapsed();
    }

    /// Records the copy of the box onto `back`, a buffer of the swap chain of
    /// that size and format in the state to be copied into.
    pub(super) fn draw(
        &mut self,
        host: &Host,
        list: &HostList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        format: DXGI_FORMAT,
    ) {
        self.last_size = (width, height);
        if self.failed {
            return;
        }
        let Some(snap) = self.snap.as_ref() else {
            return;
        };
        let began = Instant::now();
        // Not the title's: the frame recorder leaves it out.
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        let (top_h, bot_h) = overlay_heights(width);
        if self
            .layer
            .as_ref()
            .is_none_or(|l| !l.fits(format, width, top_h + bot_h))
        {
            // (What the card may still read stays: the size changes once or twice in a run.)
            std::mem::forget(self.layer.take());
            self.layer = super::overlay::Layer::new(host, format, width, top_h + bot_h);
            self.failed = self.layer.is_none();
            self.changed = true;
        }
        let Some(layer) = &mut self.layer else { return };
        // Painted on a thread of its own: a snapshot goes to it when it is free, and the picture
        // it made is taken when ready (until then the last one stays on the card).
        let painter = self.painter.get_or_insert_with(Painter::start);
        if let Ok(rows) = painter.done.try_recv() {
            painter.busy = false;
            if let Some((idx, first, last)) = rows {
                layer.commit(idx, first, last);
            }
        }
        if !painter.busy
            && std::mem::take(&mut self.changed)
            && painter
                .asks
                .send((snap.clone(), width, layer.next_slot()))
                .is_ok()
        {
            painter.busy = true;
        }
        layer.draw(
            host,
            &list.list,
            back,
            (width, height),
            &[(0, top_h, 0), (top_h, bot_h, height.saturating_sub(bot_h))],
        );
        self.cost += began.elapsed();
        self.note_cost(began.elapsed());
    }
}

/// How busy a core was between two reads of its (idle, kernel + user)
/// counters, in percent. A core's counters can step back between two
/// reads (seen on a Ryzen 7 7700): that reads as idle rather than making
/// `clamp(0, negative)` panic on the submitting thread.
fn busy_pct((pi, pt): (i64, i64), (ni, nt): (i64, i64)) -> f32 {
    let span = nt - pt;
    if span <= 0 {
        return 0.0;
    }
    let di = (ni - pi).clamp(0, span) as f32;
    ((1.0 - di / span as f32) * 100.0).clamp(0.0, 100.0)
}

/// The card's sensors from NVIDIA's management library (`nvml.dll`,
/// which the driver installs in the system's folder, the only one it is taken
/// from) and the processor's speed from the system's performance counters.
/// The processor's temperature is not among what Windows gives a program.
mod sensors {
    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows::core::{s, w};
    use windows_sys::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PdhAddEnglishCounterW, PdhCollectQueryData,
        PdhGetFormattedCounterValue, PdhOpenQueryW,
    };

    #[derive(Clone, Copy, Debug, Default)]
    pub(super) struct Reading {
        pub temperature: Option<u32>,
        pub watts: Option<u32>,
        pub mhz: Option<u32>,
        /// The power limit and the top shader clock, for the meters.
        pub watts_max: Option<u32>,
        pub mhz_max: Option<u32>,
        /// NVML's reasons for the clock being what it is, a bit each.
        pub reasons: Option<u64>,
        pub cpu_ghz: Option<f64>,
        /// The highest clock seen so far.
        pub cpu_ghz_max: Option<f64>,
        /// Percent of its full speed the system lets the processor run at.
        pub cpu_limit: Option<f64>,
    }

    /// Slowed for heat: the driver's (0x20) or the card's own (0x40).
    pub(super) fn heat(reasons: u64) -> bool {
        reasons & 0x60 != 0
    }

    /// What holds the card's clock back, the weightiest first.
    pub(super) fn limit(reasons: u64) -> &'static str {
        if heat(reasons) {
            "THERMAL LIMIT"
        } else if reasons & 0x88 != 0 {
            "HW SLOWDOWN"
        } else if reasons & 0x4 != 0 {
            "POWER LIMIT"
        } else {
            "NO LIMIT"
        }
    }

    impl Reading {
        pub(super) fn card_line(&self) -> String {
            let of = |v: Option<u32>, unit: &str| {
                v.map_or_else(|| "-".to_owned(), |v| format!("{v}{unit}"))
            };
            format!(
                "{} | {} | {} | {}",
                of(self.temperature, "C"),
                of(self.watts, "W"),
                of(self.mhz, "MHZ"),
                self.reasons.map_or("-", limit)
            )
        }

        pub(super) fn cpu_line(&self) -> String {
            let speed = self
                .cpu_ghz
                .map_or_else(|| "-".to_owned(), |v| format!("{v:.2}GHZ"));
            let held = self.cpu_limit.map_or_else(
                || "-".to_owned(),
                |v| {
                    if v < 99.5 {
                        format!("THROTTLED {v:.0}%")
                    } else {
                        "NOT THROTTLED".to_owned()
                    }
                },
            );
            format!("{speed} | {held}")
        }
    }

    type Query = unsafe extern "C" fn(usize, *mut u32) -> i32;
    type Typed = unsafe extern "C" fn(usize, u32, *mut u32) -> i32;
    type Reasons = unsafe extern "C" fn(usize, *mut u64) -> i32;

    struct Nvml {
        device: usize,
        temperature: Typed,
        power: Query,
        clock: Typed,
        reasons: Reasons,
        power_limit: Option<Query>,
        max_clock: Option<Typed>,
    }

    fn nvml() -> Option<&'static Nvml> {
        static NVML: std::sync::OnceLock<Option<Nvml>> = std::sync::OnceLock::new();
        NVML.get_or_init(|| {
            type Init = unsafe extern "C" fn() -> i32;
            type Handle = unsafe extern "C" fn(u32, *mut usize) -> i32;
            // SAFETY: the library's documented entry points, with their C
            // signatures; a failed lookup or call leaves the numbers out.
            unsafe {
                let lib =
                    LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
                let init: Init = std::mem::transmute(GetProcAddress(lib, s!("nvmlInit_v2"))?);
                let handle: Handle =
                    std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetHandleByIndex_v2"))?);
                let temperature: Typed =
                    std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetTemperature"))?);
                let power: Query =
                    std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetPowerUsage"))?);
                let clock: Typed =
                    std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetClockInfo"))?);
                let reasons: Reasons = std::mem::transmute(GetProcAddress(
                    lib,
                    s!("nvmlDeviceGetCurrentClocksThrottleReasons"),
                )?);
                let power_limit: Option<Query> =
                    GetProcAddress(lib, s!("nvmlDeviceGetEnforcedPowerLimit"))
                        .map(|f| std::mem::transmute(f));
                let max_clock: Option<Typed> = GetProcAddress(lib, s!("nvmlDeviceGetMaxClockInfo"))
                    .map(|f| std::mem::transmute(f));
                if init() != 0 {
                    return None;
                }
                let mut device = 0usize;
                (handle(0, &mut device) == 0).then_some(Nvml {
                    device,
                    temperature,
                    power,
                    clock,
                    reasons,
                    power_limit,
                    max_clock,
                })
            }
        })
        .as_ref()
    }

    /// The system's counters of the processor, opened at the first read: its
    /// nominal frequency, the percent of it that it runs at, and the limit.
    #[derive(Default)]
    pub(super) struct Sensors {
        counters: Option<Option<[isize; 4]>>,
        /// The highest processor clock seen this run, the top of its meter.
        cpu_top: f64,
    }

    impl Sensors {
        fn open() -> Option<[isize; 4]> {
            let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
            // SAFETY: a query of ours, never closed (as long as the run), and
            // counters added to it by their English names.
            unsafe {
                let mut query = std::mem::zeroed();
                if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                    return None;
                }
                let mut all = [query as isize, 0, 0, 0];
                let names = [
                    "Processor Frequency",
                    "% Processor Performance",
                    "% Performance Limit",
                ];
                for (i, name) in names.iter().enumerate() {
                    let path = wide(&format!("\\Processor Information(_Total)\\{name}"));
                    let mut counter = std::mem::zeroed();
                    if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 {
                        return None;
                    }
                    all[i + 1] = counter as isize;
                }
                PdhCollectQueryData(query);
                Some(all)
            }
        }

        pub(super) fn read(&mut self) -> Reading {
            let mut r = Reading::default();
            if let Some(n) = nvml() {
                let (mut degrees, mut milliwatts, mut mhz, mut reasons) = (0u32, 0u32, 0u32, 0u64);
                // SAFETY: the device handle the library gave, and outputs of
                // ours; sensor 0 is the GPU's own, clock 1 the shaders'.
                unsafe {
                    r.temperature =
                        ((n.temperature)(n.device, 0, &mut degrees) == 0).then_some(degrees);
                    r.watts =
                        ((n.power)(n.device, &mut milliwatts) == 0).then_some(milliwatts / 1000);
                    r.mhz = ((n.clock)(n.device, 1, &mut mhz) == 0).then_some(mhz);
                    r.reasons = ((n.reasons)(n.device, &mut reasons) == 0).then_some(reasons);
                    let (mut lim, mut top) = (0u32, 0u32);
                    r.watts_max = n.power_limit.and_then(|f| {
                        (f(n.device, &mut lim) == 0 && lim > 0).then_some(lim / 1000)
                    });
                    r.mhz_max = n
                        .max_clock
                        .and_then(|f| (f(n.device, 1, &mut top) == 0 && top > 0).then_some(top));
                }
            }
            if let Some(all) = *self.counters.get_or_insert_with(Self::open) {
                // SAFETY: the query and counters opened above.
                unsafe {
                    if PdhCollectQueryData(all[0] as _) == 0 {
                        let value = |counter: isize| {
                            let mut v: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
                            // 0x8000: do not cap the percent at 100.
                            let format = PDH_FMT_DOUBLE | 0x8000;
                            let code = PdhGetFormattedCounterValue(
                                counter as _,
                                format,
                                std::ptr::null_mut(),
                                &mut v,
                            );
                            (code == 0 && v.CStatus <= 1).then_some(v.Anonymous.doubleValue)
                        };
                        r.cpu_ghz = value(all[1])
                            .zip(value(all[2]))
                            .map(|(mhz, percent)| mhz * percent / 1e5);
                        if let Some(g) = r.cpu_ghz {
                            self.cpu_top = self.cpu_top.max(g);
                            r.cpu_ghz_max = Some(self.cpu_top);
                        }
                        r.cpu_limit = value(all[3]);
                    }
                }
            }
            r
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_weightiest_limit_is_named() {
            assert_eq!(limit(0), "NO LIMIT");
            assert_eq!(limit(0x400), "NO LIMIT");
            assert_eq!(limit(0x4), "POWER LIMIT");
            assert_eq!(limit(0x8 | 0x4), "HW SLOWDOWN");
            assert_eq!(limit(0x20 | 0x4), "THERMAL LIMIT");
        }

        #[test]
        fn the_lines_fit_and_say_what_is_missing() {
            assert_eq!(Reading::default().card_line(), "- | - | - | -");
            assert_eq!(Reading::default().cpu_line(), "- | -");
            let r = Reading {
                temperature: Some(104),
                watts: Some(175),
                mhz: Some(3105),
                reasons: Some(0x88),
                ..Default::default()
            };
            assert!(r.card_line().len() <= 35, "{}", r.card_line());
        }

        /// This PC's processor answers (the card's side needs NVIDIA's driver).
        #[test]
        fn the_processor_is_read() {
            let mut s = Sensors::default();
            s.read();
            std::thread::sleep(std::time::Duration::from_millis(1100));
            let r = s.read();
            println!("GPU {} | CPU {}", r.card_line(), r.cpu_line());
            assert!(r.cpu_ghz.is_some_and(|g| g > 0.2 && g < 10.0), "{r:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_rate_follows_the_generation() {
        assert_eq!(screen_rate(20, 0, 1.0, 0, false), ((0, false), 20.0));
        assert_eq!(screen_rate(36, 108, 2.0, 3, false), ((3, false), 54.0));
        assert_eq!(screen_rate(20, 0, 1.0, 0, true), ((2, true), 40.0));
    }

    #[test]
    fn counters_that_went_back_to_nothing_count_from_there() {
        let (mut a, mut b) = (Counters::default(), Counters::default());
        (a.0[0], b.0[0]) = (10, 30);
        (a.0[1], b.0[1]) = (50, 20);
        let c = b.since(a, 10.0);
        assert_eq!((c[0], c[1]), (2.0, 2.0));
    }
}

#[cfg(test)]
mod busy_tests {
    use super::busy_pct;

    #[test]
    fn busy_is_the_share_of_time_not_idle() {
        assert_eq!(busy_pct((0, 0), (25, 100)), 75.0);
        assert_eq!(busy_pct((0, 0), (100, 100)), 0.0);
    }

    #[test]
    fn counters_that_step_back_do_not_panic() {
        assert_eq!(busy_pct((10, 156_250), (10, 0)), 0.0);
        assert_eq!(busy_pct((500, 1_000), (400, 900)), 0.0);
        assert_eq!(busy_pct((500, 1_000), (400, 1_100)), 100.0);
    }
}
