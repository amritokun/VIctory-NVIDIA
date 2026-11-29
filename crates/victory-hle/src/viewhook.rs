//! The view settings of GAME SETTINGS (F1, `victory_gpu::view_fx`) in the title's code, for
//! the game, build 1.0.2.1 (RVAs from the preferred base `0x140000000`). Both are put in at the
//! start, before any title thread runs, whatever the settings are, so the menu can change them
//! live; at their defaults they change nothing. Every place is checked against the bytes it was
//! found with first, and none is read outside the image (a smaller one is not this build):
//! another build is left alone, logged, and the menu says so.
//!
//! FOV: an entry hook on `grcViewport::Perspective` (`0x1451d15d0`; `rcx` the viewport, xmm1 the
//! vertical field in degrees, xmm2 the aspect, xmm3 near, the stack far: it stores them at
//! `+0x6d8`, `+0x6dc`, `+0x6d0`, `+0x6d4`, then `tan(fov/2)` at `+0x6f4`, and builds the matrix
//! from them). xmm1 is changed before the function reads it: `tan(fov/2)` times the factor
//! (Kemerd's VIctory-NVIDIA-RT method, GPL-3), for perspectives of the output's shape only
//! (`view_fx::widened`; shadow maps, cube faces, reflections are another shape). The culling
//! frustum comes from the same viewport, so it follows.
//!
//! Not every call of that shape is a camera's own field, and one field the hook does not see in
//! xmm1 at all. Both are told by where the call comes from ([`origin`]; read in the image, not
//! tried in a run):
//!
//! - The frame before's field. The camera's frame goes into its viewport in `0x140874e80`, and
//!   with a frame before it (bit 3 of its `+0x8a0`: the usual case) through `0x140875af0`, which
//!   stores the frame before's field, aspect, near and far at `+0x6e8`, `+0x6ec`, `+0x6e0`,
//!   `+0x6e4` and has `Perspective` keep them; `0x144fa2370` builds a second projection from
//!   those (`+0x180`, beside the frame's at `+0x80`): the frame before's, for what the title
//!   reprojects. They are the camera's own values of that frame (the caller's `+0x880`, written
//!   from the camera's frame), not the viewport's, so with xmm1 alone changed the frame before
//!   kept the game's field while its picture had been drawn with the factor. It gets the factor
//!   there too ([`widen_last`]).
//! - Fields worked out from a viewport that has the factor already, or that are no camera's
//!   ([`LEFT`], and the mirror's through `0x140875af0`): left as they are. They are not the bits
//!   of a field we made, so [`ours`] does not know them.
//!
//! A field some other caller copies from a widened viewport is one we made, and is left as it is
//! ([`ours`]), so nothing is widened twice.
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

/// A `call rel32`.
const CALL_LEN: usize = 5;
/// The viewport's field and aspect of the frame before (see the module).
const LAST_FOV: usize = 0x6e8;
const LAST_ASPECT: usize = 0x6ec;
/// `Perspective` with the frame before's values (`0x140875af0`): `sub rsp, 0x58`, its whole
/// frame; the frame before's field stored (`vmovss [rcx+0x6e8], xmm4`) at `+0x61`; then its call
/// of `Perspective`.
const WITH_LAST: usize = 0x0087_5af0;
const WITH_LAST_PROLOGUE: [u8; 4] = [0x48, 0x83, 0xEC, 0x58];
const WITH_LAST_FRAME: usize = 0x58;
const WITH_LAST_STORED: (usize, [u8; 8]) = (0x61, [0xC5, 0xFA, 0x11, 0xA1, 0xE8, 0x06, 0x00, 0x00]);
const WITH_LAST_CALL: usize = 0x0087_5b64;
/// Its two callers: the camera's frame into its viewport (`0x140874e80`), and the mirror's view
/// (`0x141336f70`), cut out of a copy of the camera's viewport by that one's `tan(fov/2)`.
const CAMERA_CALL: usize = 0x0087_53a7;
const MIRROR_CALL: usize = 0x0133_7756;
/// Calls of `Perspective` whose field is not a camera's own, and never gets the factor: the
/// mirror's view without a frame before; a copy of a viewport with 1.3 times its field
/// (`0x140f2d140`, a wider frustum the title sets up while the camera's field is below 40
/// degrees; with the factor a second time, and that under about 0.75, it was narrower than the
/// picture); the measure of a field against the reference one of 51.28 degrees at 3840x2160
/// (`0x140770d80`: a viewport's stored field, or that reference, which widened at the start
/// only would make a factor set at the start behave unlike one set in the menu); and two that
/// pass a viewport's stored field on (`0x145b6d8f0`, `0x145ccaf80`).
const LEFT: [usize; 5] = [0x0133_779d, 0x00f2_d460, 0x0077_0e9f, 0x05b6_d969, 0x05cc_b00b];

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
/// then `mov edx, hash`), and as far as the lookup reads it (`+0x68`, `+0x88`, `+0x90`).
const TABLE: usize = 0x0ab4_68c0;
const TABLE_LEA: usize = 0x0049_4fa9;
const TABLE_READ: usize = 0x98;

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

/// Where a call of `Perspective` comes from (see the module).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// Not a camera's own field ([`LEFT`], the mirror's through `0x140875af0`): left as it is.
    Left,
    /// The camera's frame, the frame before's values in the viewport already.
    CameraWithLast,
    /// Any other call: the field gets the factor if its shape is the output's.
    Other,
}

/// Where the call of `Perspective` that `regs` were saved at comes from: by its return address,
/// and through `0x140875af0` by that function's own, above its frame.
///
/// # Safety
/// `regs` are the thunk's saved registers at the entry of `Perspective` in the image at `base`
/// (or `base` is 0), so the caller's frame lies above their `ret`.
unsafe fn origin(base: usize, regs: *const Regs) -> Origin {
    if base == 0 {
        return Origin::Other;
    }
    // SAFETY: the thunk's saved registers.
    let from = (unsafe { (*regs).ret } as usize).wrapping_sub(base);
    if LEFT.iter().any(|call| call + CALL_LEN == from) {
        return Origin::Left;
    }
    if from != WITH_LAST_CALL + CALL_LEN {
        return Origin::Other;
    }
    // SAFETY: called from `0x140875af0` (just checked), whose frame `install` checked: its own
    // return address is above those `WITH_LAST_FRAME` bytes, which begin above ours.
    let outer = unsafe { regs.cast::<u8>().add(std::mem::offset_of!(Regs, ret) + 8 + WITH_LAST_FRAME).cast::<u64>().read_unaligned() } as usize;
    match outer.wrapping_sub(base) {
        o if o == CAMERA_CALL + CALL_LEN => Origin::CameraWithLast,
        o if o == MIRROR_CALL + CALL_LEN => Origin::Left,
        _ => Origin::Other,
    }
}

/// The frame before's field in `viewport`, as `0x140875af0` has just stored it from the camera's
/// own, with the factor: what that frame was drawn with (but for the one frame after the factor
/// is changed in the menu).
///
/// # Safety
/// `viewport` is the `grcViewport` `0x140875af0` is setting up, on this thread.
unsafe fn widen_last(viewport: *mut u8, factor: f32, output: f32) {
    if viewport.is_null() {
        return;
    }
    // SAFETY: the caller's viewport, whose `+0x6e8` and `+0x6ec` the title wrote a moment ago.
    unsafe {
        let field = viewport.add(LAST_FOV).cast::<f32>();
        let (last, aspect) = (field.read_unaligned(), viewport.add(LAST_ASPECT).cast::<f32>().read_unaligned());
        if !ours(last)
            && let Some(out) = view_fx::widened(last, aspect, factor, output)
        {
            field.write_unaligned(out);
        }
    }
}

/// Before `grcViewport::Perspective`: xmm1, the field, widened by the factor.
unsafe extern "C" fn perspective_entered(regs: *mut Regs, xmm: *mut Xmm) {
    // SAFETY: the thunk's saved xmm0-5, restored from there after this returns.
    let x = unsafe { &mut *xmm };
    let (fov, aspect) = (x[1][0], x[2][0]);
    note_shape(fov, aspect);
    // SAFETY: the thunk's saved registers of this call of `Perspective`.
    let origin = unsafe { origin(BASE.load(Ordering::Acquire), regs) };
    if origin == Origin::Left {
        return;
    }
    let (factor, output) = (view_fx::fov_factor(), f32::from_bits(OUTPUT_ASPECT.load(Ordering::Relaxed)));
    if origin == Origin::CameraWithLast {
        // SAFETY: `rcx` is the viewport `0x140875af0` is setting up (it does not change `rcx`).
        unsafe { widen_last((*regs).rcx as *mut u8, factor, output) };
    }
    if ours(fov) {
        return;
    }
    if let Some(out) = view_fx::widened(fov, aspect, factor, output) {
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

/// Whether `rva .. rva + len` lies inside an image of `size` bytes.
fn inside(size: usize, rva: usize, len: usize) -> bool {
    rva.checked_add(len).is_some_and(|end| end <= size)
}

/// Whether the image holds `want` at `rva`. A place outside the image holds nothing, and is not
/// read.
///
/// # Safety
/// `base .. base + size` is the mapped image.
unsafe fn holds(base: usize, size: usize, rva: usize, want: &[u8]) -> bool {
    // SAFETY: inside the caller's image (checked first).
    inside(size, rva, want.len()) && unsafe { std::slice::from_raw_parts((base + rva) as *const u8, want.len()) == want }
}

/// Whether the image has `call target` at `site`.
///
/// # Safety
/// As [`holds`].
unsafe fn calls(base: usize, size: usize, site: usize, target: usize) -> bool {
    // SAFETY: inside the caller's image (checked first).
    inside(size, site, CALL_LEN) && inside(size, target, 1) && callhook::is_call_to(unsafe { std::slice::from_raw_parts((base + site) as *const u8, CALL_LEN) }, base + site, base + target)
}

/// Whether the image names the modifier table where the title's own lookups name it
/// (`lea rcx, [rip + ...]` at [`TABLE_LEA`], to [`TABLE`]).
///
/// # Safety
/// As [`holds`].
unsafe fn names_table(base: usize, size: usize) -> bool {
    if !(inside(size, TABLE_LEA, 7) && inside(size, TABLE, TABLE_READ)) {
        return false;
    }
    // SAFETY: inside the caller's image (checked above).
    let lea = unsafe { std::slice::from_raw_parts((base + TABLE_LEA) as *const u8, 7) };
    lea[..3] == [0x48, 0x8D, 0x0D] && (TABLE_LEA + 7).wrapping_add_signed(i32::from_le_bytes([lea[3], lea[4], lea[5], lea[6]]) as isize) == TABLE
}

/// Puts both hooks in. `size`: the image's size in memory. `output_aspect`: the output's width
/// to its height (`VICTORY_NATIVE_SIZE` and the like), the shape whose perspectives the factor
/// widens.
///
/// # Safety
/// The title image is mapped at `base`, `size` bytes of it, and bound, and no title thread runs
/// yet.
pub unsafe fn install(base: usize, size: usize, output_aspect: f32) {
    BASE.store(base, Ordering::Release);
    OUTPUT_ASPECT.store(output_aspect.to_bits(), Ordering::Relaxed);
    let fov_at = PREFERRED + PERSPECTIVE;
    // The function, and every caller the routine tells apart, as they were found.
    // SAFETY: the caller's image; each place is inside it before it is read.
    let shaped = unsafe {
        holds(base, size, PERSPECTIVE, &PERSPECTIVE_PROLOGUE)
            && holds(base, size, PERSPECTIVE + PERSPECTIVE_ASPECT_KEPT.0, &PERSPECTIVE_ASPECT_KEPT.1)
            && holds(base, size, PERSPECTIVE + PERSPECTIVE_FOV_STORED.0, &PERSPECTIVE_FOV_STORED.1)
            && holds(base, size, WITH_LAST, &WITH_LAST_PROLOGUE)
            && holds(base, size, WITH_LAST + WITH_LAST_STORED.0, &WITH_LAST_STORED.1)
            && calls(base, size, WITH_LAST_CALL, PERSPECTIVE)
            && calls(base, size, CAMERA_CALL, WITH_LAST)
            && calls(base, size, MIRROR_CALL, WITH_LAST)
            && LEFT.iter().all(|&call| calls(base, size, call, PERSPECTIVE))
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
            tracing::warn!("fov hook skipped: the code at {fov_at:#x}, or one of its callers, is not grcViewport::Perspective of this build");
        }
    }

    // The table the title names, its lookup and its apply, and the call, as they were found.
    // SAFETY: the caller's image; each place is inside it before it is read.
    let (named, entries, call) = unsafe {
        (
            names_table(base, size),
            holds(base, size, LOOKUP, &LOOKUP_PROLOGUE) && holds(base, size, APPLY, &APPLY_PROLOGUE),
            calls(base, size, MODIFIERS_CALL, MODIFIERS_FIRST),
        )
    };
    if !(named && entries && call) {
        view_fx::set_lens_flare_state(State::Refused);
        tracing::warn!(named, entries, call, "lens flare hook skipped: the title's modifier table, lookup, apply or frame update differ (another build?)");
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

    /// These tests share the routine's statics (and `view_fx`'s factor): one at a time.
    static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn alone() -> std::sync::MutexGuard<'static, ()> {
        ALONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    const WIDE: f32 = 16.0 / 9.0;
    /// An image's base for the routine to take return addresses from; nothing is read at it.
    const IMAGE: usize = 0x7ff6_1000_0000;

    /// The title's stack as it is when `Perspective` is entered: the thunk's saved registers
    /// (the return address their last), and above them the caller's frame and its own return
    /// address, as `0x140875af0` has them.
    #[repr(C)]
    struct Entered {
        regs: Regs,
        frame: [u8; WITH_LAST_FRAME],
        outer: u64,
    }

    impl Entered {
        fn from(ret: usize, outer: usize, viewport: *mut u8) -> Entered {
            Entered { regs: Regs { r11: 0, r10: 0, r9: 0, r8: 0, rdx: 0, rcx: viewport as u64, rax: 0, flags: 0, ret: ret as u64 }, frame: [0; WITH_LAST_FRAME], outer: outer as u64 }
        }
    }

    /// A viewport's bytes, the frame before's field and aspect set.
    #[repr(C, align(16))]
    struct Viewport([u8; 0x730]);

    impl Viewport {
        fn with_last(fov: f32, aspect: f32) -> Viewport {
            let mut v = Viewport([0; 0x730]);
            v.0[LAST_FOV..LAST_FOV + 4].copy_from_slice(&fov.to_le_bytes());
            v.0[LAST_ASPECT..LAST_ASPECT + 4].copy_from_slice(&aspect.to_le_bytes());
            v
        }

        fn last(&self) -> f32 {
            f32::from_le_bytes([self.0[LAST_FOV], self.0[LAST_FOV + 1], self.0[LAST_FOV + 2], self.0[LAST_FOV + 3]])
        }
    }

    /// The routine on a call from `ret` (through `0x140875af0` from `outer`) with `fov`, for a
    /// viewport whose frame before had 50 degrees: the field it leaves in xmm1, and the frame
    /// before's.
    fn entered(ret: usize, outer: usize, fov: f32) -> (f32, f32) {
        let mut viewport = Viewport::with_last(50.0, WIDE);
        let mut stack = Entered::from(ret, outer, viewport.0.as_mut_ptr());
        let mut xmm: Xmm = [[0.0; 4]; 6];
        xmm[1][0] = fov;
        xmm[2][0] = WIDE;
        // SAFETY: saved registers of a test's with the caller's frame above them, as the thunk
        // leaves them; the pointer is to the whole of it.
        unsafe { perspective_entered((&raw mut stack).cast::<Regs>(), &mut xmm) };
        (xmm[1][0], viewport.last())
    }

    #[test]
    fn a_field_we_made_is_not_widened_again() {
        let _alone = alone();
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
        let _alone = alone();
        OUTPUT_ASPECT.store(WIDE.to_bits(), Ordering::Relaxed);
        view_fx::set_fov(1.0);
        let mut regs = Regs { r11: 0, r10: 0, r9: 0, r8: 0, rdx: 0, rcx: 0, rax: 0, flags: 0, ret: 0 };
        let mut xmm: Xmm = [[0.0; 4]; 6];
        xmm[1][0] = 50.0;
        xmm[2][0] = WIDE;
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

    /// The camera's frame with a frame before it: both fields get the factor, so the frame
    /// before's projection is the one its picture was drawn with. Fields worked out from a
    /// widened viewport (the mirror's, the wider scan frustum, the reference measure, a stored
    /// field passed on) get none, whatever their bits.
    #[test]
    fn the_frame_before_gets_the_factor_and_fields_worked_out_from_a_viewport_none() {
        let _alone = alone();
        OUTPUT_ASPECT.store(WIDE.to_bits(), Ordering::Relaxed);
        BASE.store(IMAGE, Ordering::Release);
        view_fx::set_fov(1.25);
        let with_last = IMAGE + WITH_LAST_CALL + CALL_LEN;
        let wide = |fov: f32| view_fx::widened(fov, WIDE, 1.25, WIDE).unwrap();

        // The camera's: this frame's field in xmm1, the frame before's in the viewport.
        assert_eq!(entered(with_last, IMAGE + CAMERA_CALL + CALL_LEN, 52.0), (wide(52.0), wide(50.0)));
        // The mirror's through the same function: neither.
        assert_eq!(entered(with_last, IMAGE + MIRROR_CALL + CALL_LEN, 52.0), (52.0, 50.0));
        // The calls that work their field out of a viewport's: left, and nothing else touched.
        for call in LEFT {
            assert_eq!(entered(IMAGE + call + CALL_LEN, 0, 47.0), (47.0, 50.0), "{call:#x}");
        }
        // Any other call of the output's shape: its field, and no frame before.
        assert_eq!(entered(IMAGE + 0x1234, 0, 47.0), (wide(47.0), 50.0));
        // At the game's own factor nothing is written anywhere.
        view_fx::set_fov(1.0);
        assert_eq!(entered(with_last, IMAGE + CAMERA_CALL + CALL_LEN, 52.0), (52.0, 50.0));
        BASE.store(0, Ordering::Release);
    }

    /// The same through the real thunk, on code of a test's laid out as the title's is: a
    /// function with `Perspective`'s prologue, one with `0x140875af0`'s frame that stores the
    /// frame before's field and calls it, and two callers of that, one where the camera's call
    /// is. The routine finds the caller's caller above that frame: the camera's frame before
    /// gets the factor, the other caller's does not.
    #[test]
    fn the_cameras_call_is_told_from_another_through_the_same_function() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};

        let _alone = alone();
        // SAFETY: a fresh page of ours.
        let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
        assert_ne!(page, 0);
        let put = |at: usize, code: &[u8]| {
            // SAFETY: inside our writable page.
            unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), (page + at) as *mut u8, code.len()) };
        };
        let call = |at: usize, to: usize| {
            let mut c = vec![0xE8];
            c.extend(((to as i64 - (at as i64 + 5)) as i32).to_le_bytes());
            put(at, &c);
        };
        // The calls as far apart as the title's are, so one base makes both return addresses.
        let (perspective, camera_call, other_call) = (0x000, 0x100, 0x200);
        let with_last_call = camera_call + (WITH_LAST_CALL - CAMERA_CALL);
        let with_last = with_last_call - 20;
        // push rsi; sub rsp,0x30 | movaps xmm0,xmm1 | add rsp,0x30; pop rsi; ret
        put(perspective, &PERSPECTIVE_PROLOGUE);
        put(perspective + 5, &[0x0F, 0x28, 0xC1, 0x48, 0x83, 0xC4, 0x30, 0x5E, 0xC3]);
        // sub rsp,0x58 | movss [rcx+0x6e8],xmm3 | movss [rcx+0x6ec],xmm2 | call | add rsp,0x58; ret
        put(with_last, &WITH_LAST_PROLOGUE);
        put(with_last + 4, &[0xF3, 0x0F, 0x11, 0x99, 0xE8, 0x06, 0x00, 0x00, 0xF3, 0x0F, 0x11, 0x91, 0xEC, 0x06, 0x00, 0x00]);
        call(with_last_call, perspective);
        put(with_last_call + 5, &[0x48, 0x83, 0xC4, 0x58, 0xC3]);
        // sub rsp,0x28 | call | add rsp,0x28; ret
        for at in [camera_call, other_call] {
            put(at - 4, &[0x48, 0x83, 0xEC, 0x28]);
            call(at, with_last);
            put(at + 5, &[0x48, 0x83, 0xC4, 0x28, 0xC3]);
        }
        // SAFETY: our page, not running.
        unsafe { callhook::hook_entry_xmm(page + perspective, &PERSPECTIVE_PROLOGUE, perspective_entered) }.unwrap();
        // SAFETY: our code, which keeps the C convention: the viewport, this frame's field,
        // the aspect, the frame before's field; this frame's field back as `Perspective` got it.
        let entry = |at: usize| unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8, f32, f32, f32) -> f32>(page + at - 4) };
        OUTPUT_ASPECT.store(WIDE.to_bits(), Ordering::Relaxed);
        BASE.store((page + camera_call).wrapping_sub(CAMERA_CALL), Ordering::Release);
        view_fx::set_fov(1.25);
        let wide = |fov: f32| view_fx::widened(fov, WIDE, 1.25, WIDE).unwrap();

        let mut viewport = Viewport::with_last(0.0, 0.0);
        assert_eq!(entry(camera_call)(viewport.0.as_mut_ptr(), 53.0, WIDE, 51.0), wide(53.0));
        assert_eq!(viewport.last(), wide(51.0), "the camera's frame before");
        assert_eq!(entry(other_call)(viewport.0.as_mut_ptr(), 54.0, WIDE, 51.0), wide(54.0));
        assert_eq!(viewport.last(), 51.0, "another caller's is its own business");
        view_fx::set_fov(1.0);
        BASE.store(0, Ordering::Release);
    }

    /// An image that ends before the places this build has them at is not this build: nothing
    /// is read outside it, nothing is written, and both lines say NOT ACTIVE.
    #[test]
    fn an_image_too_small_is_left_alone() {
        let _alone = alone();
        assert!(inside(0x1000, 0xff8, 8) && !inside(0x1000, 0xff9, 8) && !inside(0x1000, usize::MAX, 2));
        let image = [0xCCu8; 64];
        // SAFETY: the image is those 64 bytes, and no place this build has lies in them.
        unsafe { install(image.as_ptr() as usize, image.len(), WIDE) };
        assert_eq!(view_fx::fov_state(), State::Refused);
        assert_eq!(view_fx::lens_flare_state(), State::Refused);
        view_fx::set_fov_state(State::NotInstalled);
        view_fx::set_lens_flare_state(State::NotInstalled);
        BASE.store(0, Ordering::Release);
    }
}
