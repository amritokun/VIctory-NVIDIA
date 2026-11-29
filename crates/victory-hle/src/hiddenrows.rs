//! UNLOCK HIDDEN SETTINGS (F1, GAME SETTINGS; `victory_gpu::view_fx`): the rows of the game's own
//! settings menu that this console build hides, shown, for the game, build 1.0.2.1 (RVAs from the
//! preferred base `0x140000000`). Found in the image only (read, not tried in a run).
//!
//! How the title hides a row. Each settings row is a static descriptor in `.data`, its members
//! found by name hash through a generated accessor (`cmp [rip+member], edx; lea rax, [rip+field]`).
//! One member, the row's condition (its name hash at `0x1498cbba0`), is four bytes
//! `[feature2, want2, feature, want]`. The rows' visibility (`0x1423a36d0`, the virtual of every
//! row class made from a descriptor, 40 vtables; the rows the title makes in code have a twin,
//! `0x14239ee60`, with the record in the row itself, and none of those asks for 0x1d) asks the
//! title's feature query (`0x142243190`, through the object at
//! `0x14aad3ce0`, whose `+0xf8` forwards to it) for `feature`: unequal to `want`, the row's state
//! is 2, hidden; else its state is `want2 != query(feature2)` (0 shown, 1 shown greyed out). A
//! row without the member is shown. The query has no other caller than these two, and the title
//! works a row's state out again each time it lists a settings page (`0x14239d470`) and on each
//! walk over the listed rows, so a change of the record shows from the next listing.
//!
//! The hidden ones. 21 rows have `[0, 0, 0x1d, 1]`. Feature 0x1d has no case in the query's
//! switch (`dec eax; cmp eax, 0x35; ja`, and its jump table's entry 0x1c is that `ja`'s target),
//! nor has feature 0: both answer 0, always, in this build. So those rows are never shown. They
//! are the first-person ones VI-Patch's "Unlock hidden settings" (PS5, the same version) shows:
//! by their label hashes, Camera: field of view, in vehicles, camera auto level, head bob, in
//! ragdoll, in cover, in vehicles, hood camera, underwater; and twelve of Controller's first
//! person aim and look (look and aim sensitivity and acceleration and the like), whose labels are
//! the third-person rows' own. VI-Patch shows every row whose condition fails (its byte patch of
//! the visibility's `mov cl, 2`), the mouse ones among them; this shows only these 21.
//!
//! What is changed. Their `want` byte, 1 to 0: then `query(0x1d) == 0 == want`, and the state is
//! `0 != query(0) == 0`, shown and not greyed out. Off puts the 1 back. One byte of `.data` each,
//! no code: every place (the visibility's reads and compares, the forwarder, the query's switch,
//! its jump table, both objects' vtable slots) and every row (its condition, label and setting
//! hash) is checked against what it was found as first, inside the image; any other build is left
//! as it is and the menu says NOT ACTIVE. The rows' values are the game's own: its menu sets them
//! and the game saves them (its profile settings), as any other row's.
//!
//! Not done here: the rows' names. VI-Patch also answers the title's text lookup for the camera
//! rows' labels, the underwater row's description and the "First Person Aim and Look" heading,
//! which the PS5 text has not; that lookup was not found in this build, so those may show
//! without a name here. Nor a switch into first person (VI-Patch's view-mode controller `+0x98`):
//! nothing of it follows from this place.

use std::sync::atomic::{AtomicUsize, Ordering};

use victory_gpu::view_fx::{self, State};

const PREFERRED: usize = 0x1_4000_0000;

/// The rows' visibility (`0x1423a36d0`): the condition member's hash read (`mov edx, [rip+..]`,
/// 6 bytes), the query object read (`mov rbx, [rip+..]`, 7 bytes), and the compares, as found.
const VISIBLE: usize = 0x023a_36d0;
const COND_MEMBER: usize = 0x098c_bba0;
const COND_READ: usize = 0x023a_3700;
const QUERY_OBJECT: usize = 0x0aad_3ce0;
const OBJECT_READ: usize = 0x023a_3711;
/// `mov dl, [rdi+2]`; `call [rax+0xf8]`; `mov cl, 2; cmp [rdi+3], al; jne`; `mov dl, [rdi]`;
/// `cmp [rdi+1], al; setne cl`.
const VISIBLE_CODE: [(usize, &[u8]); 6] = [
    (0x023a_3723, &[0x8A, 0x57, 0x02]),
    (0x023a_372f, &[0xFF, 0x90, 0xF8, 0x00, 0x00, 0x00]),
    (0x023a_3735, &[0xB1, 0x02, 0x38, 0x47, 0x03, 0x75]),
    (0x023a_373c, &[0x8A, 0x17]),
    (0x023a_3747, &[0xFF, 0x90, 0xF8, 0x00, 0x00, 0x00]),
    (0x023a_374d, &[0x38, 0x47, 0x01, 0x0F, 0x95, 0xC1]),
];
/// The query object's vtable (`0x146195790`) and its `+0xf8`, which forwards to the object at
/// its `+8` (`mov rcx, [rcx+8]; mov rax, [rcx]; mov rax, [rax+0xf8]; jmp rax`); that one's vtable
/// (`0x146194cc0`, set by its constructor) and its `+0xf8`, the query.
const SLOT: usize = 0xf8;
const OUTER_VTABLE: usize = 0x0619_5790;
const FORWARD: usize = 0x0224_2380;
const FORWARD_CODE: [u8; 17] = [0x48, 0x8B, 0x49, 0x08, 0x48, 0x8B, 0x01, 0x48, 0x8B, 0x80, 0xF8, 0x00, 0x00, 0x00, 0x48, 0xFF, 0xE0];
const INNER_VTABLE: usize = 0x0619_4cc0;
const QUERY: usize = 0x0224_3190;
/// The query's switch on the feature: `movzx eax, dl; xor esi, esi; dec eax; cmp eax, 0x35;
/// ja rel32` at `+7`, the jump table named (`lea rcx, [rip+..]`) right after, and the `ja`'s
/// target: `and sil, 1; mov eax, esi` (0, `esi` cleared at the start).
const SWITCH: usize = QUERY + 7;
const SWITCH_CODE: [u8; 12] = [0x0F, 0xB6, 0xC2, 0x31, 0xF6, 0xFF, 0xC8, 0x83, 0xF8, 0x35, 0x0F, 0x87];
const TABLE_LEA: usize = SWITCH + SWITCH_CODE.len() + 4;
const TABLE: usize = 0x0674_c4bc;
const DEFAULT: usize = 0x0224_33b7;
const DEFAULT_CODE: [u8; 6] = [0x40, 0x80, 0xE6, 0x01, 0x89, 0xF0];
/// The feature the 21 rows want; its entry in the jump table (the switch takes `feature - 1`).
const FEATURE: u8 = 0x1d;
const TABLE_ENTRIES: usize = 0x36;

/// A condition record as found: no second feature, feature 0x1d wanted 1.
const HIDDEN: [u8; 4] = [0, 0, FEATURE, 1];
/// The `want` byte's place in it.
const WANT: usize = 3;

/// A hidden row: its condition record, and the label and setting hashes beside it (each by where
/// its accessor names it).
#[derive(Clone, Copy, Debug)]
struct Row {
    cond: usize,
    label: (usize, u32),
    setting: (usize, u32),
}

/// The 21, in the order they lie in `.data`: Camera's first person (field of view, in vehicles,
/// auto level, head bob, ragdoll, cover, vehicles, hood camera, underwater), then Controller's
/// first person aim and look.
#[rustfmt::skip]
const ROWS: [Row; 21] = [
    Row { cond: 0x6c57c24, label: (0x6c57c08, 0xd95ac7f9), setting: (0x6c57c20, 0xbfa7a522) },
    Row { cond: 0x6c57c48, label: (0x6c57c2c, 0x01f06877), setting: (0x6c57c44, 0x7abfd4f2) },
    Row { cond: 0x6c57c60, label: (0x6c57c4c, 0x3f5aef60), setting: (0x6c57c5c, 0x5e3215e5) },
    Row { cond: 0x6c57c84, label: (0x6c57c68, 0x56b94203), setting: (0x6c57c80, 0xd1607c2d) },
    Row { cond: 0x6c57c9c, label: (0x6c57c88, 0x79133599), setting: (0x6c57c98, 0x8f5e67c4) },
    Row { cond: 0x6c57cb4, label: (0x6c57ca0, 0xc7a6d2dd), setting: (0x6c57cb0, 0x118bcfc5) },
    Row { cond: 0x6c57ccc, label: (0x6c57cb8, 0x9a2d44bb), setting: (0x6c57cc8, 0x7026dd86) },
    Row { cond: 0x6c57ce4, label: (0x6c57cd0, 0xefd8009a), setting: (0x6c57ce0, 0x0e7c9e80) },
    Row { cond: 0x6c57cfc, label: (0x6c57ce8, 0x63704a32), setting: (0x6c57cf8, 0x21f9e64e) },
    Row { cond: 0x6c57f2c, label: (0x6c57f0c, 0x1968611c), setting: (0x6c57f28, 0x18c96356) },
    Row { cond: 0x6c57f50, label: (0x6c57f34, 0xedb6d158), setting: (0x6c57f4c, 0x8e1afc3d) },
    Row { cond: 0x6c57f74, label: (0x6c57f58, 0x90854206), setting: (0x6c57f70, 0xd8270893) },
    Row { cond: 0x6c57f98, label: (0x6c57f7c, 0xde99d04b), setting: (0x6c57f94, 0x2e589577) },
    Row { cond: 0x6c57fbc, label: (0x6c57fa0, 0x6f187992), setting: (0x6c57fb8, 0xc584550a) },
    Row { cond: 0x6c57fe0, label: (0x6c57fc4, 0x7d065de1), setting: (0x6c57fdc, 0xff58454d) },
    Row { cond: 0x6c58004, label: (0x6c57fe8, 0xde70533d), setting: (0x6c58000, 0x6b812397) },
    Row { cond: 0x6c58030, label: (0x6c5800c, 0x1ceb2258), setting: (0x6c5802c, 0x803b0bd2) },
    Row { cond: 0x6c5805c, label: (0x6c58038, 0xa3e80da6), setting: (0x6c58058, 0xa263770c) },
    Row { cond: 0x6c58088, label: (0x6c58064, 0x28d06033), setting: (0x6c58084, 0x3d80b834) },
    Row { cond: 0x6c580b4, label: (0x6c58090, 0x7ce2d397), setting: (0x6c580b0, 0xc69075c6) },
    Row { cond: 0x6c580d8, label: (0x6c580bc, 0xc9e32f3e), setting: (0x6c580d4, 0xd4bd43fd) },
];

/// The image the rows were found in (0: none, nothing is written).
static BASE: AtomicUsize = AtomicUsize::new(0);

/// The title's visibility of a row with condition `record`, its feature query answering
/// `query` (the state: 0 shown, 1 shown greyed out, 2 hidden), as `0x1423a36d0` works it out:
/// what the tests hold the change against (the title does it; nothing here calls it).
#[cfg(test)]
fn state(record: [u8; 4], query: impl Fn(u8) -> u8) -> u8 {
    if record[3] != query(record[2]) {
        return 2;
    }
    u8::from(record[1] != query(record[0]))
}

/// The `want` byte for the switch: 0 shows the rows, 1 (as found) hides them.
fn want(on: bool) -> u8 {
    if on { 0 } else { HIDDEN[WANT] }
}

/// Whether `rva .. rva + len` lies inside an image of `size` bytes.
fn inside(size: usize, rva: usize, len: usize) -> bool {
    rva.checked_add(len).is_some_and(|end| end <= size)
}

/// The image's bytes at `rva`, if inside it.
///
/// # Safety
/// `base .. base + size` is the mapped image.
unsafe fn bytes<'a>(base: usize, size: usize, rva: usize, len: usize) -> Option<&'a [u8]> {
    // SAFETY: inside the caller's image (checked first).
    inside(size, rva, len).then(|| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, len) })
}

/// Whether the image holds `want` at `rva`.
///
/// # Safety
/// As [`bytes`].
unsafe fn holds(base: usize, size: usize, rva: usize, want: &[u8]) -> bool {
    // SAFETY: the caller's image.
    unsafe { bytes(base, size, rva, want.len()) }.is_some_and(|b| b == want)
}

/// The little-endian `u32` at `rva`.
///
/// # Safety
/// As [`bytes`].
unsafe fn u32_at(base: usize, size: usize, rva: usize) -> Option<u32> {
    // SAFETY: the caller's image.
    unsafe { bytes(base, size, rva, 4) }.map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Whether the rip-relative instruction at `rva`, `opcode` then a `rel32`, names `target`.
///
/// # Safety
/// As [`bytes`].
unsafe fn names(base: usize, size: usize, rva: usize, opcode: &[u8], target: usize) -> bool {
    // SAFETY: the caller's image.
    let Some(b) = (unsafe { bytes(base, size, rva, opcode.len() + 4) }) else { return false };
    let end = rva + b.len();
    let rel = i32::from_le_bytes([b[opcode.len()], b[opcode.len() + 1], b[opcode.len() + 2], b[opcode.len() + 3]]);
    b[..opcode.len()] == *opcode && inside(size, target, 1) && end.wrapping_add_signed(rel as isize) == target
}

/// Whether the vtable at `vtable` (relocated: absolute addresses) has `function` at `slot`.
///
/// # Safety
/// As [`bytes`].
unsafe fn slot_is(base: usize, size: usize, vtable: usize, slot: usize, function: usize) -> bool {
    // SAFETY: the caller's image.
    unsafe { bytes(base, size, vtable + slot, 8) }.is_some_and(|b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8])) as usize == base + function)
}

/// Whether the title's code is the one the rows were found with (see the module): the
/// visibility, the forwarder and the query, and that feature 0x1d, like 0, is no case of it.
///
/// # Safety
/// As [`bytes`].
unsafe fn code_found(base: usize, size: usize) -> bool {
    // SAFETY: the caller's image; every place is checked to lie inside it before it is read.
    unsafe {
        let visible = names(base, size, COND_READ, &[0x8B, 0x15], COND_MEMBER)
            && names(base, size, OBJECT_READ, &[0x48, 0x8B, 0x1D], QUERY_OBJECT)
            && VISIBLE_CODE.iter().all(|(at, code)| holds(base, size, *at, code));
        let query = slot_is(base, size, OUTER_VTABLE, SLOT, FORWARD)
            && holds(base, size, FORWARD, &FORWARD_CODE)
            && slot_is(base, size, INNER_VTABLE, SLOT, QUERY)
            && holds(base, size, SWITCH, &SWITCH_CODE)
            && names(base, size, SWITCH + SWITCH_CODE.len() - 2, &[0x0F, 0x87], DEFAULT)
            && names(base, size, TABLE_LEA, &[0x48, 0x8D, 0x0D], TABLE)
            && holds(base, size, DEFAULT, &DEFAULT_CODE);
        let entry = usize::from(FEATURE - 1);
        let unhandled = entry < TABLE_ENTRIES
            && u32_at(base, size, TABLE + 4 * entry).is_some_and(|rel| TABLE.wrapping_add_signed(rel as i32 as isize) == DEFAULT);
        visible && query && unhandled
    }
}

/// Whether `row` is as it was found: hidden by feature 0x1d, or shown by us (its `want` 0), and
/// its label and setting.
///
/// # Safety
/// As [`bytes`].
unsafe fn row_found(base: usize, size: usize, row: &Row) -> bool {
    // SAFETY: the caller's image.
    unsafe {
        let record = bytes(base, size, row.cond, 4).is_some_and(|r| r[..WANT] == HIDDEN[..WANT] && (r[WANT] == want(false) || r[WANT] == want(true)));
        record && u32_at(base, size, row.label.0) == Some(row.label.1) && u32_at(base, size, row.setting.0) == Some(row.setting.1)
    }
}

/// Every row's `want` byte for `on`.
///
/// # Safety
/// `base` is the image the rows were checked in (their records lie in its writable `.data`).
unsafe fn put(base: usize, rows: &[Row], on: bool) {
    for row in rows {
        // SAFETY: the record's byte, checked by `row_found`; a single byte the title reads now
        // and then, so a store of it is whole whenever it is read.
        unsafe { std::ptr::write_volatile((base + row.cond + WANT) as *mut u8, want(on)) };
    }
}

/// Whether `rva .. rva + len` is writable memory now.
///
/// # Safety
/// `base + rva` is mapped.
unsafe fn writable(base: usize, rva: usize, len: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
    };
    // SAFETY: plain data, all zero is a valid value of it.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a query of our own process's memory into a struct of ours, of its size.
    let got = unsafe { VirtualQuery((base + rva) as *const _, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
    let end = info.BaseAddress as usize + info.RegionSize;
    got != 0 && end >= base + rva + len && info.Protect & (PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY) != 0
}

/// The switch changed in the menu: into the title, if the rows were found.
fn changed(on: bool) {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    // SAFETY: `install` found every row in this image and stored its base only then.
    unsafe { put(base, &ROWS, on) };
    tracing::info!(on, rows = ROWS.len(), "hidden settings: switched (applies when the game lists its settings again)");
}

/// Finds the rows, and shows them if asked. `size`: the image's size in memory.
///
/// # Safety
/// The title image is mapped at `base`, `size` bytes of it, and bound, and no title thread runs
/// yet.
pub unsafe fn install(base: usize, size: usize) {
    // SAFETY: the caller's image; each place is inside it before it is read.
    let (code, rows) = unsafe { (code_found(base, size), ROWS.iter().filter(|r| row_found(base, size, r)).count()) };
    // SAFETY: inside the image (the rows were found there), and mapped.
    let open = rows == ROWS.len() && ROWS.iter().all(|r| unsafe { writable(base, r.cond, 4) });
    if !(code && open) {
        view_fx::set_hidden_state(State::Refused);
        tracing::warn!(code, rows, of = ROWS.len(), "hidden settings skipped: the rows' visibility or the rows at {:#x} differ (another build?)", PREFERRED + ROWS[0].cond);
        return;
    }
    BASE.store(base, Ordering::Release);
    view_fx::on_hidden_change(changed);
    view_fx::set_hidden_state(State::Active);
    let on = view_fx::hidden_on();
    // SAFETY: every row found in this image, its record writable.
    unsafe { put(base, &ROWS, on) };
    tracing::info!(on, rows = ROWS.len(), at = format_args!("{:#x}", PREFERRED + VISIBLE), "hidden settings: rows found (their visibility)");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The query of this build: no feature the rows ask for has a case (0 for both).
    fn this_build(_feature: u8) -> u8 {
        0
    }

    /// As found the rows are hidden; with `want` 0 shown and not greyed out; a query that would
    /// answer 1 for 0x1d (a build that has the feature) shows them as found and not with ours.
    #[test]
    fn a_row_is_hidden_as_found_and_shown_with_want_zero() {
        assert_eq!(state(HIDDEN, this_build), 2);
        let mut shown = HIDDEN;
        shown[WANT] = want(true);
        assert_eq!(state(shown, this_build), 0);
        assert_eq!(want(false), HIDDEN[WANT]);
        let has = |f: u8| u8::from(f == FEATURE);
        assert_eq!(state(HIDDEN, has), 0);
        assert_eq!(state(shown, has), 2);
        // A row without a second feature but greyed by one: as the title has it.
        assert_eq!(state([5, 1, FEATURE, 0], this_build), 1);
    }

    /// The rows lie in order in `.data`, each label and setting before its condition, none on
    /// another's, and all inside the image of this build.
    #[test]
    fn the_rows_are_in_order_and_apart() {
        const IMAGE_SIZE: usize = 0x0b06_d000;
        for pair in ROWS.windows(2) {
            assert!(pair[0].cond + 4 <= pair[1].label.0.min(pair[1].setting.0), "{pair:x?}");
        }
        for r in &ROWS {
            assert!(r.label.0 < r.cond && r.setting.0 < r.cond && r.setting.0 + 4 <= r.cond, "{r:x?}");
            assert!(inside(IMAGE_SIZE, r.cond, 4));
        }
        let labels: std::collections::HashSet<u32> = ROWS.iter().map(|r| r.label.1).collect();
        assert_eq!(labels.len(), ROWS.len());
    }

    /// A record of a test's, put on and off: only its `want` byte changes, and back.
    #[test]
    fn put_changes_only_the_want_byte() {
        let mut image = vec![0xAAu8; 64];
        image[16..20].copy_from_slice(&HIDDEN);
        image[8..12].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        image[12..16].copy_from_slice(&0x9abc_def0u32.to_le_bytes());
        let rows = [Row { cond: 16, label: (8, 0x1234_5678), setting: (12, 0x9abc_def0) }];
        let base = image.as_mut_ptr() as usize;
        // SAFETY: the 64 bytes of `image`.
        unsafe {
            assert!(row_found(base, image.len(), &rows[0]));
            put(base, &rows, true);
        }
        assert_eq!(image[16..20], [0, 0, FEATURE, 0]);
        // SAFETY: as above.
        unsafe {
            assert!(row_found(base, image.len(), &rows[0]), "shown by us is still found");
            put(base, &rows, false);
        }
        assert_eq!(image[16..20], HIDDEN);
        assert!(image[..16].iter().zip([0xAAu8; 8].iter().chain(&0x1234_5678u32.to_le_bytes()).chain(&0x9abc_def0u32.to_le_bytes())).all(|(a, b)| a == b));
        image[19] = 7;
        // SAFETY: as above.
        assert!(!unsafe { row_found(base, image.len(), &rows[0]) }, "another want: not this build's");
    }

    /// A rip-relative operand is read as the CPU reads it.
    #[test]
    fn a_rip_relative_operand_is_resolved_from_the_instructions_end() {
        // mov edx, [rip+0x10] at 4: ends at 10, names 26.
        let mut image = [0u8; 32];
        image[4..10].copy_from_slice(&[0x8B, 0x15, 0x10, 0, 0, 0]);
        let base = image.as_ptr() as usize;
        // SAFETY: the 32 bytes of `image`.
        unsafe {
            assert!(names(base, image.len(), 4, &[0x8B, 0x15], 26));
            assert!(!names(base, image.len(), 4, &[0x8B, 0x15], 25));
            assert!(!names(base, image.len(), 4, &[0x8B, 0x1D], 26));
            assert!(!names(base, image.len(), 30, &[0x8B, 0x15], 26), "past the end: not read");
        }
    }

    /// An image that ends before the places of this build is not it: nothing read outside it,
    /// nothing written, the line says NOT ACTIVE.
    #[test]
    fn an_image_too_small_is_left_alone() {
        let image = [0xCCu8; 64];
        // SAFETY: the image is those 64 bytes, and no place this build has lies in them.
        unsafe { install(image.as_ptr() as usize, image.len()) };
        assert_eq!(view_fx::hidden_state(), State::Refused);
        assert_eq!(BASE.load(Ordering::Acquire), 0);
        assert!(image.iter().all(|&b| b == 0xCC));
        view_fx::set_hidden_state(State::NotInstalled);
    }
}
