//! The title's render target bindings, seen at its `OMSetRenderTargets` (`draw::State::set_targets`
//! calls [`bound`]): for Ray Reconstruction, the last binding of the G-buffer pass that
//! `VICTORY_RR_GBUFFER` names ([`latest`]); and, with `VICTORY_RR_PROBE=<frames>`, every binding
//! of that many frames written out ([`Probe`]), to find that pass and its slots.
//!
//! Why the probe looks at bindings: a deferred renderer writes its G-buffer in one pass with
//! several render targets at once (multiple render targets, MRT), all at the render size, and
//! the lighting reads them afterwards. A binding of three or more colour targets of at least
//! 640x360 is taken as the first sign of a 3D frame (`G_BUFFER_LIKE`); from that frame on, every
//! binding of `n` frames is counted by its key (the formats of its slots, as
//! `VICTORY_RR_GBUFFER`'s `pass:` takes them), with each slot's texture, format and size, the
//! depth target, how often it was bound and where in the frame (the order of first binding).
//! Then the probe stops on its own: it writes `rr-gbuffer-<time>.txt` and logs where, and
//! touches nothing after (the stop criterion; it never ends the game).
//!
//! Which slot holds albedo, normals or roughness the formats only suggest (`hint`): the pictures
//! say it. A diagnostics build with `VICTORY_CAPTURE=<folder> VICTORY_DUMP_TARGETS=1
//! VICTORY_CAPTURE_WORLD=1` saves each target a captured frame writes as
//! `frame-<n>-<i>-<resource>-<w>x<h>-f<format>.png` (`capture.rs`); the probe prints the same
//! `<resource>` numbers, so a slot is matched to its picture by name.
//!
//! shortcut: bindings are seen only through `OMSetRenderTargets` (the one path the title's lists
//! bind render targets by here); bindings recorded on several threads in one frame are counted
//! in the order the threads reach the lock, so "order in frame" is a rough place, not a position.
//! Cost with neither switch set: one `OnceLock` read per binding.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::{Mutex, OnceLock};

use super::Map;

/// One slot of a binding: the title's texture (`This` as a number, 0 for a null view), the
/// view's format, the texture's own format, and its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    resource: usize,
    view_format: u32,
    format: u32,
    width: u64,
    height: u32,
}

/// The last binding of the G-buffer pass `VICTORY_RR_GBUFFER` names.
#[derive(Clone, Debug)]
pub(crate) struct Bound {
    /// The frame it was recorded for (`queue::presented() + 1` then).
    pub frame: u64,
    /// The texture of each slot (0: a null view).
    pub slots: Vec<usize>,
    /// The size of its targets (all the same: [`fits`]).
    pub size: [u32; 2],
}

static LATEST: Mutex<Option<Bound>> = Mutex::new(None);

/// The last binding of the G-buffer pass, if one was seen.
pub(crate) fn latest() -> Option<Bound> {
    LATEST.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// `pass:<f0>/<f1>/...`: a binding's key, as `VICTORY_RR_GBUFFER` takes it.
pub(crate) fn pass_key(formats: &[u32]) -> String {
    let formats: Vec<String> = formats.iter().map(|&f| if f == 0 { "_".to_owned() } else { f.to_string() }).collect();
    format!("pass:{}", formats.join("/"))
}

/// What is watched: the pass for Ray Reconstruction, the probe, both or neither (read once).
fn watching() -> (bool, bool) {
    static WATCHING: OnceLock<(bool, bool)> = OnceLock::new();
    *WATCHING.get_or_init(|| {
        let rr = super::asked() && matches!(super::map(), Some(Ok(_)));
        let probe = probe_frames().is_some();
        if probe {
            tracing::info!(
                frames = probe_frames(),
                folder = %probe_dir().display(),
                "VICTORY_RR_PROBE: render target bindings are counted from the first G-buffer-like pass (3+ colour targets) after DLSS's first upscaling, for that many frames, then written out"
            );
        }
        (rr, probe)
    })
}

/// `VICTORY_RR_PROBE=<frames>` (1 to 10000; `1` alone is taken as 120).
fn probe_frames() -> Option<u64> {
    static FRAMES: OnceLock<Option<u64>> = OnceLock::new();
    *FRAMES.get_or_init(|| parse_frames(&std::env::var("VICTORY_RR_PROBE").ok()?))
}

fn parse_frames(value: &str) -> Option<u64> {
    match value.trim().parse::<u64>().ok()? {
        0 => None,
        1 => Some(120),
        n => Some(n.min(10_000)),
    }
}

/// Where the probe's file goes: `VICTORY_RR_PROBE_DIR`, else `%LOCALAPPDATA%\victory\rr-probe`
/// (outside every repository).
fn probe_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("VICTORY_RR_PROBE_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("victory").join("rr-probe")
}

/// The title binds render targets `handles` (in slot order) and depth `depth`.
pub(crate) fn bound(handles: &[u64], depth: u64) {
    let (rr, probe) = watching();
    if !rr && !(probe && !PROBE_DONE.load(Relaxed)) {
        return;
    }
    let slots: Vec<Slot> = handles.iter().map(|&h| slot_of(h)).collect();
    let frame = crate::queue::presented() + 1;
    if rr
        && let Some(Ok(map)) = super::map()
        && matches(map, &slots)
        && let Some((_, render, ..)) = *super::super::LAST_UPSCALE.lock().unwrap_or_else(|e| e.into_inner())
    {
        let depth = crate::descriptor::dsv_record(depth).map(|r| describe(r.resource, r.depth_desc().map_or(0, |d| d.Format.0 as u32)));
        if fits(&slots, depth, render) {
            *LATEST.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(Bound { frame, slots: slots.iter().map(|s| s.resource).collect(), size: render });
        }
    }
    if probe && !PROBE_DONE.load(Relaxed) {
        let depth = crate::descriptor::dsv_record(depth).map(|r| describe(r.resource, r.depth_desc().map_or(0, |d| d.Format.0 as u32)));
        let upscaled = super::super::LAST_UPSCALE.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        let mut probe = PROBE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(text) = probe.bound(frame, &slots, depth, probe_frames().unwrap_or(0), upscaled) {
            PROBE_DONE.store(true, Relaxed);
            drop(probe);
            write_out(&text);
        }
    }
}

/// Whether `slots` is the pass `map` names: as many slots, of the same view formats.
fn matches(map: &Map, slots: &[Slot]) -> bool {
    map.pass.len() == slots.len() && map.pass.iter().zip(slots).all(|(&f, s)| f == s.view_format)
}

/// Whether a binding of the G-buffer pass's formats is the frame's G-buffer: every target and
/// the depth exactly the size DLSS renders at. The formats alone also matched the same pass
/// drawn at 1024x1024 (the probe of 2026-11-29, a mirror or reflection view, bound after the
/// main one in some frames), which then took the place of the frame's own G-buffer.
fn fits(slots: &[Slot], depth: Option<Slot>, render: [u32; 2]) -> bool {
    let sized = |s: &Slot| s.width == u64::from(render[0]) && s.height == render[1];
    depth.is_some_and(|d| sized(&d)) && slots.iter().filter(|s| s.view_format != 0).all(sized)
}

fn slot_of(handle: u64) -> Slot {
    let Some(record) = crate::descriptor::rtv_record(handle) else {
        return Slot { resource: 0, view_format: 0, format: 0, width: 0, height: 0 };
    };
    let view_format = record.desc().map_or(0, |d| d.Format.0 as u32);
    describe(record.resource, view_format)
}

fn describe(resource: crate::object::This, view_format: u32) -> Slot {
    match crate::resource::host_resource(resource) {
        Some(texture) => {
            // SAFETY: a live texture.
            let d = unsafe { texture.GetDesc() };
            let format = d.Format.0 as u32;
            Slot {
                resource: resource as usize,
                view_format: if view_format == 0 { format } else { view_format },
                format,
                width: d.Width,
                height: d.Height,
            }
        }
        None => Slot { resource: resource as usize, view_format: 0, format: 0, width: 0, height: 0 },
    }
}

static PROBE: Mutex<Probe> = Mutex::new(Probe::new());
static PROBE_DONE: AtomicBool = AtomicBool::new(false);

/// A binding seen 3+ colour targets wide, each at least this large: the G-buffer-like pass
/// the probe starts at.
const G_BUFFER_LIKE: (usize, u64, u32) = (3, 640, 360);

/// One kind of binding (by its slots' formats, sizes and depth) in the probe's frames.
#[derive(Clone, Debug, Default)]
struct Seen {
    slots: Vec<Slot>,
    depth: Option<Slot>,
    binds: u64,
    frames: u64,
    last_frame: u64,
    /// The sum of its places among the frame's first bindings, and how many.
    order_sum: u64,
    /// Other textures seen in the same slots (the same pass on other targets).
    textures: Vec<Vec<usize>>,
}

/// The probe's counts.
struct Probe {
    /// The frame it started at (`None`: not yet).
    start: Option<u64>,
    frame: u64,
    /// Bindings first seen in this frame so far.
    in_frame: u64,
    seen: BTreeMap<String, Seen>,
    /// The report was given: nothing more is counted, and it is not given again. Kept here,
    /// under the probe's lock: a list recorded on another thread that waited for the lock
    /// while the report was made had read `PROBE_DONE` before, and wrote the file a second time.
    done: bool,
}

impl Probe {
    const fn new() -> Self {
        Probe { start: None, frame: 0, in_frame: 0, seen: BTreeMap::new(), done: false }
    }

    /// Counts a binding of frame `frame`; the report, once, when `frames` frames are counted.
    /// `upscaled`: DLSS has upscaled a frame. The probe starts only then, because the first
    /// G-buffer-like pass can come long before the world: in the run of 2026-11-29 it was a
    /// 2048x2048 texture-compositing pass at the loading screen, the 300 frames ran out three
    /// seconds before DLSS's first upscaling, and the world's passes were never counted.
    fn bound(&mut self, frame: u64, slots: &[Slot], depth: Option<Slot>, frames: u64, upscaled: bool) -> Option<String> {
        if self.done {
            return None;
        }
        if self.start.is_none() {
            let wide = slots.iter().filter(|s| s.width >= G_BUFFER_LIKE.1 && s.height >= G_BUFFER_LIKE.2).count();
            if !upscaled || wide < G_BUFFER_LIKE.0 {
                return None;
            }
            self.start = Some(frame);
            tracing::info!(frame, frames, "VICTORY_RR_PROBE: first G-buffer-like pass; counting bindings");
        }
        let start = self.start?;
        if frame >= start + frames {
            self.done = true;
            let report = self.report(start, frames);
            // What was counted is in the report: its memory goes.
            self.seen = BTreeMap::new();
            return Some(report);
        }
        if frame != self.frame {
            self.frame = frame;
            self.in_frame = 0;
        }
        let key = key_of(slots, depth);
        let place = self.in_frame;
        self.in_frame += 1;
        let seen = self.seen.entry(key).or_insert_with(|| Seen { slots: slots.to_vec(), depth, ..Seen::default() });
        seen.binds += 1;
        if seen.last_frame != frame {
            seen.last_frame = frame;
            seen.frames += 1;
            seen.order_sum += place;
        }
        let textures: Vec<usize> = slots.iter().map(|s| s.resource).collect();
        if textures != seen.slots.iter().map(|s| s.resource).collect::<Vec<_>>() && !seen.textures.contains(&textures) && seen.textures.len() < 4 {
            seen.textures.push(textures);
        }
        None
    }

    /// The probe's file: the bindings, the G-buffer-like ones first, each with its slots.
    fn report(&self, start: u64, frames: u64) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "VICTORY_RR_PROBE: render target bindings of frames {start} to {} ({frames} frames).", start + frames - 1);
        if let Some((_, render, output, _, _)) = *super::super::LAST_UPSCALE.lock().unwrap_or_else(|e| e.into_inner()) {
            let _ = writeln!(out, "Last DLSS upscaling: render {}x{}, output {}x{}.", render[0], render[1], output[0], output[1]);
        } else {
            let _ = writeln!(out, "No DLSS upscaling was recorded (DLSS off, or before the first): the render size is not known here.");
        }
        let _ = writeln!(out, "Formats are DXGI_FORMAT numbers (10 RGBA16F, 24 RGB10A2, 26 R11G11B10F, 28 RGBA8, 87 BGRA8, 41 R32F, 34 RG16F).");
        let _ = writeln!(out, "A slot's texture matches VICTORY_DUMP_TARGETS' pictures by the same 0x... number.\n");
        let mut kinds: Vec<(&String, &Seen)> = self.seen.iter().collect();
        // The widest bindings first (most colour targets), then the most bound.
        kinds.sort_by_key(|(_, s)| (std::cmp::Reverse(s.slots.iter().filter(|x| x.view_format != 0).count()), std::cmp::Reverse(s.binds)));
        for (i, (_, seen)) in kinds.iter().enumerate() {
            let formats: Vec<u32> = seen.slots.iter().map(|s| s.view_format).collect();
            let order = seen.order_sum as f64 / seen.frames.max(1) as f64;
            let _ = writeln!(
                out,
                "#{i} {}  bound {} times in {} of {frames} frames, place in frame ~{order:.1}",
                super::gbuffer::pass_key(&formats),
                seen.binds,
                seen.frames
            );
            for (n, s) in seen.slots.iter().enumerate() {
                if s.resource == 0 && s.view_format == 0 {
                    let _ = writeln!(out, "   slot {n}: null view");
                    continue;
                }
                let _ = writeln!(
                    out,
                    "   slot {n}: {:#x}  view f{} (texture f{})  {}x{}  {}",
                    s.resource, s.view_format, s.format, s.width, s.height, hint(s.view_format)
                );
            }
            match seen.depth {
                Some(d) => {
                    let _ = writeln!(out, "   depth : {:#x}  f{} (texture f{})  {}x{}", d.resource, d.view_format, d.format, d.width, d.height);
                }
                None => {
                    let _ = writeln!(out, "   depth : none");
                }
            }
            for other in &seen.textures {
                let other: Vec<String> = other.iter().map(|r| format!("{r:#x}")).collect();
                let _ = writeln!(out, "   also on: {}", other.join(" "));
            }
        }
        let _ = writeln!(
            out,
            "\nTo name the G-buffer: VICTORY_RR_GBUFFER=<the pass: key above>,albedo:<slot>,specular:<slot>,normals:<slot>,roughness:<slot>a (in the normals' alpha) or roughness:<slot> (red of its own texture)[,specmv:<slot>]"
        );
        out
    }
}

/// A binding's key in the probe: its pass key, sizes and depth format.
fn key_of(slots: &[Slot], depth: Option<Slot>) -> String {
    let formats: Vec<u32> = slots.iter().map(|s| s.view_format).collect();
    let sizes: Vec<String> = slots.iter().map(|s| format!("{}x{}", s.width, s.height)).collect();
    format!("{} {} d{}", pass_key(&formats), sizes.join("/"), depth.map_or(0, |d| d.view_format))
}

/// What a format suggests a G-buffer target may hold: a guess, said as one.
fn hint(format: u32) -> &'static str {
    match format {
        2 | 10 => "(float RGBA: normals with roughness in alpha? lit colour?)",
        6 => "(float RGB: normals?)",
        24 | 25 => "(10:10:10:2: encoded normals? needs a conversion for RR)",
        26 => "(R11G11B10 float: lit colour or emissive?)",
        28 | 87 | 88 => "(8-bit RGBA: albedo, specular or material?)",
        29 | 91 | 93 => "(8-bit sRGB: albedo? RR needs linear)",
        31 | 32 | 37 | 38 => "(signed: encoded normals? needs a conversion for RR)",
        16 | 34 | 35 | 36 => "(two channels: motion vectors or encoded normals?)",
        41 | 54 | 56 | 61 | 62 | 63 | 64 | 65 => "(one channel: roughness, depth or a mask?)",
        _ => "",
    }
}

/// Writes the probe's file and says where.
fn write_out(text: &str) {
    let dir = probe_dir();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let path = dir.join(format!("rr-gbuffer-{stamp}.txt"));
    let written = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, text));
    match written {
        Ok(()) => tracing::warn!(
            path = %path.display(),
            "VICTORY_RR_PROBE: done, the render target bindings are written there; nothing more is counted (the game may be closed)"
        ),
        Err(e) => tracing::warn!(error = %e, path = %path.display(), "VICTORY_RR_PROBE: done, but the file could not be written; the bindings follow in the log"),
    }
    for line in text.lines() {
        tracing::info!(target: "rr_probe", "{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(resource: usize, format: u32, width: u64, height: u32) -> Slot {
        Slot { resource, view_format: format, format, width, height }
    }

    #[test]
    fn frames_parse_with_one_as_the_default() {
        assert_eq!(parse_frames("1"), Some(120));
        assert_eq!(parse_frames(" 300 "), Some(300));
        assert_eq!(parse_frames("0"), None);
        assert_eq!(parse_frames("many"), None);
        assert_eq!(parse_frames("99999"), Some(10_000));
    }

    #[test]
    fn a_pass_key_is_what_the_map_takes() {
        assert_eq!(pass_key(&[28, 0, 10]), "pass:28/_/10");
        let map = Map::parse(&format!("{},albedo:0,specular:0,normals:2,roughness:2a", pass_key(&[28, 0, 10]))).unwrap();
        assert!(matches(&map, &[slot(1, 28, 8, 8), slot(0, 0, 0, 0), slot(3, 10, 8, 8)]));
        assert!(!matches(&map, &[slot(1, 28, 8, 8), slot(3, 10, 8, 8)]));
        assert!(!matches(&map, &[slot(1, 87, 8, 8), slot(0, 0, 0, 0), slot(3, 10, 8, 8)]));
    }

    /// The probe waits for a G-buffer-like pass, counts that many frames, then reports once.
    #[test]
    fn the_probe_starts_at_a_g_buffer_and_stops_after_its_frames() {
        let mut probe = Probe::new();
        let ui = [slot(0x10, 28, 1920, 1080)];
        let gbuffer = [slot(0x20, 28, 1280, 720), slot(0x21, 10, 1280, 720), slot(0x22, 28, 1280, 720)];
        let depth = Some(slot(0x30, 40, 1280, 720));
        // Menus: one target, nothing counted.
        assert_eq!(probe.bound(5, &ui, None, 3, true), None);
        assert!(probe.start.is_none());
        // A G-buffer-like pass before DLSS's first upscaling (a loading screen): nothing counted.
        assert_eq!(probe.bound(7, &gbuffer, depth, 3, false), None);
        assert!(probe.start.is_none());
        for frame in 10..13 {
            assert_eq!(probe.bound(frame, &gbuffer, depth, 3, true), None);
            assert_eq!(probe.bound(frame, &ui, None, 3, true), None);
            assert_eq!(probe.bound(frame, &ui, None, 3, true), None);
        }
        let report = probe.bound(13, &gbuffer, depth, 3, true).expect("the report after three frames");
        assert!(report.contains("frames 10 to 12 (3 frames)"), "{report}");
        // The G-buffer first (three targets), bound once a frame at place 0; the interface after.
        let first = report.lines().find(|l| l.starts_with("#0")).unwrap();
        assert!(first.contains("pass:28/10/28") && first.contains("bound 3 times in 3 of 3 frames") && first.contains("~0.0"), "{first}");
        assert!(report.contains("slot 1: 0x21  view f10 (texture f10)  1280x720"), "{report}");
        assert!(report.contains("depth : 0x30  f40"), "{report}");
        let second = report.lines().find(|l| l.starts_with("#1")).unwrap();
        assert!(second.contains("pass:28") && second.contains("bound 6 times in 3 of 3 frames") && second.contains("~1.0"), "{second}");
        // Once: a binding that waited for the probe's lock on another thread gets no second report.
        assert_eq!(probe.bound(13, &ui, None, 3, true), None);
        assert_eq!(probe.bound(14, &gbuffer, depth, 3, true), None);
        assert!(probe.seen.is_empty());
    }

    /// Only the pass at the render size, with its depth of that size, is the G-buffer: the same
    /// formats at 1024x1024 (a reflection view) are not.
    #[test]
    fn only_the_pass_at_the_render_size_counts() {
        let render = [1706, 960];
        let gbuffer = [slot(1, 29, 1706, 960), slot(0, 0, 0, 0), slot(2, 28, 1706, 960)];
        let depth = Some(slot(3, 19, 1706, 960));
        assert!(fits(&gbuffer, depth, render));
        let mirror = [slot(1, 29, 1024, 1024), slot(0, 0, 0, 0), slot(2, 28, 1024, 1024)];
        assert!(!fits(&mirror, Some(slot(3, 19, 1024, 1024)), render));
        assert!(!fits(&gbuffer, None, render), "no depth");
        assert!(!fits(&gbuffer, Some(slot(3, 19, 1024, 1024)), render), "depth of another size");
        assert!(!fits(&gbuffer, depth, [2560, 1440]), "not the render size");
    }

    #[test]
    fn the_same_pass_on_other_textures_is_listed() {
        let mut probe = Probe::new();
        let a = [slot(1, 28, 1280, 720), slot(2, 10, 1280, 720), slot(3, 28, 1280, 720)];
        let b = [slot(4, 28, 1280, 720), slot(5, 10, 1280, 720), slot(6, 28, 1280, 720)];
        probe.bound(1, &a, None, 2, true);
        probe.bound(2, &b, None, 2, true);
        let report = probe.bound(3, &a, None, 2, true).unwrap();
        assert!(report.contains("also on: 0x4 0x5 0x6"), "{report}");
    }
}
