//! The display settings the title's own Settings > DISPLAY rows commit to,
//! read back from the title's settings collection, and VIctory's own file
//! of the choices it keeps for itself.
//!
//! The collection lives at a fixed offset from an image global, so no code
//! in the title has to call us. The chain (verified in the retail image):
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
//! | adapterIndex         | +0x1F4 | the Window Mode row (0/1/2)        |
//! | outputIndex          | +0x1F8 | Monitor (not offered)              |
//! | refreshRate          | +0x1FC | numerator, denominator (two u32);  |
//! |                      |        | the Refresh Rate row, Fullscreen's |
//! | resolutionFullscreen | +0x204 | width, height (two u32)            |
//! | tripleBuffered       | +0x20C | the swap chain's buffer count      |
//! | frameRateLimit       | +0x210 |                                    |
//! | vSync                | +0x214 | not read: the VSync row is ours    |
//!
//! S holds the last *committed* values (Accept -> apply); edits still in
//! the UI are invisible, which is the semantics wanted here.
//!
//! Everything here is a no-op unless [`bind_image_base`] ran (the retail
//! build only, `VICTORY_PC_SETTINGS=0` turns it off): [`poll`] and
//! [`window`] then report nothing and the layer keeps its stock
//! behaviour.
//!
//! VIctory's own file, `<VIctory home>/pc-settings.txt`, holds `key=value`
//! lines: `resolution=WxH` (the Resolution row's, `crate::pc_rows`),
//! `vsync=<n>` (the VSync row's, [`vsync`]) and `triple=<0|1>` (the Triple
//! Buffering row's, [`poll`]). [`saved_value`] and [`save_value`] are its
//! only reader and writer.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};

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
const OFF_TRIPLE_BUFFERED: usize = 0x20C;
/// The bytes of S the fields lie in, checked once, when S is found.
const FIELDS_END: usize = OFF_TRIPLE_BUFFERED + 4;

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
/// The row the layer follows only once it was changed ([`RowRule`]): Triple
/// Buffering, whose default (off) would take the swap chain's eight buffers
/// (`crate::host`'s `BUFFERS`) down to two for everyone who never opened the
/// row.
static TRIPLE: Followed = Followed::new("Triple Buffering", "triple", 1, "the swap chain keeps its buffers until then");
/// The VSync row's value the layer presents with ([`vsync`]): `vsync=` in
/// VIctory's file at the first ask ([`saved_vsync`]), then each one chosen
/// ([`set_vsync`]); [`NEVER_CHOSEN`] while there is none.
static VSYNC: LazyLock<AtomicU32> = LazyLock::new(|| AtomicU32::new(saved_vsync().unwrap_or(NEVER_CHOSEN)));
/// [`VSYNC`] while the VSync row was never changed.
const NEVER_CHOSEN: u32 = u32::MAX;
/// The VSync row's largest value, every second refresh.
const VSYNC_MOST: u32 = 2;
/// `VICTORY_FULLSCREEN=1` (the F1 menu's FULLSCREEN (NO BORDER)), read at
/// the start as the window's popup is: the Window Mode row is then not
/// followed.
static FULLSCREEN_SWITCH: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("VICTORY_FULLSCREEN").is_some_and(|v| v == "1"));

/// The committed display settings, as the snapshot contract names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// adapterIndex: 0 Windowed, 1 Borderless, 2 Fullscreen.
    pub window_mode: u32,
    /// resolutionFullscreen width/height.
    pub res_w: u32,
    pub res_h: u32,
    /// refreshRate numerator/denominator.
    pub refresh_num: u32,
    pub refresh_den: u32,
    pub triple_buffered: u32,
}

/// Points the reader at the mapped title image, and the VSync and Triple
/// Buffering choices at VIctory's own settings file
/// (`<VIctory home>/pc-settings.txt`, the launcher's home). Called once by
/// the front end after the image is mapped and before the title runs, only
/// with the feature on; nothing is read until the title's own init has made
/// its settings service (the walk finds a null holder until then).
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
        triple_buffered: field(OFF_TRIPLE_BUFFERED),
    }
}

/// The committed settings, or None while the title has not made its
/// settings service yet (or the feature is off).
pub fn snapshot() -> Option<Snapshot> {
    let s = settings_s();
    // SAFETY: `settings_s` hands out only a collection `walk` found.
    (s != 0).then(|| unsafe { read_fields(s) })
}

/// What the committed settings ask of the title's window ([`window`],
/// [`poll`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// The Window Mode row's value: 0 Windowed, 1 Borderless, 2 Fullscreen.
    pub mode: u32,
    /// The Refresh Rate row's committed refreshRate, `{num, den}` (Hz =
    /// num / den): what Fullscreen switches the monitor to
    /// (`crate::window_mode`).
    pub refresh: (u32, u32),
}

/// What the committed settings ask of the title's window, or None while
/// the collection is not reachable, with the feature off, or where the
/// Window Mode row is not followed ([`followed_window`]:
/// `VICTORY_FULLSCREEN=1` makes its own popup when the window is made).
pub fn window() -> Option<Window> {
    snapshot().and_then(|s| followed_window(&s))
}

/// What `snapshot` asks of the window when the Window Mode row is
/// followed: not with `VICTORY_FULLSCREEN=1`, and not a value past the
/// row's three (the row steps through 0..=2 only, but adapterIndex may come
/// from settings saved before it did), which leaves the window as it is.
fn followed_window(snapshot: &Snapshot) -> Option<Window> {
    (!*FULLSCREEN_SWITCH && snapshot.window_mode < WINDOW_MODE_NAMES.len() as u32).then_some(Window {
        mode: snapshot.window_mode,
        refresh: (snapshot.refresh_num, snapshot.refresh_den),
    })
}

/// What the layer does with the committed settings ([`poll`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Applied {
    /// What the title's window takes, as [`window`] says.
    pub window: Option<Window>,
    /// The vSync to present with as the VSync row chose it (0 the stock
    /// present, 1 every refresh, 2 every second refresh: [`vsync`]), or
    /// None: the stock presents, the row never having been changed.
    pub vsync: Option<u32>,
    /// The Triple Buffering row's value (0 off, 1 on) once it is followed
    /// ([`RowRule`]), which the swap chain's buffer count follows
    /// (`crate::host`), or None: the row never having been changed, the
    /// swap chain keeps its own count.
    pub triple_buffered: Option<u32>,
}

/// One look at the committed settings for the layer's present path (a few
/// times a second): what the window takes and the Triple Buffering row's
/// value, saved once it was changed ([`RowRule`]), with the VSync row's
/// choice ([`vsync`]). None while the collection is not reachable (the
/// feature off, or the title has not made it yet).
///
/// The first look of a session takes the session's first values: the polls
/// start with the presents, after the title made its device from the
/// settings it loaded.
pub fn poll() -> Option<Applied> {
    let snapshot = snapshot()?;
    Some(Applied {
        window: followed_window(&snapshot),
        vsync: vsync(),
        triple_buffered: TRIPLE.look(snapshot.triple_buffered),
    })
}

/// The Triple Buffering row's value where the layer follows it already
/// ([`RowRule`]), for a swap chain made between two looks; None: the row
/// never changed.
pub fn triple_buffered() -> Option<u32> {
    TRIPLE.followed()
}

/// The VSync row's value the layer presents with (0 off, 1 every refresh, 2
/// every second refresh), as chosen in this session ([`set_vsync`]) or an
/// earlier one (`vsync=` in VIctory's file); None: never chosen, the stock
/// presents, which are Off's. The row is the layer's alone
/// (`crate::pc_rows`): the game's vSync is never written, as the game
/// resets its graphics device for a committed one.
pub fn vsync() -> Option<u32> {
    let value = VSYNC.load(Ordering::Relaxed);
    (value != NEVER_CHOSEN).then_some(value)
}

/// Makes `value` (past 2 taken as 2) the VSync the layer presents with from
/// its next look ([`poll`]), and saves it as `vsync=`, so that later starts
/// present with it from their first frame. Logged, not fatal, when the file
/// cannot be written.
pub fn set_vsync(value: u32) {
    let value = value.min(VSYNC_MOST);
    VSYNC.store(value, Ordering::Relaxed);
    let Some(path) = SETTINGS_FILE.get() else {
        return;
    };
    if let Err(error) = save_value(path, "vsync", &value.to_string()) {
        tracing::warn!(%error, path = %path.display(), "display settings: the vsync choice was not saved");
    }
}

/// `vsync=` in VIctory's file, read once, at the layer's first ask
/// ([`VSYNC`]), and logged: the VSync row's value chosen in an earlier
/// session, or None (never chosen, a value past the row's, or the feature
/// off).
fn saved_vsync() -> Option<u32> {
    let saved = SETTINGS_FILE.get().and_then(|path| saved_value(path, "vsync")?.parse().ok()).filter(|v| *v <= VSYNC_MOST);
    match saved {
        Some(value) => tracing::info!(value, "display settings: VSync as the VSync row chose it in an earlier session"),
        None => tracing::info!("display settings: the VSync row was never changed; presents as before until it is"),
    }
    saved
}

/// The rule for a row the layer follows only once it was changed (Triple
/// Buffering). The game's saved default Triple Buffering is 0 (off):
/// followed from the start, it would take the swap chain's eight buffers
/// down to two for everyone who never opened the row. So the layer keeps
/// its own until the user changes the row — in an earlier session (the
/// row's key in VIctory's file) or in this one (the committed value moves
/// off the session's first) — and follows it from then on, saving each
/// value it takes.
#[derive(Debug)]
struct RowRule {
    /// The row's largest value: a value past it is taken as it.
    most: u32,
    /// The session's first committed value (None before the first look).
    first: Option<u32>,
    /// The value in VIctory's file (None: the row was never changed).
    saved: Option<u32>,
}

/// What one look at a row's committed value decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RowStep {
    /// The value the layer follows, or None while it keeps its own.
    follow: Option<u32>,
    /// A value to save as the row's key.
    save: Option<u32>,
}

impl RowRule {
    const fn new(most: u32) -> RowRule {
        RowRule { most, first: None, saved: None }
    }

    /// `live`: the committed value now (more than [`RowRule::most`] is
    /// taken as that). `saved`: reads VIctory's file; asked at the first
    /// look only, a value past the row's taken as none.
    fn look(&mut self, live: u32, saved: impl FnOnce() -> Option<u32>) -> RowStep {
        let live = live.min(self.most);
        let first = match self.first {
            Some(first) => first,
            None => {
                self.saved = saved().filter(|v| *v <= self.most);
                *self.first.insert(live)
            }
        };
        let followed = self.saved.is_some() || live != first;
        let save = (followed && self.saved != Some(live)).then_some(live);
        if save.is_some() {
            self.saved = save;
        }
        RowStep { follow: followed.then_some(live), save }
    }
}

/// A row the layer follows only once it was changed ([`RowRule`]): its name
/// for the log, its key in VIctory's file and what the layer does until it
/// follows it.
struct Followed {
    rule: Mutex<RowRule>,
    row: &'static str,
    key: &'static str,
    until: &'static str,
}

impl Followed {
    const fn new(row: &'static str, key: &'static str, most: u32, until: &'static str) -> Followed {
        Followed { rule: Mutex::new(RowRule::new(most)), row, key, until }
    }

    /// One look at the row's committed value `live` ([`RowRule::look`]),
    /// logged, a value it takes saved: the value the layer follows, or None
    /// while the row was never changed.
    fn look(&self, live: u32) -> Option<u32> {
        let mut rule = self.rule.lock().unwrap_or_else(|e| e.into_inner());
        let first_look = rule.first.is_none();
        let step = rule.look(live, || self.saved());
        drop(rule);
        if first_look {
            match step.follow {
                Some(value) => tracing::info!(value, "display settings: the game's {} row is followed (changed in an earlier session)", self.row),
                None => tracing::info!(
                    value = live,
                    "display settings: the game's {} row is followed once it is changed; {}",
                    self.row,
                    self.until
                ),
            }
        }
        if let Some(value) = step.save {
            tracing::info!(value, "display settings: the game's {} row changed; followed and saved", self.row);
            self.save(value);
        }
        step.follow
    }

    /// The value the layer follows now, without a look: the rule's, or,
    /// before the session's first look, the one an earlier session saved.
    fn followed(&self) -> Option<u32> {
        let rule = self.rule.lock().unwrap_or_else(|e| e.into_inner());
        if rule.first.is_some() {
            return rule.saved;
        }
        let most = rule.most;
        drop(rule);
        self.saved().filter(|v| *v <= most)
    }

    /// The value chosen in an earlier session (the row's key in VIctory's
    /// file), or None: never changed (or the feature is off).
    fn saved(&self) -> Option<u32> {
        saved_value(SETTINGS_FILE.get()?, self.key)?.parse().ok()
    }

    /// Saves `<key>=<value>`, so later sessions follow the row from their
    /// first frame. Logged, not fatal, when it cannot be written.
    fn save(&self, value: u32) {
        let Some(path) = SETTINGS_FILE.get() else {
            return;
        };
        if let Err(error) = save_value(path, self.key, &value.to_string()) {
            tracing::warn!(%error, path = %path.display(), "display settings: the {} choice was not saved", self.key);
        }
    }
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
/// native output path can start at: every size the host's monitors
/// enumerate that is at least 1280x720, even in both dimensions and no
/// larger than 3840x2160 (the UI's pool math is sized for up to 4K), plus
/// 2560x1440, 3840x2160 and the size `VICTORY_DISPLAY_MODE` names when it
/// fits the same bounds — deduplicated, sorted by width then height, and
/// stable across runs. (Not the mode list the title is told of: that stays
/// the session's one size, `dxgi::display_size`.)
pub fn modes() -> &'static [(u32, u32)] {
    static MODES: std::sync::OnceLock<Vec<(u32, u32)>> = std::sync::OnceLock::new();
    MODES
        .get_or_init(|| {
            fn fits(&(w, h): &(u32, u32)) -> bool {
                w >= 1280 && h >= 720 && w <= 3840 && h <= 2160 && w % 2 == 0 && h % 2 == 0
            }
            let mut modes: Vec<(u32, u32)> = monitor_modes()
                .into_iter()
                .filter(fits)
                .collect();
            modes.extend([(2560, 1440), (3840, 2160)]);
            if let Some(env) = display_mode_env()
                && fits(&env)
            {
                modes.push(env);
            }
            modes.extend(native_size().into_iter().filter(fits));
            modes.sort_unstable();
            modes.dedup();
            tracing::info!(count = modes.len(), "display modes offered to the game");
            modes
        })
        .as_slice()
}

/// The refresh rates the game's Refresh Rate row offers: 60 and the host's
/// higher rates, plus `VICTORY_DISPLAY_REFRESH=<hz>` when set. (Not the
/// rates the title is told of: those stay `dxgi::refresh_rates`'.)
pub fn refresh_rates() -> &'static [u32] {
    static RATES: std::sync::OnceLock<Vec<u32>> = std::sync::OnceLock::new();
    RATES
        .get_or_init(|| {
            let mut rates: Vec<u32> = monitor_rates();
            rates.retain(|&hz| hz > 60);
            rates.push(60);
            if let Some(hz) = std::env::var("VICTORY_DISPLAY_REFRESH")
                .ok()
                .and_then(|v| v.trim().parse::<u32>().ok())
                && (61..=240).contains(&hz)
            {
                rates.push(hz);
            }
            rates.sort_unstable();
            rates.dedup();
            tracing::info!(?rates, "refresh rates offered to the game");
            rates
        })
        .as_slice()
}

/// Every (width, height) the primary display's mode list names.
fn monitor_modes() -> Vec<(u32, u32)> {
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, EnumDisplaySettingsW};
    let mut modes = Vec::new();
    let mut dm = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let mut i = 0u32;
    // SAFETY: `dm` is a valid DEVMODEW of the size given; a null device name
    // is the primary display.
    while unsafe { EnumDisplaySettingsW(std::ptr::null::<u16>().cast(), i, &raw mut dm) } != 0 {
        if dm.dmPelsWidth > 0 && dm.dmPelsHeight > 0 {
            modes.push((dm.dmPelsWidth, dm.dmPelsHeight));
        }
        i += 1;
        dm = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
    }
    modes
}

/// Every refresh rate (Hz) the primary display's mode list names.
fn monitor_rates() -> Vec<u32> {
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, EnumDisplaySettingsW};
    let mut rates = Vec::new();
    let mut dm = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let mut i = 0u32;
    // SAFETY: as `monitor_modes`.
    while unsafe { EnumDisplaySettingsW(std::ptr::null::<u16>().cast(), i, &raw mut dm) } != 0 {
        if dm.dmDisplayFrequency > 0 {
            rates.push(dm.dmDisplayFrequency);
        }
        i += 1;
        dm = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
    }
    rates
}

/// The primary display's current mode, when it can be asked for.
fn native_size() -> Option<(u32, u32)> {
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    let mut dm = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: `dm` is a valid DEVMODEW of the size given.
    let ok = unsafe { EnumDisplaySettingsW(std::ptr::null::<u16>().cast(), ENUM_CURRENT_SETTINGS, &raw mut dm) };
    (ok != 0 && dm.dmPelsWidth > 0 && dm.dmPelsHeight > 0)
        .then_some((dm.dmPelsWidth, dm.dmPelsHeight))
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
            ((s + OFF_TRIPLE_BUFFERED) as *mut u32).write(1);
            ((s + OFF_RESOLUTION) as *mut u32).write(2560);
            ((s + OFF_RESOLUTION + 4) as *mut u32).write(1440);
        }
        // SAFETY: `walk` found it; `service` outlives the read.
        let read = unsafe { read_fields(s) };
        assert_eq!((read.window_mode, read.triple_buffered, read.res_w, read.res_h), (2, 1, 2560, 1440));
    }

    /// The game's default Triple Buffering is off: untouched, the swap chain
    /// keeps its own buffers; changed (now, or saved before), the row is
    /// followed and each value it takes is saved.
    #[test]
    fn triple_buffering_is_followed_only_once_changed() {
        let mut rule = RowRule::new(1);
        for _ in 0..3 {
            assert_eq!(rule.look(0, || None), RowStep { follow: None, save: None });
        }
        assert_eq!(rule.look(1, || unreachable!()), RowStep { follow: Some(1), save: Some(1) });
        assert_eq!(rule.look(1, || unreachable!()), RowStep { follow: Some(1), save: None });
        // Back at the session's first value: still followed, and saved.
        assert_eq!(rule.look(0, || unreachable!()), RowStep { follow: Some(0), save: Some(0) });
        let mut rule = RowRule::new(1);
        assert_eq!(rule.look(0, || Some(0)), RowStep { follow: Some(0), save: None });
        // The file and the game's committed value differ: the game's is
        // followed, and the file follows it.
        let mut rule = RowRule::new(1);
        assert_eq!(rule.look(1, || Some(0)), RowStep { follow: Some(1), save: Some(1) });
        assert_eq!(rule.look(1, || unreachable!()), RowStep { follow: Some(1), save: None });
        // Any value but 0 is on; a saved value past the row is none.
        let mut rule = RowRule::new(1);
        assert_eq!(rule.look(7, || Some(1)), RowStep { follow: Some(1), save: None });
        let mut rule = RowRule::new(1);
        assert_eq!(rule.look(0, || Some(9)), RowStep { follow: None, save: None });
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
}
