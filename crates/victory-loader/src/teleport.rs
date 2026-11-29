//! Scripted moves of the player for automated performance sessions
//! (`VICTORY_TELEPORT`, off without it) and a log of where the player is
//! (`VICTORY_TELEPORT_PROBE=1`).
//!
//! What is known of game_scarlett_master.exe 1.0.2.1 starts from the mod menu
//! of ProjectLeonida/mandy (GPL-3.0, `docs/mod-menu.md` and
//! `d3d12/crates/leonida-loader/src/game_actions.rs`): one global holds the
//! player's ped, and the title's position function loads it and reads 16
//! bytes at +0x70 of the ped (the position row of the 4x4 matrix at +0x40).
//! Read here from the same code (the function at rva 0x4dc3790 it calls):
//! those 16 bytes are x, y, z as floats and two i16 sector numbers in the
//! fourth dword (low half x, high half y); the world position is
//! `(x + 32 * sx, y + 32 * sy, z)`. The global is set by the title's
//! set-player function through a counted reference.
//!
//! Writing the ped's position alone does not move the player: the title puts
//! it back within a frame. So, as mandy's trainer-style teleport
//! (`d3d12/apps/leonida/src/player.rs`) does, every copy of the position that
//! moves with the player is shifted by the same amount and written again
//! every 2 ms for `VICTORY_TELEPORT_HOLD_MS`. The copies are found at run
//! time, once the player is in the world ([`discover`]): the readable memory
//! is searched for the player's position (in the ped's packed form, as its
//! floats, as floats or doubles of the world position), the objects the ped
//! points to are compared over time for any triple that moves by what the
//! ped moves, and only the candidates that then move with the walking player
//! are kept. Every access goes through `ReadProcessMemory` /
//! `WriteProcessMemory` of our own process: a page that is gone is a failed
//! call, not a fault.
//!
//! - `VICTORY_TELEPORT=<s>:<place>;<s>:<place>...`: timed moves, `<s>`
//!   seconds after the copies are found (about a minute after the player is
//!   in the world: the search reads all memory once). A place is world
//!   metres `x,y,z`, `+dx,dy,dz` from where the player is, or `start` (where
//!   the player was first seen in the world). Proven in a session: the player
//!   stays where it is put, walks on from there, the copies agree, and the
//!   streaming reads rise after each move.
//! - `VICTORY_TELEPORT_FILE=<file>`: lines `<place> [<after s>]`, read as the
//!   file grows.
//! - `VICTORY_TELEPORT_HOLD_MS` (4000): how long each move is held.
//! - `VICTORY_TELEPORT_PROBE=1`: only the search and a line every 5 s.
//!   `scripts/teleport-report.py <log>` sums each move up.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The bytes of the function that gives the player's position: `sub rsp, 38h;
/// mov rax, [player]; mov rdx, rcx; test rax, rax; je +1Bh; vmovaps xmm0,
/// [rax + 70h]`. The displacement of the `mov` (bytes 7 to 10, from the byte
/// after it, 11) leads to the global.
const PLAYER_PED: &str = "48 83 EC 38 48 8B 05 ?? ?? ?? ?? 48 89 CA 48 85 C0 74 1B C5 F8 28 40 70";
const DISP_AT: usize = 7;
const DISP_NEXT: usize = 11;
/// Where the ped keeps its packed position.
const POSITION_AT: usize = 0x70;
/// The size of a sector, in metres (the constant the title's decoder multiplies by).
const SECTOR: f64 = 32.0;

/// The image offset of the global that holds the player's ped, 0 until found.
static GLOBAL: AtomicUsize = AtomicUsize::new(0);
/// The address the image is mapped at.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// DirectStorage reads the title asked for, and their bytes (counted by
/// victory-hle's dstorage, logged here around each move).
static STREAM_READS: AtomicU64 = AtomicU64::new(0);
static STREAM_BYTES: AtomicU64 = AtomicU64::new(0);

/// Counts one DirectStorage read of `bytes` (the streaming after a move).
pub fn stream_read(bytes: u64) {
    STREAM_READS.fetch_add(1, Ordering::Relaxed);
    STREAM_BYTES.fetch_add(bytes, Ordering::Relaxed);
}

fn stream_now() -> (u64, u64) {
    (STREAM_READS.load(Ordering::Relaxed), STREAM_BYTES.load(Ordering::Relaxed))
}

/// A byte pattern: `None` is `??`.
#[derive(Debug, PartialEq)]
pub struct Pattern(Vec<Option<u8>>);

impl Pattern {
    /// `48 8B ?? 05`: hex bytes and `??`, `None` for anything else.
    pub fn parse(text: &str) -> Option<Pattern> {
        let bytes: Option<Vec<Option<u8>>> = text
            .split_whitespace()
            .map(|w| if w == "??" { Some(None) } else { u8::from_str_radix(w, 16).ok().map(Some) })
            .collect();
        bytes.filter(|b| !b.is_empty() && b[0].is_some()).map(Pattern)
    }

    /// The offsets in `hay` where the pattern is, at most `limit` of them.
    pub fn find(&self, hay: &[u8], limit: usize) -> Vec<usize> {
        let mut found = Vec::new();
        let first = self.0[0].unwrap_or(0);
        let n = self.0.len();
        let mut from = 0;
        while from + n <= hay.len() && found.len() < limit {
            let Some(i) = hay[from..hay.len() - n + 1].iter().position(|&b| b == first) else { break };
            let at = from + i;
            if self.0.iter().zip(&hay[at..at + n]).all(|(p, &b)| p.is_none_or(|p| p == b)) {
                found.push(at);
            }
            from = at + 1;
        }
        found
    }
}

/// The offset of the player global when `code` (sections as offset in the
/// image and bytes) holds [`PLAYER_PED`] exactly once and its displacement
/// stays inside an image of `image_size` bytes.
pub fn resolve(code: &[(usize, &[u8])], image_size: usize) -> Result<usize, String> {
    let pattern = Pattern::parse(PLAYER_PED).ok_or("the pattern does not read")?;
    let mut hits = Vec::new();
    for &(start, bytes) in code {
        hits.extend(pattern.find(bytes, 2).into_iter().map(|o| (start, bytes, o)));
    }
    let [(start, bytes, offset)] = hits[..] else {
        return Err(format!("the player function's code is there {} times, not once", hits.len()));
    };
    let disp = bytes.get(offset + DISP_AT..offset + DISP_AT + 4).ok_or("pattern ends the section")?;
    let disp = i32::from_le_bytes(disp.try_into().map_err(|_| "short")?);
    let target = (start + offset + DISP_NEXT) as i64 + i64::from(disp);
    usize::try_from(target)
        .ok()
        .filter(|t| *t > 0 && t + 8 <= image_size)
        .ok_or_else(|| "the displacement leads outside the image".to_string())
}

/// The ped's packed position: x, y, z inside a sector and the sector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packed {
    pub local: [f32; 3],
    pub sector: [i16; 2],
}

impl Packed {
    pub fn from_bytes(b: &[u8; 16]) -> Packed {
        let f = |i: usize| f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
        let s = |i: usize| i16::from_le_bytes(b[12 + i * 2..14 + i * 2].try_into().unwrap());
        Packed { local: [f(0), f(1), f(2)], sector: [s(0), s(1)] }
    }

    pub fn to_bytes(self) -> [u8; 16] {
        let mut b = [0u8; 16];
        for i in 0..3 {
            b[i * 4..i * 4 + 4].copy_from_slice(&self.local[i].to_le_bytes());
        }
        b[12..14].copy_from_slice(&self.sector[0].to_le_bytes());
        b[14..16].copy_from_slice(&self.sector[1].to_le_bytes());
        b
    }

    pub fn world(self) -> [f64; 3] {
        [
            f64::from(self.local[0]) + SECTOR * f64::from(self.sector[0]),
            f64::from(self.local[1]) + SECTOR * f64::from(self.sector[1]),
            f64::from(self.local[2]),
        ]
    }

    /// Moved by `d` metres: whole sectors go into the sector, the rest into
    /// the floats, so the floats stay in the range the title keeps them in.
    pub fn moved(self, d: [f64; 3]) -> Packed {
        let mut p = self;
        for i in 0..2 {
            let whole = (d[i] / SECTOR).round();
            p.sector[i] = (f64::from(p.sector[i]) + whole).clamp(-32768.0, 32767.0) as i16;
            p.local[i] = (f64::from(p.local[i]) + d[i] - whole * SECTOR) as f32;
        }
        p.local[2] = (f64::from(p.local[2]) + d[2]) as f32;
        p
    }
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// A place to go to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Where the player was when first seen in the world.
    Start,
    /// World x, y, z.
    At([f64; 3]),
    /// Added to the position now.
    By([f64; 3]),
    /// The n-th point (from 1) of the points file ([`points_file`]), lifted
    /// by `VICTORY_TELEPORT_LIFT` (0.1 m): the ped's z where it stood.
    Point(usize),
}

/// `start`, `x,y,z`, `+dx,dy,dz` (finite numbers, world metres) or `p<n>`.
pub fn parse_place(text: &str) -> Option<Place> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("start") {
        return Some(Place::Start);
    }
    if let Some(n) = text.strip_prefix(['p', 'P']) {
        return n.parse::<usize>().ok().filter(|n| *n > 0).map(Place::Point);
    }
    let (relative, rest) = match text.strip_prefix('+') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let v: Vec<f64> = rest.split(',').map(|n| n.trim().parse::<f64>().ok().filter(|f| f.is_finite())).collect::<Option<_>>()?;
    let v: [f64; 3] = v.try_into().ok()?;
    Some(if relative { Place::By(v) } else { Place::At(v) })
}

/// `VICTORY_TELEPORT`: `<seconds>:<place>;...`, sorted by time. Entries that
/// do not read are returned apart, for the log.
pub fn parse_list(list: &str) -> (Vec<(Duration, Place)>, Vec<String>) {
    let (mut keep, mut bad) = (Vec::new(), Vec::new());
    for entry in list.split(';').map(str::trim).filter(|e| !e.is_empty()) {
        let parsed = entry.split_once(':').and_then(|(at, place)| {
            let at = Duration::try_from_secs_f64(at.trim().parse().ok()?).ok()?;
            Some((at, parse_place(place)?))
        });
        match parsed {
            Some(p) => keep.push(p),
            None => bad.push(entry.to_owned()),
        }
    }
    keep.sort_by_key(|p| p.0);
    (keep, bad)
}

/// One line of `VICTORY_TELEPORT_FILE`: `<place> [<after s>]`, anything
/// after `#` left out.
pub fn parse_file_line(line: &str) -> Option<(Duration, Place)> {
    let line = line.split('#').next().unwrap_or_default();
    let mut words = line.split_whitespace();
    let place = parse_place(words.next()?)?;
    let after = match words.next() {
        Some(w) => Duration::try_from_secs_f64(w.parse().ok()?).ok()?.min(Duration::from_secs(600)),
        None => Duration::ZERO,
    };
    Some((after, place))
}

/// Whether `VICTORY_TELEPORT`, its file or the probe is asked for.
pub fn asked() -> bool {
    ["VICTORY_TELEPORT", "VICTORY_TELEPORT_FILE", "VICTORY_TELEPORT_PROBE"].iter().any(|v| std::env::var_os(v).is_some())
}

/// Whether F8 saves the player's position to [`points_file`]
/// (`VICTORY_TP_RECORD`, on; `0`: not). It only reads the ped's position.
fn record_on() -> bool {
    std::env::var("VICTORY_TP_RECORD").map_or(true, |v| v.trim() != "0")
}

/// `VICTORY_TELEPORT_POINTS`, else `tp-points.txt` in `VICTORY_HOME` or
/// `%LOCALAPPDATA%\victory`: one point a line, `x,y,z  # when`.
pub fn points_file() -> Option<std::path::PathBuf> {
    if let Some(f) = std::env::var_os("VICTORY_TELEPORT_POINTS").filter(|v| !v.is_empty()) {
        return Some(f.into());
    }
    let dir = std::env::var_os("VICTORY_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| std::path::Path::new(&d).join("victory")))?;
    Some(dir.join("tp-points.txt"))
}

/// The points of `text` (lines `x,y,z`, `#` comments), in order.
pub fn parse_points(text: &str) -> Vec<[f64; 3]> {
    text.lines()
        .filter_map(|l| match parse_place(l.split('#').next().unwrap_or_default()) {
            Some(Place::At(p)) => Some(p),
            _ => None,
        })
        .collect()
}

/// The n-th point (from 1) of the points file.
fn point(n: usize) -> Option<[f64; 3]> {
    let text = std::fs::read_to_string(points_file()?).ok()?;
    parse_points(&text).get(n.checked_sub(1)?).copied()
}

/// Appends where the player is to the points file, and logs it.
fn save_point() {
    let (Some(p), Some(file)) = (position(), points_file()) else {
        tracing::warn!("teleport: F8, but the player's position or the points file is not there");
        return;
    };
    let n = std::fs::read_to_string(&file).map_or(0, |t| parse_points(&t).len()) + 1;
    let line = format!("{:.2},{:.2},{:.2}  # p{n}, saved {}\n", p[0], p[1], p[2], unix_time());
    let written = file.parent().is_none_or(|d| std::fs::create_dir_all(d).is_ok())
        && std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
            .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()))
            .is_ok();
    tracing::info!(point = n, position = ?p, file = %file.display(), written, "teleport: F8 saved the player's position (VICTORY_TELEPORT=<s>:p<n>)");
}

/// Seconds since 1970, for the points file.
fn unix_time() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    format!("unix {s}")
}

/// Watches F8 while one of our windows is in front.
#[cfg(windows)]
fn record_keys() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F8};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut was = false;
    loop {
        std::thread::sleep(Duration::from_millis(50));
        // SAFETY: a plain query.
        let down = unsafe { GetAsyncKeyState(i32::from(VK_F8)) } < 0;
        if down && !was {
            let mut process = 0;
            // SAFETY: plain queries; room for the answer.
            unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
            if process == std::process::id() {
                save_point();
            }
        }
        was = down;
    }
}

#[cfg(not(windows))]
fn record_keys() {}

/// Finds the player global in the image mapped at `base` (once, before the
/// title runs) and logs the address or why not. Without any of the switches
/// it does nothing.
///
/// # Safety
/// `base` is the mapped image `info` describes.
#[cfg(windows)]
pub unsafe fn prepare(base: usize, info: &victory_pe::ImageInfo) {
    const SCN_MEM_EXECUTE: u32 = 0x2000_0000;
    if !asked() && !record_on() {
        return;
    }
    let size = info.size_of_image as usize;
    let code: Vec<(usize, &[u8])> = info
        .sections
        .iter()
        .filter(|s| s.characteristics & SCN_MEM_EXECUTE != 0)
        .filter(|s| u64::from(s.rva) + u64::from(s.virtual_size) <= u64::from(info.size_of_image))
        .map(|s| {
            let (start, len) = (s.rva as usize, s.virtual_size as usize);
            // SAFETY: a section of the mapped image, readable, which nothing writes now.
            (start, unsafe { std::slice::from_raw_parts((base + start) as *const u8, len) })
        })
        .collect();
    match resolve(&code, size) {
        Ok(rva) => {
            BASE.store(base, Ordering::Relaxed);
            GLOBAL.store(rva, Ordering::Relaxed);
            tracing::info!(
                global_rva = format_args!("{rva:#x}"),
                address = format_args!("{:#x}", base + rva),
                "teleport: the global of the player's ped found (VICTORY_TELEPORT; F8 saves a point unless VICTORY_TP_RECORD=0)"
            );
        }
        Err(why) => tracing::warn!(why, "teleport: the player's ped was not found; nothing will move (VICTORY_TELEPORT)"),
    }
}

#[cfg(not(windows))]
pub unsafe fn prepare(_base: usize, _info: &victory_pe::ImageInfo) {}

#[cfg(windows)]
mod mem {
    use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY,
        PAGE_GUARD, PAGE_NOCACHE, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOMBINE, PAGE_WRITECOPY, VirtualQuery,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    pub fn read(at: usize, out: &mut [u8]) -> bool {
        let mut got = 0usize;
        // SAFETY: a read of our own process into a buffer of `out.len()` bytes; a bad address fails.
        let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), out.len(), &mut got) };
        ok != 0 && got == out.len()
    }
    pub fn write(at: usize, data: &[u8]) -> bool {
        let mut put = 0usize;
        // SAFETY: a write into our own process from `data`; a bad or read-only address fails.
        let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), at as *mut _, data.as_ptr().cast(), data.len(), &mut put) };
        ok != 0 && put == data.len()
    }
    fn query(at: usize) -> Option<MEMORY_BASIC_INFORMATION> {
        // SAFETY: a zeroed MEMORY_BASIC_INFORMATION is valid; VirtualQuery fills it.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query of our own address space into `info`.
        (unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } != 0).then_some(info)
    }
    /// Committed and readable, and not a guard, uncached or write-combined
    /// page (which a read would disturb or crawl through), nor a read-only
    /// view of a file (which a read would page in from the disk).
    fn plain(info: &MEMORY_BASIC_INFORMATION) -> bool {
        let readable = PAGE_READONLY | PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
        info.State == MEM_COMMIT
            && info.Protect & readable != 0
            && info.Protect & (PAGE_GUARD | PAGE_NOCACHE | PAGE_WRITECOMBINE) == 0
            && !(info.Type == MEM_MAPPED && info.Protect & (PAGE_READWRITE | PAGE_EXECUTE_READWRITE) == 0)
    }
    /// Whether `at` is on a page [`plain`] takes.
    pub fn readable(at: usize) -> bool {
        query(at).is_some_and(|i| plain(&i))
    }
    /// The ranges [`plain`] takes.
    pub fn regions() -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut at = 0x10000usize;
        while at < 0x7FFF_FFFF_0000 {
            let Some(info) = query(at) else { break };
            let (start, size) = (info.BaseAddress as usize, info.RegionSize);
            if plain(&info) {
                out.push((start, size));
            }
            at = start.saturating_add(size.max(0x1000));
        }
        out
    }
}
#[cfg(not(windows))]
mod mem {
    pub fn read(_: usize, _: &mut [u8]) -> bool {
        false
    }
    pub fn write(_: usize, _: &[u8]) -> bool {
        false
    }
    pub fn readable(_: usize) -> bool {
        false
    }
    pub fn regions() -> Vec<(usize, usize)> {
        Vec::new()
    }
}

fn read_u64(at: usize) -> Option<u64> {
    let mut b = [0u8; 8];
    mem::read(at, &mut b).then(|| u64::from_le_bytes(b))
}

fn is_pointer(p: u64) -> bool {
    (0x10000..0x7FFF_FFFF_0000).contains(&p) && p.is_multiple_of(8)
}

/// The player's ped, if there now.
fn ped() -> Option<usize> {
    let rva = GLOBAL.load(Ordering::Relaxed);
    if rva == 0 {
        return None;
    }
    let ped = read_u64(BASE.load(Ordering::Relaxed) + rva)?;
    // A pointer into user space, 16-aligned as the title's entities are.
    (is_pointer(ped) && ped % 16 == 0).then_some(ped as usize)
}

fn read_packed(at: usize) -> Option<Packed> {
    let mut b = [0u8; 16];
    mem::read(at, &mut b).then_some(())?;
    let p = Packed::from_bytes(&b);
    p.local.iter().all(|c| c.is_finite() && c.abs() < 1.0e6).then_some(p)
}

/// The player's packed position now.
pub fn packed() -> Option<Packed> {
    read_packed(ped()? + POSITION_AT)
}

/// The player's world position now.
pub fn position() -> Option<[f64; 3]> {
    packed().map(Packed::world)
}

/// How a copy of the position is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// As the ped's: three floats in a sector and the sector.
    Packed,
    /// The ped's three floats, without its sector after them.
    Local,
    /// Three floats of the world position (or of one shifted by a constant).
    F32,
    /// Three doubles of the world position (or shifted).
    F64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    at: usize,
    kind: Kind,
}

impl Spot {
    /// Its value, in a frame where moving the player by d moves it by d.
    fn read(self) -> Option<[f64; 3]> {
        match self.kind {
            Kind::Packed => read_packed(self.at).map(Packed::world),
            Kind::Local | Kind::F32 => {
                let mut b = [0u8; 12];
                mem::read(self.at, &mut b).then_some(())?;
                let f = |i: usize| f64::from(f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap()));
                Some([f(0), f(1), f(2)]).filter(|v| v.iter().all(|c| c.is_finite()))
            }
            Kind::F64 => {
                let mut b = [0u8; 24];
                mem::read(self.at, &mut b).then_some(())?;
                let f = |i: usize| f64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap());
                Some([f(0), f(1), f(2)]).filter(|v| v.iter().all(|c| c.is_finite()))
            }
        }
    }

    /// The bytes that put it `d` metres from where it is now.
    fn moved_bytes(self, d: [f64; 3]) -> Option<Vec<u8>> {
        match self.kind {
            Kind::Packed => Some(read_packed(self.at)?.moved(d).to_bytes().to_vec()),
            Kind::Local | Kind::F32 => {
                let v = self.read()?;
                Some((0..3).flat_map(|i| ((v[i] + d[i]) as f32).to_le_bytes()).collect())
            }
            Kind::F64 => {
                let v = self.read()?;
                Some((0..3).flat_map(|i| (v[i] + d[i]).to_le_bytes()).collect())
            }
        }
    }
}

/// A copy and how the ped leads to it, for the log.
struct Found {
    copy: Spot,
    path: String,
    /// How it was found.
    by: &'static str,
    /// Its value less the ped's when found: a copy whose value is no longer
    /// that far from the ped's is not one any more (its memory was freed and
    /// used again) and is not written.
    offset: [f64; 3],
}

/// Searches the readable memory for the player's position: the ped's packed
/// form, its floats, and the world position as floats and doubles, within
/// `tol` metres of the position re-read before every block (the player may
/// walk). At most `limit` hits.
fn scan(ped_at: usize, tol: f32, limit: usize) -> (Vec<Spot>, u64) {
    const BLOCK: usize = 1 << 20;
    let mut blocks = Vec::new();
    for (start, size) in mem::regions() {
        let mut at = start;
        while at < start + size {
            let len = BLOCK.min(start + size - at);
            blocks.push((at, len));
            at += len;
        }
    }
    let bytes: u64 = blocks.iter().map(|b| b.1 as u64).sum();
    let next = AtomicUsize::new(0);
    let found = std::sync::Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 8));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let mut buf = vec![0u8; BLOCK + 32];
                let own = buf.as_ptr() as usize..buf.as_ptr() as usize + buf.len();
                let mut hits = Vec::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&(at, len)) = blocks.get(i) else { break };
                    if own.contains(&at) || hits.len() >= limit {
                        continue;
                    }
                    let Some(p) = read_packed(ped_at + POSITION_AT) else { continue };
                    let w = p.world();
                    let wf = [w[0] as f32, w[1] as f32, w[2] as f32];
                    let sector = u32::from_le_bytes(p.to_bytes()[12..16].try_into().unwrap());
                    // Each block with the 28 bytes after it, so a triple across the edge is seen once.
                    let take = len + 28;
                    let data = if mem::read(at, &mut buf[..take]) {
                        &buf[..take]
                    } else if mem::read(at, &mut buf[..len]) {
                        &buf[..len]
                    } else {
                        continue;
                    };
                    let f = |o: usize| f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
                    let d = |o: usize| f64::from_le_bytes(data[o..o + 8].try_into().unwrap());
                    let tol64 = f64::from(tol);
                    let mut o = 0;
                    while o + 12 <= data.len() && o < len {
                        let a = f(o);
                        if (a - p.local[0]).abs() < tol && (f(o + 4) - p.local[1]).abs() < tol && (f(o + 8) - p.local[2]).abs() < tol {
                            let packed = o + 16 <= data.len() && u32::from_le_bytes(data[o + 12..o + 16].try_into().unwrap()) == sector;
                            hits.push(Spot { at: at + o, kind: if packed { Kind::Packed } else { Kind::Local } });
                        } else if (a - wf[0]).abs() < tol && (f(o + 4) - wf[1]).abs() < tol && (f(o + 8) - wf[2]).abs() < tol {
                            hits.push(Spot { at: at + o, kind: Kind::F32 });
                        }
                        if o % 8 == 0
                            && o + 24 <= data.len()
                            && (d(o) - w[0]).abs() < tol64
                            && (d(o + 8) - w[1]).abs() < tol64
                            && (d(o + 16) - w[2]).abs() < tol64
                        {
                            hits.push(Spot { at: at + o, kind: Kind::F64 });
                        }
                        o += 4;
                    }
                }
                found.lock().unwrap().extend(hits);
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    found.sort_by_key(|c| c.at);
    found.dedup_by_key(|c| c.at);
    found.truncate(limit);
    (found, bytes)
}

/// The objects the ped leads to: itself (0x1000 bytes), what its pointers
/// point at (0x800), and what theirs point at (0x400), with their paths.
fn graph(ped_at: usize) -> Vec<(usize, usize, String)> {
    let mut nodes: Vec<(usize, usize, String)> = vec![(ped_at, 0x1000, "ped".into())];
    let mut seen = std::collections::HashSet::from([ped_at]);
    for depth in 0..2 {
        let (scan_len, len) = if depth == 0 { (0x1000, 0x800) } else { (0x200, 0x400) };
        let parents: Vec<(usize, String)> =
            nodes.iter().filter(|n| n.2.matches('[').count() == depth).map(|n| (n.0, n.2.clone())).collect();
        for (at, path) in parents {
            let mut b = vec![0u8; scan_len];
            if !mem::read(at, &mut b) {
                continue;
            }
            for o in (0..scan_len).step_by(8) {
                let p = u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) as usize;
                if nodes.len() < 6000
                    && is_pointer(p as u64)
                    && !seen.contains(&p)
                    && mem::readable(p)
                    && mem::readable(p + len - 1)
                {
                    seen.insert(p);
                    nodes.push((p, len, format!("[{path}+{o:#x}]")));
                }
            }
        }
    }
    nodes
}

fn snapshot(nodes: &[(usize, usize, String)]) -> Vec<Option<Vec<u8>>> {
    nodes
        .iter()
        .map(|n| {
            let mut b = vec![0u8; n.1];
            mem::read(n.0, &mut b).then_some(b)
        })
        .collect()
}

/// The triples in `nodes` that moved by `d` (within 3 cm) between the two
/// snapshots.
fn moved_like(nodes: &[(usize, usize, String)], a: &[Option<Vec<u8>>], b: &[Option<Vec<u8>>], d: [f64; 3]) -> Vec<Spot> {
    let mut out = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        let (Some(a), Some(b)) = (&a[i], &b[i]) else { continue };
        let f = |x: &[u8], o: usize| f64::from(f32::from_le_bytes(x[o..o + 4].try_into().unwrap()));
        let g = |x: &[u8], o: usize| f64::from_le_bytes(x[o..o + 8].try_into().unwrap());
        for o in (0..n.1.saturating_sub(12)).step_by(4) {
            if (0..3).all(|k| (f(b, o + k * 4) - f(a, o + k * 4) - d[k]).abs() < 0.03) {
                out.push(Spot { at: n.0 + o, kind: Kind::F32 });
            }
            if o % 8 == 0 && o + 24 <= n.1 && (0..3).all(|k| (g(b, o + k * 8) - g(a, o + k * 8) - d[k]).abs() < 0.03) {
                out.push(Spot { at: n.0 + o, kind: Kind::F64 });
            }
        }
    }
    out
}

fn path_of(at: usize, nodes: &[(usize, usize, String)]) -> String {
    nodes
        .iter()
        .filter(|n| (n.0..n.0 + n.1).contains(&at))
        .min_by_key(|n| n.2.len())
        .map_or_else(|| "elsewhere".into(), |n| format!("{}+{:#x}", n.2, at - n.0))
}

/// Finds the copies of the player's position that move with the player
/// (which the session's input keeps walking). The ped's own is the first.
fn discover(ped_at: usize) -> Vec<Found> {
    let t = Instant::now();
    let (r0, _) = stream_now();
    let ped_copy = Spot { at: ped_at + POSITION_AT, kind: Kind::Packed };
    let only_ped = || vec![Found { copy: ped_copy, path: "ped+0x70".into(), by: "ped", offset: [0.0; 3] }];
    let (hits, bytes) = scan(ped_at, 0.25, 20_000);
    let nodes = graph(ped_at);
    tracing::info!(
        hits = hits.len(),
        gib = format_args!("{:.2}", bytes as f64 / f64::from(1u32 << 30)),
        ms = t.elapsed().as_millis() as u64,
        objects = nodes.len(),
        "teleport discover: memory searched for the player's position"
    );
    // Objects of the ped compared over time: what moves as the ped moves.
    let mut graph_hits = Vec::new();
    for _ in 0..20 {
        let (Some(p0), s0) = (position(), snapshot(&nodes)) else { break };
        std::thread::sleep(Duration::from_millis(1500));
        let (Some(p1), s1) = (position(), snapshot(&nodes)) else { break };
        let d = sub(p1, p0);
        if (d[0] * d[0] + d[1] * d[1]).sqrt() > 0.3 {
            graph_hits = moved_like(&nodes, &s0, &s1, d);
            tracing::info!(
                hits = graph_hits.len(),
                moved = format_args!("{:.2}", dist(p0, p1)),
                "teleport discover: triples in the ped's objects that moved as it did"
            );
            break;
        }
    }
    let mut cands: Vec<(Spot, &'static str)> = vec![(ped_copy, "ped")];
    for c in hits {
        if !cands.iter().any(|(x, _)| x.at == c.at) {
            cands.push((c, "search"));
        }
    }
    for c in graph_hits {
        if !cands.iter().any(|(x, _)| x.at.abs_diff(c.at) < 12) {
            cands.push((c, "moved-with"));
        }
    }
    // Kept: what moves with the ped, sampled every 100 ms until the ped has
    // walked 1 m (at most 20 s).
    let firsts: Vec<Option<[f64; 3]>> = cands.iter().map(|c| c.0.read()).collect();
    let Some(ped0) = position() else { return only_ped() };
    let mut alive: Vec<bool> = firsts.iter().map(Option::is_some).collect();
    alive[0] = true;
    let mut walked = 0.0;
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until && walked < 1.0 {
        std::thread::sleep(Duration::from_millis(100));
        let Some(p) = position() else { continue };
        let d = sub(p, ped0);
        walked = dist(p, ped0);
        for (i, c) in cands.iter().enumerate().skip(1) {
            if alive[i] {
                alive[i] = c.0.read().zip(firsts[i]).is_some_and(|(now, first)| (0..3).all(|k| (now[k] - first[k] - d[k]).abs() < 0.15));
            }
        }
    }
    let (r1, _) = stream_now();
    let ped_now = position().unwrap_or(ped0);
    let found: Vec<Found> = cands
        .iter()
        .zip(&alive)
        .filter(|(_, a)| **a)
        .filter_map(|((c, by), _)| {
            let offset = sub(c.read()?, ped_now);
            Some(Found { copy: *c, path: path_of(c.at, &nodes), by, offset })
        })
        .collect();
    tracing::info!(
        candidates = cands.len(),
        moving_with_the_player = found.len(),
        walked = format_args!("{walked:.2}"),
        confirmed = walked >= 1.0,
        ms = t.elapsed().as_millis() as u64,
        stream_reads = r1 - r0,
        "teleport discover: copies of the player's position kept"
    );
    for f in found.iter().take(64) {
        tracing::info!(
            address = format_args!("{:#x}", f.copy.at),
            kind = ?f.copy.kind,
            path = %f.path,
            by = f.by,
            value = ?f.copy.read(),
            "teleport discover: a copy that moves with the player"
        );
    }
    if found.is_empty() { only_ped() } else { found }
}

/// Whether `off` (metres, axis `k`) is within 5 m: for floats without their
/// sector ([`Kind::Local`]), within 5 m of whole sectors across, since the
/// title moves whole sectors out of them into a sector we do not see.
fn near(kind: Kind, k: usize, off: f64) -> bool {
    let off = if kind == Kind::Local && k < 2 { off - (off / SECTOR).round() * SECTOR } else { off };
    off.abs() < 5.0
}

/// Watches the player between our moves: a jump of the ped we did not make
/// (the title put the player back, or a respawn after a death) is logged.
struct Watch {
    last: Option<[f64; 3]>,
    /// When our last hold ended.
    moved_at: Option<Instant>,
}

/// How far (across) the ped must jump between two looks 50 ms apart to be a
/// jump (running is 0.4 m, a fast car 3 m).
const JUMP_M: f64 = 8.0;

impl Watch {
    fn new() -> Watch {
        Watch { last: position(), moved_at: None }
    }

    fn tick(&mut self) {
        let p = position();
        if let (Some(p), Some(last)) = (p, self.last)
            && ((p[0] - last[0]).powi(2) + (p[1] - last[1]).powi(2)).sqrt() > JUMP_M
        {
            tracing::info!(
                from = ?last,
                to = ?p,
                distance = format_args!("{:.1}", dist(p, last)),
                after_our_move_s = format_args!("{:.1}", self.moved_at.map_or(f64::NAN, |t| t.elapsed().as_secs_f64())),
                "teleport: the title moved the player (put back, or a respawn after a death)"
            );
        }
        if p.is_some() {
            self.last = p;
        }
    }

    /// After our hold: where we put the player is not a jump.
    fn after_move(&mut self) {
        self.last = position();
        self.moved_at = Some(Instant::now());
    }

    /// Ticks every 50 ms for `d`.
    fn wait(&mut self, d: Duration) {
        let until = Instant::now() + d;
        while Instant::now() < until {
            self.tick();
            std::thread::sleep(Duration::from_millis(50).min(until.saturating_duration_since(Instant::now())));
        }
    }
}

/// Whether move `n` (from 0) writes only what still holds the player's
/// position: `VICTORY_TELEPORT_GUARD` (on), `0` (off), or a list (`1,0`)
/// taken in turn.
fn guard_for(n: usize) -> bool {
    let list: Vec<bool> = std::env::var("VICTORY_TELEPORT_GUARD").unwrap_or_default().split(',').map(|v| v.trim() != "0").collect();
    if list.is_empty() { true } else { list[n % list.len()] }
}

/// Moves the player to `to` (world) and holds it there for `hold`: every
/// copy is shifted by the same amount. Logs what held.
fn go(to: [f64; 3], copies: &[Found], hold: Duration, label: &str, guard: bool, watch: &mut Watch) {
    let Some(from) = position() else {
        tracing::warn!(label, "teleport: the player's ped is not there; no move");
        return;
    };
    let d = sub(to, from);
    let (r0, b0) = stream_now();
    let firsts: Vec<Option<[f64; 3]>> = copies.iter().map(|c| c.copy.read()).collect();
    // With the guard: only what still holds the player's position (5 m), so
    // memory the title freed and used again for something else is never
    // written: a write into such an object broke the title's own check of it
    // (int3 at rva 0x1884a) and froze the session. Without it
    // (`VICTORY_TELEPORT_GUARD=0`) every copy found is written, as in the
    // sessions before the freeze.
    let is_copy = |c: &Found, v: [f64; 3]| !guard || (0..3).all(|k| near(c.copy.kind, k, v[k] - from[k] - c.offset[k]));
    let mut writes: Vec<(usize, [f64; 3], Vec<u8>)> = Vec::new();
    let mut stale = 0;
    for (i, (c, f)) in copies.iter().zip(&firsts).enumerate() {
        match (*f).filter(|v| is_copy(c, *v)).and_then(|f| Some((f, c.copy.moved_bytes(d)?))) {
            Some((f, bytes)) => writes.push((i, f, bytes)),
            None => {
                stale += 1;
                tracing::info!(label, path = %c.path, kind = ?c.copy.kind, value = ?f, ped = ?from, offset = ?c.offset, "teleport: a copy not written (it no longer follows the player)");
            }
        }
    }
    tracing::info!(
        label,
        from = ?from,
        to = ?to,
        distance = format_args!("{:.1}", dist(from, to)),
        copies = writes.len(),
        stale,
        guard,
        hold_ms = hold.as_millis() as u64,
        "teleport: moving the player"
    );
    let start = Instant::now();
    let until = start + hold;
    let (mut rounds, mut failed, mut pulled, mut pulled_last, mut dropped) = (0u32, 0u32, 0.0f64, 0.0f64, 0usize);
    while Instant::now() < until {
        let ped_now = position();
        // How far the title moved the ped from the target since our last write.
        if rounds > 0
            && let Some(p) = ped_now
        {
            let off = dist(p, to);
            pulled = pulled.max(off);
            if until.saturating_duration_since(Instant::now()) < Duration::from_millis(500) {
                pulled_last = pulled_last.max(off);
            }
        }
        // Each still where it was, where it was put, or where the title put
        // the ped (5 m, kept as far from it as it was before the move); else
        // it is no longer written.
        if guard {
            writes.retain(|(i, first, _)| {
                let c = &copies[*i];
                let v = c.copy.read();
                let keep = v.is_some_and(|v| {
                    let at = |base: [f64; 3]| (0..3).all(|k| near(c.copy.kind, k, v[k] - base[k]));
                    at(*first)
                        || at([first[0] + d[0], first[1] + d[1], first[2] + d[2]])
                        || ped_now.is_some_and(|p| at([p[0] + first[0] - from[0], p[1] + first[1] - from[1], p[2] + first[2] - from[2]]))
                });
                if !keep {
                    dropped += 1;
                    if dropped <= 8 {
                        tracing::info!(label, path = %c.path, kind = ?c.copy.kind, value = ?v, first = ?first, ped = ?ped_now, "teleport: a copy dropped in the hold (it went elsewhere)");
                    }
                }
                keep
            });
        }
        for (i, _, bytes) in &writes {
            if !mem::write(copies[*i].copy.at, bytes) {
                failed += 1;
            }
        }
        rounds += 1;
        std::thread::sleep(Duration::from_millis(2));
    }
    watch.after_move();
    tracing::info!(
        label,
        rounds,
        failed,
        dropped,
        moved_back_up_to_m = format_args!("{pulled:.2}"),
        in_the_last_half_second = format_args!("{pulled_last:.2}"),
        "teleport: held (how far the title moved the ped from the target between our writes)"
    );
    for wait in [500u64, 1500, 3000, 5000, 5000] {
        watch.wait(Duration::from_millis(wait));
        let now = position();
        // Each copy's move against the ped's: the camera alone would leave them apart.
        let ped_moved = now.map(|n| sub(n, from));
        let spread = copies
            .iter()
            .zip(&firsts)
            .skip(1)
            .filter_map(|(c, f)| Some((c.copy.read()?, (*f)?)))
            .filter_map(|(n, f)| ped_moved.map(|pm| (0..3).map(|k| (n[k] - f[k] - pm[k]).abs()).fold(0.0, f64::max)))
            .fold(0.0, f64::max);
        let (r, b) = stream_now();
        tracing::info!(
            label,
            after_ms = start.elapsed().as_millis() as u64,
            position = ?now,
            off_target_m = format_args!("{:.2}", now.map_or(f64::NAN, |n| dist(n, to))),
            moved_m = format_args!("{:.1}", now.map_or(f64::NAN, |n| dist(n, from))),
            stuck = now.is_some_and(|n| dist(n, to) < 5.0),
            copies_apart_m = format_args!("{spread:.2}"),
            stream_reads = r - r0,
            stream_mb = (b - b0) >> 20,
            "teleport: after the hold"
        );
    }
}

/// Starts the threads of ours that do what was asked, once. Called when the
/// title's input starts.
pub fn input_started() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    if GLOBAL.load(Ordering::Relaxed) == 0 {
        return;
    }
    STARTED.call_once(|| {
        if record_on() {
            let _ = std::thread::Builder::new().name("victory-tp-record".into()).spawn(record_keys);
        }
        if asked() {
            let _ = std::thread::Builder::new().name("victory-teleport".into()).spawn(run);
        }
    });
}

fn run() {
    let hold = std::env::var("VICTORY_TELEPORT_HOLD_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map_or(Duration::from_millis(4000), |ms| Duration::from_millis(ms.min(60_000)));
    let lift = std::env::var("VICTORY_TELEPORT_LIFT").ok().and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.1);
    let (mut queue, bad) = parse_list(&std::env::var("VICTORY_TELEPORT").unwrap_or_default());
    for entry in bad {
        tracing::warn!(entry, "VICTORY_TELEPORT: not <seconds>:<start|x,y,z|+dx,dy,dz|p<n>>");
    }
    let file = std::env::var_os("VICTORY_TELEPORT_FILE");
    let mut file_at = file.as_ref().and_then(|f| std::fs::metadata(f).ok()).map_or(0, |m| m.len());
    let mut rest = String::new();
    // In the world: the ped is there and not at the origin (where it is made).
    let start = loop {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(p) = position()
            && (p[0].abs() > 0.5 || p[1].abs() > 0.5)
        {
            break p;
        }
    };
    tracing::info!(position = ?start, packed = ?packed(), "teleport: the player is in the world (place `start`)");
    let copies = discover(ped().unwrap_or_default());
    let t0 = Instant::now();
    tracing::info!(position = ?position(), "teleport: ready; teleport times count from here");
    let mut ped_at = ped();
    let mut watch = Watch::new();
    let mut next_probe = Duration::ZERO;
    let mut last_stream = stream_now();
    let mut moves = 0usize;
    loop {
        watch.wait(Duration::from_millis(50));
        let now = t0.elapsed();
        if ped_at.is_some() && ped() != ped_at {
            tracing::warn!(was = ?ped_at, now = ?ped(), "teleport: the player's ped changed; the copies found are not used");
            ped_at = None;
        }
        if let Some(file) = &file
            && let Ok(text) = std::fs::read(file)
        {
            if (text.len() as u64) < file_at {
                file_at = 0;
                rest.clear();
            }
            rest.push_str(&String::from_utf8_lossy(&text[file_at as usize..]));
            file_at = text.len() as u64;
            if let Some(end) = rest.rfind('\n') {
                let lines: String = rest.drain(..=end).collect();
                for line in lines.lines().filter(|l| !l.split('#').next().unwrap_or_default().trim().is_empty()) {
                    match parse_file_line(line) {
                        Some((after, place)) => queue.push((now + after, place)),
                        None => tracing::warn!(line, "VICTORY_TELEPORT_FILE: not a teleport line"),
                    }
                }
                queue.sort_by_key(|p| p.0);
            }
        }
        if now >= next_probe {
            next_probe = now + Duration::from_secs(5);
            let s = stream_now();
            tracing::info!(
                t = now.as_secs(),
                position = ?position(),
                stream_reads_5s = s.0 - last_stream.0,
                stream_mb_5s = (s.1 - last_stream.1) >> 20,
                "teleport probe: the player is at"
            );
            last_stream = s;
        }
        if queue.first().is_some_and(|q| q.0 <= now) {
            let (at, place) = queue.remove(0);
            let to = match (place, position()) {
                (Place::At(p), _) => Some(p),
                (Place::By(d), Some(n)) => Some([n[0] + d[0], n[1] + d[1], n[2] + d[2]]),
                (Place::Start, _) => Some(start),
                (Place::Point(n), _) => point(n).map(|p| [p[0], p[1], p[2] + lift]),
                _ => None,
            };
            match (to, ped_at.is_some()) {
                (Some(to), true) => {
                    go(to, &copies, hold, &format!("{}s {place:?}", at.as_secs_f32()), guard_for(moves), &mut watch);
                    moves += 1;
                }
                _ => tracing::warn!(?place, "teleport: no position to go from or to (a point not in the file?), or the ped changed; skipped"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places() {
        assert_eq!(parse_place("start"), Some(Place::Start));
        assert_eq!(parse_place("1,-2.5,30"), Some(Place::At([1.0, -2.5, 30.0])));
        assert_eq!(parse_place("+0,0,5"), Some(Place::By([0.0, 0.0, 5.0])));
        assert_eq!(parse_place("1,2"), None);
        assert_eq!(parse_place("1,2,nan"), None);
        assert_eq!(parse_place("beach"), None);
        assert_eq!(parse_place("p3"), Some(Place::Point(3)));
        assert_eq!(parse_place("p0"), None);
        assert_eq!(parse_points("1,2,3  # p1, saved

# note
-4.5,5,6.25
bad
"), vec![[1.0, 2.0, 3.0], [-4.5, 5.0, 6.25]]);
        assert_eq!(parse_file_line("1,2,3 4.5 # x"), Some((Duration::from_secs_f64(4.5), Place::At([1.0, 2.0, 3.0]))));
    }

    #[test]
    fn list_is_sorted_and_bad_entries_are_kept_apart() {
        let (list, bad) = parse_list("60:start; 10:1,2,3;x:1,2,3;5:oops");
        assert_eq!(list, vec![(Duration::from_secs(10), Place::At([1.0, 2.0, 3.0])), (Duration::from_secs(60), Place::Start)]);
        assert_eq!(bad, ["x:1,2,3", "5:oops"]);
        assert_eq!(parse_file_line("1,2,3 4.5"), Some((Duration::from_secs_f64(4.5), Place::At([1.0, 2.0, 3.0]))));
        assert_eq!(parse_file_line("start"), Some((Duration::ZERO, Place::Start)));
    }

    #[test]
    fn packed_positions() {
        let p = Packed { local: [-26.5, -0.96, 3.79], sector: [10, -3] };
        assert_eq!(Packed::from_bytes(&p.to_bytes()), p);
        let w = p.world();
        assert!((w[0] - (320.0 - 26.5)).abs() < 1e-4 && (w[1] - (-96.0 - 0.96)).abs() < 1e-4);
        let q = p.moved([1000.0, -50.0, 2.0]);
        let v = q.world();
        assert!((v[0] - w[0] - 1000.0).abs() < 1e-3 && (v[1] - w[1] + 50.0).abs() < 1e-3 && (v[2] - w[2] - 2.0).abs() < 1e-4);
        assert!(q.local[0].abs() < 32.0 && q.local[1].abs() < 32.0);
    }

    #[test]
    fn global_is_found_once() {
        // The function, with the displacement 0x100 from the next instruction, at 0x1000 of an image of 0x4000.
        let mut code = vec![0xCCu8; 0x200];
        let f = [0x48, 0x83, 0xEC, 0x38, 0x48, 0x8B, 0x05, 0x00, 0x01, 0x00, 0x00, 0x48, 0x89, 0xCA, 0x48, 0x85, 0xC0, 0x74, 0x1B, 0xC5, 0xF8, 0x28, 0x40, 0x70];
        code[0x20..0x20 + f.len()].copy_from_slice(&f);
        assert_eq!(resolve(&[(0x1000, &code)], 0x4000), Ok(0x1000 + 0x20 + 11 + 0x100));
        assert!(resolve(&[(0x1000, &code), (0x2000, &code)], 0x4000).is_err());
        assert!(resolve(&[(0x1000, &code[..0x10])], 0x4000).is_err());
        assert!(resolve(&[(0x1000, &code)], 0x1100).is_err());
    }
}
