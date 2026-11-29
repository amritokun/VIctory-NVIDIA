//! The view settings of GAME SETTINGS (F1, `victory_gpu::view_fx`) in the title's code, for
//! the game, build 1.0.2.1 (RVAs from the preferred base `0x140000000`). Both are put in at the
//! start, before any title thread runs, whatever the settings are, so the menu can change them
//! live; at their defaults they change nothing. Every place is checked against the bytes it was
//! found with first: another build is left alone, logged, and the menu says so.
//!
//! FOV: an entry hook on `grcViewport::Perspective` (`0x1451d15d0`; `rcx` the viewport, xmm1 the
//! vertical field in degrees, xmm2 the aspect, xmm3 near, the stack far: it stores them at
//! `+0x6d8`, `+0x6dc`, `+0x6d0`, `+0x6d4`, then `tan(fov/2)` at `+0x6f4`, and builds the matrix
//! from them). xmm1 is changed before the function reads it: `tan(fov/2)` times the factor
//! (Kemerd's VIctory-NVIDIA-RT method, GPL-3), for perspectives of the output's shape only
//! (`view_fx::widened`; shadow maps, cube faces, reflections are another shape). The culling
//! frustum and the next frame's reprojection come from the same viewport, so they follow. A field
//! some viewport copies from a widened one (callers pass `+0x6d8` of another viewport on) is one
//! we made, and is left as it is ([`ours`]), so nothing is widened twice.
//!
//! LENS FLARE: the title's timecycle modifiers are applied each frame in `0x140494db0`, which
//! first calls `0x140494eb0` (a fading modifier, `0x8d18d398`, and one more, `0x4b925e2c`). That
//! call (`0x140494dcb`) gets a routine before it which, with the lens flares asked off, looks up
//! `PhotoMode_LensFlaresMin` in the title's modifier table (`0x14ab468c0`, by `0x140494d20`, the
//! title's own lookup) and applies it at strength 1 (by `0x1452a9890`, as the title applies its
//! own there). The modifier's name: its hash is the one VI-Patch (PS5, the same build) uses for
//! "No lens flare"; the title's data could not be read here, so whether this build's table holds
//! it shows only at run time (logged once; the menu says MISSING then).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use victory_gpu::view_fx::{self, State};
use victory_loader::callhook::{self, Regs, Xmm};

const PREFERRED: usize = 0x1_4000_0000;
/// `grcViewport::Perspective`: `push rsi; sub rsp, 0x30`.
const PERSPECTIVE: usize = 0x051d_15d0;
const PERSPECTIVE_PROLOGUE: [u8; 5] = [0x56, 0x48, 0x83, 0xEC, 0x30];
/// What says it is that function with those arguments: `vmovaps xmm6, xmm2` (the aspect kept)
/// at `+0x11`, `vmovss [rsi+0x6d8], xmm1` (the field stored) at `+0x47`.
const PERSPECTIVE_ASPECT_KEPT: (usize, [u8; 4]) = (0x11, [0xC5, 0xF8, 0x28, 0xF2]);
const PERSPECTIVE_FOV_STORED: (usize, [u8; 8]) = (0x47, [0xC5, 0xFA, 0x11, 0x8E, 0xD8, 0x06, 0x00, 0x00]);

/// The modifiers' frame update calls the fading modifier first: `call 0x140494eb0`.
const MODIFIERS_CALL: usize = 0x0049_4dcb;
const MODIFIERS_FIRST: usize = 0x0049_4eb0;
/// The title's modifier lookup (`rcx` the table, `edx` the hash; the modifier or 0):
/// `push rsi; test edx, edx; je`.
const LOOKUP: usize = 0x0049_4d20;
const LOOKUP_PROLOGUE: [u8; 5] = [0x56, 0x85, 0xD2, 0x0F, 0x84];
/// Its apply (`rcx` the modifier, xmm1 the strength, `r8d` -1: the modifier's own):
/// `push rsi; push rdi; sub rsp, 0x38`.
const APPLY: usize = 0x052a_9890;
const APPLY_PROLOGUE: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x38];
/// The modifier table, as the title names it at `0x140494fa9` (`lea rcx, [rip+...]`, 7 bytes,
/// then `mov edx, hash`).
const TABLE: usize = 0x0ab4_68c0;
const TABLE_LEA: usize = 0x0049_4fa9;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The output's width to its height (f32 bits).
static OUTPUT_ASPECT: AtomicU32 = AtomicU32::new(0);
/// The fields we made last, so one copied on is not widened again.
static MADE: [AtomicU32; 16] = [const { AtomicU32::new(0) }; 16];
static MADE_AT: AtomicUsize = AtomicUsize::new(0);
/// Perspectives seen (to log the first shapes, for a run's log), and the shapes logged.
static CALLS: AtomicUsize = AtomicUsize::new(0);
static SHAPES: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
static MISSING_SAID: AtomicBool = AtomicBool::new(false);

/// Whether `fov` is a field this hook made (a copy of a widened viewport's).
fn ours(fov: f32) -> bool {
    let bits = fov.to_bits();
    bits != 0 && MADE.iter().any(|m| m.load(Ordering::Relaxed) == bits)
}

fn made(fov: f32) {
    let at = MADE_AT.fetch_add(1, Ordering::Relaxed) % MADE.len();
    MADE[at].store(fov.to_bits(), Ordering::Relaxed);
}

/// The first few shapes of perspective the title sets up, logged once each: which one is the
/// picture's shows in the log when the factor seems to do nothing.
fn note_shape(fov: f32, aspect: f32) {
    if CALLS.fetch_add(1, Ordering::Relaxed) > 20_000 {
        return;
    }
    let mut shapes = SHAPES.lock().unwrap_or_else(|e| e.into_inner());
    let key = (aspect * 100.0).round().to_bits();
    if shapes.len() < 12 && !shapes.contains(&key) {
        shapes.push(key);
        tracing::info!(aspect, fov, "fov hook: a perspective of this shape");
    }
}

/// Before `grcViewport::Perspective`: xmm1, the field, widened by the factor.
unsafe extern "C" fn perspective_entered(_regs: *mut Regs, xmm: *mut Xmm) {
    // SAFETY: the thunk's saved xmm0-5, restored from there after this returns.
    let x = unsafe { &mut *xmm };
    let (fov, aspect) = (x[1][0], x[2][0]);
    note_shape(fov, aspect);
    if ours(fov) {
        return;
    }
    let output = f32::from_bits(OUTPUT_ASPECT.load(Ordering::Relaxed));
    if let Some(out) = view_fx::widened(fov, aspect, view_fx::fov_factor(), output) {
        x[1][0] = out;
        made(out);
    }
}

type Lookup = unsafe extern "system" fn(*mut u8, u32) -> *mut u8;
type Apply = unsafe extern "system" fn(*mut u8, f32, i32);

/// Before the modifiers' frame update's first call: the lens flares' modifier, if asked.
unsafe extern "C" fn modifiers_updating(_regs: *mut Regs) {
    if !view_fx::lens_flare_off() {
        return;
    }
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    // SAFETY: the title's lookup and apply, whose entries `install` checked, called on the
    // title's thread where it calls them itself, with its table and the arguments it gives them.
    unsafe {
        let lookup: Lookup = std::mem::transmute::<usize, Lookup>(base + LOOKUP);
        let apply: Apply = std::mem::transmute::<usize, Apply>(base + APPLY);
        let modifier = lookup((base + TABLE) as *mut u8, view_fx::LENS_FLARES_MIN);
        if modifier.is_null() {
            if !MISSING_SAID.swap(true, Ordering::Relaxed) {
                tracing::warn!("lens flares: the title's table has no PhotoMode_LensFlaresMin (yet); nothing applied");
            }
            view_fx::set_lens_flare_state(State::Missing);
            return;
        }
        view_fx::set_lens_flare_state(State::Active);
        apply(modifier, 1.0, -1);
    }
}

/// Whether the bytes at `base + rva` are `want`.
///
/// # Safety
/// `base + rva .. + want.len()` is mapped.
unsafe fn holds(base: usize, rva: usize, want: &[u8]) -> bool {
    // SAFETY: the caller's mapped bytes.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, want.len()) == want }
}

/// Puts both hooks in. `output_aspect`: the output's width to its height (`VICTORY_NATIVE_SIZE`
/// and the like), the shape whose perspectives the factor widens.
///
/// # Safety
/// The title image is mapped at `base` and bound, and no title thread runs yet.
pub unsafe fn install(base: usize, output_aspect: f32) {
    BASE.store(base, Ordering::Release);
    OUTPUT_ASPECT.store(output_aspect.to_bits(), Ordering::Relaxed);
    let fov_at = PREFERRED + PERSPECTIVE;
    // SAFETY: inside the mapped image (the caller's promise); the entry's bytes are checked by
    // `hook_entry_xmm` too.
    let shaped = unsafe {
        holds(base, PERSPECTIVE + PERSPECTIVE_ASPECT_KEPT.0, &PERSPECTIVE_ASPECT_KEPT.1)
            && holds(base, PERSPECTIVE + PERSPECTIVE_FOV_STORED.0, &PERSPECTIVE_FOV_STORED.1)
    };
    // SAFETY: the caller's promise; the prologue is checked before anything is written.
    match shaped.then(|| unsafe { callhook::hook_entry_xmm(base + PERSPECTIVE, &PERSPECTIVE_PROLOGUE, perspective_entered) }) {
        Some(Ok(())) => {
            view_fx::set_fov_state(State::Active);
            tracing::info!(at = format_args!("{fov_at:#x}"), output_aspect, factor = view_fx::fov_factor(), "fov hook installed (grcViewport::Perspective)");
        }
        Some(Err(e)) => {
            view_fx::set_fov_state(State::Refused);
            tracing::warn!(error = %e, "fov hook skipped: grcViewport::Perspective at {fov_at:#x} differs (another build?)");
        }
        None => {
            view_fx::set_fov_state(State::Refused);
            tracing::warn!("fov hook skipped: the code at {fov_at:#x} is not grcViewport::Perspective of this build");
        }
    }

    // The table the title names, its lookup and its apply, as they were found.
    // SAFETY: inside the mapped image.
    let table_named = unsafe { std::slice::from_raw_parts((base + TABLE_LEA) as *const u8, 7) };
    let named = table_named[..3] == [0x48, 0x8D, 0x0D]
        && (TABLE_LEA + 7).wrapping_add_signed(i32::from_le_bytes([table_named[3], table_named[4], table_named[5], table_named[6]]) as isize) == TABLE;
    // SAFETY: inside the mapped image.
    let entries = unsafe { holds(base, LOOKUP, &LOOKUP_PROLOGUE) && holds(base, APPLY, &APPLY_PROLOGUE) };
    if !(named && entries) {
        view_fx::set_lens_flare_state(State::Refused);
        tracing::warn!(named, entries, "lens flare hook skipped: the title's modifier table, lookup or apply differ (another build?)");
        return;
    }
    // SAFETY: the caller's promise; `redirect_call` checks the call's target first.
    match unsafe { callhook::redirect_call(base + MODIFIERS_CALL, base + MODIFIERS_FIRST, modifiers_updating) } {
        Ok(()) => {
            view_fx::set_lens_flare_state(State::Active);
            tracing::info!(off = view_fx::lens_flare_off(), "lens flare hook installed (timecycle modifiers' frame update)");
        }
        Err(e) => {
            view_fx::set_lens_flare_state(State::Refused);
            tracing::warn!(error = %e, "lens flare hook skipped: the call at {:#x} differs", PREFERRED + MODIFIERS_CALL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_we_made_is_not_widened_again() {
        assert!(!ours(0.0));
        assert!(!ours(61.25));
        made(61.25);
        assert!(ours(61.25));
        // The ring keeps the last sixteen.
        for i in 0..16 {
            made(100.0 + i as f32);
        }
        assert!(!ours(61.25));
    }

    /// The hook's routine on saved registers of a test's: the field of the output's shape is
    /// widened, a 1:1 one and one of ours are not.
    #[test]
    fn the_routine_widens_only_the_pictures_perspective() {
        OUTPUT_ASPECT.store((16.0f32 / 9.0).to_bits(), Ordering::Relaxed);
        view_fx::set_fov(1.0);
        let mut regs = Regs { r11: 0, r10: 0, r9: 0, r8: 0, rdx: 0, rcx: 0, rax: 0, flags: 0, ret: 0 };
        let mut xmm: Xmm = [[0.0; 4]; 6];
        xmm[1][0] = 50.0;
        xmm[2][0] = 16.0 / 9.0;
        // SAFETY: our own saved registers.
        unsafe { perspective_entered(&mut regs, &mut xmm) };
        assert_eq!(xmm[1][0], 50.0, "factor 1: the game's own");
        view_fx::set_fov(1.25);
        // SAFETY: as above.
        unsafe { perspective_entered(&mut regs, &mut xmm) };
        let wide = xmm[1][0];
        assert!(wide > 50.0);
        // The widened field passed on again: left.
        // SAFETY: as above.
        unsafe { perspective_entered(&mut regs, &mut xmm) };
        assert_eq!(xmm[1][0], wide);
        xmm[1][0] = 90.0;
        xmm[2][0] = 1.0;
        // SAFETY: as above.
        unsafe { perspective_entered(&mut regs, &mut xmm) };
        assert_eq!(xmm[1][0], 90.0, "a cube face");
        view_fx::set_fov(1.0);
    }
}
