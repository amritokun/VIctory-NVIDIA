//! WEATHER FIX (F1, GAME SETTINGS; `victory_gpu::view_fx`): the season of the weather follows the
//! story, for the game, build 1.0.2.1 (RVAs from the preferred base `0x140000000`). After VI-Patch
//! by ZiZc3 (https://github.com/ZiZc3/VI-Patch), its PS5 "Weather fix" (01.002.001, the same
//! version), the findings behind it by idarius and TaPiOn-. Its logic is taken over one to one;
//! no byte of it: every place here was found in this build's image, and the bytes checked are
//! this build's own. Read in the image and its decompile (2026-11-29/30), not tried in a run.
//!
//! What the bug is. The weather picks its next state from a list, and the list is the one of the
//! season it is in: four seasons (winter, spring, summer, autumn by the joaat of their names), two
//! lists each, 181 states in all (the game's weather data in `data.rpf`, read here, not in the
//! repository). Winter's lists hold clear, overcast, light rain and mist, no storm, and its rain
//! modifier (`MODULE_weather_rainProb_winter`) is 0 all day. The season is never changed by the
//! game's own code: only by its scripts (the native at `0x143e91ed0`), by a network event and by a
//! loaded save (`0x142880d50`), each through the setter `0x142370890` (season and list by hash);
//! two more natives set the season alone (`0x14236fb30`, where the load of the weather's data
//! ends too, for the default) and the list alone (`0x14236ff50`). Nothing else writes the two.
//! Stuck in winter, the weather stays fair for days: VI-Patch's note, "the weather getting stuck
//! in winter", and Rockstar's 1.0.2.2 note, "weather not changing for extended periods". That
//! Rockstar's fix is this one is not known.
//!
//! What is done, as VI-Patch does it: before each run of the weather's update (`0x142370f50`, an
//! entry hook), when the game is not changing the weather itself (no change under way, `+0x1c`
//! of the block at `0x14ab461cc` is -1; none asked by a script, `0x14ab461cc` below 0; not held,
//! the byte at `0x14ab461d0` 0), the story's progress picks the season: the first of five story
//! flags that is set (the game's own lookup of its set flags, `0x1400fce80`) names a season and
//! one of its lists. If the weather is not in that list, the game's setter puts it there, under
//! the lock the script native takes (`0x14aad44e0`), as the native does. Then the update picks the
//! next state from that list, as it does each time. Once there, the list is kept for 600 runs of
//! the update: should the weather go back to the list it was in before, and that is one of the
//! five story lists, it is put back (and the 600 shortened to a quarter). A list the setter does
//! not take is tried eight times, then left. No flag set: nothing is done. The flags, the
//! seasons and lists are VI-Patch's (their hashes); that each flag and list exists in this build
//! was checked in its data: the flags in the story flow table (type `flow`), each list under the
//! season it is named with.
//!
//! The PS5 places and their Xbox twins (the same block of globals, every offset in it the same):
//! the weather's update (PS5 `0x151bf25`, its first compare; here `0x142370f50`); the held byte,
//! the script's asked state and the change under way (PS5 `0xd796d50`, `0xd796d4c`, `0xd796d68`;
//! here `0x14ab461d0`, `0x14ab461cc`, `0x14ab461e8`); the seasons, their count, the season and
//! list now (PS5 `0xd7970b8`, `0xd7970c0`, `0xd7970c8`, `0xd7970cc`; here `0x14ab46538`,
//! `0x14ab46540`, `0x14ab46548`, `0x14ab4654c`, `0x36c` after the asked state on both); the set
//! flags, 12-byte entries (PS5 `0xc3546b8`/`0xc3546c0`; here `0x149df7a28`/`0x149df7a30`); the
//! setter (PS5 `0x53bacd0`; here `0x142370890`) and its lock (PS5 `0xe6b6f10`, also taken by
//! VI-Patch's other patches; here the script lock `0x14aad44e0`, a recursive one).
//!
//! Why the setter may be called from the update, and under that lock (read in the image,
//! 2026-11-30). The update has one caller (`0x140b0c990`, which leaves it out while the game is
//! paused, and is itself called from the weather's step of the game's update, `0x140b0bec0`); no
//! lock is taken on the way from that step's entry to the hook, and the setter does not call the
//! update. What the setter writes the update's own thread writes anyway: season and list are the
//! weather's, the day of the year (`0x14337c590`) is set by the update too when it picks, and
//! the two events for a changed season and list are sent as the update's caller sends the one
//! for a changed weather type. The script lock is taken by the natives alone (some 6700 of them,
//! each for the length of its own call): the hook takes it as one more native would. Whether a
//! native can wait for the weather's step while it holds the lock was not read out of the image;
//! that is for a run to show (VI-Patch does the same on the PS5). The network event takes the
//! weather's own lock instead (`0x14ab45e60`), the loaded save none: that lock is not taken
//! here, as VI-Patch does not take it.
//!
//! Not done: VI-Patch's "Weather fix Classic" (its first one: the next state picked from all 181
//! of them, whatever the season; on the Xbox in `0x1415812e0`). Both together are not meant.
//!
//! Every place is checked against the bytes it was found with first, inside the image; another
//! build is left as it is and the menu says NOT ACTIVE. Off (the default), the hook does nothing
//! but, once a minute, log the weather's season and list (for a run that measures it), and it
//! forgets what it aimed at: switched on again it starts as VI-Patch starts, not from a season
//! settled before the switch (which would not be set again, whatever a script or a loaded save
//! did to the weather in between).
//! Missions and scripts that set the weather themselves come first: while one holds it, nothing
//! is done; the story's season may follow when it lets go.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use victory_gpu::view_fx::{self, State, joaat};
use victory_loader::callhook::{self, Regs};

const PREFERRED: usize = 0x1_4000_0000;

/// The weather's update, its entry (`push rsi; sub rsp, 0x50`), and the reads in it that name
/// the globals used here: opcode, the place read.
const UPDATE: usize = 0x0237_0f50;
const UPDATE_PROLOGUE: [u8; 5] = [0x56, 0x48, 0x83, 0xEC, 0x50];
/// `cmp byte [rip+..], 0`: held. `cmp dword [rip+..], 0`: the script's asked state.
const HELD_READ: usize = 0x0237_0f62;
const HELD: usize = 0x0ab4_61d0;
const ASKED_READ: usize = 0x0237_0f9b;
const ASKED: usize = 0x0ab4_61cc;
/// `mov eax, [season]; mov rcx, [seasons]; mov edx, [list]`.
const SEASON_READ: usize = 0x0237_0fa8;
const SEASON: usize = 0x0ab4_6548;
const SEASONS_READ: usize = 0x0237_0fae;
const SEASONS: usize = 0x0ab4_6538;
const LIST_READ: usize = 0x0237_0fb5;
const LIST: usize = 0x0ab4_654c;
/// How it walks them: `lea rax, [rax+rax*2]; mov rax, [rcx+rax*8+8]; lea rcx, [rdx+rdx*4];
/// mov ecx, [rax+rcx*8+4]`: seasons of 0x18 bytes, their lists at `+8`; lists of 0x28 bytes.
const WALK: usize = 0x0237_0fc2;
const WALK_CODE: [u8; 17] = [0x48, 0x8D, 0x04, 0x40, 0x48, 0x8B, 0x44, 0xC1, 0x08, 0x48, 0x8D, 0x0C, 0x92, 0x8B, 0x4C, 0xC8, 0x04];
/// The update's call of the change under way, which reads its `from` first (`mov eax, [rip+..];
/// cmp eax, -1`).
const CHANGE_CALL: usize = 0x0237_0f8e;
const CHANGE: usize = 0x0237_0970;
const CHANGE_READ: usize = 0x0237_0976;
const CHANGING: usize = 0x0ab4_61e8;
/// The weather types now (from, to), as the update writes them (`mov [rip+..], eax`).
const TYPES_WRITE: usize = 0x0237_1083;
const TYPE_TO: usize = 0x0ab4_6194;
const TYPE_FROM: usize = 0x0ab4_6190;
/// The seasons' count (a `u16`), as the setter reads it (`movzx r9d, word [rip+..]`).
const COUNT: usize = 0x0ab4_6540;

/// The setter: season and list by hash (`0x142370890`): reads the count and the seasons, walks
/// them by hash, then the lists of 0x28 bytes, and goes on to `0x1423707d0`.
const SETTER: usize = 0x0237_0890;
const SETTER_CODE: [(usize, &[u8]); 6] = [
    (0x0237_0890, &[0x56]),
    (0x0237_08ab, &[0x43, 0x39, 0x0C, 0xC2]),
    (0x0237_08b5, &[0x45, 0x0F, 0xB7, 0x58, 0x10]),
    (0x0237_08bf, &[0x49, 0x8B, 0x70, 0x08]),
    (0x0237_08c6, &[0x39, 0x16]),
    (0x0237_08cd, &[0x48, 0x83, 0xC6, 0x28]),
];
const SETTER_ON: usize = 0x0237_07d0;
const SETTER_JUMP: usize = 0x0237_08e6;

/// The game's lookup of its set story flags (`0x1400fce80`): `test ecx, ecx; je`, then the count
/// and the entries (`mov r8d, [rip+..]`, `mov rax, [rip+..]`), 12 bytes each (`lea r9,
/// [rdx+rdx*2]; mov r9d, [rax+r9*4]`).
const FLAGS_LOOKUP: usize = 0x000f_ce80;
const FLAGS_CODE: [(usize, &[u8]); 2] = [(0x000f_ce80, &[0x85, 0xC9, 0x74, 0x76]), (0x000f_ce9f, &[0x4C, 0x8D, 0x0C, 0x52, 0x46, 0x8B, 0x0C, 0x88])];
const FLAGS_COUNT_READ: usize = 0x000f_ce84;
const FLAGS_COUNT: usize = 0x09df_7a28;
const FLAGS_READ: usize = 0x000f_ce93;
const FLAGS: usize = 0x09df_7a30;

/// The script native that sets season and list (`0x143e91ed0`): `lea rdi, [lock]; call lock;
/// call 0x143e95280 (jmp setter); jmp unlock`. Its lock and the two functions are taken from it.
const NATIVE_LOCK_LEA: usize = 0x03e9_1edf;
const SCRIPT_LOCK: usize = 0x0aad_44e0;
const NATIVE_LOCK_CALL: usize = 0x03e9_1ee9;
const LOCK: usize = 0x0000_4b40;
const NATIVE_SET_CALL: usize = 0x03e9_1ef6;
const NATIVE_SET: usize = 0x03e9_5280;
const NATIVE_UNLOCK_JUMP: usize = 0x03e9_1f04;
const UNLOCK: usize = 0x04d9_dab0;

/// A story flag, and the season and list it names (VI-Patch's, in its order: the latest first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Story {
    flag: u32,
    season: u32,
    list: u32,
}

const STORY: [Story; 5] = [
    Story { flag: 0x9817_5b29, season: joaat("autumn"), list: 0xb0f3_4e0c },
    Story { flag: 0x47b0_3a5c, season: joaat("summer"), list: 0xe402_eeea },
    Story { flag: 0x35c1_167e, season: joaat("spring"), list: 0x6f9d_6d8a },
    Story { flag: 0x63f7_f2eb, season: joaat("spring"), list: 0x011c_fbc6 },
    Story { flag: 0x0161_2dbb, season: joaat("winter"), list: 0xd74c_17e3 },
];

/// How many runs of the update a list put in is watched (VI-Patch's 600), and the tries a list
/// the setter does not take gets (eight: a byte counted up by 0x20 until it carries).
const KEEP: u16 = 600;
const TRY_STEP: u8 = 0x20;

/// What was done so far: the list aimed at (0: none), the tries, the runs it is still watched,
/// and the list the weather was in when the aim was new.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Aim {
    list: u32,
    tries: u8,
    watch: u16,
    before: u32,
}

/// One run of the update, as VI-Patch's: `story`, the season the flags pick (None: no flag set);
/// `now`, the list the weather is in (None: not readable); `set`, the game's setter. Returns
/// whether the setter was called.
fn step(aim: &mut Aim, story: Option<Story>, mut now: impl FnMut() -> Option<u32>, mut set: impl FnMut(Story)) -> bool {
    let Some(story) = story else {
        aim.list = 0;
        return false;
    };
    if story.list == aim.list && aim.watch == 0 {
        return false;
    }
    let Some(current) = now() else { return false };
    if story.list == aim.list {
        aim.watch = aim.watch.wrapping_sub(1);
        if current == story.list || current != aim.before || !STORY.iter().any(|s| s.list == current) {
            return false;
        }
        aim.watch >>= 2;
        set(story);
        return true;
    }
    aim.before = current;
    let mut called = false;
    if current != story.list {
        set(story);
        called = true;
        if now() != Some(story.list) {
            let (tries, carried) = aim.tries.overflowing_add(TRY_STEP);
            aim.tries = tries;
            if carried {
                *aim = Aim { list: story.list, tries: 0, watch: 0, before: aim.before };
            }
            return true;
        }
    }
    *aim = Aim { list: story.list, tries: 0, watch: KEEP, before: aim.before };
    called
}

/// The image the places were found in (0: none, nothing is done).
static BASE: AtomicUsize = AtomicUsize::new(0);
static AIM: Mutex<Aim> = Mutex::new(Aim { list: 0, tries: 0, watch: 0, before: 0 });
/// When the weather was last logged (milliseconds since the first run).
static LOGGED: AtomicU64 = AtomicU64::new(0);
const LOG_EVERY_MS: u64 = 60_000;

/// Whether `rva .. rva + len` lies inside an image of `size` bytes.
pub(crate) fn inside(size: usize, rva: usize, len: usize) -> bool {
    rva.checked_add(len).is_some_and(|end| end <= size)
}

/// The image's bytes at `rva`, if inside it.
///
/// # Safety
/// `base .. base + size` is the mapped image.
pub(crate) unsafe fn bytes<'a>(base: usize, size: usize, rva: usize, len: usize) -> Option<&'a [u8]> {
    // SAFETY: inside the caller's image (checked first).
    inside(size, rva, len).then(|| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, len) })
}

/// Whether the image holds `want` at `rva`.
///
/// # Safety
/// As [`bytes`].
pub(crate) unsafe fn holds(base: usize, size: usize, rva: usize, want: &[u8]) -> bool {
    // SAFETY: the caller's image.
    unsafe { bytes(base, size, rva, want.len()) }.is_some_and(|b| b == want)
}

/// Whether the instruction at `rva`, `opcode` then a `rel32`, names `target`.
///
/// # Safety
/// As [`bytes`].
pub(crate) unsafe fn names(base: usize, size: usize, rva: usize, opcode: &[u8], target: usize) -> bool {
    // SAFETY: the caller's image.
    let Some(b) = (unsafe { bytes(base, size, rva, opcode.len() + 4) }) else { return false };
    let end = rva + b.len();
    let rel = i32::from_le_bytes([b[opcode.len()], b[opcode.len() + 1], b[opcode.len() + 2], b[opcode.len() + 3]]);
    b[..opcode.len()] == *opcode && inside(size, target, 1) && end.wrapping_add_signed(rel as isize) == target
}

/// [`names`] for an instruction with an immediate after the `rel32` (`cmp [rip+..], imm8`): the
/// place is counted from the end of the immediate, which must be `imm`.
///
/// # Safety
/// As [`bytes`].
pub(crate) unsafe fn names_with(base: usize, size: usize, rva: usize, opcode: &[u8], target: usize, imm: &[u8]) -> bool {
    let at = opcode.len() + 4;
    // SAFETY: the caller's image.
    let Some(b) = (unsafe { bytes(base, size, rva, at + imm.len()) }) else { return false };
    let end = rva + b.len();
    let rel = i32::from_le_bytes([b[opcode.len()], b[opcode.len() + 1], b[opcode.len() + 2], b[opcode.len() + 3]]);
    b[..opcode.len()] == *opcode && b[at..] == *imm && inside(size, target, 1) && end.wrapping_add_signed(rel as isize) == target
}

/// Whether the title's code is the one the places were found in (see the module).
///
/// # Safety
/// As [`bytes`].
unsafe fn code_found(base: usize, size: usize) -> bool {
    // SAFETY: the caller's image; every place is checked to lie inside it before it is read.
    unsafe {
        let update = holds(base, size, UPDATE, &UPDATE_PROLOGUE)
            && names_with(base, size, HELD_READ, &[0x80, 0x3D], HELD, &[0x00])
            && names_with(base, size, ASKED_READ, &[0x83, 0x3D], ASKED, &[0x00])
            && names(base, size, SEASON_READ, &[0x8B, 0x05], SEASON)
            && names(base, size, SEASONS_READ, &[0x48, 0x8B, 0x0D], SEASONS)
            && names(base, size, LIST_READ, &[0x8B, 0x15], LIST)
            && holds(base, size, WALK, &WALK_CODE)
            && names(base, size, CHANGE_CALL, &[0xE8], CHANGE)
            && names(base, size, CHANGE_READ, &[0x8B, 0x05], CHANGING)
            && holds(base, size, CHANGE_READ + 6, &[0x83, 0xF8, 0xFF])
            && names(base, size, TYPES_WRITE, &[0x89, 0x05], TYPE_TO)
            && names(base, size, TYPES_WRITE + 6, &[0x89, 0x05], TYPE_FROM);
        let setter = SETTER_CODE.iter().all(|(at, code)| holds(base, size, *at, code))
            && names(base, size, SETTER + 1, &[0x44, 0x0F, 0xB7, 0x0D], COUNT)
            && names(base, size, SETTER + 0x0e, &[0x4C, 0x8B, 0x15], SEASONS)
            && names(base, size, SETTER_JUMP, &[0xE9], SETTER_ON);
        let flags = FLAGS_CODE.iter().all(|(at, code)| holds(base, size, *at, code))
            && names(base, size, FLAGS_COUNT_READ, &[0x44, 0x8B, 0x05], FLAGS_COUNT)
            && names(base, size, FLAGS_READ, &[0x48, 0x8B, 0x05], FLAGS);
        let native = names(base, size, NATIVE_LOCK_LEA, &[0x48, 0x8D, 0x3D], SCRIPT_LOCK)
            && names(base, size, NATIVE_LOCK_CALL, &[0xE8], LOCK)
            && names(base, size, NATIVE_SET_CALL, &[0xE8], NATIVE_SET)
            && names(base, size, NATIVE_SET, &[0xE9], SETTER)
            && names(base, size, NATIVE_UNLOCK_JUMP, &[0xE9], UNLOCK);
        update && setter && flags && native
    }
}

/// A value of the title's at `rva` (a global it changes on its own thread: read whole, as it is
/// now).
///
/// # Safety
/// `base + rva` is mapped and aligned for `T` (the title's own globals, found in `install`).
pub(crate) unsafe fn read<T: Copy>(base: usize, rva: usize) -> T {
    // SAFETY: the caller's promise.
    unsafe { std::ptr::read_volatile((base + rva) as *const T) }
}

/// The season and list the weather is in now, by hash, as the update reads them (None: no
/// season, or out of its range).
///
/// # Safety
/// `base` is the image the places were found in.
unsafe fn current(base: usize) -> Option<(u32, u32, u32)> {
    // SAFETY: the title's globals and the arrays they point at, walked as the update walks them,
    // on the thread that changes them (the update's own).
    unsafe {
        let season = read::<u32>(base, SEASON);
        let count = read::<u16>(base, COUNT);
        let seasons = read::<usize>(base, SEASONS);
        if season >= u32::from(count) || seasons == 0 {
            return None;
        }
        let entry = seasons + season as usize * 0x18;
        let list = read::<u32>(base, LIST);
        let lists_count = std::ptr::read_volatile((entry + 0x10) as *const u16);
        let lists = std::ptr::read_volatile((entry + 8) as *const usize);
        if list >= u32::from(lists_count) || lists == 0 {
            return None;
        }
        let at = lists + list as usize * 0x28;
        Some((std::ptr::read_volatile(entry as *const u32), std::ptr::read_volatile(at as *const u32), std::ptr::read_volatile((at + 4) as *const u32)))
    }
}

type FlagSet = unsafe extern "system" fn(u32) -> u8;
type Setter = unsafe extern "system" fn(u32, u32);
type Lock = unsafe extern "system" fn(*mut u8);

/// The story's season now: the first flag of [`STORY`] that is set (None: none, or the game's
/// table of set flags not made yet, which VI-Patch asks first too).
///
/// # Safety
/// `base` is the image the places were found in; on the title's thread.
unsafe fn story(base: usize) -> Option<Story> {
    // SAFETY: the title's globals, found in `install`.
    if unsafe { read::<u32>(base, FLAGS_COUNT) == 0 || read::<usize>(base, FLAGS) == 0 } {
        return None;
    }
    // SAFETY: the title's lookup, a leaf reading its table (there, checked above), checked in
    // `install`.
    let set = unsafe { std::mem::transmute::<usize, FlagSet>(base + FLAGS_LOOKUP) };
    // SAFETY: as above.
    STORY.iter().copied().find(|s| unsafe { set(s.flag) } != 0)
}

/// Puts the weather into `story`'s season and list, as the script native does.
///
/// # Safety
/// As [`story`].
unsafe fn put(base: usize, story: Story) {
    // SAFETY: the lock, setter and unlock the native calls, checked in `install`, called as it
    // calls them (the lock is recursive: the update's thread may hold it already).
    unsafe {
        let lock = std::mem::transmute::<usize, Lock>(base + LOCK);
        let unlock = std::mem::transmute::<usize, Lock>(base + UNLOCK);
        let setter = std::mem::transmute::<usize, Setter>(base + SETTER);
        lock((base + SCRIPT_LOCK) as *mut u8);
        setter(story.season, story.list);
        unlock((base + SCRIPT_LOCK) as *mut u8);
    }
}

/// The switch is off: what was aimed at is forgotten, so that switched on again the fix starts
/// as VI-Patch starts. A season settled before the switch would else not be set again (nothing
/// is watched once the 600 runs are over), whatever a script or a loaded save did to the weather
/// while the switch was off.
fn forget() {
    *AIM.lock().unwrap_or_else(|e| e.into_inner()) = Aim::default();
}

/// Milliseconds since the first call.
fn millis() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// Once a minute, the weather as it is (for a run that measures it): season, list, its day,
/// the weather types, and whether the game holds it.
///
/// # Safety
/// As [`story`].
unsafe fn log_now(base: usize, on: bool) {
    let t = millis();
    let last = LOGGED.load(Ordering::Relaxed);
    if last != 0 && t.saturating_sub(last) < LOG_EVERY_MS {
        return;
    }
    LOGGED.store(t.max(1), Ordering::Relaxed);
    // SAFETY: the caller's image and thread.
    unsafe {
        let now = current(base);
        let flag = story(base).map(|s| s.flag);
        let aim = *AIM.lock().unwrap_or_else(|e| e.into_inner());
        tracing::info!(
            on,
            season = format_args!("{:#010x}", now.map_or(0, |n| n.0)),
            list = format_args!("{:#010x}", now.map_or(0, |n| n.1)),
            day = now.map_or(0, |n| n.2),
            types = format_args!("{}->{}", read::<u32>(base, TYPE_FROM), read::<u32>(base, TYPE_TO)),
            changing = read::<i32>(base, CHANGING),
            asked = read::<i32>(base, ASKED),
            held = read::<u8>(base, HELD),
            story = format_args!("{:#010x}", flag.unwrap_or(0)),
            aim = format_args!("{:#010x}", aim.list),
            watch = aim.watch,
            "weather fix: the weather now"
        );
    }
}

/// Before each run of the weather's update.
unsafe extern "C" fn updating(_regs: *mut Regs) {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    let on = view_fx::weather_fix_on();
    // SAFETY: the image the places were found in, on the update's thread.
    unsafe { log_now(base, on) };
    // MANUAL WEATHER first (`crate::weatherpick`), on the same thread: while it holds a weather
    // of the player's, or is changing to one, the story's season is not touched (held, the
    // script's asked state keeps VI-Patch's conditions from holding anyway; changing, it does
    // not, so it is asked here).
    // SAFETY: the image the places were found in, on the update's thread.
    let manual = unsafe { crate::weatherpick::before_update(base) };
    if !on {
        forget();
        return;
    }
    if manual {
        return;
    }
    // SAFETY: as above; the game's own conditions for changing the weather, VI-Patch's.
    let free = unsafe { read::<u8>(base, HELD) == 0 && read::<u32>(base, CHANGING) == u32::MAX && read::<i32>(base, ASKED) < 0 };
    // SAFETY: as above.
    let flags = unsafe { read::<u32>(base, FLAGS_COUNT) != 0 && read::<usize>(base, FLAGS) != 0 };
    if !(free && flags) {
        return;
    }
    // SAFETY: as above.
    let story = unsafe { story(base) };
    let mut aim = AIM.lock().unwrap_or_else(|e| e.into_inner());
    let was = *aim;
    // SAFETY: as above.
    let now = || unsafe { current(base) }.map(|c| c.1);
    let set = |s: Story| {
        // SAFETY: as above.
        unsafe { put(base, s) };
    };
    if step(&mut aim, story, now, set) {
        let s = story.unwrap_or(STORY[0]);
        // SAFETY: as above.
        let got = unsafe { current(base) }.map(|c| c.1);
        tracing::info!(
            flag = format_args!("{:#010x}", s.flag),
            season = format_args!("{:#010x}", s.season),
            list = format_args!("{:#010x}", s.list),
            from = format_args!("{:#010x}", aim.before),
            taken = got == Some(s.list),
            "weather fix: season set by the story"
        );
        if aim.list == s.list && aim.watch == 0 && was.list != s.list && got != Some(s.list) {
            tracing::warn!(list = format_args!("{:#010x}", s.list), "weather fix: the game did not take the season, left as it is");
        }
    }
}

/// Whether the hook is in the weather's update (MANUAL WEATHER works through it).
static HOOKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn hooked() -> bool {
    HOOKED.load(Ordering::Acquire)
}

/// Finds the places and puts the hook in (it does nothing while the switch is off).
///
/// # Safety
/// The title image is mapped at `base`, `size` bytes of it, and bound, and no title thread runs
/// yet.
pub unsafe fn install(base: usize, size: usize) {
    // SAFETY: the caller's image; each place is inside it before it is read.
    if !unsafe { code_found(base, size) } {
        view_fx::set_weather_state(State::Refused);
        tracing::warn!("weather fix skipped: the weather's update at {:#x} or what it uses differs (another build?)", PREFERRED + UPDATE);
        return;
    }
    BASE.store(base, Ordering::Release);
    // SAFETY: the caller's promise: the update's entry, its prologue checked, no title thread yet.
    match unsafe { callhook::hook_entry(base + UPDATE, &UPDATE_PROLOGUE, updating) } {
        Ok(()) => {
            HOOKED.store(true, Ordering::Release);
            view_fx::set_weather_state(State::Active);
            tracing::info!(on = view_fx::weather_fix_on(), at = format_args!("{:#x}", PREFERRED + UPDATE), "weather fix: in the weather's update");
        }
        Err(e) => {
            BASE.store(0, Ordering::Release);
            view_fx::set_weather_state(State::Refused);
            tracing::warn!(error = %e, "weather fix: the hook was not put in");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A weather of a test's: the list it is in, what the setter does (takes the list, or not).
    struct Weather {
        list: Cell<u32>,
        takes: bool,
        sets: RefCell<Vec<Story>>,
    }

    impl Weather {
        fn new(list: u32, takes: bool) -> Weather {
            Weather { list: Cell::new(list), takes, sets: RefCell::new(Vec::new()) }
        }
        fn run(&self, aim: &mut Aim, story: Option<Story>) -> bool {
            step(aim, story, || Some(self.list.get()), |s| {
                self.sets.borrow_mut().push(s);
                if self.takes {
                    self.list.set(s.list);
                }
            })
        }
    }

    /// VI-Patch's seasons by name, and each flag once; the lists not one of another's.
    #[test]
    fn the_story_names_the_seasons_vi_patch_names() {
        assert_eq!(STORY.map(|s| s.season), [0x6c51_f409, 0x91f6_d955, 0x6a4f_dbc9, 0x6a4f_dbc9, 0x3eac_282a]);
        let flags: std::collections::HashSet<u32> = STORY.iter().map(|s| s.flag).collect();
        let lists: std::collections::HashSet<u32> = STORY.iter().map(|s| s.list).collect();
        assert_eq!((flags.len(), lists.len()), (5, 5));
        assert!(STORY.iter().all(|s| s.list != 0), "0 is the aim's none");
    }

    /// A new season is set once, then kept: watched 600 runs, nothing set while the weather stays.
    #[test]
    fn a_new_season_is_set_once_and_then_watched() {
        let w = Weather::new(0x1111, true);
        let mut aim = Aim::default();
        assert!(w.run(&mut aim, Some(STORY[1])));
        assert_eq!(w.list.get(), STORY[1].list);
        assert_eq!(aim, Aim { list: STORY[1].list, tries: 0, watch: KEEP, before: 0x1111 });
        for _ in 0..KEEP {
            assert!(!w.run(&mut aim, Some(STORY[1])));
        }
        assert_eq!(aim.watch, 0);
        assert!(!w.run(&mut aim, Some(STORY[1])), "settled: nothing more");
        assert_eq!(w.sets.borrow().len(), 1);
    }

    /// Already in the list: nothing set, watched as if set.
    #[test]
    fn already_there_is_only_watched() {
        let w = Weather::new(STORY[4].list, true);
        let mut aim = Aim::default();
        assert!(!w.run(&mut aim, Some(STORY[4])));
        assert_eq!((aim.list, aim.watch), (STORY[4].list, KEEP));
        assert!(w.sets.borrow().is_empty());
    }

    /// Put back while watched only if the weather went back to the story list it was in, and the
    /// watch is shortened to a quarter; another list (a mission's) is left alone.
    #[test]
    fn going_back_while_watched_is_undone_only_to_a_story_list() {
        let w = Weather::new(STORY[4].list, true);
        let mut aim = Aim::default();
        w.run(&mut aim, Some(STORY[2]));
        assert_eq!(aim.before, STORY[4].list);
        // A list of no story: left.
        w.list.set(0x2f8a_57a0);
        assert!(!w.run(&mut aim, Some(STORY[2])));
        assert_eq!(aim.watch, KEEP - 1);
        // Back to the winter list it came from: put back, the watch shortened.
        w.list.set(STORY[4].list);
        assert!(w.run(&mut aim, Some(STORY[2])));
        assert_eq!(w.list.get(), STORY[2].list);
        assert_eq!(aim.watch, (KEEP - 2) >> 2);
        assert_eq!(w.sets.borrow().len(), 2);
    }

    /// A list the setter does not take: tried eight times, then left (settled, no more tries).
    #[test]
    fn a_list_not_taken_is_tried_eight_times() {
        let w = Weather::new(0x1111, false);
        let mut aim = Aim::default();
        for n in 1..=8u8 {
            assert!(w.run(&mut aim, Some(STORY[0])));
            assert_eq!(aim.list == STORY[0].list, n == 8, "try {n}");
        }
        assert_eq!((aim.tries, aim.watch), (0, 0));
        assert!(!w.run(&mut aim, Some(STORY[0])));
        assert_eq!(w.sets.borrow().len(), 8);
    }

    /// No flag set: the aim is forgotten and nothing is done; a later season is new again.
    #[test]
    fn no_flag_does_nothing_and_forgets_the_aim() {
        let w = Weather::new(0x1111, true);
        let mut aim = Aim::default();
        w.run(&mut aim, Some(STORY[3]));
        assert!(!w.run(&mut aim, None));
        assert_eq!(aim.list, 0);
        w.list.set(0x1111);
        assert!(w.run(&mut aim, Some(STORY[3])));
        // Not readable: nothing.
        let mut fresh = Aim::default();
        assert!(!step(&mut fresh, Some(STORY[0]), || None, |_| panic!("no set without a list")));
    }

    /// The switch off forgets the aim: a season settled before it is set again once the switch
    /// is on again, if the weather was put elsewhere meanwhile (settled, the logic leaves it).
    #[test]
    fn off_forgets_a_settled_aim_and_on_again_sets_the_season_again() {
        let w = Weather::new(STORY[4].list, true);
        let mut aim = Aim::default();
        w.run(&mut aim, Some(STORY[1]));
        for _ in 0..KEEP {
            w.run(&mut aim, Some(STORY[1]));
        }
        // Settled: a loaded save puts the weather back to winter, and it stays there.
        w.list.set(STORY[4].list);
        assert!(!w.run(&mut aim, Some(STORY[1])), "settled: left as it is");
        assert_eq!(w.list.get(), STORY[4].list);
        // The switch off: what the hook aimed at is forgotten. On again, the season is set.
        *AIM.lock().unwrap() = aim;
        forget();
        let mut aim = *AIM.lock().unwrap();
        assert_eq!(aim, Aim::default());
        assert!(w.run(&mut aim, Some(STORY[1])));
        assert_eq!(w.list.get(), STORY[1].list);
        assert_eq!(w.sets.borrow().len(), 2);
    }

    /// A rip-relative operand is read as the CPU reads it, and nothing outside the image.
    #[test]
    fn a_rip_relative_operand_is_resolved_from_the_instructions_end() {
        let mut image = [0u8; 32];
        image[4..10].copy_from_slice(&[0x8B, 0x15, 0x10, 0, 0, 0]);
        let base = image.as_ptr() as usize;
        // SAFETY: the 32 bytes of `image`.
        unsafe {
            assert!(names(base, image.len(), 4, &[0x8B, 0x15], 26));
            assert!(!names(base, image.len(), 4, &[0x8B, 0x15], 25));
            assert!(!names(base, image.len(), 30, &[0x8B, 0x15], 26));
        }
        // cmp byte [rip+0x10], 0 at 4: the place is counted from the immediate's end (11).
        let mut image = [0u8; 32];
        image[4..11].copy_from_slice(&[0x80, 0x3D, 0x10, 0, 0, 0, 0x00]);
        let base = image.as_ptr() as usize;
        // SAFETY: the 32 bytes of `image`.
        unsafe {
            assert!(names_with(base, image.len(), 4, &[0x80, 0x3D], 27, &[0x00]));
            assert!(!names_with(base, image.len(), 4, &[0x80, 0x3D], 26, &[0x00]));
            assert!(!names_with(base, image.len(), 4, &[0x80, 0x3D], 27, &[0x01]), "another immediate");
        }
    }

    /// An image that ends before this build's places is not it: nothing read outside it, nothing
    /// changed, the line says NOT ACTIVE.
    #[test]
    fn an_image_too_small_is_left_alone() {
        let image = [0xCCu8; 64];
        // SAFETY: the image is those 64 bytes, and no place this build has lies in them.
        unsafe { install(image.as_ptr() as usize, image.len()) };
        assert_eq!(view_fx::weather_state(), State::Refused);
        assert_eq!(BASE.load(Ordering::Acquire), 0);
        assert!(image.iter().all(|&b| b == 0xCC));
        view_fx::set_weather_state(State::NotInstalled);
    }
}
