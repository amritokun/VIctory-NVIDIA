//! What Studio reads of a running game, once a second on a thread of its own: the layer's
//! window title (frame rate, milliseconds a frame, draws), the card (load, memory, power) and
//! the frames the present trace has gained.

use std::io::{Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct Sample {
    pub running: bool,
    pub title: String,
    pub fps: f32,
    pub ms: f32,
    pub draws: u32,
    pub card: f32,
    pub vram_gb: f32,
    pub watts: f32,
}

#[derive(Default)]
pub struct Live {
    pub now: Sample,
    /// One a second, the newest last.
    pub history: Vec<Sample>,
    /// Frame intervals of the run, in milliseconds.
    pub frames: Vec<f32>,
    /// The game went since the last look.
    pub ended: bool,
}

/// The number before `unit` in `text`.
fn number_before(text: &str, unit: &str) -> Option<f32> {
    let at = text.find(unit)?;
    text[..at].trim_end().rsplit(' ').next()?.parse().ok()
}

#[cfg(windows)]
fn title() -> Option<String> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> i32 {
        let mut text = [0u16; 512];
        // SAFETY: a buffer of that length; the window is the one being enumerated.
        let n = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
        if n > 0 && unsafe { IsWindowVisible(window) } != 0 {
            let text = String::from_utf16_lossy(&text[..n as usize]);
            if text.contains(" fps ") && text.contains("draws/frame") {
                // SAFETY: the pointer `title` passes below, alive for the enumeration.
                unsafe { *(found as *mut Option<String>) = Some(text) };
                return 0;
            }
        }
        1
    }
    let mut found: Option<String> = None;
    // SAFETY: the callback writes only through the pointer given here.
    unsafe { EnumWindows(Some(each), &mut found as *mut Option<String> as LPARAM) };
    found
}

#[cfg(not(windows))]
fn title() -> Option<String> {
    None
}

/// Load in percent, memory in GB and power in watts, of an NVIDIA card (its own tool).
fn card() -> Option<(f32, f32, f32)> {
    let mut command = std::process::Command::new("nvidia-smi");
    command.args(["--query-gpu=utilization.gpu,memory.used,power.draw", "--format=csv,noheader,nounits"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let out = command.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.lines().next()?.split(',').map(|p| p.trim().parse::<f32>().ok());
    Some((parts.next()??, parts.next()?? / 1024.0, parts.next()??))
}

pub fn start(trace: std::path::PathBuf, repaint: impl Fn() + Send + 'static) -> Arc<Mutex<Live>> {
    let live = Arc::new(Mutex::new(Live::default()));
    let shared = live.clone();
    let _ = std::thread::Builder::new().name("studio-probe".into()).spawn(move || {
        let mut read_to = 0u64;
        let mut last_returned: Option<u64> = None;
        let mut was_running = false;
        let mut rest = String::new();
        loop {
            let mut sample = Sample::default();
            if let Some(title) = title() {
                sample.running = true;
                sample.fps = number_before(&title, " fps").unwrap_or(0.0);
                sample.ms = number_before(&title, " ms/frame").unwrap_or(0.0);
                sample.draws = number_before(&title, " draws/frame").unwrap_or(0.0) as u32;
                sample.title = title.split('|').next().unwrap_or("").trim().to_owned();
            }
            if let Some((load, gb, watts)) = card() {
                (sample.card, sample.vram_gb, sample.watts) = (load, gb, watts);
            }
            // What the trace has gained: whole lines only.
            let mut new_frames = Vec::new();
            if let Ok(mut file) = std::fs::File::open(&trace) {
                let len = file.metadata().map(|m| m.len()).unwrap_or(0);
                if len < read_to {
                    (read_to, last_returned) = (0, None);
                    rest.clear();
                }
                if len > read_to && file.seek(SeekFrom::Start(read_to)).is_ok() {
                    let mut text = String::new();
                    if file.take(8 << 20).read_to_string(&mut text).is_ok() {
                        read_to += text.len() as u64;
                        rest.push_str(&text);
                        let whole = rest.rfind('\n').map_or(0, |i| i + 1);
                        for line in rest[..whole].lines() {
                            let Some(returned) = line.split(',').nth(5).and_then(|v| v.parse::<u64>().ok()) else { continue };
                            if let Some(before) = last_returned {
                                let ms = returned.saturating_sub(before) as f32 / 1000.0;
                                if (8.0..5000.0).contains(&ms) {
                                    new_frames.push(ms);
                                }
                            }
                            last_returned = Some(returned);
                        }
                        rest.drain(..whole);
                    }
                }
            }
            {
                let mut live = shared.lock().unwrap_or_else(|e| e.into_inner());
                if sample.running && !was_running {
                    live.history.clear();
                    live.frames.clear();
                }
                if !sample.running && was_running {
                    live.ended = true;
                }
                live.frames.extend(new_frames);
                if sample.running {
                    live.history.push(sample.clone());
                    if live.history.len() > 3600 {
                        live.history.remove(0);
                    }
                }
                live.now = sample.clone();
            }
            was_running = sample.running;
            repaint();
            std::thread::sleep(std::time::Duration::from_millis(1000));
        }
    });
    live
}
