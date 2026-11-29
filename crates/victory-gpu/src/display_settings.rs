//! The Settings > DISPLAY rows VIctory keeps for itself — Refresh Rate,
//! Window Mode, VSync and Triple Buffering — which the layer applies from
//! their choices, with the title's settings collection read where a row was
//! never chosen, and VIctory's own file of the choices.
//!
//! The rows write no title member (`crate::pc_rows`): a row that writes no
//! title member never hands the title a changed setting. A choice is kept
//! host-side until the menu is left, which saves it in VIctory's file, and
//! the layer applies it from its next look — the window takes the mode and,
//! in Fullscreen, the rate ([`window`], [`poll`]), the presents the vSync
//! ([`vsync`]), the swap chain the buffer count ([`triple_buffered`]).
//!
//! Until the Refresh Rate and Window Mode rows are chosen, the layer goes by
//! what the title committed for them, which keeps what an earlier session
//! committed. That is read back from the title's settings collection, which
//! lives at a fixed offset from an image global, so no code in the title
//! has to call us. The chain (verified in the retail image):
//!
//! ```text
//! holder  = *(u64*)(image + 0xAAD3CE0)
//! service = *(u64*)(holder + 8)        ; a 9360-byte object
//! S       = service + 0xC98           ; the committed settings collection
//! ```
//!
//! The holder is null until the title's system init has made the service.
//! Each hop is checked to be committed, readable memory before it is read,
//! and the walk is repeated by the layer's poll (a few times a second)
//! until it resolves. S is embedded in the service allocation, which is
//! made once and never freed: the S found is kept, and the fields are then
//! read with plain loads, no system call. Fields (S-relative, all u32):
//!
//! | setting              | offset | notes                              |
//! |----------------------|--------|------------------------------------|
//! | adapterIndex         | +0x1F4 | the Window Mode row's member, read |
//! |                      |        | where the row was never chosen     |
//! | outputIndex          | +0x1F8 | Monitor (not offered)              |
//! | refreshRate          | +0x1FC | numerator, denominator (two u32);  |
//! |                      |        | the Refresh Rate row's, likewise   |
//! | resolutionFullscreen | +0x204 | width, height (two u32)            |
//! | tripleBuffered       | +0x20C | not read: the row is VIctory's     |
//! | frameRateLimit       | +0x210 |                                    |
//! | vSync                | +0x214 | not read: the row is VIctory's     |
//!
//! S holds the last *committed* values (Accept -> apply); edits still in
//! the UI are invisible.
//!
//! Everything here is a no-op unless [`bind_image_base`] ran (the retail
//! build only, `VICTORY_PC_SETTINGS=0` turns it off): [`poll`] and
//! [`window`] then report nothing and the layer keeps its stock
//! behaviour.
//!
//! VIctory's own file, `<VIctory home>/pc-settings.txt`, holds `key=value`
//! lines: `resolution=WxH` (the Resolution row's, `crate::pc_rows`),
//! `refresh=<hz>` (the Refresh Rate row's, [`refresh`]), `window=<0|1|2>`
//! (Window Mode's, [`mode`]), `vsync=<n>` (VSync's, [`vsync`]) and
//! `triple=<0|1>` (Triple Buffering's, [`triple_buffered`]). [`saved_value`]
//! and [`save_value`] are its only reader and writer.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

/// Offset of the holder pointer from the image base (`qword_14AAD3CE0`).
const HOLDER_RVA: usize = 0xAAD3CE0;
/// The holder's second qword is the service object.
const SERVICE_OFF: usize = 8;
/// The committed settings collection inside the service object.
const SETTINGS_OFF: usize = 0xC98;

/// S-relative field offsets (see the table above).
const OFF_WINDOW_MODE: usize = 0x1F4;
const OFF_REFRESH: usize = 0x1FC;
const OFF_RESOLUTION: usize = 0x204;
/// The bytes of S the fields lie in, checked once, when S is found.
const FIELDS_END: usize = OFF_RESOLUTION + 8;

/// The retail executable this feature was verified against (BLAKE3, hex).
pub const RETAIL_HASH: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// What the Window Mode row offers, in the game's order.
pub const WINDOW_MODE_NAMES: [&str; 3] = ["Windowed", "Borderless", "Fullscreen"];

/// The image base, once [`bind_image_base`] ran (0: the feature is off).
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
/// The settings collection S, once found; 0 until then.
static SETTINGS_S: AtomicUsize = AtomicUsize::new(0);
/// VIctory's own settings file, named by [`bind_image_base`].
static SETTINGS_FILE: OnceLock<PathBuf> = OnceLock::new();
/// The rows' choices as the layer holds them: the row's key in VIctory's
/// file at the first ask ([`cell`]), then each one chosen; [`NEVER_CHOSEN`]
/// while there is none. The Window Mode row's ([`mode`]), the Refresh Rate
/// row's, a rate in Hz ([`refresh`]), VSync's ([`vsync`]) and Triple
/// Buffering's ([`triple_buffered`]).
static MODE: LazyLock<AtomicU32> = LazyLock::new(|| cell("window", "Window Mode", "the window stays as the title made it", |v| v <= MODE_MOST));
static REFRESH: LazyLock<AtomicU32> = LazyLock::new(|| {
    cell("refresh", "Refresh Rate", "Fullscreen keeps the desktop's rate", |hz| refresh_rates().contains(&hz))
});
static VSYNC: LazyLock<AtomicU32> = LazyLock::new(|| cell("vsync", "VSync", "presents as before", |v| v <= VSYNC_MOST));
static TRIPLE: LazyLock<AtomicU32> = LazyLock::new(|| cell("triple", "Triple Buffering", "the swap chain keeps its own buffers", |v| v <= TRIPLE_MOST));
/// The cells while their rows were never chosen.
const NEVER_CHOSEN: u32 = u32::MAX;
/// The Window Mode row's largest value, Fullscreen.
const MODE_MOST: u32 = WINDOW_MODE_NAMES.len() as u32 - 1;
/// The VSync row's largest value, every second refresh.
const VSYNC_MOST: u32 = 2;
/// The Triple Buffering row's largest value, on.
const TRIPLE_MOST: u32 = 1;
/// `VICTORY_FULLSCREEN=1` (the F1 menu's FULLSCREEN (NO BORDER)), read at
/// the start as the window's popup is: the Window Mode row is then not
/// followed.
static FULLSCREEN_SWITCH: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("VICTORY_FULLSCREEN").is_some_and(|v| v == "1"));

/// The committed display settings, as the snapshot contract names them: what
/// the Window Mode and Refresh Rate rows go by where they were never chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// adapterIndex: 0 Windowed, 1 Borderless, 2 Fullscreen (the Window
    /// Mode row's member).
    pub window_mode: u32,
    /// resolutionFullscreen width/height.
    pub res_w: u32,
    pub res_h: u32,
    /// refreshRate numerator/denominator (the Refresh Rate row's member).
    pub refresh_num: u32,
    pub refresh_den: u32,
}

/// Points the reader at the mapped title image, and the rows' choices at
/// VIctory's own settings file (`<VIctory home>/pc-settings.txt`, the
/// launcher's home). Called once by the front end after the image is mapped
/// and before the title runs, only with the feature on; the collection is
/// not read until the title's own init has made its settings service (the
/// walk finds a null holder until then).
pub fn bind_image_base(base: usize, settings_file: PathBuf) {
    let _ = SETTINGS_FILE.set(settings_file);
    SETTINGS_S.store(0, Ordering::Relaxed);
    IMAGE_BASE.store(base, Ordering::Relaxed);
}

/// VIctory's own settings file, once [`bind_image_base`] named it (the
/// feature on).
pub(crate) fn settings_file() -> Option<&'static Path> {
    SETTINGS_FILE.get().map(PathBuf::as_path)
}

/// Whether the `len` bytes at `addr` are committed memory this process may
/// read (the title's image and heap live in this address space). Asked
/// only while the chain is walked: a free or reserved page, a guard page,
/// or one without read access is not.
fn readable(addr: usize, len: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
        PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
        PAGE_WRITECOPY, VirtualQuery,
    };
    const READ: u32 = PAGE_READONLY
        | PAGE_READWRITE
        | PAGE_WRITECOPY
        | PAGE_EXECUTE_READ
        | PAGE_EXECUTE_READWRITE
        | PAGE_EXECUTE_WRITECOPY;
    let Some(end) = addr.checked_add(len) else {
        return false;
    };
    if addr == 0 {
        return false;
    }
    // The span may run from one region of pages into the next.
    let mut at = addr;
    while at < end {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: `info` is a valid out-buffer of the size given; the query
        // reads nothing at `at`.
        let n = unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
        if n == 0
            || info.State != MEM_COMMIT
            || info.Protect & (PAGE_NOACCESS | PAGE_GUARD) != 0
            || info.Protect & READ == 0
        {
            return false;
        }
        at = info.BaseAddress as usize + info.RegionSize;
    }
    true
}

/// The non-null pointer stored at `at`, once `at` is found readable.
fn read_pointer(at: usize) -> Option<usize> {
    if !at.is_multiple_of(align_of::<usize>()) || !readable(at, size_of::<usize>()) {
        return None;
    }
    // SAFETY: an aligned, pointer-sized read of memory just found committed
    // and readable. The title stores each pointer once (the holder's fields
    // before the holder itself); a null is read again at the next poll.
    let value = unsafe { (at as *const usize).read_volatile() };
    (value != 0).then_some(value)
}

/// holder -> service -> S from the image at `base`, each hop read only
/// once it is found readable; None while a hop is null.
fn walk(base: usize) -> Option<usize> {
    let holder = read_pointer(base.checked_add(HOLDER_RVA)?)?;
    let service = read_pointer(holder.checked_add(SERVICE_OFF)?)?;
    let s = service.checked_add(SETTINGS_OFF)?;
    (s.is_multiple_of(align_of::<u32>()) && readable(s, FIELDS_END)).then_some(s)
}

/// The settings collection S, or 0 while the title has not made it (and
/// always with the feature off). Walked at every call until found, then
/// kept; the callers are the layer's throttled poll and window creation.
fn settings_s() -> usize {
    let found = SETTINGS_S.load(Ordering::Relaxed);
    if found != 0 {
        return found;
    }
    let base = IMAGE_BASE.load(Ordering::Relaxed);
    let Some(s) = (base != 0).then(|| walk(base)).flatten() else {
        return 0;
    };
    SETTINGS_S.store(s, Ordering::Relaxed);
    tracing::info!("display settings: the game's settings collection found at {s:#x}");
    s
}

/// The fields of the collection at `s`: plain loads, no system call.
///
/// # Safety
///
/// `s` is a collection [`walk`] found: its fields were readable then, and
/// stay so for the life of the process.
unsafe fn read_fields(s: usize) -> Snapshot {
    // SAFETY: aligned u32 loads inside the span `walk` checked (the
    // caller's promise). The title rewrites a field on Accept; a load
    // across that write is the one value or the other, and the next poll
    // reads it again.
    let field = |off: usize| unsafe { ((s + off) as *const u32).read_volatile() };
    Snapshot {
        window_mode: field(OFF_WINDOW_MODE),
        res_w: field(OFF_RESOLUTION),
        res_h: field(OFF_RESOLUTION + 4),
        refresh_num: field(OFF_REFRESH),
        refresh_den: field(OFF_REFRESH + 4),
    }
}

/// The committed settings, or None while the title has not made its
/// settings service yet (or the feature is off).
pub fn snapshot() -> Option<Snapshot> {
    let s = settings_s();
    // SAFETY: `settings_s` hands out only a collection `walk` found.
    (s != 0).then(|| unsafe { read_fields(s) })
}

/// What the Window Mode and Refresh Rate rows ask of the title's window
/// ([`window`], [`poll`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// The Window Mode row's value: 0 Windowed, 1 Borderless, 2 Fullscreen.
    pub mode: u32,
    /// The Refresh Rate row's rate as a refreshRate, `{num, den}` (Hz =
    /// num / den): a chosen rate as `{hz, 1}`, else the committed one; what
    /// Fullscreen switches the monitor to (`crate::window_mode`).
    pub refresh: (u32, u32),
}

/// What the rows ask of the title's window ([`window_of`]), or None while
/// the collection is not reachable, with the feature off, or where the
/// Window Mode row is not followed ([`followed_window`]:
/// `VICTORY_FULLSCREEN=1` makes its own popup when the window is made).
pub fn window() -> Option<Window> {
    snapshot().as_ref().and_then(followed_window)
}

/// [`window_of`] the committed `snapshot` and the rows' choices, where the
/// Window Mode row is followed: not with `VICTORY_FULLSCREEN=1`, and not a
/// mode past the row's three (the row steps through 0..=2 only, but a
/// committed adapterIndex may come from settings saved before the row was
/// VIctory's), which leaves the window as it is.
fn followed_window(snapshot: &Snapshot) -> Option<Window> {
    (!*FULLSCREEN_SWITCH).then(|| window_of(snapshot, mode(), refresh())).flatten()
}

/// What the window takes: the `mode` and the `refresh` rate the rows chose
/// ([`mode`], [`refresh`]), else — a row never chosen — what the `snapshot`
/// committed for the row's member (adapterIndex, refreshRate), which is only
/// read: what an earlier session committed stays until the row is chosen.
/// None for a mode past the row's three.
fn window_of(snapshot: &Snapshot, mode: Option<u32>, refresh: Option<u32>) -> Option<Window> {
    let mode = mode.unwrap_or(snapshot.window_mode);
    (mode <= MODE_MOST).then_some(Window {
        mode,
        refresh: refresh.map_or((snapshot.refresh_num, snapshot.refresh_den), |hz| (hz, 1)),
    })
}

/// What the layer does with the rows' choices ([`poll`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Applied {
    /// What the title's window takes, as [`window`] says.
    pub window: Option<Window>,
    /// The vSync to present with as the VSync row chose it (0 the stock
    /// present, 1 every refresh, 2 every second refresh: [`vsync`]), or
    /// None: the stock presents, the row never having been chosen.
    pub vsync: Option<u32>,
    /// The Triple Buffering row's value (0 off, 1 on) as it chose it
    /// ([`triple_buffered`]), which the swap chain's buffer count follows
    /// (`crate::host`), or None: the row never having been chosen, the swap
    /// chain keeps its own count, which is On's.
    pub triple_buffered: Option<u32>,
}

/// One look for the layer's present path (a few times a second): what the
/// window takes — the rows' choices, else the committed members — and the
/// VSync and Triple Buffering rows' choices ([`vsync`],
/// [`triple_buffered`]). None while the collection is not reachable (the
/// feature off, or the title has not made it yet).
///
/// The first look of a session takes the session's first values: the polls
/// start with the presents, after the title made its device from the
/// settings it loaded.
pub fn poll() -> Option<Applied> {
    let snapshot = snapshot()?;
    Some(Applied { window: followed_window(&snapshot), vsync: vsync(), triple_buffered: triple_buffered() })
}

/// The Window Mode row's value the window takes (0 Windowed, 1 Borderless, 2
/// Fullscreen), as chosen in this session ([`set_mode`]) or an earlier one
/// (`window=` in VIctory's file); None: never chosen, the committed
/// adapterIndex is gone by ([`window_of`]). The row is the layer's alone
/// (`crate::pc_rows`): the game's adapterIndex is never written.
pub fn mode() -> Option<u32> {
    chosen(MODE.load(Ordering::Relaxed))
}

/// The Refresh Rate row's rate in Hz, one [`refresh_rates`] offers, as chosen
/// in this session ([`set_refresh`]) or an earlier one (`refresh=` in
/// VIctory's file); None: never chosen, the committed refreshRate is gone
/// by ([`window_of`]). The row is the layer's alone: the game's refreshRate
/// is never written.
pub fn refresh() -> Option<u32> {
    chosen(REFRESH.load(Ordering::Relaxed))
}

/// The VSync row's value the layer presents with (0 off, 1 every refresh, 2
/// every second refresh), as chosen in this session ([`set_vsync`]) or an
/// earlier one (`vsync=` in VIctory's file); None: never chosen, the stock
/// presents, which are Off's. The row is the layer's alone
/// (`crate::pc_rows`): the game's vSync is never written, so the title is
/// never handed a changed setting for it.
pub fn vsync() -> Option<u32> {
    chosen(VSYNC.load(Ordering::Relaxed))
}

/// The Triple Buffering row's value (0 off, 1 on), as chosen in this session
/// ([`set_triple_buffered`]) or an earlier one (`triple=` in VIctory's
/// file); None: never chosen, the swap chain keeps its own count, which is
/// On's (eight buffers: the game's default, off, would take it down to two
/// for everyone who never opened the row). The row is the layer's alone:
/// the game's tripleBuffered is never written.
pub fn triple_buffered() -> Option<u32> {
    chosen(TRIPLE.load(Ordering::Relaxed))
}

/// A cell's value, or None while its row was [`NEVER_CHOSEN`].
fn chosen(value: u32) -> Option<u32> {
    (value != NEVER_CHOSEN).then_some(value)
}

/// Makes `value` (past Fullscreen taken as it) the mode the window takes
/// from the layer's next look ([`poll`]), and saves it as `window=`, so
/// that later starts take it from their first frame. Logged, not fatal,
/// when the file cannot be written.
pub fn set_mode(value: u32) {
    let value = value.min(MODE_MOST);
    MODE.store(value, Ordering::Relaxed);
    save_choice("window", value);
}

/// Makes `hz` (a rate the row offers) the rate Fullscreen switches its
/// monitor to from the layer's next look ([`poll`]), and saves it as
/// `refresh=`, so that later starts take it from their first frame. Logged,
/// not fatal, when the file cannot be written.
pub fn set_refresh(hz: u32) {
    REFRESH.store(hz, Ordering::Relaxed);
    save_choice("refresh", hz);
}

/// Makes `value` (past 2 taken as 2) the VSync the layer presents with from
/// its next look ([`poll`]), and saves it as `vsync=`, so that later starts
/// present with it from their first frame. Logged, not fatal, when the file
/// cannot be written.
pub fn set_vsync(value: u32) {
    let value = value.min(VSYNC_MOST);
    VSYNC.store(value, Ordering::Relaxed);
    save_choice("vsync", value);
}

/// Makes `value` (past 1 taken as 1) the value the swap chain's buffer count
/// follows from the layer's next look ([`poll`]), and saves it as
/// `triple=`, so that later starts take it from their first frame. Logged,
/// not fatal, when the file cannot be written.
pub fn set_triple_buffered(value: u32) {
    let value = value.min(TRIPLE_MOST);
    TRIPLE.store(value, Ordering::Relaxed);
    save_choice("triple", value);
}

/// Saves a row's `value` as `<key>=` in VIctory's file, so that later starts
/// take it from their first frame. Logged, not fatal, when the file cannot
/// be written.
fn save_choice(key: &str, value: u32) {
    let Some(path) = SETTINGS_FILE.get() else {
        return;
    };
    if let Err(error) = save_value(path, key, &value.to_string()) {
        tracing::warn!(%error, path = %path.display(), "display settings: the {key} choice was not saved");
    }
}

/// A row's cell: what an earlier session chose for it, read from `key=` in
/// VIctory's file once, at the layer's first ask, and logged (a value the
/// row does not offer is none), or [`NEVER_CHOSEN`]; `until` is what the
/// layer does meanwhile.
fn cell(key: &str, row: &str, until: &'static str, offers: impl Fn(u32) -> bool) -> AtomicU32 {
    let saved = SETTINGS_FILE
        .get()
        .and_then(|path| saved_value(path, key)?.parse().ok())
        .filter(|value| offers(*value));
    match saved {
        Some(value) => tracing::info!(value, "display settings: {row} as its row chose it in an earlier session"),
        None => tracing::info!("display settings: the {row} row was never changed; {until} until it is"),
    }
    AtomicU32::new(saved.unwrap_or(NEVER_CHOSEN))
}

/// The value of `key` in VIctory's settings file at `path` (`key=value`
/// lines), or None when the file or the key is absent.
pub fn saved_value(path: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_owned())
    })
}

/// Sets `key=value` in the settings file at `path`, keeping every other
/// line. Written to a file beside it and renamed over it, so a crash
/// mid-write leaves the old file whole; writes are serialised, so two keys
/// saved at once (the present thread's vsync, the title thread's
/// resolution) both land. A file that exists but cannot be read is left
/// alone (its other keys would be lost).
pub fn save_value(path: &Path, key: &str, value: &str) -> std::io::Result<()> {
    static WRITE: Mutex<()> = Mutex::new(());
    let _one = WRITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let old = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let mut text: String = old
        .lines()
        .filter(|line| line.split_once('=').is_none_or(|(k, _)| k.trim() != key))
        .flat_map(|line| [line, "\n"])
        .collect();
    text.push_str(key);
    text.push('=');
    text.push_str(value);
    text.push('\n');
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("txt.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// `2560x1440` -> (2560, 1440); also `2560X1440`, spaces around either
/// number allowed.
pub fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.trim().split_once(['x', 'X'])?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// `VICTORY_DISPLAY_MODE=WxH` as the user wrote it, when it parses.
fn display_mode_env() -> Option<(u32, u32)> {
    parse_size(&std::env::var("VICTORY_DISPLAY_MODE").ok()?)
}

/// The output sizes the game's Resolution row offers, and the sizes the
/// native output path can start at: [`Offer::modes`] of the display the
/// game's window is on ([`offer`]).
pub fn modes() -> Arc<[(u32, u32)]> {
    offer().modes
}

/// The refresh rates the game's Refresh Rate row offers: [`Offer::rates`]
/// of the display the game's window is on ([`offer`]).
pub fn refresh_rates() -> Arc<[u32]> {
    offer().rates
}

/// What the Resolution and Refresh Rate rows offer on one display. (Not
/// the mode list the title is told of: that stays the session's one size
/// and its rates, `dxgi::display_size` and `dxgi::refresh_rates`, whatever
/// the display.)
#[derive(Clone, Debug, PartialEq)]
struct Offer {
    /// Every size the display lists that is at least 1280x720, even in
    /// both dimensions and no larger than 3840x2160 (the UI's pool math is
    /// sized for up to 4K), plus 2560x1440, 3840x2160, the display's
    /// current size and the size `VICTORY_DISPLAY_MODE` names when they fit
    /// the same bounds — deduplicated, sorted by width then height.
    modes: Arc<[(u32, u32)]>,
    /// 60 and the display's higher rates, plus `VICTORY_DISPLAY_REFRESH`
    /// (61..=240) when set; sorted, deduplicated.
    rates: Arc<[u32]>,
}

/// What one display lists: each of its modes as `(width, height, Hz)`, and
/// the size it is at now.
struct Listed {
    modes: Vec<(u32, u32, u32)>,
    current: Option<(u32, u32)>,
}

impl Offer {
    /// The offer of a display that lists `listed`, with the switches'
    /// `env_mode` and `env_hz`.
    fn of(listed: &Listed, env_mode: Option<(u32, u32)>, env_hz: Option<u32>) -> Offer {
        fn fits(&(w, h): &(u32, u32)) -> bool {
            w >= 1280 && h >= 720 && w <= 3840 && h <= 2160 && w % 2 == 0 && h % 2 == 0
        }
        let mut modes: Vec<(u32, u32)> = listed.modes.iter().map(|&(w, h, _)| (w, h)).collect();
        modes.extend([(2560, 1440), (3840, 2160)]);
        modes.extend(env_mode);
        modes.extend(listed.current);
        modes.retain(fits);
        modes.sort_unstable();
        modes.dedup();
        let mut rates: Vec<u32> = listed.modes.iter().map(|&(_, _, hz)| hz).filter(|&hz| hz > 60).collect();
        rates.push(60);
        rates.extend(env_hz.filter(|hz| (61..=240).contains(hz)));
        rates.sort_unstable();
        rates.dedup();
        Offer { modes: modes.into(), rates: rates.into() }
    }
}

/// A display by its device name (`\\.\DISPLAY1`, NUL-terminated); None:
/// the primary, before the game's window is there.
type Display = Option<[u16; 32]>;

/// The offer of each display the game's window has been on, made once per
/// display, so a row's stubs index the same list from one call to the
/// next while the window stays on its display.
static OFFERS: Mutex<Vec<(Display, Offer)>> = Mutex::new(Vec::new());

/// The offer of the one display the game's window is on — the display
/// whose refresh rate Fullscreen changes (`window_mode`) — or of the
/// primary display before the window is there (the start: the saved
/// resolution's check and the native output's default size, which is the
/// primary's too, `native_1440p::size`). Never more than one display's.
fn offer() -> Offer {
    let display = crate::window_mode::display();
    offer_in(&OFFERS, display, || {
        Offer::of(&listed(display.as_ref()), display_mode_env(), refresh_env())
    })
}

/// `display`'s offer in `offers`, made by `make` the first time.
fn offer_in(offers: &Mutex<Vec<(Display, Offer)>>, display: Display, make: impl FnOnce() -> Offer) -> Offer {
    let mut offers = offers.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, offer)) = offers.iter().find(|(d, _)| *d == display) {
        return offer.clone();
    }
    let offer = make();
    let name = display.map_or_else(|| "the primary display".to_owned(), |d| display_name(&d));
    tracing::info!(display = %name, sizes = offer.modes.len(), rates = ?offer.rates, "display modes and refresh rates offered to the game");
    offers.push((display, offer.clone()));
    offer
}

/// A device name as text.
fn display_name(device: &[u16; 32]) -> String {
    let len = device.iter().position(|&c| c == 0).unwrap_or(device.len());
    String::from_utf16_lossy(&device[..len])
}

/// `VICTORY_DISPLAY_REFRESH=<hz>` when it parses.
fn refresh_env() -> Option<u32> {
    std::env::var("VICTORY_DISPLAY_REFRESH").ok()?.trim().parse().ok()
}

/// What `device` lists (None: the primary display): its modes and its
/// current size.
fn listed(device: Option<&[u16; 32]>) -> Listed {
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    let name = device.map_or(std::ptr::null(), |d| d.as_ptr());
    let mode = |index: u32| {
        let mut dm = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: `dm` is a valid DEVMODEW of the size given; `name` is a
        // NUL-terminated device name, or null for the primary display.
        (unsafe { EnumDisplaySettingsW(name, index, &raw mut dm) } != 0).then_some(dm)
    };
    let modes = (0..)
        .map_while(mode)
        .filter(|dm| dm.dmPelsWidth > 0 && dm.dmPelsHeight > 0)
        .map(|dm| (dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency))
        .collect();
    let current = mode(ENUM_CURRENT_SETTINGS)
        .filter(|dm| dm.dmPelsWidth > 0 && dm.dmPelsHeight > 0)
        .map(|dm| (dm.dmPelsWidth, dm.dmPelsHeight));
    Listed { modes, current }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE, VirtualAlloc,
        VirtualFree,
    };

    /// A reservation of `len` bytes, nothing committed; released on drop.
    struct Reserved(usize);

    impl Reserved {
        fn new(len: usize) -> Reserved {
            // SAFETY: a fresh reservation of our own.
            let at = unsafe { VirtualAlloc(std::ptr::null(), len, MEM_RESERVE, PAGE_READWRITE) };
            assert!(!at.is_null());
            Reserved(at as usize)
        }

        /// Commits the page(s) holding `off..off + len` with `protect`.
        fn commit(&self, off: usize, len: usize, protect: u32) -> usize {
            // SAFETY: inside our reservation.
            let at = unsafe { VirtualAlloc((self.0 + off) as *const _, len, MEM_COMMIT, protect) };
            assert!(!at.is_null());
            self.0 + off
        }
    }

    impl Drop for Reserved {
        fn drop(&mut self) {
            // SAFETY: our reservation, released once.
            unsafe { VirtualFree(self.0 as *mut _, 0, MEM_RELEASE) };
        }
    }

    #[test]
    fn readable_needs_committed_readable_pages() {
        let local = 0u64;
        assert!(readable(&raw const local as usize, 8));
        assert!(!readable(0, 8));
        assert!(!readable(usize::MAX - 4, 8));
        let reserved = Reserved::new(0x40000);
        assert!(!readable(reserved.0, 8), "reserved, not committed");
        let page = reserved.commit(0, 0x1000, PAGE_READWRITE);
        assert!(readable(page, 0x1000));
        assert!(!readable(page + 0xff8, 16), "runs on into reserved pages");
        let both = reserved.commit(0x1000, 0x1000, PAGE_READWRITE);
        assert!(readable(both - 8, 16), "two committed pages");
        let no_access = reserved.commit(0x10000, 0x1000, PAGE_NOACCESS);
        assert!(!readable(no_access, 4));
        let guard = reserved.commit(0x20000, 0x1000, PAGE_READWRITE | PAGE_GUARD);
        assert!(!readable(guard, 4));
    }

    #[test]
    fn the_chain_resolves_once_every_hop_is_there() {
        // An "image" as far as the holder global: reserved, with only the
        // global's page committed (and zero, as before the title's init).
        let image = Reserved::new(HOLDER_RVA + 0x1000);
        let global = image.commit(HOLDER_RVA, 8, PAGE_READWRITE) as *mut usize;
        assert_eq!(walk(image.0), None, "holder null");
        let mut holder = Box::new([0usize; 2]);
        // SAFETY: the committed global.
        unsafe { global.write(holder.as_ptr() as usize) };
        assert_eq!(walk(image.0), None, "service null");
        // A service whose collection lies in memory that is not committed.
        holder[1] = image.0;
        assert_eq!(walk(image.0), None, "collection not readable");
        let mut service = vec![0u64; 0x2490 / 8];
        holder[1] = service.as_mut_ptr() as usize;
        let s = walk(image.0).expect("every hop there");
        assert_eq!(s, holder[1] + SETTINGS_OFF);
        // SAFETY: inside `service`, u32-aligned.
        unsafe {
            ((s + OFF_WINDOW_MODE) as *mut u32).write(2);
            ((s + OFF_REFRESH) as *mut u32).write(120);
            ((s + OFF_REFRESH + 4) as *mut u32).write(1);
            ((s + OFF_RESOLUTION) as *mut u32).write(2560);
            ((s + OFF_RESOLUTION + 4) as *mut u32).write(1440);
        }
        // SAFETY: `walk` found it; `service` outlives the read.
        let read = unsafe { read_fields(s) };
        assert_eq!((read.window_mode, read.refresh_num, read.refresh_den, read.res_w, read.res_h), (2, 120, 1, 2560, 1440));
    }

    /// The window goes by the rows' choices, else by what the title
    /// committed for their members — only read, so that an earlier session's
    /// value stays until the row is chosen: a chosen rate as `{hz, 1}`, a
    /// committed one as it is, each row on its own; a committed mode past the
    /// three leaves the window as it is, a chosen one is one of the three.
    #[test]
    fn the_window_goes_by_the_choices_else_the_committed_settings() {
        let committed = Snapshot { window_mode: 2, refresh_num: 60_000, refresh_den: 1001, ..Default::default() };
        let window = |mode, refresh| window_of(&committed, mode, refresh);
        assert_eq!(window(None, None), Some(Window { mode: 2, refresh: (60_000, 1001) }), "never chosen: the committed members'");
        assert_eq!(window(Some(1), Some(120)), Some(Window { mode: 1, refresh: (120, 1) }), "chosen");
        assert_eq!(window(Some(0), None), Some(Window { mode: 0, refresh: (60_000, 1001) }), "each row on its own");
        let past = Snapshot { window_mode: 7, ..committed };
        assert_eq!(window_of(&past, None, Some(120)), None, "a committed mode past the three");
        assert_eq!(window_of(&past, Some(1), None), Some(Window { mode: 1, refresh: (60_000, 1001) }), "a chosen one shows in its place");
    }

    /// A choice set is the row's from then on, a value past the row's
    /// largest taken as that. (No settings file is bound in the tests:
    /// nothing is written.)
    #[test]
    fn a_choice_set_is_held_from_then_on() {
        let _shared = crate::launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_mode(9);
        set_refresh(144);
        set_vsync(9);
        set_triple_buffered(9);
        assert_eq!((mode(), refresh(), vsync(), triple_buffered()), (Some(2), Some(144), Some(2), Some(1)));
    }

    #[test]
    fn settings_file_keeps_other_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pc-settings.txt");
        assert_eq!(saved_value(&path, "vsync"), None);
        std::fs::write(&path, "# mine\r\nresolution=2560x1440\r\nother = 7\r\n").unwrap();
        save_value(&path, "vsync", "1").unwrap();
        assert_eq!(saved_value(&path, "vsync").as_deref(), Some("1"));
        assert_eq!(saved_value(&path, "resolution").as_deref(), Some("2560x1440"));
        assert_eq!(saved_value(&path, "other").as_deref(), Some("7"));
        save_value(&path, "vsync", "2").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("vsync=").count(), 1);
        assert!(text.starts_with("# mine\n"));
        assert!(text.ends_with("vsync=2\n"));
        assert!(!dir.path().join("pc-settings.txt.tmp").exists());
    }

    #[test]
    fn settings_file_is_made_where_there_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("victory").join("pc-settings.txt");
        save_value(&path, "vsync", "0").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "vsync=0\n");
        assert_eq!(saved_value(&path, "resolution"), None);
    }

    #[test]
    fn sizes_parse_as_written() {
        assert_eq!(parse_size("2560x1440"), Some((2560, 1440)));
        assert_eq!(parse_size(" 3840X2160 "), Some((3840, 2160)));
        assert_eq!(parse_size("1920 x 1080"), Some((1920, 1080)));
        assert_eq!(parse_size("2560"), None);
        assert_eq!(parse_size("x1440"), None);
    }

    /// Two displays that list different modes: each offer is made of its
    /// own display's modes and rates only (and the fixed sizes), never of
    /// the other's, and is made once per display.
    #[test]
    fn each_display_offers_only_its_own_modes() {
        let a = Listed { modes: vec![(1920, 1080, 60), (1920, 1080, 144), (2560, 1600, 60), (1024, 768, 60)], current: Some((2560, 1600)) };
        let b = Listed { modes: vec![(3440, 1440, 60), (3440, 1440, 100), (1920, 1200, 60)], current: Some((3440, 1440)) };
        let offers = Mutex::new(Vec::new());
        let display = |name: &str| {
            let mut device = [0u16; 32];
            for (at, unit) in device.iter_mut().zip(name.encode_utf16()) {
                *at = unit;
            }
            Some(device)
        };
        let mut made = 0;
        let on_a = offer_in(&offers, display(r"\\.\DISPLAY1"), || {
            made += 1;
            Offer::of(&a, None, None)
        });
        assert_eq!(*on_a.modes, [(1920, 1080), (2560, 1440), (2560, 1600), (3840, 2160)]);
        assert_eq!(*on_a.rates, [60, 144]);
        let on_b = offer_in(&offers, display(r"\\.\DISPLAY2"), || {
            made += 1;
            Offer::of(&b, None, None)
        });
        assert_eq!(*on_b.modes, [(1920, 1200), (2560, 1440), (3440, 1440), (3840, 2160)]);
        assert_eq!(*on_b.rates, [60, 100]);
        // Back on the first display: its offer as it was, not made again.
        let again = offer_in(&offers, display(r"\\.\DISPLAY1"), || panic!("made again"));
        assert!(Arc::ptr_eq(&again.modes, &on_a.modes));
        assert_eq!(made, 2);
        // The switches add to the display's own, within the bounds.
        let with_env = Offer::of(&a, Some((1600, 900)), Some(120));
        assert!(with_env.modes.contains(&(1600, 900)) && *with_env.rates == [60, 120, 144]);
        assert_eq!(Offer::of(&a, Some((7680, 4320)), Some(500)), Offer::of(&a, None, None));
    }
}
