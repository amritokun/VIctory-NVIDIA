//! What the trainer knows about the title right now, and whether an action
//! can work: the offsets for this build, the player, the phase after a load
//! or a respawn, the window focus, the saved spots.
//!
//! Why every action checks first (the user's rule, 2026-11-29): an action
//! that cannot work must not run at all, nor be left half done. Each one
//! below found by trial on an RTX 4060 Ti, Ryzen 9 5900X, with the title's
//! own placing routine:
//!
//! * without the focus the title pauses its input and simulation, and a
//!   placing call made then is lost;
//! * after a load or a respawn the title ignores the first placing until the
//!   player has moved (walking for a second was enough). Told here by the
//!   title's own respawn routine (an execute breakpoint counts its calls),
//!   then by the player's position: it settles at the respawn point, and the
//!   phase is ready once it moves away from there;
//! * a wrong entity handed to the routine ends the title, so the player is
//!   checked by its table of virtual functions and its entity's handle type.
//!
//! Where things live: per-build offsets under names of our own, keyed by
//! the build (the loader names the title's image after the first 16 hex
//! digits of the BLAKE3 of its executable), which docs/asset-policy.md
//! allows; nothing of the title itself is stored. The build this was made
//! on is in [`BUILT_IN`]; `mod.cfg` adds other builds, or replaces single
//! values of a known one, in a `[<build>]` section. Offsets are never used
//! on a build they were not found for.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible,
};
use windows_sys::core::BOOL;

use crate::home;
use crate::text::Msg;

/// Calls of the title's respawn routine seen by its execute breakpoint.
pub static RESPAWNS: AtomicU64 = AtomicU64::new(0);

/// The player moved this far (flat, metres) from where they settled: ready.
const MOVED: f32 = 0.75;
/// Settled: moved less than this (metres) for [`STILL`].
const JITTER: f32 = 0.05;
const STILL: Duration = Duration::from_millis(1500);
/// A respawn that never settles (falling forever, a scripted scene) gives up waiting here.
const SETTLE_MAX: Duration = Duration::from_secs(30);

// ---------------------------------------------------------------------------
// Memory, read and written without faulting

pub fn read<const N: usize>(a: u64) -> Option<[u8; N]> {
    let mut b = [0u8; N];
    let mut got = 0usize;
    // SAFETY: the system checks the range; a page that is not there fails the call.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), a as *const c_void, b.as_mut_ptr().cast(), N, &mut got) };
    (ok != 0 && got == N).then_some(b)
}

pub fn read_u64(a: u64) -> Option<u64> {
    read::<8>(a).map(u64::from_le_bytes)
}

pub fn read_u32(a: u64) -> Option<u32> {
    read::<4>(a).map(u32::from_le_bytes)
}

pub fn write(a: u64, b: &[u8]) -> bool {
    let mut put = 0usize;
    // SAFETY: as for `read`.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), a as *const c_void, b.as_ptr().cast(), b.len(), &mut put) };
    ok != 0 && put == b.len()
}

/// A position in the title's encoding: three local floats, then two i16
/// sector indices of 32 m (x low, y high).
pub fn read_pos(a: u64) -> Option<[f32; 3]> {
    let b = read::<16>(a)?;
    let v = crate::decode(&b);
    v.iter().all(|f| f.is_finite() && f.abs() < 1.0e6).then_some(v)
}

pub fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    (flat(a, b).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

// ---------------------------------------------------------------------------
// Offsets, per build

/// Offsets found on a build, under our names:
///
/// * `place`: the title's "place this entity at a world position" routine
///   (its respawn uses it); `safe_point`: a function the title runs between
///   scripts on one of its threads, where the routine is called from;
/// * `respawn`: a routine the title runs at a respawn (and around its pause
///   menu and phone), whose calls are counted;
/// * `player`: image globals that point at the player object, whose table
///   of virtual functions is `player_vtable`; `player_entity`: the object's
///   field with its entity; `entity_pos`, `entity_handle`: the entity's
///   encoded position and handle, whose type bits (`entity_handle_mask`)
///   are `entity_handle_type` for the player;
/// * `hour`, `minute`: the world clock, two i32 words of the image;
/// * `camera_matrix` (optional): the camera's matrix, rows right, forward,
///   up, position (the forward row gives where it looks; the camera turns
///   with the right stick, measured 2026-11-29);
/// * `vehicle_handle_type` (optional): the handle type of a vehicle's
///   entity. In a vehicle, the player object's entity field holds the
///   vehicle's entity instead of its own (seen 2026-11-29 getting back into
///   a car, and on a load that starts in one; on foot, every time, its own).
///   Words of the object that looked like an "in a vehicle" flag in four
///   snapshots (in, out, in, out) stayed 1 next to the car on foot, so they
///   are not used: pressing the get-out button on a wrong guess would get
///   the player into a vehicle instead.
pub const BUILT_IN: &[Known] = &[Known {
    build: "b99f876b74d4a77f",
    label: "Xbox Series master (victory-game's KNOWN_BUILDS)",
    keys: &[
        ("place", "img+0x1caad40"),
        ("safe_point", "img+0x29e5a80"),
        ("respawn", "img+0x5bb4260"),
        ("player", "img+0x98c1580,img+0x98c1588,img+0x98c15b8"),
        ("player_vtable", "img+0x65b60b0"),
        ("player_entity", "0x258"),
        ("entity_pos", "0x70"),
        ("entity_handle", "0x9c"),
        ("entity_handle_type", "0x60000"),
        ("entity_handle_mask", "0xf0000"),
        ("hour", "img+0xab5cdd0"),
        ("minute", "img+0xab5cdd4"),
        ("vehicle_handle_type", "0x40000"),
        ("camera_matrix", "img+0xa02cf40"),
    ],
}];

/// A build's built-in offsets.
pub struct Known {
    /// The first 16 hex digits of the BLAKE3 of its executable.
    pub build: &'static str,
    /// Our own label for it.
    pub label: &'static str,
    pub keys: &'static [(&'static str, &'static str)],
}

/// Places that come with a known build, written to `spots.cfg` when there
/// is none yet (then they are the user's to change): the ones the example
/// test plan (plans/bench-example.txt) goes to. World metres, where the
/// player stood when each was saved.
pub const DEFAULT_SPOTS: &[(&str, &[DefaultSpot])] = &[(
    "b99f876b74d4a77f",
    &[
        ("casa", [-2354.25, -5519.25, 5.98], Some([101.5, -8.4])),
        ("porche", [-2341.98, -5526.71, 2.99], Some([-106.2, -9.5])),
        ("salida_casa", [-2294.03, -5563.36, 2.91], Some([116.7, -3.3])),
        ("avenida", [-2111.14, -5636.82, 5.92], Some([-126.6, -5.4])),
    ],
)];

/// A place that comes with a build: its name, world position and camera.
pub type DefaultSpot = (&'static str, [f32; 3], Option<[f32; 2]>);

/// A saved place: where the player stood, and where the camera looked
/// (yaw and pitch in degrees; yaw 0 along +x, 90 along +y).
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub name: String,
    pub pos: [f32; 3],
    pub view: Option<[f32; 2]>,
}

/// The keys every build needs, for checking a section of mod.cfg.
pub const KEYS: [&str; 12] = [
    "place",
    "safe_point",
    "respawn",
    "player",
    "player_vtable",
    "player_entity",
    "entity_pos",
    "entity_handle",
    "entity_handle_type",
    "entity_handle_mask",
    "hour",
    "minute",
];

#[derive(Clone, Default)]
pub struct Offsets {
    pub map: BTreeMap<String, String>,
}

impl Offsets {
    /// An address: `img+0x...` or `0x...`.
    pub fn addr(&self, base: u64, k: &str) -> Option<u64> {
        parse(base, self.map.get(k)?)
    }
    /// All addresses of a comma list.
    pub fn addrs(&self, base: u64, k: &str) -> Vec<u64> {
        self.map.get(k).map(|v| v.split(',').filter_map(|s| parse(base, s)).collect()).unwrap_or_default()
    }
    /// The keys of [`KEYS`] it lacks.
    pub fn missing(&self) -> Vec<&'static str> {
        KEYS.iter().copied().filter(|k| !self.map.contains_key(*k)).collect()
    }
    /// A plain number (hex with 0x).
    pub fn num(&self, k: &str) -> Option<u64> {
        let v = self.map.get(k)?.trim();
        match v.strip_prefix("0x") {
            Some(h) => u64::from_str_radix(h, 16).ok(),
            None => v.parse().ok(),
        }
    }
}

fn parse(base: u64, s: &str) -> Option<u64> {
    let s = s.trim();
    let hex = |t: &str| u64::from_str_radix(t.trim().trim_start_matches("0x"), 16).ok();
    match s.strip_prefix("img+") {
        Some(o) => hex(o).map(|o| base + o),
        None => hex(s),
    }
}

pub fn cfg_path() -> PathBuf {
    home().join("mod.cfg")
}

/// The section of `mod.cfg` for `build`, and the keys outside any section.
pub fn load_offsets(build: &str) -> (Option<Offsets>, BTreeMap<String, String>) {
    parse_offsets(&std::fs::read_to_string(cfg_path()).unwrap_or_default(), build)
}

/// The build part of an image name's hash: `-p<patches>` (title-code
/// patches, which change bytes, not where things are) left out.
pub fn build_of(image_hash: &str) -> String {
    image_hash.split('-').next().unwrap_or(image_hash).to_ascii_lowercase()
}

/// This build's offsets: the built-in ones, with mod.cfg's section over
/// them key by key, and where they came from.
pub fn offsets_for(build: &str) -> (Option<Offsets>, String) {
    let known = BUILT_IN.iter().find(|k| k.build == build);
    let built_in = known.map(|k| Offsets { map: k.keys.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect() });
    let label = known.map(|k| k.label).unwrap_or_default();
    match (built_in, load_offsets(build).0) {
        (None, None) => (None, "none".into()),
        (Some(b), None) => (Some(b), format!("built in, {label}")),
        (None, Some(c)) => (Some(c), "mod.cfg".into()),
        (Some(mut b), Some(c)) => {
            b.map.extend(c.map);
            (Some(b), format!("built in, {label}, with mod.cfg over it"))
        }
    }
}

fn parse_offsets(text: &str, build: &str) -> (Option<Offsets>, BTreeMap<String, String>) {
    let mut global = BTreeMap::new();
    let mut mine: Option<Offsets> = None;
    let mut section: Option<String> = None;
    for line in text.lines() {
        // A comment: a whole line from `#` or `;`, or the rest of one after `;` or ` #`.
        let line = line.split(';').next().unwrap_or_default();
        let line = line.split(" #").next().unwrap_or_default().trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = Some(name.trim().to_ascii_lowercase());
            if section.as_deref() == Some(build) {
                mine.get_or_insert_with(Offsets::default);
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim().to_owned(), v.trim().to_owned());
        match &section {
            None => {
                global.insert(k, v);
            }
            Some(s) if s == build => {
                mine.get_or_insert_with(Offsets::default).map.insert(k, v);
            }
            Some(_) => {}
        }
    }
    (mine, global)
}

// ---------------------------------------------------------------------------
// Spots

pub fn spots_path() -> PathBuf {
    home().join("spots.cfg")
}

/// Saved places, `name = x y z [yaw pitch]` (world metres, degrees), kept
/// across runs.
pub fn load_spots() -> Vec<Spot> {
    parse_spots(&std::fs::read_to_string(spots_path()).unwrap_or_default())
}

fn parse_spots(text: &str) -> Vec<Spot> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let n: Vec<f32> = v.split_whitespace().filter_map(|s| s.parse().ok()).collect();
        let (pos, view) = match n[..] {
            [x, y, z] => ([x, y, z], None),
            [x, y, z, yaw, pitch] => ([x, y, z], Some([yaw, pitch])),
            _ => continue,
        };
        out.push(Spot { name: k.trim().to_owned(), pos, view });
    }
    out
}

pub fn save_spots(spots: &[Spot]) -> bool {
    let mut text = String::from("# victory-probe-mod: saved places, name = x y z [yaw pitch] (world metres; the camera in degrees)\n");
    for s in spots {
        let [x, y, z] = s.pos;
        let view = s.view.map(|[yaw, pitch]| format!(" {yaw:.1} {pitch:.1}")).unwrap_or_default();
        text.push_str(&format!("{} = {x:.2} {y:.2} {z:.2}{view}\n", s.name));
    }
    std::fs::write(spots_path(), text).is_ok()
}

/// A spot name: letters, digits, `-` and `_` (one word, for `goto <name>`).
pub fn clean_name(s: &str) -> String {
    s.trim().chars().map(|c| if c.is_whitespace() { '-' } else { c }).filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_').take(24).collect()
}

// ---------------------------------------------------------------------------
// The game window

/// The title's window: the largest visible top-level window of this
/// process that is not one of ours.
pub fn game_window(ours: &[HWND]) -> Option<HWND> {
    struct Find<'a> {
        pid: u32,
        ours: &'a [HWND],
        best: Option<(HWND, i64)>,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: `l` is the `Find` passed below, alive for the enumeration.
        let f = unsafe { &mut *(l as *mut Find) };
        let mut pid = 0u32;
        // SAFETY: plain calls on a window handle the system gave.
        unsafe {
            GetWindowThreadProcessId(h, &mut pid);
            if pid != f.pid || IsWindowVisible(h) == 0 || f.ours.contains(&h) {
                return 1;
            }
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            let area = i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
            if area > 0 && f.best.is_none_or(|(_, a)| area > a) {
                f.best = Some((h, area));
            }
        }
        1
    }
    // SAFETY: plain call.
    let mut f = Find { pid: unsafe { GetCurrentProcessId() }, ours, best: None };
    // SAFETY: the callback only touches `f`, which outlives the call.
    unsafe { EnumWindows(Some(each), &mut f as *mut Find as LPARAM) };
    f.best.map(|(h, _)| h)
}

/// Brings the game window to the front for a test plan, when another window
/// took it (the title pauses without the focus). Windows lets a thread set
/// the foreground only with the foreground window's input attached, so it
/// is attached for the moment of the call.
pub fn bring_to_front(game: HWND) -> bool {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{BringWindowToTop, SetForegroundWindow};
    // SAFETY: plain calls; the input is detached again before returning.
    unsafe {
        let front = GetForegroundWindow();
        let theirs = GetWindowThreadProcessId(front, std::ptr::null_mut());
        let mine = GetCurrentThreadId();
        let attached = theirs != 0 && theirs != mine && AttachThreadInput(mine, theirs, 1) != 0;
        BringWindowToTop(game);
        let done = SetForegroundWindow(game) != 0;
        if attached {
            AttachThreadInput(mine, theirs, 0);
        }
        done
    }
}

pub fn has_focus(game: Option<HWND>) -> bool {
    // SAFETY: plain call.
    let fg = unsafe { GetForegroundWindow() };
    game.is_some_and(|g| g == fg)
}

// ---------------------------------------------------------------------------
// The state

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    /// No section for this build in mod.cfg.
    NoOffsets,
    /// No player found (menus, loading).
    NoPlayer,
    /// After a load or a respawn, until the player stands still.
    Settling { since: Instant, still: Instant, last: [f32; 3] },
    /// Settled at `base`; the title ignores a placing until they move.
    NeedMove { base: [f32; 3] },
    Ready,
}

#[derive(Clone)]
pub struct State {
    pub build: String,
    pub img: (u64, u64),
    pub offsets: Option<Offsets>,
    pub phase: Phase,
    pub entity: u64,
    pub pos: Option<[f32; 3]>,
    pub respawns_seen: u64,
    pub clock: Option<(i32, i32)>,
    pub held: Option<(i32, i32)>,
    pub spots: Vec<Spot>,
    pub game: Option<HWND>,
    pub menu_key: &'static str,
    /// Where the offsets came from (built in, mod.cfg).
    pub offsets_from: String,
    /// In a vehicle (the object's entity is a vehicle's), on foot (its own),
    /// or unknown (no object found, or no `vehicle_handle_type`).
    pub vehicle: Option<bool>,
    /// The player object last found, kept for when the globals point at
    /// something else (on a load that starts in a vehicle, at a death).
    object: u64,
    /// When the memory near the globals' object was last searched for it.
    searched: Option<Instant>,
}

// SAFETY: HWND is a handle, valid from any thread.
unsafe impl Send for State {}

pub static STATE: Mutex<Option<State>> = Mutex::new(None);

pub fn snapshot() -> Option<State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(f)
}

impl State {
    pub fn new(build: String, img: (u64, u64)) -> State {
        let (offsets, offsets_from) = offsets_for(&build);
        if !spots_path().exists()
            && let Some((_, spots)) = DEFAULT_SPOTS.iter().find(|(b, _)| *b == build)
        {
            save_spots(&spots.iter().map(|(n, pos, view)| Spot { name: (*n).to_owned(), pos: *pos, view: *view }).collect::<Vec<_>>());
        }
        let phase = if offsets.is_some() { Phase::NoPlayer } else { Phase::NoOffsets };
        State {
            build,
            img,
            offsets,
            phase,
            entity: 0,
            pos: None,
            respawns_seen: RESPAWNS.load(Ordering::Acquire),
            clock: None,
            held: None,
            spots: load_spots(),
            game: None,
            menu_key: "F4",
            offsets_from,
            vehicle: None,
            object: 0,
            searched: None,
        }
    }

    fn a(&self, k: &str) -> Option<u64> {
        self.offsets.as_ref()?.addr(self.img.0, k)
    }

    /// The type bits of the entity in the object's entity field.
    fn entity_type(&self, obj: u64) -> Option<(u64, u64)> {
        let o = self.offsets.as_ref()?;
        let entity = read_u64(obj + o.num("player_entity")?)?;
        if entity == 0 {
            return None;
        }
        let h = read_u32(entity + o.num("entity_handle")?)?;
        Some((entity, u64::from(h) & o.num("entity_handle_mask")?))
    }

    /// A player object: the expected table of virtual functions, and an
    /// entity of the player's or a vehicle's type.
    fn is_object(&self, obj: u64) -> bool {
        let Some(o) = self.offsets.as_ref() else { return false };
        let (Some(vtable), Some(ty)) = (o.addr(self.img.0, "player_vtable"), o.num("entity_handle_type")) else { return false };
        let vehicle = o.num("vehicle_handle_type");
        obj != 0 && read_u64(obj) == Some(vtable) && self.entity_type(obj).is_some_and(|(_, t)| t == ty || Some(t) == vehicle)
    }

    /// The player object: behind one of the globals; else the one found
    /// last, if it still is one; else searched for near the globals' object
    /// (at most every 5 s; the player object was 0x7000 bytes from it).
    fn find_object(&mut self) -> Option<u64> {
        let o = self.offsets.as_ref()?;
        let globals: Vec<u64> = o.addrs(self.img.0, "player").into_iter().filter_map(read_u64).collect();
        if let Some(&obj) = globals.iter().find(|&&g| self.is_object(g)) {
            self.object = obj;
            return Some(obj);
        }
        if self.is_object(self.object) {
            return Some(self.object);
        }
        let near = *globals.iter().find(|&&g| g != 0)?;
        if self.searched.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return None;
        }
        self.searched = Some(Instant::now());
        let vtable = o.addr(self.img.0, "player_vtable")?.to_le_bytes();
        const SPAN: u64 = 2 << 20;
        const CHUNK: usize = 1 << 16;
        let mut at = near.saturating_sub(SPAN) & !0xf;
        while at < near + SPAN {
            let mut buf = vec![0u8; CHUNK];
            let mut got = 0usize;
            // SAFETY: the system checks the range; unmapped pages fail the call.
            let ok = unsafe {
                windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory(
                    GetCurrentProcess(),
                    at as *const c_void,
                    buf.as_mut_ptr().cast(),
                    CHUNK,
                    &mut got,
                )
            };
            if ok != 0 && got == CHUNK {
                for i in (0..CHUNK).step_by(16) {
                    if buf[i..i + 8] == vtable && self.is_object(at + i as u64) {
                        self.object = at + i as u64;
                        return Some(self.object);
                    }
                }
            }
            at += CHUNK as u64;
        }
        None
    }

    /// Where the camera looks: yaw and pitch in degrees.
    pub fn camera_view(&self) -> Option<[f32; 2]> {
        let m = self.a("camera_matrix")?;
        let b = read::<12>(m + 0x10)?;
        let f = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let (x, y, z) = (f(0), f(4), f(8));
        let len = (x * x + y * y + z * z).sqrt();
        (len > 0.9 && len < 1.1).then(|| [y.atan2(x).to_degrees(), z.clamp(-1.0, 1.0).asin().to_degrees()])
    }

    pub fn entity_pos(&self, entity: u64) -> Option<[f32; 3]> {
        read_pos(entity + self.offsets.as_ref()?.num("entity_pos")?)
    }

    /// One look at the title, every ~100 ms.
    pub fn tick(&mut self, ours: &[HWND]) {
        self.game = game_window(ours);
        if self.offsets.is_none() {
            self.phase = Phase::NoOffsets;
            return;
        }
        let (h, m) = (self.a("hour"), self.a("minute"));
        if let (Some(ha), Some(ma), Some((hh, mm))) = (h, m, self.held) {
            write(ha, &hh.to_le_bytes());
            write(ma, &mm.to_le_bytes());
        }
        self.clock = match (h.and_then(read_u32), m.and_then(read_u32)) {
            (Some(h), Some(m)) if h < 24 && m < 60 => Some((h as i32, m as i32)),
            _ => None,
        };
        let now = Instant::now();
        let obj = self.find_object();
        let player_type = self.offsets.as_ref().and_then(|o| o.num("entity_handle_type"));
        let vehicle_type = self.offsets.as_ref().and_then(|o| o.num("vehicle_handle_type"));
        let typed = obj.and_then(|o| self.entity_type(o));
        self.vehicle = match (typed, vehicle_type) {
            (Some((_, t)), Some(v)) if t == v => Some(true),
            (Some((_, t)), Some(_)) if Some(t) == player_type => Some(false),
            _ => None,
        };
        let found = typed.filter(|(_, t)| Some(*t) == player_type).and_then(|(e, _)| self.entity_pos(e).map(|p| (e, p)));
        let Some((entity, pos)) = found else {
            self.entity = 0;
            self.pos = None;
            self.phase = Phase::NoPlayer;
            return;
        };
        let respawns = RESPAWNS.load(Ordering::Acquire);
        let fresh = matches!(self.phase, Phase::NoPlayer | Phase::NoOffsets) || entity != self.entity || respawns != self.respawns_seen;
        self.entity = entity;
        self.pos = Some(pos);
        self.respawns_seen = respawns;
        if fresh {
            self.phase = Phase::Settling { since: now, still: now, last: pos };
            return;
        }
        match self.phase {
            Phase::Settling { since, still, last } => {
                if dist(pos, last) > JITTER {
                    self.phase = Phase::Settling { since, still: now, last: pos };
                } else if now - still >= STILL || now - since >= SETTLE_MAX {
                    self.phase = Phase::NeedMove { base: pos };
                }
            }
            Phase::NeedMove { base } if flat(pos, base) > MOVED => self.phase = Phase::Ready,
            _ => {}
        }
    }

    fn no_offsets(&self) -> Msg {
        Msg::fill(
            [
                "no offsets for this build ({0}) in mod.cfg",
                "no hay offsets para este build ({0}) en mod.cfg",
                "não há offsets para esta build ({0}) no mod.cfg",
            ],
            &[&Msg::plain(&self.build)],
        )
    }

    /// Why a teleport cannot run now, in the user's words; None: it can.
    pub fn teleport_blocker(&self, focus_needed: bool) -> Option<Msg> {
        if self.phase != Phase::NoOffsets && self.vehicle == Some(true) {
            return Some(Msg::new([
                "the player is in a vehicle: get out first",
                "el personaje está en un vehículo: bájate primero",
                "o personagem está em um veículo: saia primeiro",
            ]));
        }
        match self.phase {
            Phase::NoOffsets => return Some(self.no_offsets()),
            Phase::NoPlayer => {
                return Some(Msg::new([
                    "the player is not found (loading, or in a menu?)",
                    "no encuentro al personaje (¿está cargando o en un menú?)",
                    "personagem não encontrado (carregando, ou em um menu?)",
                ]));
            }
            Phase::Settling { .. } => {
                return Some(Msg::new([
                    "the player is spawning: wait until they stand still",
                    "el personaje está apareciendo: espera a que quede quieto",
                    "o personagem está aparecendo: espere até ele ficar parado",
                ]));
            }
            Phase::NeedMove { .. } => {
                return Some(Msg::new([
                    "move the player once (the game ignores a teleport until they move)",
                    "mueve al personaje una vez (el juego ignora el teleport hasta que se mueve)",
                    "mova o personagem uma vez (o jogo ignora o teleporte até ele se mover)",
                ]));
            }
            Phase::Ready => {}
        }
        if self.a("place").is_none() || self.a("safe_point").is_none() {
            return Some(Msg::new([
                "'place' or 'safe_point' is missing in mod.cfg",
                "faltan 'place' o 'safe_point' en mod.cfg",
                "faltam 'place' ou 'safe_point' no mod.cfg",
            ]));
        }
        if focus_needed && !has_focus(self.game) {
            return Some(Msg::new(["give the game window the focus", "dale el foco a la ventana del juego", "dê o foco à janela do jogo"]));
        }
        None
    }

    /// Why the clock cannot be set now; None: it can.
    pub fn clock_blocker(&self) -> Option<Msg> {
        if self.offsets.is_none() {
            return Some(self.no_offsets());
        }
        if self.a("hour").is_none() || self.a("minute").is_none() {
            return Some(Msg::new([
                "'hour' or 'minute' is missing in mod.cfg",
                "faltan 'hour' o 'minute' en mod.cfg",
                "faltam 'hour' ou 'minute' no mod.cfg",
            ]));
        }
        // In the world: the player found, on foot or in a vehicle.
        if self.clock.is_none() || (self.pos.is_none() && self.vehicle.is_none()) {
            return Some(Msg::new([
                "the clock is not there yet (loading, or in a menu?)",
                "el reloj todavía no está (¿está cargando o en un menú?)",
                "o relógio ainda não está disponível (carregando, ou em um menu?)",
            ]));
        }
        None
    }

    pub fn set_clock(&mut self, h: i32, m: i32) -> Result<(), Msg> {
        if let Some(why) = self.clock_blocker() {
            return Err(why);
        }
        let (ha, ma) = (self.a("hour").unwrap_or(0), self.a("minute").unwrap_or(0));
        if !(write(ha, &h.to_le_bytes()) && write(ma, &m.to_le_bytes())) {
            return Err(Msg::new(["could not write the clock", "no pude escribir el reloj", "não consegui escrever o relógio"]));
        }
        if self.held.is_some() {
            self.held = Some((h, m));
        }
        self.clock = Some((h, m));
        Ok(())
    }

    /// A one-line summary, for `status` and state.txt.
    pub fn state_line(&self) -> String {
        let pos = self.pos.map(|p| format!("{:.2} {:.2} {:.2}", p[0], p[1], p[2])).unwrap_or_else(|| "-".into());
        let clock = self.clock.map(|(h, m)| format!("{h:02}:{m:02}")).unwrap_or_else(|| "-".into());
        let phase = match self.phase {
            Phase::NoOffsets => "no-offsets",
            Phase::NoPlayer => "no-player",
            Phase::Settling { .. } => "settling",
            Phase::NeedMove { .. } => "need-move",
            Phase::Ready => "ready",
        };
        format!(
            "build={} phase={phase} focus={} pos={pos} clock={clock} held={} respawns={} vehicle={} plan={}",
            self.build,
            u8::from(has_focus(self.game)),
            u8::from(self.held.is_some()),
            self.respawns_seen,
            match self.vehicle {
                Some(true) => "1",
                Some(false) => "0",
                None => "-",
            },
            crate::plan::status_word()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_applies_to_its_build_only() {
        let text = "menu_key = F6\n# a comment\n[aaaa]\nplace = img+0x10\n[bbbb]\nplace = img+0x20\nhour = 0x30\n";
        let (mine, global) = parse_offsets(text, "bbbb");
        let mine = mine.expect("a section for bbbb");
        assert_eq!(mine.addr(0x1000, "place"), Some(0x1020));
        assert_eq!(mine.num("hour"), Some(0x30));
        assert_eq!(global.get("menu_key").map(String::as_str), Some("F6"));
        assert!(parse_offsets(text, "cccc").0.is_none());
    }

    #[test]
    fn comments_end_a_line() {
        let text = "; a note\n[aaaa]\nplace = img+0x10   ; the placing routine\nhour = img+0x20 # the clock\n";
        let mine = parse_offsets(text, "aaaa").0.expect("a section");
        assert_eq!(mine.addr(0x1000, "place"), Some(0x1010));
        assert_eq!(mine.addr(0x1000, "hour"), Some(0x1020));
    }

    #[test]
    fn patched_images_count_as_their_build() {
        assert_eq!(build_of("b99f876b74d4a77f"), "b99f876b74d4a77f");
        assert_eq!(build_of("B99F876B74D4A77F-p0123abcd"), "b99f876b74d4a77f");
    }

    #[test]
    fn every_built_in_build_has_every_key() {
        for known in BUILT_IN {
            assert_eq!(known.build.len(), 16);
            assert!(known.build.bytes().all(|b| b.is_ascii_hexdigit()));
            let o = Offsets { map: known.keys.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect() };
            assert_eq!(o.missing(), Vec::<&str>::new(), "{}", known.build);
            assert!(o.addr(0x1000, "place").is_some_and(|a| a > 0x1000));
            assert_eq!(o.addrs(0x1000, "player").len(), 3);
        }
    }

    #[test]
    fn spot_names_are_one_word() {
        assert_eq!(clean_name("  mi casa nueva "), "mi-casa-nueva");
        assert_eq!(clean_name("a/b\\c:d"), "abcd");
        assert_eq!(clean_name("salida_casa"), "salida_casa");
        assert_eq!(clean_name(&"x".repeat(40)).len(), 24);
    }

    #[test]
    fn default_spots_are_for_a_built_in_build() {
        for (build, spots) in DEFAULT_SPOTS {
            assert!(BUILT_IN.iter().any(|k| k.build == *build));
            for (name, _, _) in *spots {
                assert_eq!(clean_name(name), *name);
            }
        }
    }

    #[test]
    fn places_keep_the_camera_when_they_have_one() {
        let spots = parse_spots("# x\ncasa = 1 2 3\nporche = 4 5 6 -90.5 12\nbad = 1 2\n");
        assert_eq!(spots.len(), 2);
        assert_eq!(spots[0], Spot { name: "casa".into(), pos: [1.0, 2.0, 3.0], view: None });
        assert_eq!(spots[1].view, Some([-90.5, 12.0]));
    }

    #[test]
    fn flat_distance_ignores_height() {
        assert_eq!(flat([0.0, 0.0, 0.0], [3.0, 4.0, 100.0]), 5.0);
    }
}
