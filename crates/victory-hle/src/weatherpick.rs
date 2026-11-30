//! MANUAL WEATHER (F1, GAME SETTINGS; `victory_gpu::view_fx`): "rain now, sun now" from the menu,
//! for the game, build 1.0.2.1 (RVAs from the preferred base `0x140000000`), without the game's
//! own cheat (its "cycle weather" comes only after the story and stops saving and achievements).
//! Read in the image and its decompile (2026-11-30), not tried in a run.
//!
//! How the game's scripts set the weather. One script native (`0x143e920d0`, its native hash
//! obscured in this build) takes the script lock (`0x14aad44e0`) and calls `0x143e950f0` with a
//! weather type's hash and six more arguments: at once, held, over time, its seconds (a float),
//! and two switches (below). That looks the type up (`0x141cd5210`, through the game's
//! indirection list: `RAIN` is `AM_Rain`) and then:
//!
//! - at once and held: `0x142371e60`: from and to both that type, the script's asked state
//!   (`0x14ab461cc`) set to it. The weather's own update (`0x142370f50`) then picks no next
//!   weather while that state is set: the type stays until the state is cleared.
//! - over time (seconds not 0): `0x142370eb0`: a change to that type over the seconds
//!   (`0x14ab461b0` the type, `+4`/`+8` the time), drawn by the game's timecycle (its update,
//!   `0x1405ddda0`, counts it down in `0x142371b40`); at its end the game calls `0x142371e60`
//!   itself (the change's "hold at the end" byte, `+0x15`, is set by the native), so it is held
//!   as above. What was asked before stays asked until then: a weather of ours held before is
//!   still the asked state while the change to the next one runs.
//! - at once, not held: `0x142370c10`: the weather is put into a state of its season's list that
//!   has the type, and the game goes on from there; with no such state in the list nothing
//!   happens. So a weather "once" works only for types the season has: not offered here.
//!
//! The two switches, both passed as 0 here (read in the image, 2026-11-30). The sixth argument
//! goes to `0x142371e60` (at once and held only): its bit 0 is kept in `0x14ab461ac`, which the
//! sky's update (`0x140f740a0`, where the cloud settings of the weather types are read) asks each
//! frame: set, one of its flags for the frame (`0x148420e31`) is forced to 0, until
//! `0x142371b30` or the next weather held clears it; another setter of the weather
//! (`0x144c39e40`, under the weather's own lock) passes 1. What that flag does to the picture
//! was not read; 0 is the sky drawn as without a script. The seventh, set, zeroes `0x14ab46220`
//! and `0x14ab4622c`: how wet the ground is (it rises while it rains and falls after,
//! `0x140d74bf0`; `0x144e8f280` gives it to what gets wet) and the puddles that follow it
//! (`0x140d74d60`): the ground dry at once. 0 leaves both to the weather: after rain the ground
//! dries as it does in the game. Neither is part of what is asked, changed or held, nor sent
//! anywhere: the places named here are all that read the three by address (beside them only the
//! weather's reset and one more native's function, `0x143e99cf0`, the same zeroing, write them).
//!
//! The script native that lets go (`0x143e83470`, the same lock) calls `0x143eb8510`: with an
//! asked state set, `0x142370c10(type, 1)`: into a state of that type if the season's list has
//! one, and the asked state cleared (`0x142370e70`); else a change over 45 s to a type the season
//! picks, the asked state kept until that change ends (then `0x142370c10` again, which clears
//! it). That is GAME DECIDES here; a change of ours under way with nothing asked is ended by
//! `0x142370e70` alone (asked state and change cleared, as the game ends them).
//!
//! What is done. The menu asks (`view_fx::ask_weather`); the hook in the weather's update
//! (`crate::weatherfix`, the update's thread, where the game changes its weather) does it at the
//! update's next run, under the script lock (the look at what is asked and the call both, so no
//! native sets a weather between the two), by those two natives' own functions, with "held"
//! always: at once, or over 10, 30 or 60 seconds. Not when a mission or script holds the weather
//! (its asked state, a change of its, or its fixed mix, `0x14ab461d0`): then nothing is done and
//! the menu says so. What is ours is kept as the game shows it ([`Ours`]): the type held, or the
//! change to it over what was asked when it began, or, after GAME DECIDES, the 45 s the game
//! takes to let go. Each run, ours is looked at: if the game set another weather since (a
//! mission's script, a cutscene, a change of theirs over ours), ours is forgotten as it is,
//! nothing undone, and the menu says ENDED. WEATHER FIX does nothing while ours is held, under
//! way or being let go.
//!
//! Saved? The game's save holds the clock, the date, the season and its list, nothing of a
//! weather asked (`0x142880cb0` writes it: no asked state, no change); nor is ours written into
//! the settings file: a weather of the world, not a setting, and one held at every start would
//! surprise. The weather's own reset (`0x1415ddcb0`, its mode `0x20`) clears the asked state,
//! the change and the mix; when the game runs it (a loaded save, a new game) was not read: if
//! it does, the menu says ENDED.
//!
//! Every place is checked against the bytes it was found with first; another build is left as it
//! is and the line says NOT ACTIVE.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use victory_gpu::view_fx::{self, Manual, State, WEATHERS, joaat};

use crate::weatherfix::{holds, inside, names, names_with, read};

/// The weather types' count, as the native compares a type's index with it.
const TYPES_COUNT: usize = 0x0ab4_5e80;
/// The script's asked state, the change to a type (its type), the fixed mix byte.
const ASKED: usize = 0x0ab4_61cc;
const CHANGING_TO: usize = 0x0ab4_61b0;
const MIX: usize = 0x0ab4_61d0;

/// The native that sets a weather (`0x143e920d0`): `lea rdi, [lock]; call lock; ..; call set;
/// ..; jmp unlock`.
const SET_NATIVE_LOCK_LEA: usize = 0x03e9_20df;
const SET_NATIVE_LOCK_CALL: usize = 0x03e9_20e9;
const SET_NATIVE_CALL: usize = 0x03e9_212a;
const SET_NATIVE_UNLOCK: usize = 0x03e9_2138;
const SCRIPT_LOCK: usize = 0x0aad_44e0;
const LOCK: usize = 0x0000_4b40;
const UNLOCK: usize = 0x04d9_dab0;
/// Its body (`0x143e950f0`): what it calls and reads, and where it takes its 5th to 7th
/// arguments (the seconds, a float, at `[rsp+0x70]`; the 6th at `+0x78`; the 7th at `+0x80`).
const SET: usize = 0x03e9_50f0;
const SET_CALLS: [(usize, usize); 6] = [
    (0x03e9_5104, 0x0237_0e20),
    (0x03e9_510b, LOOKUP),
    (0x03e9_5144, CHANGE),
    (0x03e9_5175, HOLD),
    (0x03e9_5182, 0x0237_1fa0),
    (0x03e9_518d, 0x0237_0c10),
];
const SET_COUNT_READ: usize = 0x03e9_5110;
const SET_ARGS: [(usize, &[u8]); 3] = [
    (0x03e9_5118, &[0xC5, 0xFA, 0x10, 0x4C, 0x24, 0x70]),
    (0x03e9_5122, &[0x40, 0x8A, 0xAC, 0x24, 0x80, 0x00, 0x00, 0x00]),
    (0x03e9_516e, &[0x0F, 0xB6, 0x54, 0x24, 0x78]),
];
/// The type lookup (`0x141cd5210`): the indirection list's count, then the types' count.
const LOOKUP: usize = 0x01cd_5210;
const LOOKUP_READS: [(usize, &[u8], usize); 2] = [(0x01cd_5210, &[0x8B, 0x05], 0x0ab4_5ed4), (0x01cd_5238, &[0x8B, 0x15], TYPES_COUNT)];
/// The change over time (`0x142370eb0`), writing the type it changes to; the hold
/// (`0x142371e60`), writing the asked state.
const CHANGE: usize = 0x0237_0eb0;
const CHANGE_WRITE: usize = 0x0237_0ecf;
const HOLD: usize = 0x0237_1e60;
const HOLD_WRITE: usize = 0x0237_1ea7;
/// The native that lets go (`0x143e83470`) and its body (`0x143eb8510`: `mov ecx, [asked]; test
/// ecx, ecx; js; mov dl, 1; jmp 0x142370c10`).
const CLEAR_NATIVE_LOCK_LEA: usize = 0x03e8_347b;
const CLEAR_NATIVE_LOCK_CALL: usize = 0x03e8_3485;
const CLEAR_NATIVE_CALL: usize = 0x03e8_348a;
const CLEAR_NATIVE_UNLOCK: usize = 0x03e8_3497;
const CLEAR: usize = 0x03eb_8510;
const CLEAR_CODE: [u8; 6] = [0x85, 0xC9, 0x78, 0x07, 0xB2, 0x01];
/// The game's end of every asking (`0x142370e70`): the asked state -1, the change ended, the mix
/// byte 0.
const END: usize = 0x0237_0e70;
const END_CODE: [u8; 16] = [0x48, 0x83, 0xEC, 0x28, 0xC5, 0xF0, 0x57, 0xC9, 0xB9, 0xFF, 0xFF, 0xFF, 0xFF, 0x41, 0xB0, 0x01];

/// The image the places were found in (0: none, nothing is done).
static BASE: AtomicUsize = AtomicUsize::new(0);

/// What of the game's asking is ours (types by the game's index). Read and written in the
/// weather update's hook alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ours {
    /// Nothing.
    Nothing,
    /// A weather asked (`pick`, its place in `WEATHERS`): `to`, held or the change to it under
    /// way; `under`, what was asked when the change began (below 0: nothing; else one of ours
    /// held before, which the game keeps asked until the change ends and it holds the new one).
    Weather { pick: usize, to: i32, under: i32 },
    /// Let go where the season's list has no state of the type: the game keeps it asked while it
    /// changes to a type it picked (`to`, 45 s), and lets go at that change's end.
    Leaving { asked: i32, to: i32 },
}

static OURS: Mutex<Ours> = Mutex::new(Ours::Nothing);

/// Whether the title's code is the one the places were found in.
///
/// # Safety
/// `base .. base + size` is the mapped image.
unsafe fn code_found(base: usize, size: usize) -> bool {
    // SAFETY: the caller's image; every place is checked to lie inside it before it is read.
    unsafe {
        let set_native = names(base, size, SET_NATIVE_LOCK_LEA, &[0x48, 0x8D, 0x3D], SCRIPT_LOCK)
            && names(base, size, SET_NATIVE_LOCK_CALL, &[0xE8], LOCK)
            && names(base, size, SET_NATIVE_CALL, &[0xE8], SET)
            && names(base, size, SET_NATIVE_UNLOCK, &[0xE9], UNLOCK);
        let set = SET_CALLS.iter().all(|(at, to)| names(base, size, *at, &[0xE8], *to))
            && names(base, size, SET_COUNT_READ, &[0x3B, 0x05], TYPES_COUNT)
            && SET_ARGS.iter().all(|(at, code)| holds(base, size, *at, code));
        let lookup = LOOKUP_READS.iter().all(|(at, op, to)| names(base, size, *at, op, *to));
        let change = names(base, size, CHANGE_WRITE, &[0x89, 0x0D], CHANGING_TO) && names(base, size, HOLD_WRITE, &[0x89, 0x3D], ASKED);
        let clear = names(base, size, CLEAR_NATIVE_LOCK_LEA, &[0x48, 0x8D, 0x35], SCRIPT_LOCK)
            && names(base, size, CLEAR_NATIVE_LOCK_CALL, &[0xE8], LOCK)
            && names(base, size, CLEAR_NATIVE_CALL, &[0xE8], CLEAR)
            && names(base, size, CLEAR_NATIVE_UNLOCK, &[0xE9], UNLOCK)
            && names(base, size, CLEAR, &[0x8B, 0x0D], ASKED)
            && holds(base, size, CLEAR + 6, &CLEAR_CODE)
            && names(base, size, CLEAR + 12, &[0xE9], 0x0237_0c10);
        let end = holds(base, size, END, &END_CODE)
            && names_with(base, size, END + 0x10, &[0xC7, 0x05], ASKED, &[0xFF, 0xFF, 0xFF, 0xFF])
            && names(base, size, END + 0x1a, &[0xE8], CHANGE)
            && names_with(base, size, END + 0x1f, &[0xC6, 0x05], MIX, &[0x00]);
        set_native && set && lookup && change && clear && end && inside(size, TYPES_COUNT, 4)
    }
}

type Lookup = unsafe extern "system" fn(u32) -> u32;
type SetWeather = unsafe extern "system" fn(u32, u8, u8, u8, f32, u8, u8);
type Plain = unsafe extern "system" fn();
type Lock = unsafe extern "system" fn(*mut u8);

/// `f` under the script lock, as the natives call theirs.
///
/// # Safety
/// `base` is the image the places were found in; on the weather update's thread.
unsafe fn locked<R>(base: usize, f: impl FnOnce() -> R) -> R {
    // SAFETY: the lock and unlock the natives call, checked in `install` (recursive).
    unsafe {
        let lock = std::mem::transmute::<usize, Lock>(base + LOCK);
        let unlock = std::mem::transmute::<usize, Lock>(base + UNLOCK);
        lock((base + SCRIPT_LOCK) as *mut u8);
        let r = f();
        unlock((base + SCRIPT_LOCK) as *mut u8);
        r
    }
}

/// What the game's weather is now, as far as asking goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asking {
    /// The script's asked state (-1: none).
    asked: i32,
    /// The type a change goes to (-1: none).
    changing_to: i32,
    /// The fixed mix byte.
    mix: u8,
}

/// Whether nothing is asked of the weather: the game decides.
fn free(a: Asking) -> bool {
    a.mix == 0 && a.asked < 0 && a.changing_to < 0
}

/// Whether the game shows what `ours` left there, nothing of it changed by another (a mission's
/// script, a cutscene): then all that is asked is ours, and a new weather may replace it.
fn stands(a: Asking, ours: Ours) -> bool {
    a.mix == 0
        && match ours {
            Ours::Nothing => false,
            Ours::Weather { to, under, .. } => (a.asked == to && a.changing_to < 0) || (a.asked == under && a.changing_to == to),
            Ours::Leaving { asked, to } => a.asked == asked && a.changing_to == to,
        }
}

/// The game's side of a step: the title's own functions, or a test's weather.
trait Game {
    /// What is asked now.
    fn now(&self) -> Asking;
    /// The game's index of the type `WEATHERS[pick]` (None: no such type loaded).
    fn index(&self, pick: usize) -> Option<i32>;
    /// The set-weather native's function for `WEATHERS[pick]`, held: at once (`seconds` 0), or
    /// over them.
    fn set(&mut self, pick: usize, seconds: u32);
    /// The let-go native's function.
    fn let_go(&mut self);
    /// The game's end of every asking.
    fn end(&mut self);
}

/// GAME DECIDES for what of ours stands in `a`. Returns what is left of ours.
fn leave(game: &mut impl Game, a: Asking) -> Ours {
    if a.asked < 0 {
        // Only the change to it, nothing asked yet: ended as the game ends one.
        game.end();
        return Ours::Nothing;
    }
    game.let_go();
    let after = game.now();
    if after.asked != a.asked {
        // The season's list has a state of the type: the weather is in it, nothing asked.
        return Ours::Nothing;
    }
    if after.changing_to >= 0 {
        // It has none: the game changes to a type it picked and lets go at that change's end.
        return Ours::Leaving { asked: after.asked, to: after.changing_to };
    }
    // Neither (the game picked no type it has): nothing may stay asked that the menu cannot let
    // go any more.
    game.end();
    Ours::Nothing
}

/// One run of the weather's update: ours looked at, then what the menu asked done (`request`:
/// None nothing, Some(None) GAME DECIDES, Some(Some(pick)) the weather `WEATHERS[pick]`, over
/// `seconds`). `said`: what the menu says now. Returns what it is to say (None: as before).
fn step(ours: &mut Ours, request: Option<Option<usize>>, seconds: u32, said: Manual, game: &mut impl Game) -> Option<Manual> {
    let mut say = None;
    let a = game.now();
    match *ours {
        Ours::Nothing => {}
        Ours::Weather { pick, to, .. } if stands(a, *ours) => {
            if a.asked == to && a.changing_to < 0 {
                // Held: what was asked under the change is gone.
                *ours = Ours::Weather { pick, to, under: -1 };
                if said == Manual::Changing {
                    say = Some(Manual::Held);
                }
            }
        }
        Ours::Leaving { .. } if stands(a, *ours) => {}
        // The change the game let go by is over and ours is asked still (the type it changed to
        // is in the season's list no more): let go again.
        Ours::Leaving { asked, .. } if a.mix == 0 && a.asked == asked && a.changing_to < 0 => *ours = leave(game, a),
        // Let go by the game, as asked.
        Ours::Leaving { .. } => *ours = Ours::Nothing,
        // The game set another weather since: ours is forgotten as it is, nothing undone.
        Ours::Weather { .. } => {
            *ours = Ours::Nothing;
            say = Some(Manual::Ended);
        }
    }
    match request {
        None => {}
        Some(None) => {
            // A weather of ours (it stands: one that did not was forgotten above): let go. One
            // on its way out already, or none of ours (a mission's is left alone): nothing to do.
            if matches!(*ours, Ours::Weather { .. }) {
                let a = game.now();
                *ours = leave(game, a);
            }
            say = Some(Manual::Game);
        }
        Some(Some(pick)) => {
            let Some(index) = game.index(pick) else { return Some(Manual::NotThere) };
            let a = game.now();
            if !(free(a) || stands(a, *ours)) {
                return Some(Manual::Mission);
            }
            game.set(pick, seconds);
            let after = game.now();
            // At once it is held. Over time the change to it is under way, and what was asked
            // before (nothing, or one of ours) stays asked until the game holds this one.
            let next = Ours::Weather { pick, to: index, under: if after.changing_to < 0 { -1 } else { after.asked } };
            if stands(after, next) {
                *ours = next;
                say = Some(if after.changing_to < 0 { Manual::Held } else { Manual::Changing });
            } else {
                // Not taken by the game: what stood before is kept if it stands still.
                if !stands(after, *ours) {
                    *ours = Ours::Nothing;
                }
                say = Some(Manual::NotThere);
            }
        }
    }
    say
}

/// The title's weather, by the functions found in `install`.
struct Title {
    base: usize,
}

impl Title {
    /// # Safety
    /// `base` is the image the places were found in; used on the weather update's thread, and
    /// for [`Game::set`], [`Game::let_go`] and [`Game::end`] under the script lock.
    unsafe fn at(base: usize) -> Title {
        Title { base }
    }
}

impl Game for Title {
    fn now(&self) -> Asking {
        // SAFETY: the title's globals, found in `install`, read on the thread that runs the
        // weather's update (`Title::at`).
        unsafe { Asking { asked: read::<i32>(self.base, ASKED).max(-1), changing_to: read::<i32>(self.base, CHANGING_TO).max(-1), mix: read::<u8>(self.base, MIX) } }
    }

    fn index(&self, pick: usize) -> Option<i32> {
        // SAFETY: the game's type lookup, a leaf, and the types' count, both checked in
        // `install` (`Title::at`).
        let (index, count) = unsafe { (std::mem::transmute::<usize, Lookup>(self.base + LOOKUP)(joaat(WEATHERS.get(pick)?)), read::<u32>(self.base, TYPES_COUNT)) };
        (index < count).then_some(index as i32)
    }

    fn set(&mut self, pick: usize, seconds: u32) {
        let over = u8::from(seconds > 0);
        // SAFETY: the native's own function, checked in `install`, with the arguments the native
        // passes (held; at once, or over the seconds; its two switches 0: see the module), under
        // the lock (`Title::at`).
        unsafe { std::mem::transmute::<usize, SetWeather>(self.base + SET)(joaat(WEATHERS[pick]), 1 - over, 1, over, seconds as f32, 0, 0) }
    }

    fn let_go(&mut self) {
        // SAFETY: the game's own letting go, checked in `install`, under the lock (`Title::at`).
        unsafe { std::mem::transmute::<usize, Plain>(self.base + CLEAR)() }
    }

    fn end(&mut self) {
        // SAFETY: the game's end of every asking, checked in `install`, under the lock
        // (`Title::at`).
        unsafe { std::mem::transmute::<usize, Plain>(self.base + END)() }
    }
}

/// What the menu asked, done; and ours looked at. Returns whether a weather of ours is held or
/// under way, or being let go (WEATHER FIX keeps out then).
///
/// # Safety
/// `base` is the image `crate::weatherfix` found its places in, on the weather update's thread.
pub(crate) unsafe fn before_update(base: usize) -> bool {
    if BASE.load(Ordering::Acquire) != base || base == 0 {
        return false;
    }
    let request = view_fx::take_asked();
    let was = *OURS.lock().unwrap_or_else(|e| e.into_inner());
    if request.is_none() && was == Ours::Nothing {
        return false;
    }
    let seconds = view_fx::weather_change();
    let said = view_fx::manual_outcome();
    let mut ours = was;
    // SAFETY: the caller's image and thread.
    let mut game = unsafe { Title::at(base) };
    let before = game.now();
    // Under the script lock when something may be done: the look at what is asked and the call
    // both, so that no native sets a weather between the two. Only looked at (a weather of ours
    // held or under way, nothing asked of us), nothing is called and the lock is left alone.
    let say = if request.is_some() || matches!(was, Ours::Leaving { .. }) {
        // SAFETY: the caller's image and thread.
        unsafe { locked(base, || step(&mut ours, request, seconds, said, &mut game)) }
    } else {
        step(&mut ours, request, seconds, said, &mut game)
    };
    let after = game.now();
    *OURS.lock().unwrap_or_else(|e| e.into_inner()) = ours;
    if request.is_some() || ours != was {
        view_fx::set_weather_now(match ours {
            Ours::Weather { pick, .. } => Some(pick),
            _ => None,
        });
        let weather = request.flatten().and_then(|pick| WEATHERS.get(pick).copied());
        tracing::info!(
            ?request,
            weather,
            seconds,
            was = ?was,
            ours = ?ours,
            said = ?say,
            before = format_args!("{}/{}/{}", before.asked, before.changing_to, before.mix),
            after = format_args!("{}/{}/{}", after.asked, after.changing_to, after.mix),
            "manual weather: asked, changing to, mix before and after"
        );
    }
    if let Some(say) = say {
        view_fx::set_manual_outcome(say);
    }
    ours != Ours::Nothing
}

/// Finds the places (the hook is `crate::weatherfix`'s, put in before).
///
/// # Safety
/// The title image is mapped at `base`, `size` bytes of it, and bound, and no title thread runs
/// yet.
pub unsafe fn install(base: usize, size: usize) {
    // SAFETY: the caller's image; each place is inside it before it is read.
    let found = unsafe { code_found(base, size) };
    if !(found && crate::weatherfix::hooked()) {
        view_fx::set_manual_state(State::Refused);
        tracing::warn!(found, hooked = crate::weatherfix::hooked(), "manual weather skipped: the game's weather natives or the update's hook are not as expected (another build?)");
        return;
    }
    BASE.store(base, Ordering::Release);
    view_fx::set_manual_state(State::Active);
    tracing::info!(weathers = WEATHERS.len(), "manual weather: the game's weather natives found");
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE: Asking = Asking { asked: -1, changing_to: -1, mix: 0 };
    /// The menu's picks used here, and the game's index a test's weather gives each (`100 +`).
    const RAIN: usize = 14;
    const SUNNY: usize = 2;
    const FOG: usize = 9;
    const fn index(pick: usize) -> i32 {
        100 + pick as i32
    }
    /// A type of a mission's, and the one a test's season picks when it has no state of a type.
    const MISSION: i32 = 7;
    const PICKED: i32 = 90;

    /// A weather of a test's, after the title's functions as read (see the module): what is
    /// asked, the change and its "hold at the end", and the types the season's list has a state
    /// of.
    struct Sky {
        a: Asking,
        hold: bool,
        listed: Vec<i32>,
        missing: Option<usize>,
        calls: Vec<&'static str>,
    }

    impl Sky {
        fn new(listed: &[i32]) -> Sky {
            Sky { a: FREE, hold: false, listed: listed.to_vec(), missing: None, calls: Vec::new() }
        }
        /// `0x142371e60`: held at once, a change ended.
        fn hold_now(&mut self, t: i32) {
            self.a.asked = t;
            self.a.changing_to = -1;
        }
        /// `0x142370eb0`: a change to `t`; what is asked stays.
        fn change(&mut self, t: i32, hold: bool) {
            self.a.changing_to = t;
            self.hold = hold;
        }
        /// `0x142370c10`: into a state of `t` if the season's list has one (nothing asked then);
        /// else, `or_change`, a change to a type the season picks.
        fn state_of(&mut self, t: i32, or_change: bool) {
            if self.listed.contains(&t) {
                self.a = FREE;
            } else if or_change {
                self.change(PICKED, false);
            }
        }
        /// The change's end (`0x142371b40`): held, or into a state of its type.
        fn change_ends(&mut self) {
            let to = self.a.changing_to;
            assert!(to >= 0, "no change under way");
            if self.hold { self.hold_now(to) } else { self.state_of(to, false) }
            self.a.changing_to = -1;
        }
        /// One run with nothing asked by the menu.
        fn run(&mut self, ours: &mut Ours, said: Manual) -> Option<Manual> {
            step(ours, None, 0, said, self)
        }
    }

    impl Game for Sky {
        fn now(&self) -> Asking {
            self.a
        }
        fn index(&self, pick: usize) -> Option<i32> {
            (self.missing != Some(pick)).then_some(index(pick))
        }
        fn set(&mut self, pick: usize, seconds: u32) {
            self.calls.push("set");
            if seconds == 0 { self.hold_now(index(pick)) } else { self.change(index(pick), true) }
        }
        fn let_go(&mut self) {
            self.calls.push("let go");
            if self.a.asked >= 0 {
                self.state_of(self.a.asked, true);
            }
        }
        fn end(&mut self) {
            self.calls.push("end");
            self.a = FREE;
        }
    }

    /// Ours stands as the game was left: held, or the change to it over what was asked before,
    /// or the game's own letting go; anything another did ends it.
    #[test]
    fn ours_stands_only_as_it_was_left() {
        let held = Ours::Weather { pick: RAIN, to: 7, under: -1 };
        assert!(stands(Asking { asked: 7, ..FREE }, held));
        assert!(stands(Asking { changing_to: 7, ..FREE }, held), "the first change to it");
        assert!(!stands(FREE, held), "cleared by the game");
        assert!(!stands(Asking { asked: 3, ..FREE }, held), "a mission's");
        assert!(!stands(Asking { asked: 3, changing_to: 7, ..FREE }, held));
        assert!(!stands(Asking { asked: 7, changing_to: 3, ..FREE }, held), "a mission's change over ours");
        assert!(!stands(Asking { asked: 7, mix: 1, ..FREE }, held));
        let over = Ours::Weather { pick: SUNNY, to: 5, under: 7 };
        assert!(stands(Asking { asked: 7, changing_to: 5, ..FREE }, over), "the one held before stays asked");
        assert!(stands(Asking { asked: 5, ..FREE }, over));
        assert!(!stands(Asking { asked: 7, ..FREE }, over));
        let leaving = Ours::Leaving { asked: 7, to: PICKED };
        assert!(stands(Asking { asked: 7, changing_to: PICKED, ..FREE }, leaving));
        assert!(!stands(Asking { asked: 7, ..FREE }, leaving));
        assert!(!stands(FREE, leaving));
        assert!(!stands(Asking { asked: 7, ..FREE }, Ours::Nothing), "none of ours");
        assert!(free(FREE) && !free(Asking { asked: 7, ..FREE }) && !free(Asking { changing_to: 7, ..FREE }) && !free(Asking { mix: 1, ..FREE }));
    }

    /// At once: held; GAME DECIDES lets it go the game's way, and nothing stays asked.
    #[test]
    fn at_once_is_held_until_game_decides() {
        let mut sky = Sky::new(&[index(RAIN)]);
        let mut ours = Ours::Nothing;
        assert_eq!(step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky), Some(Manual::Held));
        assert_eq!(ours, Ours::Weather { pick: RAIN, to: index(RAIN), under: -1 });
        assert_eq!(sky.a, Asking { asked: index(RAIN), ..FREE });
        assert_eq!(sky.run(&mut ours, Manual::Held), None);
        assert_eq!(step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky), Some(Manual::Game));
        assert_eq!((ours, sky.a), (Ours::Nothing, FREE));
        assert_eq!(sky.calls, ["set", "let go"]);
    }

    /// Over time: changing, then held when the game ends the change. GAME DECIDES during the
    /// first change, nothing asked yet, ends it as the game ends one.
    #[test]
    fn over_time_is_changing_and_then_held() {
        let mut sky = Sky::new(&[]);
        let mut ours = Ours::Nothing;
        assert_eq!(step(&mut ours, Some(Some(RAIN)), 30, Manual::Waiting, &mut sky), Some(Manual::Changing));
        assert_eq!(sky.a, Asking { changing_to: index(RAIN), ..FREE });
        assert_eq!(sky.run(&mut ours, Manual::Changing), None);
        sky.change_ends();
        assert_eq!(sky.run(&mut ours, Manual::Changing), Some(Manual::Held));
        assert_eq!(ours, Ours::Weather { pick: RAIN, to: index(RAIN), under: -1 });
        // Again, and let go before the change is over.
        let (mut sky, mut ours) = (Sky::new(&[]), Ours::Nothing);
        step(&mut ours, Some(Some(RAIN)), 30, Manual::Waiting, &mut sky);
        assert_eq!(step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky), Some(Manual::Game));
        assert_eq!((ours, sky.a), (Ours::Nothing, FREE));
        assert_eq!(sky.calls, ["set", "end"]);
    }

    /// A second weather over time while one of ours is held: the game keeps the first asked
    /// until it holds the second. Both are ours: CHANGING, not a mission's and not ENDED, and it
    /// can be replaced and let go.
    #[test]
    fn a_second_weather_over_time_is_ours_while_the_first_stays_asked() {
        let mut sky = Sky::new(&[index(FOG)]);
        let mut ours = Ours::Nothing;
        step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky);
        assert_eq!(step(&mut ours, Some(Some(SUNNY)), 30, Manual::Waiting, &mut sky), Some(Manual::Changing));
        assert_eq!(sky.a, Asking { asked: index(RAIN), changing_to: index(SUNNY), mix: 0 });
        assert_eq!(ours, Ours::Weather { pick: SUNNY, to: index(SUNNY), under: index(RAIN) });
        assert_eq!(sky.run(&mut ours, Manual::Changing), None, "it stands");
        // A third one during the change: ours to replace.
        assert_eq!(step(&mut ours, Some(Some(FOG)), 10, Manual::Waiting, &mut sky), Some(Manual::Changing));
        assert_eq!(ours, Ours::Weather { pick: FOG, to: index(FOG), under: index(RAIN) });
        sky.change_ends();
        assert_eq!(sky.run(&mut ours, Manual::Changing), Some(Manual::Held));
        assert_eq!((ours, sky.a), (Ours::Weather { pick: FOG, to: index(FOG), under: -1 }, Asking { asked: index(FOG), ..FREE }));
        assert_eq!(step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky), Some(Manual::Game));
        assert_eq!((ours, sky.a), (Ours::Nothing, FREE), "nothing stays asked");
        // Let go during a change over one held: the one asked is let go, the change with it.
        let (mut sky, mut ours) = (Sky::new(&[index(RAIN)]), Ours::Nothing);
        step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky);
        step(&mut ours, Some(Some(SUNNY)), 30, Manual::Waiting, &mut sky);
        step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky);
        assert_eq!((ours, sky.a), (Ours::Nothing, FREE));
    }

    /// GAME DECIDES where the season's list has no state of the type: the game changes to a type
    /// it picks and keeps ours asked until then. That is still ours: a weather asked meanwhile
    /// is not refused as a mission's, and when the change is over nothing is asked.
    #[test]
    fn letting_go_takes_the_games_time_where_the_season_has_no_such_state() {
        let mut sky = Sky::new(&[PICKED]);
        let mut ours = Ours::Nothing;
        step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky);
        assert_eq!(step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky), Some(Manual::Game));
        assert_eq!(sky.a, Asking { asked: index(RAIN), changing_to: PICKED, mix: 0 });
        assert_eq!(ours, Ours::Leaving { asked: index(RAIN), to: PICKED });
        assert_eq!(sky.run(&mut ours, Manual::Game), None);
        // GAME DECIDES again: on its way already, the game is not asked twice.
        assert_eq!(step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky), Some(Manual::Game));
        assert_eq!(sky.calls, ["set", "let go"]);
        // The change over: nothing asked, nothing of ours.
        sky.change_ends();
        assert_eq!(sky.run(&mut ours, Manual::Game), None);
        assert_eq!((ours, sky.a), (Ours::Nothing, FREE));
        // A weather asked while the game lets go: taken, at once or over time.
        for seconds in [0, 30] {
            let (mut sky, mut ours) = (Sky::new(&[]), Ours::Nothing);
            step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky);
            step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky);
            let said = step(&mut ours, Some(Some(SUNNY)), seconds, Manual::Waiting, &mut sky);
            assert_eq!(said, Some(if seconds == 0 { Manual::Held } else { Manual::Changing }));
            if seconds > 0 {
                assert_eq!(ours, Ours::Weather { pick: SUNNY, to: index(SUNNY), under: index(RAIN) });
                sky.change_ends();
                sky.run(&mut ours, Manual::Changing);
            }
            assert_eq!((ours, sky.a), (Ours::Weather { pick: SUNNY, to: index(SUNNY), under: -1 }, Asking { asked: index(SUNNY), ..FREE }));
        }
    }

    /// The change the game let go by is over, but its type is in the season's list no more:
    /// ours would stay asked with nothing in the menu to let it go. It is let go again.
    #[test]
    fn a_letting_go_that_did_not_end_is_done_again() {
        let mut sky = Sky::new(&[]);
        let mut ours = Ours::Nothing;
        step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky);
        step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky);
        sky.change_ends();
        assert_eq!(sky.a, Asking { asked: index(RAIN), ..FREE }, "asked still");
        assert_eq!(sky.run(&mut ours, Manual::Game), None);
        assert_eq!(ours, Ours::Leaving { asked: index(RAIN), to: PICKED });
        assert_eq!(sky.calls, ["set", "let go", "let go"]);
        sky.listed.push(PICKED);
        sky.change_ends();
        sky.run(&mut ours, Manual::Game);
        assert_eq!((ours, sky.a), (Ours::Nothing, FREE));
        // A mission's own weather during the letting go is the mission's: nothing more is done.
        let (mut sky, mut ours) = (Sky::new(&[]), Ours::Nothing);
        step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky);
        step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky);
        sky.hold_now(MISSION);
        assert_eq!(sky.run(&mut ours, Manual::Game), None);
        assert_eq!((ours, sky.a), (Ours::Nothing, Asking { asked: MISSION, ..FREE }));
        assert_eq!(sky.calls, ["set", "let go"]);
    }

    /// A mission's asked state, change or mix holds the weather: nothing is called, MISSION;
    /// GAME DECIDES does not let a mission's weather go.
    #[test]
    fn a_mission_holding_the_weather_is_left_alone() {
        for a in [Asking { asked: MISSION, ..FREE }, Asking { changing_to: MISSION, ..FREE }, Asking { mix: 1, ..FREE }, Asking { asked: MISSION, changing_to: PICKED, mix: 0 }] {
            let mut sky = Sky::new(&[]);
            sky.a = a;
            let mut ours = Ours::Nothing;
            assert_eq!(step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky), Some(Manual::Mission), "{a:?}");
            assert_eq!(step(&mut ours, Some(Some(RAIN)), 30, Manual::Waiting, &mut sky), Some(Manual::Mission), "{a:?}");
            assert_eq!(step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky), Some(Manual::Game));
            assert_eq!((ours, sky.a), (Ours::Nothing, a));
            assert!(sky.calls.is_empty(), "{:?}", sky.calls);
        }
        // A mission's weather of the very type the menu offers is the mission's too.
        let mut sky = Sky::new(&[]);
        sky.a = Asking { asked: index(RAIN), ..FREE };
        let mut ours = Ours::Nothing;
        assert_eq!(step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky), Some(Manual::Mission));
        assert!(sky.calls.is_empty());
    }

    /// A mission that sets its own weather later wins: ours is forgotten as it is (ENDED),
    /// nothing undone, and the mission's is neither replaced nor let go.
    #[test]
    fn a_missions_weather_later_ends_ours() {
        // Held at once over ours; a change of the mission's over ours; ours cleared by the game.
        let theirs: [fn(&mut Sky); 3] = [|s| s.hold_now(MISSION), |s| s.change(MISSION, true), |s| s.a = FREE];
        for (n, their) in theirs.into_iter().enumerate() {
            let mut sky = Sky::new(&[]);
            let mut ours = Ours::Nothing;
            step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky);
            their(&mut sky);
            let after = sky.a;
            assert_eq!(sky.run(&mut ours, Manual::Held), Some(Manual::Ended), "{n}");
            assert_eq!(ours, Ours::Nothing);
            assert_eq!(sky.run(&mut ours, Manual::Ended), None);
            if after != FREE {
                assert_eq!(step(&mut ours, Some(Some(SUNNY)), 0, Manual::Waiting, &mut sky), Some(Manual::Mission), "{n}");
                assert_eq!(step(&mut ours, Some(None), 0, Manual::Waiting, &mut sky), Some(Manual::Game));
            }
            assert_eq!(sky.a, after, "{n}: nothing undone");
            assert_eq!(sky.calls, ["set"], "{n}");
        }
        // Seen only when the next weather is asked: MISSION, and ours is forgotten.
        let (mut sky, mut ours) = (Sky::new(&[]), Ours::Nothing);
        step(&mut ours, Some(Some(RAIN)), 30, Manual::Waiting, &mut sky);
        sky.hold_now(MISSION);
        assert_eq!(step(&mut ours, Some(Some(SUNNY)), 0, Manual::Waiting, &mut sky), Some(Manual::Mission));
        assert_eq!((ours, sky.a), (Ours::Nothing, Asking { asked: MISSION, ..FREE }));
    }

    /// A type the game has not loaded: MISSING, nothing called, and a weather of ours stays.
    #[test]
    fn a_weather_the_game_has_not_is_missing_and_ours_stays() {
        let mut sky = Sky::new(&[]);
        sky.missing = Some(FOG);
        let mut ours = Ours::Nothing;
        assert_eq!(step(&mut ours, Some(Some(FOG)), 0, Manual::Waiting, &mut sky), Some(Manual::NotThere));
        assert_eq!((ours, sky.a), (Ours::Nothing, FREE));
        step(&mut ours, Some(Some(RAIN)), 0, Manual::Waiting, &mut sky);
        assert_eq!(step(&mut ours, Some(Some(FOG)), 30, Manual::Waiting, &mut sky), Some(Manual::NotThere));
        assert_eq!(ours, Ours::Weather { pick: RAIN, to: index(RAIN), under: -1 });
        assert_eq!(sky.calls, ["set"]);
    }

    /// An image that ends before this build's places is not it: nothing read outside it, the line
    /// says NOT ACTIVE, and asking does nothing.
    #[test]
    fn an_image_too_small_is_left_alone() {
        let image = [0xCCu8; 64];
        // SAFETY: the image is those 64 bytes, and no place this build has lies in them.
        unsafe { install(image.as_ptr() as usize, image.len()) };
        assert_eq!(view_fx::manual_state(), State::Refused);
        assert_eq!(BASE.load(Ordering::Acquire), 0);
        // SAFETY: BASE is 0: nothing is read.
        assert!(!unsafe { before_update(image.as_ptr() as usize) });
        view_fx::set_manual_state(State::NotInstalled);
    }
}
