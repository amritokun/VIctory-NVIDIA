//! MANUAL WEATHER (F1, GAME SETTINGS; `victory_gpu::view_fx`): "rain now, sun now" from the menu,
//! for the game, build 1.0.2.1 (RVAs from the preferred base `0x140000000`), without the game's
//! own cheat (its "cycle weather" comes only after the story and stops saving and achievements).
//! Read in the image and its decompile (2026-11-30), not tried in a run.
//!
//! How the game's scripts set the weather. One script native (`0x143e920d0`, its native hash
//! obscured in this build) takes the script lock (`0x14aad44e0`) and calls `0x143e950f0` with a
//! weather type's hash and four switches: at once, held, over time, its seconds. That looks the
//! type up (`0x141cd5210`, through the game's indirection list: `RAIN` is `AM_Rain`) and then:
//!
//! - at once and held: `0x142371e60`: from and to both that type, the script's asked state
//!   (`0x14ab461cc`) set to it. The weather's own update (`0x142370f50`) then picks no next
//!   weather while that state is set: the type stays until the state is cleared.
//! - over time (seconds not 0): `0x142370eb0`: a change to that type over the seconds
//!   (`0x14ab461b0` the type, `+4`/`+8` the time), drawn by the game's timecycle; at its end the
//!   game calls `0x142371e60` itself (the change's "hold at the end" byte, `+0x15`, is set by the
//!   native), so it is held as above.
//! - at once, not held: `0x142370c10`: the weather is put into a state of its season's list that
//!   has the type, and the game goes on from there; with no such state in the list nothing
//!   happens. So a weather "once" works only for types the season has: not offered here.
//!
//! The script native that lets go (`0x143e83470`, the same lock) calls `0x143eb8510`: with an
//! asked state set, `0x142370c10(type, 1)`: into a state of that type if the season has one, else
//! a change over 45 s to one the season picks; the asked state cleared (`0x142370e70`). That is
//! GAME DECIDES here; a change of ours still under way is ended by `0x142370e70` alone (asked
//! state and change cleared, as the game ends them).
//!
//! What is done. The menu asks (`view_fx::ask_weather`); the hook in the weather's update
//! (`crate::weatherfix`, the update's thread, where the game changes its weather) does it at the
//! update's next run, under the script lock, by those two natives' own functions, with "held"
//! always: at once, or over 10, 30 or 60 seconds. Not when a mission or script holds the weather
//! (its asked state, a change of its, or its fixed mix, `0x14ab461d0`): then nothing is done and
//! the menu says so. Each run after, ours is looked at: if the game set another weather since (a
//! mission's script, a cutscene), ours is let go as it is, nothing undone, and the menu says ENDED.
//! WEATHER FIX does nothing while ours is held or under way.
//!
//! Saved? The game's save holds the clock, the date, the season and its list, nothing of a
//! weather asked (`0x142880cb0` writes it: no asked state, no change); nor is ours written into
//! the settings file: a weather of the world, not a setting, and one held at every start would
//! surprise. Whether one held survives loading a save was not read; if the game clears it, the
//! menu says ENDED.
//!
//! Every place is checked against the bytes it was found with first; another build is left as it
//! is and the line says NOT ACTIVE.

use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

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
/// The game's index of the type held or changed to (-1: none of ours).
static OURS: AtomicI32 = AtomicI32::new(-1);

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
unsafe fn locked(base: usize, f: impl FnOnce()) {
    // SAFETY: the lock and unlock the natives call, checked in `install` (recursive).
    unsafe {
        let lock = std::mem::transmute::<usize, Lock>(base + LOCK);
        let unlock = std::mem::transmute::<usize, Lock>(base + UNLOCK);
        lock((base + SCRIPT_LOCK) as *mut u8);
        f();
        unlock((base + SCRIPT_LOCK) as *mut u8);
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

/// Whether the weather is held by someone else than us (a mission's script).
fn others_hold(a: Asking, ours: i32) -> bool {
    let theirs = |t: i32| t >= 0 && t != ours;
    theirs(a.asked) || theirs(a.changing_to) || a.mix != 0
}

/// Whether ours still stands: held as asked, or the change to it under way.
fn ours_stands(a: Asking, ours: i32) -> bool {
    ours >= 0 && a.mix == 0 && (a.asked == ours || (a.asked < 0 && a.changing_to == ours))
}

/// What the menu asked, done; and ours looked at. Returns whether a weather of ours is held or
/// under way (WEATHER FIX keeps out then).
///
/// # Safety
/// `base` is the image `crate::weatherfix` found its places in, on the weather update's thread.
pub(crate) unsafe fn before_update(base: usize) -> bool {
    if BASE.load(Ordering::Acquire) != base || base == 0 {
        return false;
    }
    // SAFETY: the title's globals, found in `install`, read on the thread that writes them.
    let now = || unsafe { Asking { asked: read::<i32>(base, ASKED), changing_to: read::<i32>(base, CHANGING_TO), mix: read::<u8>(base, MIX) } };
    let ours = OURS.load(Ordering::Relaxed);
    match view_fx::take_asked() {
        Some(None) => {
            let a = now();
            if ours_stands(a, ours) {
                // SAFETY: the game's own letting go, checked in `install`, under the lock.
                unsafe {
                    if a.asked == ours {
                        locked(base, || std::mem::transmute::<usize, Plain>(base + CLEAR)());
                    } else {
                        locked(base, || std::mem::transmute::<usize, Plain>(base + END)());
                    }
                }
                tracing::info!(type_index = ours, "manual weather: let go, the game decides");
            }
            OURS.store(-1, Ordering::Relaxed);
            view_fx::set_weather_now(None);
            view_fx::set_manual_outcome(Manual::Game);
            false
        }
        Some(Some(i)) => {
            let hash = joaat(WEATHERS[i]);
            // SAFETY: the game's type lookup, a leaf, checked in `install`.
            let index = unsafe { std::mem::transmute::<usize, Lookup>(base + LOOKUP)(hash) };
            // SAFETY: the types' count, found in `install`.
            if index >= unsafe { read::<u32>(base, TYPES_COUNT) } {
                tracing::warn!(weather = WEATHERS[i], "manual weather: the game has no such weather loaded");
                view_fx::set_manual_outcome(Manual::NotThere);
                return ours_stands(now(), ours);
            }
            let a = now();
            if others_hold(a, ours) {
                tracing::info!(weather = WEATHERS[i], asked = a.asked, changing_to = a.changing_to, mix = a.mix, "manual weather: a mission holds the weather, nothing done");
                view_fx::set_manual_outcome(Manual::Mission);
                return ours_stands(a, ours);
            }
            let seconds = view_fx::weather_change();
            // SAFETY: the native's own function, checked in `install`, with the arguments it
            // passes (held; at once, or over the seconds), under the lock.
            unsafe {
                let set = std::mem::transmute::<usize, SetWeather>(base + SET);
                let over = u8::from(seconds > 0);
                locked(base, || set(hash, 1 - over, 1, over, seconds as f32, 0, 0));
            }
            let after = now();
            let index = index as i32;
            let stands = ours_stands(after, index);
            OURS.store(if stands { index } else { -1 }, Ordering::Relaxed);
            view_fx::set_weather_now(stands.then_some(i));
            view_fx::set_manual_outcome(match (stands, after.asked == index) {
                (true, true) => Manual::Held,
                (true, false) => Manual::Changing,
                (false, _) => Manual::Ended,
            });
            tracing::info!(weather = WEATHERS[i], type_index = index, seconds, stands, "manual weather: asked");
            stands
        }
        None => {
            if ours < 0 {
                return false;
            }
            let a = now();
            if ours_stands(a, ours) {
                if a.asked == ours && view_fx::manual_outcome() == Manual::Changing {
                    view_fx::set_manual_outcome(Manual::Held);
                }
                return true;
            }
            tracing::info!(type_index = ours, asked = a.asked, changing_to = a.changing_to, mix = a.mix, "manual weather: the game set another weather, ours let go");
            OURS.store(-1, Ordering::Relaxed);
            view_fx::set_weather_now(None);
            view_fx::set_manual_outcome(Manual::Ended);
            false
        }
    }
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

    /// A mission's asked state, change or mix holds the weather; ours does not stop us.
    #[test]
    fn only_another_holder_stops_a_new_weather() {
        assert!(!others_hold(FREE, -1));
        assert!(others_hold(Asking { asked: 7, ..FREE }, -1));
        assert!(others_hold(Asking { changing_to: 7, ..FREE }, -1));
        assert!(others_hold(Asking { mix: 1, ..FREE }, -1));
        assert!(!others_hold(Asking { asked: 7, ..FREE }, 7), "ours: replaced");
        assert!(!others_hold(Asking { changing_to: 7, ..FREE }, 7));
        assert!(others_hold(Asking { asked: 3, ..FREE }, 7));
    }

    /// Ours stands while held, or changing to it with nothing asked; anything else ends it.
    #[test]
    fn ours_stands_held_or_changing_and_not_after_another() {
        assert!(ours_stands(Asking { asked: 7, ..FREE }, 7));
        assert!(ours_stands(Asking { changing_to: 7, ..FREE }, 7));
        assert!(!ours_stands(FREE, 7), "cleared by the game");
        assert!(!ours_stands(Asking { asked: 3, ..FREE }, 7), "a mission's");
        assert!(!ours_stands(Asking { asked: 3, changing_to: 7, ..FREE }, 7));
        assert!(!ours_stands(Asking { asked: 7, mix: 1, ..FREE }, 7));
        assert!(!ours_stands(Asking { asked: 7, ..FREE }, -1), "none of ours");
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
