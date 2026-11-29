//! The game-side half of the PC Settings > DISPLAY rows: the data patches
//! that move the video rows onto the Display tab and make the adapterIndex
//! row Window Mode's, the near-page caves that hide the Monitor row, make
//! Accept apply the graphics and video rows and register the ninth
//! (Graphics) tab, and the two patches that keep the game itself from
//! acting on adapterIndex. The Resolution, Refresh Rate, Window Mode and
//! VSync rows are the title's u32 stepper with VIctory's vtables: C1 lets
//! the widget factory build one for the two struct members, C2 swaps the
//! vtables in (and the plain Stepper template) as the u32 builder
//! finishes, and their count, get and set slots are value stubs calling
//! `victory_gpu::pc_rows`. The stepper shows its Value looked up as a text
//! key, so the stubs step through the keys of the row's value names. The
//! title's text resolver asks `victory_gpu::pc_text` first, which names the
//! rows, their values and the tab. On the native output path (`native_1440p`) the
//! settings-store stub that path needs is written here too. All of it is
//! written after the image is mapped, like `victory_loader::frame_rate::apply`,
//! before any of the title runs.
//!
//! Every site is checked against the retail build's stock bytes (length +
//! BLAKE3; no title bytes are kept here) before anything is written, and so
//! are the widget vtables the rows' are copied from; one mismatch — or no
//! near page — skips the rows with a single log line. The caves, the
//! vtables and the stubs live in one VIctory-allocated RWX page within
//! `rel32` reach of the image; the cached patched image stays
//! build-identical because no absolute address is ever baked into it.

use std::path::Path;

use victory_gpu::{pc_rows, pc_text};

/// VIctory's own settings file in its home folder: `key=value` lines,
/// `resolution=WxH` (the Resolution row's, `victory_gpu::pc_rows`) and the
/// layer's `vsync=` (`victory_gpu::display_settings`).
pub(crate) const FILE: &str = "pc-settings.txt";

/// The Resolution and Refresh Rate rows (C1, their conditions, Refresh
/// Rate's kind). Off, those two stay hidden as the console has them; the
/// Window Mode and VSync rows are VIctory's either way.
const STRUCT_ROWS: bool = true;

/// The legacy UI size the settings-store stub keeps writing (Series S's
/// value, what the native path's UI pool is sized for).
const LEGACY_UI_WIDTH: u32 = 3840;
const LEGACY_UI_HEIGHT: u32 = 2160;

// The title's places (RVAs, game_scarlett_master.exe 1.0.2.1).
/// adapterIndex's apply-time setter in `0x22434A0`: `mov ecx, [rsi+0x1F4]`
/// before `call 0x5EA7450` (the adapter global's low dword).
const ADAPTER_SETTER: u32 = 0x0224_34d6;
/// `0x1E0FB30`'s copy of the packed adapterIndex|outputIndex qword into
/// the device settings (`mov rax, [rcx+0x1F4]`, stored at DS+0x170).
const ADAPTER_COPY: u32 = 0x01e0_fb3c;
/// outputIndex's attribute Get (`0x3E33230`), its tail: `cmovz rax, rcx;
/// ret; int3`, the flags from `cmp [rtflag typeId], edx`.
const MONITOR_GET_TAIL: u32 = 0x03e3_326f;
/// The cond attribute's typeId global, which a Get answers with its row's
/// cond instance (resolutionFullscreen's Get does, `0x3E33110`).
const COND_TYPE_ID: u32 = 0x098c_bba0;
/// Accept (`0x23A66D0`): the load of the settings service before its
/// SetSettings call (19 bytes, four instructions), and the call itself.
const ACCEPT_SITE: u32 = 0x023a_6e90;
const ACCEPT_CALL: u32 = 0x023a_6ea3;
/// The settings holder (`qword_14AAD3CE0`), whose `+8` is the service.
const SETTINGS_HOLDER: u32 = 0x0aad_3ce0;
/// The settings collection copy (`0x1D70750`, every settings store goes
/// through it): its last store of the video block and the `vzeroupper`
/// after it (11 bytes), and the call that follows (its `rcx`/`rdx` set).
const SETTINGS_STORE_SITE: u32 = 0x01d7_0b98;
const SETTINGS_STORE_NEXT: u32 = 0x01d7_0ba3;
/// The tab registration (`0x23A5590`), its tail after the Account tab's
/// conditional registration (`nop; add rsp, 0x58`, then `pop rdi; pop rsi;
/// ret`), and the function that adds one tab.
const TAB_SITE: u32 = 0x023a_5703;
const ADD_TAB: u32 = 0x023a_5790;
/// The video group's tab (joaat_cs "Graphics", never registered on the
/// console), and adapterIndex's label and description attributes.
const VIDEO_TAB: u32 = 0x06c5_a364;
const WINDOW_MODE_LABEL: u32 = 0x06c5_a254;
const WINDOW_MODE_DESC: u32 = 0x06c5_a25c;
/// resolutionFullscreen's and refreshRate's cond instances, and
/// refreshRate's kind.
const RESOLUTION_COND: u32 = 0x06c5_a2b4;
const REFRESH_COND: u32 = 0x06c5_a294;
const REFRESH_KIND: u32 = 0x06c5_a28c;
/// The widget factory's (`0x23A1050`) jump table, indexed by the parser
/// type minus 5 (`lea rax, [table]; movsxd rcx, [rax+rcx*4]; add rcx, rax;
/// jmp rcx`: its entries are i32 offsets from the table itself), and its
/// entry for type 12 (struct), stock the factory's NULL return.
const FACTORY_TABLE: u32 = 0x0674_d3ac;
const FACTORY_STRUCT_ENTRY: u32 = 0x0674_d3c8;
/// The factory's u32 (type 6) widget builder, and its return of `rdi` (0
/// on the type-12 path: no widget).
const U32_BUILDER: u32 = 0x023a_1686;
const FACTORY_RETURN: u32 = 0x023a_31c2;
/// The u32 builder's exit (`jmp` to the factory's return, `rdi` the
/// finished widget); only the u32 builder leaves this way.
const BUILDER_EXIT: u32 = 0x023a_1745;
/// The widget ctor (`0x23A3230`, every widget class's), its tail after the
/// call that reads the member's attributes into the widget (`0x23A4E10`:
/// the label key into `+0x1C`, the description key into `+0x20`): `mov
/// rax, rsi; add rsp, 0x20; pop rsi; ret`, `rsi` the widget.
const WIDGET_CTOR_TAIL: u32 = 0x023a_3289;
/// The u32 widget's vtables: its main one, and right after it the one at
/// `widget+0x60`.
const WIDGET_VTABLES: u32 = 0x061c_ad60;
/// The u32 widget's helpers the stubs call as its own get and set do: the
/// enabled/state binds (widget, context), the property binder (field,
/// value, context, property: stores the field and announces the change
/// when it differs) and the member's change notify (the member).
const WIDGET_STATE: u32 = 0x023a_3870;
const BIND: u32 = 0x023a_38e0;
const NOTIFY: u32 = 0x023a_3420;
/// The u32 widget's fields, as its class (`0x2381A80`) declares them to
/// the UI: Value, Minimum, Maximum, Step, Index and RangeSize. The Stepper
/// item shows Value as a text key and `Index + 1 / RangeSize + 1` beside
/// it, and steps Value by Step between Minimum and Maximum.
const VALUE_FIELD: u8 = 0x68;
const MIN_FIELD: u8 = 0x6c;
const MAX_FIELD: u8 = 0x70;
const STEP_FIELD: u8 = 0x74;
const INDEX_FIELD: u8 = 0x78;
const RANGE_FIELD: u8 = 0x7c;
/// The properties the get stub binds: Value, Index and RangeSize.
const VALUE: u32 = 0xf4e5_3011;
const INDEX: u32 = 0x3dbc_f2f4;
const RANGE_SIZE: u32 = 0x3790_f4f2;
/// The Stepper template (joaat_cs "Stepper"), the one plain u32 steppers
/// get; C2 clears its param, so no conversion stands between Value and the
/// text it shows.
const STEPPER: u32 = 0xe870_16bd;

// Cave offsets inside the page.
const C1: usize = 0x000; // widget factory's type-12 name gate
const C4: usize = 0x040; // outputIndex Get tail: the Monitor row hidden
const HIDDEN: usize = 0x060; // the always-hidden cond instance C4 answers
const ACCEPT: usize = 0x080; // Accept applies the graphics and video rows
const SETTINGS: usize = 0x0e0; // settings-store stub (native output path)
const TAB: usize = 0x120; // ninth (Graphics) tab registration
const C2: usize = 0x160; // u32 builder exit: the rows' vtables and template
const TEXT: usize = 0x1c0; // text resolver entry: VIctory's text first
const STUB_COUNT: usize = 0x200; // the rows' count slot
const STUB_GET: usize = 0x270; // their get slot
const STUB_SET: usize = 0x340; // their set slot
const VTABLES: usize = 0x390; // their vtables: the u32 widget's, with the stubs
const LABELS: usize = 0x400; // widget ctor tail: keys for the rows without a label
const LABEL_TABLE: usize = 0x460; // its table: member name hash, label key, description key
/// One entry of [`LABEL_TABLE`], three dwords; a zero name hash ends it.
const LABEL_ENTRY: usize = 12;
const PAGE_USED: usize = LABEL_TABLE + (pc_text::LABELS.len() + 1) * LABEL_ENTRY;
const _: () = assert!(VTABLES + VT_SLOTS * 8 <= LABELS, "the rows' vtables run into the labels cave");
const PAGE_LEN: usize = 0x1000;

/// A cond instance `[b0, b1, b2, b3]` (the visibility eval `0x23A36D0`)
/// hides its row unless `query(b2) == b3`, and disables it unless
/// `query(b0) == b1`. The query (`0x2243190`) answers 1 for 1 and 0 for 0
/// whatever else holds, so this one shows its row, enabled...
const SHOWN_COND: [u8; 4] = [0x00, 0x00, 0x00, 0x00];
/// ... and this one never does. The title has no such instance of its own
/// to point at: this one lives in the page.
const HIDDEN_COND: [u8; 4] = [0x00, 0x00, 0x00, 0x01];

/// One patch site: its RVA, and the stock length and BLAKE3 checked before
/// anything is written.
struct Stock {
    rva: u32,
    len: usize,
    hash: &'static str,
}

/// The rows' sites, as the retail build has them; the unit test gated on
/// `VICTORY_DISPLAY_PROFILE_TEST_IMAGE` re-checks every hash here.
const ROWS: &[Stock] = &[
    Stock { rva: ADAPTER_SETTER, len: 6, hash: "7343c6bafeebbcadeb43f544119bd10bb08682ecd0ccb3897c6787337feb1ace" },
    Stock { rva: ADAPTER_COPY, len: 7, hash: "53ac74fabb2f2f6173e730a1063300763d83474b8143b6415a8694699a888590" },
    Stock { rva: MONITOR_GET_TAIL, len: 6, hash: "49ca6d7bd70e72478fc188817509a32b1129a35429eff109fde01adf0153f969" },
    Stock { rva: ACCEPT_SITE, len: 19, hash: "d41644dc1dbd9893c6ce734035b22585b16ca04cbf19845e4ba3efcd2bcbfbba" },
    Stock { rva: TAB_SITE, len: 5, hash: "78e9aa857f5b24c85338482043dc070076c7e399bc30a8129be88f1825ea669c" },
    Stock { rva: VIDEO_TAB, len: 4, hash: "d01d70e328a7b2faa5c7cea1d7f52f0ff6f52f9bcddf44606ab623b30d4eee09" },
    Stock { rva: WINDOW_MODE_LABEL, len: 4, hash: "f6637ce0b5e92c292ab749b0ab6d3d73cf7a61e3e4a1b85e7368460ebc48235b" },
    Stock { rva: WINDOW_MODE_DESC, len: 4, hash: "d41e0fd8920cc4cf367b08df85c0aec10aed3dc0e5cc07ce7b474c52915f8230" },
    Stock { rva: BUILDER_EXIT, len: 5, hash: "413090130a3576dd0d7686ecfa0d3cde1a04dc2328154cb06276d736e86ebb0b" },
    Stock { rva: WIDGET_CTOR_TAIL, len: 9, hash: "e04be83d35ccc460435e5ce851d7ad9a5f5568d6126f95c37f4d41fcc67a0c59" },
    Stock {
        rva: pc_text::TEXT_SITE_RVA,
        len: pc_text::TEXT_SITE_STOCK.len(),
        hash: "183c2e9371bdb2479ec808a3091bdc67e0d41f3d7299f28b4d4df551ded062f5",
    },
];

/// The Resolution and Refresh Rate rows' sites ([`STRUCT_ROWS`]).
const STRUCT_ROW_SITES: &[Stock] = &[
    Stock { rva: RESOLUTION_COND, len: 4, hash: "8c3d9f23c28a387079938003f2903e4f1928ddeb88bfccf065008a8b5141715f" },
    Stock { rva: REFRESH_COND, len: 4, hash: "cabb163ea8b383114bab0450f2ea4bdf6f97d50dc22e57b50903db81e30bce47" },
    Stock { rva: REFRESH_KIND, len: 1, hash: "7219aa1099ced7445c5bf949990ff7d9f6b71a94b8ec02b3eb61fb175a66ba25" },
    Stock { rva: FACTORY_STRUCT_ENTRY, len: 4, hash: "be579dc00b490acbd789d0f1fae9574e2cad1b69c0959eb54e59002c012c0502" },
];

/// The settings copy's last store and `vzeroupper`.
const SETTINGS_STORE: Stock =
    Stock { rva: SETTINGS_STORE_SITE, len: 11, hash: "9d8829e6720f7624fd7004b8905ccfd6e1d9c6610ec186100f8350e091344038" };

/// The u32 widget's vtable slots: the main table's 10, then the `+0x60`
/// table's 2, as the image lays them out.
const MAIN_SLOTS: usize = 10;
const VT_SLOTS: usize = MAIN_SLOTS + 2;
/// The slots the stubs take: main 7 (count: the range and the value),
/// main 9 (get: the binds) and the `+0x60` table's 1 (set).
const COUNT_SLOT: usize = 7;
const GET_SLOT: usize = 9;
const SET_SLOT: usize = MAIN_SLOTS + 1;

/// The u32 widget's vtables as the retail image has them, at its preferred
/// base ([`stock_vtables`] moves the mapped slots back there).
const VTABLES_STOCK: Stock =
    Stock { rva: WIDGET_VTABLES, len: VT_SLOTS * 8, hash: "1b1b657dab60458959b97bcc6e0559697a9802283549e49fd7862d5c6544c37e" };
/// The base the retail image's pointers are written for.
const PREFERRED_BASE: u64 = 0x1_4000_0000;

/// The VIctory functions the page's code calls, by absolute address.
#[derive(Clone, Copy, Debug)]
struct Host {
    /// `victory_gpu::pc_rows`' row functions.
    row_count: usize,
    row_get: usize,
    row_set: usize,
    row_text: usize,
    /// `victory_gpu::pc_text::victory_text`.
    text: usize,
}

impl Host {
    /// This process's.
    fn victory() -> Host {
        Host {
            row_count: pc_rows::victory_row_count as *const () as usize,
            row_get: pc_rows::victory_row_get as *const () as usize,
            row_set: pc_rows::victory_row_set as *const () as usize,
            row_text: pc_rows::victory_row_text as *const () as usize,
            text: pc_text::victory_text as *const () as usize,
        }
    }
}

/// What the rows' part of the page needs besides the image's addresses.
#[derive(Clone, Copy, Debug)]
struct Rows {
    /// [`STRUCT_ROWS`].
    struct_rows: bool,
    host: Host,
    /// The u32 widget's vtable slots as mapped ([`stock_vtables`]).
    vtables: [u64; VT_SLOTS],
}

/// What [`apply`] writes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Parts {
    /// The Settings > DISPLAY rows.
    pub(crate) rows: bool,
    /// The native output path's size, which its settings-store stub keeps
    /// in resFS. None on the stock output path, whose settings copy is left
    /// as it is: the stub's legacy UI values would overflow the stock UI
    /// pool (`int3` at `0x56A2AFD`).
    pub(crate) native_output: Option<(u32, u32)>,
}

/// The resolution chosen in the game's Settings > DISPLAY rows
/// (`resolution=WxH` in `file`, which the Resolution row keeps with
/// `victory_gpu::display_settings::save_value`), when it is one the rows
/// offer (`victory_gpu::display_settings::modes`); read before the image is
/// prepared. None when absent; a size the rows do not offer (a hand edit,
/// another monitor) is ignored with a line saying so.
pub(crate) fn saved_resolution(file: &Path) -> Option<(u32, u32)> {
    use victory_gpu::display_settings::{modes, parse_size, saved_value};
    let text = saved_value(file, "resolution")?;
    let size = parse_size(&text).filter(|size| modes().contains(size));
    if size.is_none() {
        println!("display        resolution={text} in {} is not one the Settings rows offer: ignored", file.display());
    }
    size
}

/// `w | h << 32` as the stub's qword.
fn pair(w: u32, h: u32) -> [u8; 8] {
    (u64::from(h) << 32 | u64::from(w)).to_le_bytes()
}

/// The rel32 from the end of an instruction at `next` to `to`, when it
/// reaches.
fn rel32(next: usize, to: usize) -> Option<[u8; 4]> {
    Some(i32::try_from(to as i64 - next as i64).ok()?.to_le_bytes())
}

/// `jmp rel32` bytes from `at` to `to`, when it reaches.
fn jmp(at: usize, to: usize) -> Option<[u8; 5]> {
    let [a, b, c, d] = rel32(at + 5, to)?;
    Some([0xe9, a, b, c, d])
}

/// `call rel32` bytes from `at` to `to`, when it reaches.
fn call(at: usize, to: usize) -> Option<[u8; 5]> {
    let [a, b, c, d] = rel32(at + 5, to)?;
    Some([0xe8, a, b, c, d])
}

/// Points the two-byte forward `jcc`/`jmp` at `code[at]` at `code[to]`.
fn short(code: &mut [u8], at: usize, to: usize) {
    code[at + 1] = u8::try_from(to - (at + 2)).ok().filter(|rel| *rel < 0x80).expect("short jump out of reach");
}

/// A `jmp rel32` site patch of `len` bytes: the jump plus NOPs.
fn jump_patch(site_va: usize, target: usize, len: usize) -> Vec<u8> {
    let mut patch = vec![0x90; len];
    patch[..5].copy_from_slice(&jmp(site_va, target).expect("site out of rel32 reach"));
    patch
}

/// One RWX page within `rel32` reach of `at`: the same search
/// `console_insn::near` does (private to the loader), at page granularity.
/// Every place the caves reach is within 0xB06D000 of the image base, the
/// page within 0x7000_0000 of it: all of them stay in `rel32` reach.
#[cfg(windows)]
fn near(at: usize) -> Option<usize> {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
    let at = at & !0xffff;
    (0x10_0000..0x7000_0000)
        .step_by(0x10_0000)
        .flat_map(|d| [at.checked_sub(d), at.checked_add(d)])
        .flatten()
        .find_map(|place| {
            // SAFETY: reserves free memory at that address or fails.
            let got = unsafe { VirtualAlloc(place as *const _, PAGE_LEN, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
            (got != 0).then_some(got)
        })
}

/// Writes `bytes` at `at` inside the mapped image: make it writable,
/// copy, restore the protection, flush the instruction cache.
#[cfg(windows)]
fn write_site(at: usize, bytes: &[u8]) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut old = 0;
    // SAFETY: `at` is inside the mapped image and its stock bytes were
    // verified first; the page is made writable for the copy and put
    // back, and nothing of the title runs yet.
    unsafe {
        if VirtualProtect(at as *const _, bytes.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        VirtualProtect(at as *const _, bytes.len(), old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, bytes.len());
    }
    true
}

/// C1: the widget factory's type-12 jump-table target. Only the two struct
/// members that get rows (resolutionFullscreen, refreshRate) go to the u32
/// widget builder; every other type-12 node still returns NULL —
/// uiResolution is one, and so is a struct node with no member at all
/// (`[rsi]` NULL: `0x50559F0` reports type 12 for it). `[rsi]` is the
/// parMember object, whose data record `[+8]` holds the name hash at
/// `+0x18`. Clobbers `rax` only; `rsi` (the factory arg) and `rdi` (0, the
/// NULL result) are as both targets expect.
fn cave_c1(image_base: usize, cave: usize) -> Vec<u8> {
    let mut c = vec![
        0x48, 0x8b, 0x06, // mov rax, [rsi]        ; parMember
        0x48, 0x85, 0xc0, // test rax, rax
    ];
    let jz = c.len();
    c.extend([0x74, 0x00]); // jz .null
    c.extend([
        0x48, 0x8b, 0x40, 0x08, // mov rax, [rax+8]   ; its data record
        0x8b, 0x40, 0x18, // mov eax, [rax+0x18]       ; name hash
        0x3d, // cmp eax, resolutionFullscreen
    ]);
    c.extend(pc_rows::RESOLUTION.to_le_bytes());
    let je = c.len();
    c.extend([0x74, 0x00, 0x3d]); // je .build; cmp eax, refreshRate
    c.extend(pc_rows::REFRESH_RATE.to_le_bytes());
    let jne = c.len();
    c.extend([0x75, 0x00]); // jne .null
    let build = c.len();
    c.extend(jmp(cave + build, image_base + U32_BUILDER as usize).expect("cave out of rel32 reach"));
    let null = c.len();
    c.extend(jmp(cave + null, image_base + FACTORY_RETURN as usize).expect("cave out of rel32 reach"));
    short(&mut c, jz, null);
    short(&mut c, je, build);
    short(&mut c, jne, null);
    c
}

/// C4: the outputIndex Get tail (`cmovz rax, rcx; ret` replaced, the flags
/// still those of the site's `cmp`). Asked for the cond typeId, which the
/// stock Get does not know (`rax` is 0 then), it answers the always-hidden
/// cond instance at `hidden`, so the Monitor row never shows; everything
/// else is answered as before.
fn cave_c4(image_base: usize, cave: usize, hidden: usize) -> Vec<u8> {
    let mut c = vec![
        0x48, 0x0f, 0x44, 0xc1, // cmovz rax, rcx  (the rtflag answer)
        0x48, 0x85, 0xc0, // test rax, rax
    ];
    let jnz = c.len();
    c.extend([0x75, 0x00]); // jnz .ret
    c.extend([0x39, 0x15]); // cmp [rip+condTypeId], edx
    c.extend(rel32(cave + c.len() + 4, image_base + COND_TYPE_ID as usize).expect("cave out of rel32 reach"));
    let jne = c.len();
    c.extend([0x75, 0x00]); // jne .ret  (rax is 0: no such attribute)
    c.extend([0x48, 0x8d, 0x05]); // lea rax, [rip+hidden]
    c.extend(rel32(cave + c.len() + 4, hidden).expect("cave out of rel32 reach"));
    let ret = c.len();
    c.push(0xc3); // ret
    short(&mut c, jnz, ret);
    short(&mut c, jne, ret);
    c
}

/// ACCEPT: makes Accept apply the graphics, advanced graphics and video
/// rows. Accept builds the object it hands to SetSettings (`newobj`, at
/// `rsp+0x20`) from the current settings (`rbx`, GetCurrent()) and copies
/// only the Display-tab fields from the menu's working copy (`ctrl+0x10`,
/// `rsi` = ctrl), so every other edit was dropped. This copies the working
/// copy's whole obj +0x450..0x667 (536 bytes: the graphics, advanced
/// graphics and video sub-settings, plain data with the same sub-struct
/// vtables) over newobj's — `r14` is newobj + 0x668 here — then puts back
/// what the rows must not change from the current settings: the legacy UI
/// flag and UI size (+0x638..+0x643) and resolutionFullscreen (+0x654), the
/// session's output size (the native path's stub keeps it in every store;
/// the stock path's is the title's own), so Accept never hands SetSettings
/// another output size. Then the four instructions the detour displaced
/// (the service's load, re-aimed from here) and back to the call. `rsi` is
/// kept (used after the call); `rdi` and `rcx` are dead or reloaded.
fn cave_accept(image_base: usize, cave: usize) -> Vec<u8> {
    let mut c = vec![
        0x56, // push rsi
        0x48, 0x8d, 0xb6, 0x60, 0x04, 0x00, 0x00, // lea rsi, [rsi+0x460]  ; working copy + 0x450
        0x49, 0x8d, 0xbe, 0xe8, 0xfd, 0xff, 0xff, // lea rdi, [r14-0x218]  ; newobj + 0x450
        0xb9, 0x18, 0x02, 0x00, 0x00, // mov ecx, 0x218
        0xf3, 0xa4, // rep movsb
        0x5e, // pop rsi
        0x48, 0x8b, 0x83, 0x38, 0x06, 0x00, 0x00, // mov rax, [rbx+0x638]  ; legacy UI flag, UI width
        0x49, 0x89, 0x46, 0xd0, // mov [r14-0x30], rax                     ; newobj + 0x638
        0x8b, 0x83, 0x40, 0x06, 0x00, 0x00, // mov eax, [rbx+0x640]        ; UI height
        0x41, 0x89, 0x46, 0xd8, // mov [r14-0x28], eax                     ; newobj + 0x640
        0x48, 0x8b, 0x83, 0x54, 0x06, 0x00, 0x00, // mov rax, [rbx+0x654]  ; resolutionFullscreen
        0x49, 0x89, 0x46, 0xec, // mov [r14-0x14], rax                     ; newobj + 0x654
        0x48, 0x8b, 0x05, // mov rax, [rip+holder]  (displaced)
    ];
    c.extend(rel32(cave + c.len() + 4, image_base + SETTINGS_HOLDER as usize).expect("cave out of rel32 reach"));
    c.extend([
        0x48, 0x8d, 0x54, 0x24, 0x20, // lea rdx, [rsp+0x20]  ; newobj
        0x48, 0x8b, 0x48, 0x08, // mov rcx, [rax+8]          ; the service
        0x48, 0x8b, 0x01, // mov rax, [rcx]
    ]);
    c.extend(jmp(cave + c.len(), image_base + ACCEPT_CALL as usize).expect("cave out of rel32 reach")); // call [rax+0x40]
    c
}

/// SETTINGS: the settings-collection copy's last store, as the near-page
/// version of the in-image cave the native path had (upstream #541).
/// Replays the overwritten store, writes the legacy UI flag and UI size as
/// Series S's preset has them — what the native path's UI pool is sized
/// for — and the session's output size into resFS on every store, so a
/// Resolution-row choice never reaches SetSettings live; then the
/// `vzeroupper` and back. `rsi` is the destination collection; only `rax`
/// and the flags change (`rcx`/`rdx` are the next call's arguments).
fn cave_settings(image_base: usize, cave: usize, (out_w, out_h): (u32, u32)) -> Vec<u8> {
    let mut c = vec![0xc5, 0xfc, 0x11, 0x86, 0x38, 0x06, 0x00, 0x00]; // vmovups [rsi+0x638], ymm0 (the stock store)
    c.extend([0xc6, 0x86, 0x38, 0x06, 0x00, 0x00, 0x01]); // mov byte [rsi+0x638], 1 (legacy UI flag)
    c.extend([0x48, 0xb8]); // mov rax, legacy UI size
    c.extend(pair(LEGACY_UI_WIDTH, LEGACY_UI_HEIGHT));
    c.extend([0x48, 0x89, 0x86, 0x3c, 0x06, 0x00, 0x00]); // mov [rsi+0x63c], rax
    c.extend([0x48, 0xb8]); // mov rax, the session's output size
    c.extend(pair(out_w, out_h));
    c.extend([0x48, 0x89, 0x86, 0x54, 0x06, 0x00, 0x00]); // mov [rsi+0x654], rax (resFS)
    c.extend([0xc5, 0xf8, 0x77]); // vzeroupper
    c.extend(jmp(cave + c.len(), image_base + SETTINGS_STORE_NEXT as usize).expect("cave out of rel32 reach"));
    c
}

/// TAB: registers the hidden PC Graphics page as a ninth settings tab,
/// as the other eight are: `0x23A5790(ctrl, &tabId, nameHash, pageHash,
/// layout)`. The patched site is the tail after the Account tab's
/// conditional registration (its skip lands on it too), so Account stays
/// conditional and Graphics is always appended; the cave then runs the
/// epilogue it replaced. `rsi` is the controller, `rsp+0x2c` a frame slot
/// no tab uses (theirs are `+0x34..+0x54`; the callee copies the id), and
/// `rsp+0x20` the fifth argument; `rsp` is as aligned as at the other calls.
fn cave_tab(image_base: usize, cave: usize) -> Vec<u8> {
    let mut c = vec![
        0x48, 0x89, 0xf1, // mov rcx, rsi
        0x48, 0x8d, 0x54, 0x24, 0x2c, // lea rdx, [rsp+0x2c]
        0xc7, 0x02, 0x2d, 0xca, 0x62, 0x7a, // mov dword [rdx], 0x7A62CA2D (joaat_cs "Graphics")
        0x41, 0xb8, 0xd9, 0x8e, 0x09, 0xbc, // mov r8d, 0xBC098ED9 (joaat "graphics")
        0x41, 0xb9, 0xb1, 0xcd, 0x46, 0x9a, // mov r9d, 0x9A46CDB1 (joaat "pm_scr_graphics")
        0xc7, 0x44, 0x24, 0x20, 0xd5, 0x46, 0xdf, 0xe4, // mov dword [rsp+0x20], 0xE4DF46D5 (joaat "default")
    ];
    c.extend(call(cave + c.len(), image_base + ADD_TAB as usize).expect("cave out of rel32 reach"));
    c.extend([0x48, 0x83, 0xc4, 0x58, 0x5f, 0x5e, 0xc3]); // add rsp,0x58; pop rdi; pop rsi; ret
    c
}

/// The rows C2 finishes, by their members' name hashes: Resolution and
/// Refresh Rate (built through C1), Window Mode (adapterIndex) and VSync.
const WIDGET_ROWS: [u32; 4] = [pc_rows::RESOLUTION, pc_rows::REFRESH_RATE, pc_rows::WINDOW_MODE, pc_rows::VSYNC];

/// C2: the u32 builder's exit (`jmp` to the factory's return of `rdi`, the
/// finished widget). The rows' widgets ([`WIDGET_ROWS`]) get the page's
/// vtables at `vtables` (main, then the `+0x60` one), whose count, get and
/// set slots are the value stubs, and the Stepper template (`+0x34`) with
/// its param (`+0x58`) cleared: the ctor gave the struct members the
/// struct template and VSync its kind's. The name hash is read as C1
/// reads it, a NULL parMember left as built. Clobbers `rax` and the flags,
/// which the factory's return does not read.
fn cave_c2(image_base: usize, cave: usize, vtables: usize) -> Vec<u8> {
    let mut c = vec![
        0x48, 0x8b, 0x47, 0x40, // mov rax, [rdi+0x40]   ; parMember
        0x48, 0x85, 0xc0, // test rax, rax
    ];
    let jz = c.len();
    c.extend([0x74, 0x00]); // jz .done
    c.extend([
        0x48, 0x8b, 0x40, 0x08, // mov rax, [rax+8]      ; its data record
        0x8b, 0x40, 0x18, // mov eax, [rax+0x18]          ; name hash
    ]);
    // cmp eax, row; je .swap — after the last row's cmp, jne .done.
    let mut to_swap: Vec<usize> = WIDGET_ROWS
        .iter()
        .map(|row| {
            c.push(0x3d);
            c.extend(row.to_le_bytes());
            c.extend([0x74, 0x00]);
            c.len() - 2
        })
        .collect();
    let jne = to_swap.pop().expect("C2 has rows");
    c[jne] = 0x75;
    let swap = c.len();
    c.extend([0x48, 0x8d, 0x05]); // lea rax, [rip+main vtable]
    c.extend(rel32(cave + c.len() + 4, vtables).expect("cave out of rel32 reach"));
    c.extend([0x48, 0x89, 0x07]); // mov [rdi], rax
    c.extend([0x48, 0x8d, 0x05]); // lea rax, [rip+the +0x60 vtable]
    c.extend(rel32(cave + c.len() + 4, vtables + MAIN_SLOTS * 8).expect("cave out of rel32 reach"));
    c.extend([0x48, 0x89, 0x47, 0x60]); // mov [rdi+0x60], rax
    c.extend([0xc7, 0x47, 0x34]); // mov dword [rdi+0x34], Stepper
    c.extend(STEPPER.to_le_bytes());
    c.extend([0x48, 0xc7, 0x47, 0x58, 0x00, 0x00, 0x00, 0x00]); // mov qword [rdi+0x58], 0  ; its params
    let done = c.len();
    c.extend(jmp(cave + done, image_base + FACTORY_RETURN as usize).expect("cave out of rel32 reach"));
    short(&mut c, jz, done);
    for je in to_swap {
        short(&mut c, je, swap);
    }
    short(&mut c, jne, done);
    c
}

/// `mov rax, target; call rax`: a call that reaches anywhere.
fn call_abs(c: &mut Vec<u8>, target: usize) {
    c.extend([0x48, 0xb8]);
    c.extend((target as u64).to_le_bytes());
    c.extend([0xff, 0xd0]);
}

/// The value stubs' frame: `push rbx; push rsi; push rdi; sub rsp, 0x20`
/// (`rsp` 16-aligned at their calls, with the callee's shadow space) and
/// its end, `add rsp, 0x20; pop rdi; pop rsi; pop rbx; ret`. Only those
/// three of the non-volatile registers are used.
const STUB_ENTER: [u8; 7] = [0x53, 0x56, 0x57, 0x48, 0x83, 0xec, 0x20];
const STUB_LEAVE: [u8; 8] = [0x48, 0x83, 0xc4, 0x20, 0x5f, 0x5e, 0x5b, 0xc3];
/// `edi` = the row's name hash, from the widget in `rbx`: `mov rax,
/// [rbx+0x40]` (parMember; C2 gave the vtables only to widgets that have
/// one), `mov rax, [rax+8]` (its data record), `mov edi, [rax+0x18]`.
const NAME_HASH: [u8; 11] = [0x48, 0x8b, 0x43, 0x40, 0x48, 0x8b, 0x40, 0x08, 0x8b, 0x78, 0x18];
/// `call victory_row_get` for the widget in `rbx`, its name hash in `edi`:
/// `mov r8, [rbx+0x50]` (the member), `mov ecx, edi`, `mov rdx, rbx`.
const GET_ARGS: [u8; 9] = [0x4c, 0x8b, 0x43, 0x50, 0x89, 0xf9, 0x48, 0x89, 0xda];

/// The count slot (main slot 7, `rcx` the widget; the row builder calls it
/// right after the factory), filling the widget's fields as the stock
/// count fills them from the member, without binds. Value steps through
/// the text keys of the row's `n` value names (`victory_row_count`), which
/// follow each other from the first (`victory_row_text` of index 0):
/// Minimum is the first key, Maximum the last, Step 1. Value is the key of
/// the value shown (`victory_row_get`), Index that value's index and
/// RangeSize `n - 1`, which the stepper shows as `Index + 1 / n`.
fn stub_count(host: &Host) -> Vec<u8> {
    let mut c = STUB_ENTER.to_vec();
    c.extend([0x48, 0x89, 0xcb]); // mov rbx, rcx  ; the widget
    c.extend(NAME_HASH);
    c.extend([0x89, 0xf9]); // mov ecx, edi
    call_abs(&mut c, host.row_count);
    c.extend([0x8d, 0x70, 0xff]); // lea esi, [rax-1]  ; n - 1
    c.extend([0x89, 0x73, RANGE_FIELD]); // mov [rbx+range], esi
    c.extend([0xc7, 0x43, STEP_FIELD, 0x01, 0x00, 0x00, 0x00]); // mov dword [rbx+step], 1
    c.extend([0x89, 0xf9, 0x31, 0xd2]); // mov ecx, edi; xor edx, edx
    call_abs(&mut c, host.row_text);
    c.extend([0x89, 0x43, MIN_FIELD]); // mov [rbx+min], eax  ; the first key
    c.extend([0x01, 0xf0, 0x89, 0x43, MAX_FIELD]); // add eax, esi; mov [rbx+max], eax  ; the last
    c.extend(GET_ARGS);
    call_abs(&mut c, host.row_get);
    c.extend([0x89, 0x43, INDEX_FIELD]); // mov [rbx+index], eax
    c.extend([0x03, 0x43, MIN_FIELD, 0x89, 0x43, VALUE_FIELD]); // add eax, [rbx+min]; mov [rbx+value], eax
    c.extend(STUB_LEAVE);
    c
}

/// The get slot (main slot 9; `rcx` the widget, `rdx` the binding
/// context), binding as the stock get does: the widget's enabled/state
/// binds, then the value shown (`victory_row_get`) as Value — its key,
/// Minimum plus the index — its index and RangeSize. The binder stores each
/// field itself, so a change is announced.
fn stub_get(image_base: usize, host: &Host) -> Vec<u8> {
    let bind = image_base + BIND as usize;
    // lea rcx, [rbx+field]; mov r8, rsi; mov r9d, property; call the binder
    // (`edx` the value).
    let bind_to = |c: &mut Vec<u8>, field: u8, property: u32| {
        c.extend([0x48, 0x8d, 0x4b, field, 0x49, 0x89, 0xf0, 0x41, 0xb9]);
        c.extend(property.to_le_bytes());
        call_abs(c, bind);
    };
    let mut c = STUB_ENTER.to_vec();
    c.extend([0x48, 0x89, 0xcb, 0x48, 0x89, 0xd6]); // mov rbx, rcx; mov rsi, rdx  ; widget, context
    call_abs(&mut c, image_base + WIDGET_STATE as usize); // rcx, rdx as they came
    c.extend(NAME_HASH);
    c.extend(GET_ARGS);
    call_abs(&mut c, host.row_get);
    c.extend([0x89, 0xc7]); // mov edi, eax  ; the index (the name hash is done with)
    c.extend([0x89, 0xc2, 0x03, 0x53, MIN_FIELD]); // mov edx, eax; add edx, [rbx+min]
    bind_to(&mut c, VALUE_FIELD, VALUE);
    c.extend([0x89, 0xfa]); // mov edx, edi
    bind_to(&mut c, INDEX_FIELD, INDEX);
    c.extend([0x8b, 0x53, MAX_FIELD, 0x2b, 0x53, MIN_FIELD]); // mov edx, [rbx+max]; sub edx, [rbx+min]
    bind_to(&mut c, RANGE_FIELD, RANGE_SIZE);
    c.extend(STUB_LEAVE);
    c
}

/// The set slot (slot 1 of the `+0x60` table, `rcx` that table's place in
/// the widget): the UI stored the key the user stepped to as Value, so
/// Value minus Minimum is the index handed to `victory_row_set` with the
/// member; then the member's change notify, as the stock set sends it.
fn stub_set(image_base: usize, host: &Host) -> Vec<u8> {
    let mut c = STUB_ENTER.to_vec();
    c.extend([0x48, 0x8d, 0x59, 0xa0]); // lea rbx, [rcx-0x60]  ; the widget
    c.extend(NAME_HASH);
    c.extend([
        0x4c, 0x8b, 0x4b, 0x50, // mov r9, [rbx+0x50]            ; the member
        0x89, 0xf9, // mov ecx, edi
        0x48, 0x89, 0xda, // mov rdx, rbx
        0x44, 0x8b, 0x43, VALUE_FIELD, // mov r8d, [rbx+value]
        0x44, 0x2b, 0x43, MIN_FIELD, // sub r8d, [rbx+min]      ; the index
    ]);
    call_abs(&mut c, host.row_set);
    c.extend([0x48, 0x8b, 0x4b, 0x50]); // mov rcx, [rbx+0x50]
    call_abs(&mut c, image_base + NOTIFY as usize);
    c.extend(STUB_LEAVE);
    c
}

/// The rows' vtables: the u32 widget's `stock` slots with main 7 and 9 and
/// the `+0x60` table's 1 the stubs in the page at `page`; every other slot
/// (the class, the destructor thunk, visibility, ...) the title's own.
fn row_vtables(stock: &[u64; VT_SLOTS], page: usize) -> Vec<u8> {
    let mut slots = *stock;
    slots[COUNT_SLOT] = (page + STUB_COUNT) as u64;
    slots[GET_SLOT] = (page + STUB_GET) as u64;
    slots[SET_SLOT] = (page + STUB_SET) as u64;
    slots.iter().flat_map(|slot| slot.to_le_bytes()).collect()
}

/// LABELS: the widget ctor's tail. A widget whose member's attributes name
/// no label (`+0x1C` still 0) and whose member's name hash is in the table
/// at `table` ([`label_table`]) gets that entry's label and description
/// keys; then the tail the jump displaced, which returns the widget.
/// `rsi` is the widget; only the volatile `rax`, `rcx`, `rdx` and the flags
/// change, which the ctor's callers do not read past its return.
fn cave_labels(cave: usize, table: usize) -> Vec<u8> {
    let mut c = vec![0x83, 0x7e, 0x1c, 0x00]; // cmp dword [rsi+0x1c], 0  ; a label already?
    let has_label = c.len();
    c.extend([0x75, 0x00]); // jne .done
    c.extend([0x48, 0x8b, 0x46, 0x40, 0x48, 0x85, 0xc0]); // mov rax, [rsi+0x40]; test rax, rax  ; parMember
    let no_member = c.len();
    c.extend([0x74, 0x00]); // jz .done
    c.extend([
        0x48, 0x8b, 0x40, 0x08, // mov rax, [rax+8]               ; its data record
        0x8b, 0x40, 0x18, // mov eax, [rax+0x18]                   ; name hash
        0x48, 0x8d, 0x0d, // lea rcx, [rip+table]
    ]);
    c.extend(rel32(cave + c.len() + 4, table).expect("cave out of rel32 reach"));
    let next = c.len();
    c.extend([0x8b, 0x11, 0x85, 0xd2]); // .next: mov edx, [rcx]; test edx, edx
    let end = c.len();
    c.extend([0x74, 0x00, 0x39, 0xc2]); // jz .done  ; the table's end; cmp edx, eax
    let found = c.len();
    c.extend([0x74, 0x00]); // je .found
    c.extend([0x48, 0x83, 0xc1, LABEL_ENTRY as u8]); // add rcx, 12
    let back = i8::try_from(next as isize - (c.len() + 2) as isize).expect("short jump out of reach");
    c.extend([0xeb, back as u8]); // jmp .next
    let set = c.len();
    c.extend([
        0x8b, 0x51, 0x04, 0x89, 0x56, 0x1c, // mov edx, [rcx+4]; mov [rsi+0x1c], edx  ; the label key
        0x8b, 0x51, 0x08, 0x89, 0x56, 0x20, // mov edx, [rcx+8]; mov [rsi+0x20], edx  ; the description key
    ]);
    let done = c.len();
    c.extend([0x48, 0x89, 0xf0, 0x48, 0x83, 0xc4, 0x20, 0x5e, 0xc3]); // mov rax, rsi; add rsp, 0x20; pop rsi; ret
    short(&mut c, has_label, done);
    short(&mut c, no_member, done);
    short(&mut c, end, done);
    short(&mut c, found, set);
    c
}

/// [`cave_labels`]' table: `pc_text::LABELS` as dwords (member name hash,
/// label key, description key), then an entry of zeros.
fn label_table() -> Vec<u8> {
    let entries = pc_text::LABELS.iter().flat_map(|&(member, label, desc)| [member, label, desc]);
    entries.chain([0; 3]).flat_map(u32::to_le_bytes).collect()
}

/// Copies `code` into the page image at `offset`.
fn put(caves: &mut [u8], offset: usize, code: &[u8]) {
    caves[offset..offset + code.len()].copy_from_slice(code);
}

/// The page's bytes and the site patches (RVA, bytes, in the order they
/// are written) for an image mapped at `image_base` with its caves at
/// `page`: the rows' with `rows`, the native output's settings-store stub
/// with `native_output`. The game's adapterIndex consumers are neutralised
/// before the row that sets it is shown, the caves are in the page before
/// any jump to them, the text hook, the widgets' vtable swap and their
/// labels come before the rows that need them, and the factory's entry
/// after the rows it builds. Pure: the tests call it with chosen addresses.
fn build(
    image_base: usize,
    page: usize,
    rows: Option<&Rows>,
    native_output: Option<(u32, u32)>,
) -> (Vec<u8>, Vec<(u32, Vec<u8>)>) {
    let mut caves = vec![0xcc; PAGE_USED];
    let mut patches = Vec::new();
    let hook = |rva: u32, cave: usize, len: usize| (rva, jump_patch(image_base + rva as usize, page + cave, len));
    if let Some(rows) = rows {
        let text_site = image_base + pc_text::TEXT_SITE_RVA as usize;
        put(&mut caves, C4, &cave_c4(image_base, page + C4, page + HIDDEN));
        put(&mut caves, HIDDEN, &HIDDEN_COND);
        put(&mut caves, ACCEPT, &cave_accept(image_base, page + ACCEPT));
        put(&mut caves, TAB, &cave_tab(image_base, page + TAB));
        put(&mut caves, C2, &cave_c2(image_base, page + C2, page + VTABLES));
        put(&mut caves, TEXT, &pc_text::text_cave(page + TEXT, text_site, rows.host.text));
        put(&mut caves, STUB_COUNT, &stub_count(&rows.host));
        put(&mut caves, STUB_GET, &stub_get(image_base, &rows.host));
        put(&mut caves, STUB_SET, &stub_set(image_base, &rows.host));
        put(&mut caves, VTABLES, &row_vtables(&rows.vtables, page));
        put(&mut caves, LABELS, &cave_labels(page + LABELS, page + LABEL_TABLE));
        put(&mut caves, LABEL_TABLE, &label_table());
        patches.extend([
            // The game must not act on the Window Mode value: the
            // apply-time setter becomes `xor ecx, ecx`, the packed
            // adapter|output copy `xor rax, rax` (output 0 too — the
            // Monitor row is hidden).
            (ADAPTER_SETTER, vec![0x31, 0xc9, 0x90, 0x90, 0x90, 0x90]),
            (ADAPTER_COPY, vec![0x48, 0x31, 0xc0, 0x90, 0x90, 0x90, 0x90]),
            // The rows' text, and their widgets (Window Mode's and VSync's
            // are built as the u32s they are; the rows built without a
            // label get keys of VIctory's).
            hook(pc_text::TEXT_SITE_RVA, TEXT, pc_text::TEXT_SITE_STOCK.len()),
            hook(BUILDER_EXIT, C2, 5),
            hook(WIDGET_CTOR_TAIL, LABELS, 9),
            hook(MONITOR_GET_TAIL, C4, 6),
            hook(ACCEPT_SITE, ACCEPT, 19),
            hook(TAB_SITE, TAB, 5),
            // The video rows onto the Display tab (joaat_cs "Display");
            // adapterIndex's label and description become Window Mode's
            // (joaat "vid_window_mode", "vid_window_mode_desc").
            (VIDEO_TAB, 0x8cb1_18f1_u32.to_le_bytes().to_vec()),
            (WINDOW_MODE_LABEL, 0xe445_328c_u32.to_le_bytes().to_vec()),
            (WINDOW_MODE_DESC, 0xa1c7_1d90_u32.to_le_bytes().to_vec()),
        ]);
        if rows.struct_rows {
            put(&mut caves, C1, &cave_c1(image_base, page + C1));
            let entry = i32::try_from((page + C1) as i64 - (image_base + FACTORY_TABLE as usize) as i64)
                .expect("cave out of jump-table reach");
            patches.extend([
                // The two rows' conditions: always visible and enabled;
                // Refresh Rate's kind 9 -> 3 (Resolution's, StepperRaw).
                (RESOLUTION_COND, SHOWN_COND.to_vec()),
                (REFRESH_COND, SHOWN_COND.to_vec()),
                (REFRESH_KIND, vec![0x03]),
                (FACTORY_STRUCT_ENTRY, entry.to_le_bytes().to_vec()),
            ]);
        }
    }
    if let Some(size) = native_output {
        put(&mut caves, SETTINGS, &cave_settings(image_base, page + SETTINGS, size));
        patches.push(hook(SETTINGS_STORE_SITE, SETTINGS, 11));
    }
    (caves, patches)
}

/// `bytes` (None: not in the image) are `site`'s retail bytes.
fn check_site(site: &Stock, bytes: Option<&[u8]>) -> Result<(), String> {
    match bytes {
        None => Err(format!("site {:#x} is outside the image", site.rva)),
        Some(bytes) if bytes.len() == site.len && blake3::hash(bytes).to_hex().as_str() == site.hash => Ok(()),
        Some(_) => Err(format!("site {:#x} is not the retail bytes (another build?)", site.rva)),
    }
}

/// Every site of `sites` reads as the retail bytes; `bytes_at(rva, len)`
/// returns the image bytes there. The first mismatch is the error.
fn check_stock<'a, 'b>(
    bytes_at: impl Fn(u32, usize) -> Option<&'a [u8]>,
    sites: impl IntoIterator<Item = &'b Stock>,
) -> Result<(), String> {
    sites.into_iter().try_for_each(|site| check_site(site, bytes_at(site.rva, site.len)))
}

/// The u32 widget's vtable slots as mapped at `image_base` (`bytes_at` as
/// for [`check_stock`]), once they are the retail ones. Every slot is
/// relocated with the image, so they are checked moved back to its
/// preferred base.
fn stock_vtables<'a>(
    bytes_at: impl Fn(u32, usize) -> Option<&'a [u8]>,
    image_base: usize,
) -> Result<[u64; VT_SLOTS], String> {
    let mapped = bytes_at(VTABLES_STOCK.rva, VTABLES_STOCK.len);
    let mut slots = [0; VT_SLOTS];
    let mut moved = [0; VT_SLOTS * 8];
    for ((slot, from), to) in slots.iter_mut().zip(mapped.unwrap_or_default().chunks_exact(8)).zip(moved.chunks_exact_mut(8)) {
        *slot = u64::from_le_bytes(from.try_into().expect("8-byte chunks"));
        to.copy_from_slice(&slot.wrapping_sub(image_base as u64).wrapping_add(PREFERRED_BASE).to_le_bytes());
    }
    check_site(&VTABLES_STOCK, mapped.map(|bytes| &moved[..bytes.len().min(moved.len())]))?;
    Ok(slots)
}

/// Writes `parts` into the image of `size` bytes mapped at `image_base`,
/// before any of it runs. The rows are skipped with one log line when a
/// site of theirs or the widget vtables they copy are not the retail bytes,
/// or no page is within reach; whether they were written is the answer.
/// The native output's settings-store stub cannot be skipped — the image
/// was patched for it before it was mapped, and the title's UI setup
/// asserts without it — so it failing, or any site failing to be written,
/// is the error.
#[cfg(windows)]
pub(crate) fn apply(image_base: usize, size: usize, parts: Parts) -> anyhow::Result<bool> {
    let bytes_at = |rva: u32, len: usize| -> Option<&'static [u8]> {
        let start = image_base.checked_add(rva as usize)?;
        (start.checked_add(len)? <= image_base + size)
            // SAFETY: inside the mapped image (bounds checked), which stays
            // mapped; the bytes are only read.
            .then(|| unsafe { std::slice::from_raw_parts(start as *const u8, len) })
    };
    let rows = if parts.rows {
        let sites = ROWS.iter().chain(STRUCT_ROW_SITES.iter().filter(|_| STRUCT_ROWS));
        match check_stock(bytes_at, sites).and_then(|()| stock_vtables(bytes_at, image_base)) {
            Ok(vtables) => Some(Rows { struct_rows: STRUCT_ROWS, host: Host::victory(), vtables }),
            Err(why) => {
                println!("pc settings    skipped: {why}");
                None
            }
        }
    } else {
        None
    };
    if let Some((w, h)) = parts.native_output {
        check_stock(bytes_at, [&SETTINGS_STORE])
            .map_err(|why| anyhow::anyhow!("the {w}x{h} output's settings-store stub: {why}"))?;
    }
    if rows.is_none() && parts.native_output.is_none() {
        return Ok(false);
    }
    let Some(page) = near(image_base) else {
        if let Some((w, h)) = parts.native_output {
            anyhow::bail!("no memory within rel32 reach of the image for the {w}x{h} output's settings-store stub");
        }
        println!("pc settings    skipped: no RWX page within reach of the image");
        return Ok(false);
    };
    let (caves, patches) = build(image_base, page, rows.as_ref(), parts.native_output);
    // SAFETY: our own fresh RWX page, written before anything can run it.
    unsafe { std::ptr::copy_nonoverlapping(caves.as_ptr(), page as *mut u8, caves.len()) };
    for (rva, bytes) in &patches {
        anyhow::ensure!(write_site(image_base + *rva as usize, bytes), "pc settings: site {rva:#x} could not be written");
    }
    if let Some(rows) = &rows {
        let names = if rows.struct_rows { "Resolution, Refresh Rate, Window Mode, VSync" } else { "Window Mode, VSync" };
        println!("pc settings    Display rows ({names}) and their text, Graphics tab (caves at {page:#x})");
    }
    if let Some((w, h)) = parts.native_output {
        println!("display        every settings store keeps the {w}x{h} output and the legacy UI (stub at {:#x})", page + SETTINGS);
    }
    Ok(rows.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chosen addresses for the builder tests: the image's preferred base,
    /// a page inside rel32 reach, and host functions far from both.
    const TEST_BASE: usize = 0x1_4000_0000;
    const TEST_PAGE: usize = 0x1_5000_0000;
    const TEST_HOST: Host = Host {
        row_count: 0x7ff6_1000_0010,
        row_get: 0x7ff6_1000_0020,
        row_set: 0x7ff6_1000_0030,
        row_text: 0x7ff6_1000_0040,
        text: 0x7ff6_1000_0050,
    };
    /// The u32 widget's vtable slots as RVAs, the main table's 0..=9 then
    /// the `+0x60` table's 0..=1: at the preferred base, the bytes
    /// [`VTABLES_STOCK`] hashes.
    const STOCK_SLOTS: [u32; VT_SLOTS] = [
        0x0239_f170,
        0x023a_34a0,
        0x0238_1a80, // the class
        0x023a_34d0,
        0x023a_3510,
        0x023a_3530,
        0x022f_bba0,
        0x023a_4410, // count
        0x023a_36d0, // visibility
        0x023a_4590, // get
        0x023a_32a0, // the destructor thunk
        0x023a_4360, // set
    ];

    /// The widget's slots as mapped at `base`.
    fn mapped(base: usize) -> [u64; VT_SLOTS] {
        STOCK_SLOTS.map(|rva| (base + rva as usize) as u64)
    }

    /// The rows' part with the chosen addresses.
    fn rows(struct_rows: bool) -> Rows {
        Rows { struct_rows, host: TEST_HOST, vtables: mapped(TEST_BASE) }
    }

    /// The target of the rel32 whose four bytes are at `code[at]`, in an
    /// instruction ending `end` bytes into the code at `va`.
    fn rel_target(code: &[u8], at: usize, end: usize, va: usize) -> usize {
        let rel = i32::from_le_bytes(code[at..at + 4].try_into().unwrap());
        (va + end).wrapping_add_signed(rel as isize)
    }

    /// The target of the `jmp`/`call rel32` whose opcode is at `code[at]`.
    fn branch_target(code: &[u8], at: usize, va: usize) -> usize {
        rel_target(code, at + 1, at + 5, va)
    }

    /// The offset the two-byte `jcc`/`jmp` at `code[at]` lands on.
    fn short_target(code: &[u8], at: usize) -> usize {
        at + 2 + code[at + 1] as usize
    }

    /// The `mov rax, imm64` immediate at `code[at]`.
    fn imm64(code: &[u8], at: usize) -> usize {
        assert_eq!(code[at - 2..at], [0x48, 0xb8], "mov rax, imm64 at {at:#x}");
        u64::from_le_bytes(code[at..at + 8].try_into().unwrap()) as usize
    }

    /// Every cave's jumps and rip-relative operands land where the design
    /// says, for chosen addresses.
    #[test]
    fn caves_reach_the_right_places() {
        let base = TEST_BASE;
        let at = |rva: u32| base + rva as usize;

        let s = cave_settings(base, TEST_PAGE + SETTINGS, (3440, 1440));
        assert_eq!(&s[..8], &[0xc5, 0xfc, 0x11, 0x86, 0x38, 0x06, 0x00, 0x00], "the replayed stock store");
        assert_eq!(s[s.len() - 5], 0xe9);
        assert_eq!(branch_target(&s, s.len() - 5, TEST_PAGE + SETTINGS), at(SETTINGS_STORE_NEXT));
        let imm: Vec<usize> = s.windows(2).enumerate().filter_map(|(i, w)| (w == [0x48, 0xb8]).then_some(i + 2)).collect();
        assert_eq!(imm.len(), 2);
        assert_eq!(s[imm[0]..imm[0] + 8], pair(LEGACY_UI_WIDTH, LEGACY_UI_HEIGHT));
        assert_eq!(s[imm[1]..imm[1] + 8], pair(3440, 1440));
        assert_eq!(&s[s.len() - 8..s.len() - 5], &[0xc5, 0xf8, 0x77], "vzeroupper before the jump back");

        let a = cave_accept(base, TEST_PAGE + ACCEPT);
        // The copy goes from the working copy (rsi-based) into newobj (r14-based).
        assert_eq!(&a[1..8], &[0x48, 0x8d, 0xb6, 0x60, 0x04, 0x00, 0x00]);
        assert_eq!(&a[8..15], &[0x49, 0x8d, 0xbe, 0xe8, 0xfd, 0xff, 0xff]);
        assert_eq!(&a[15..20], &[0xb9, 0x18, 0x02, 0x00, 0x00]);
        // The displaced service load reads the holder; the jump goes to the call.
        let load = a.windows(3).position(|w| w == [0x48, 0x8b, 0x05]).unwrap();
        assert_eq!(rel_target(&a, load + 3, load + 7, TEST_PAGE + ACCEPT), at(SETTINGS_HOLDER));
        assert_eq!(&a[load + 7..a.len() - 5], &[0x48, 0x8d, 0x54, 0x24, 0x20, 0x48, 0x8b, 0x48, 0x08, 0x48, 0x8b, 0x01]);
        assert_eq!(branch_target(&a, a.len() - 5, TEST_PAGE + ACCEPT), at(ACCEPT_CALL));
        assert!(a.len() <= SETTINGS - ACCEPT);

        let c1 = cave_c1(base, TEST_PAGE + C1);
        assert_eq!(&c1[..8], &[0x48, 0x8b, 0x06, 0x48, 0x85, 0xc0, 0x74, (c1.len() - 5 - 8) as u8], "NULL parMember -> NULL");
        assert_eq!(&c1[8..15], &[0x48, 0x8b, 0x40, 0x08, 0x8b, 0x40, 0x18], "the name hash is in the data record");
        assert_eq!((c1[15], &c1[16..20]), (0x3d, &pc_rows::RESOLUTION.to_le_bytes()[..]));
        assert_eq!((c1[22], &c1[23..27]), (0x3d, &pc_rows::REFRESH_RATE.to_le_bytes()[..]));
        assert_eq!([short_target(&c1, 20), short_target(&c1, 27)], [c1.len() - 10, c1.len() - 5]);
        assert_eq!(branch_target(&c1, c1.len() - 10, TEST_PAGE + C1), at(U32_BUILDER));
        assert_eq!(branch_target(&c1, c1.len() - 5, TEST_PAGE + C1), at(FACTORY_RETURN));
        assert!(c1.len() <= C4 - C1);

        let c4 = cave_c4(base, TEST_PAGE + C4, TEST_PAGE + HIDDEN);
        assert_eq!(&c4[9..11], &[0x39, 0x15]);
        assert_eq!(rel_target(&c4, 11, 15, TEST_PAGE + C4), at(COND_TYPE_ID));
        assert_eq!(&c4[17..20], &[0x48, 0x8d, 0x05]);
        assert_eq!(rel_target(&c4, 20, 24, TEST_PAGE + C4), TEST_PAGE + HIDDEN);
        assert!(c4.len() <= HIDDEN - C4);

        let t = cave_tab(base, TEST_PAGE + TAB);
        let call_at = 34; // 3+5+6+6+6+8 bytes before it
        assert_eq!(t[call_at], 0xe8);
        assert_eq!(branch_target(&t, call_at, TEST_PAGE + TAB), at(ADD_TAB));
        assert_eq!(&t[t.len() - 7..], &[0x48, 0x83, 0xc4, 0x58, 0x5f, 0x5e, 0xc3]);
        assert!(t.len() <= C2 - TAB);

        let c2 = cave_c2(base, TEST_PAGE + C2, TEST_PAGE + VTABLES);
        let done = c2.len() - 5;
        assert_eq!(&c2[..7], &[0x48, 0x8b, 0x47, 0x40, 0x48, 0x85, 0xc0]);
        assert_eq!((c2[7], short_target(&c2, 7)), (0x74, done), "NULL parMember: left as built");
        assert_eq!(&c2[9..16], &[0x48, 0x8b, 0x40, 0x08, 0x8b, 0x40, 0x18], "the name hash is in the data record");
        let compares = [(16, pc_rows::RESOLUTION), (23, pc_rows::REFRESH_RATE), (30, pc_rows::WINDOW_MODE), (37, pc_rows::VSYNC)];
        for (cmp, hash) in compares {
            assert_eq!((c2[cmp], &c2[cmp + 1..cmp + 5]), (0x3d, &hash.to_le_bytes()[..]));
        }
        let swap = 44;
        assert_eq!([c2[21], c2[28], c2[35], c2[42]], [0x74, 0x74, 0x74, 0x75]);
        let targets = [21, 28, 35, 42].map(|at| short_target(&c2, at));
        assert_eq!(targets, [swap, swap, swap, done]);
        assert_eq!(&c2[swap..swap + 3], &[0x48, 0x8d, 0x05]);
        assert_eq!(rel_target(&c2, swap + 3, swap + 7, TEST_PAGE + C2), TEST_PAGE + VTABLES);
        assert_eq!(&c2[swap + 7..swap + 13], &[0x48, 0x89, 0x07, 0x48, 0x8d, 0x05], "the main vtable stored");
        assert_eq!(rel_target(&c2, swap + 13, swap + 17, TEST_PAGE + C2), TEST_PAGE + VTABLES + MAIN_SLOTS * 8);
        assert_eq!(
            &c2[swap + 17..done],
            &[0x48, 0x89, 0x47, 0x60, 0xc7, 0x47, 0x34, 0xbd, 0x16, 0x70, 0xe8, 0x48, 0xc7, 0x47, 0x58, 0, 0, 0, 0],
            "the +0x60 vtable, the Stepper template and its param"
        );
        assert_eq!(branch_target(&c2, done, TEST_PAGE + C2), at(FACTORY_RETURN));
        assert!(c2.len() <= TEXT - C2);

        // The factory's entry is an offset from the jump table itself.
        let (_, patches) = build(base, TEST_PAGE, Some(&rows(true)), Some((2560, 1440)));
        let (_, entry) = patches.iter().find(|(rva, _)| *rva == FACTORY_STRUCT_ENTRY).unwrap();
        let entry = i32::from_le_bytes(entry[..].try_into().unwrap());
        assert_eq!(at(FACTORY_TABLE).wrapping_add_signed(entry as isize), TEST_PAGE + C1);
    }

    /// The value stubs are this code (checked by a disassembler round
    /// trip), every `mov rax, imm64` aimed at its function, and each fits
    /// its place in the page.
    #[test]
    fn stubs_are_the_designed_code() {
        let check = |code: &[u8], design: &str, calls: &[(usize, usize)], room: usize| {
            let mut zeroed = code.to_vec();
            for &(at, target) in calls {
                assert_eq!(imm64(code, at), target, "the call at {at:#x}");
                zeroed[at..at + 8].fill(0);
            }
            let design: Vec<u8> = design.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
            assert_eq!(zeroed, design);
            assert!(code.len() <= room);
        };
        let game = |rva: u32| TEST_BASE + rva as usize;
        check(
            &stub_count(&TEST_HOST),
            "53 56 57 48 83 ec 20 48 89 cb 48 8b 43 40 48 8b 40 08 8b 78 18 89 f9 48 b8 00 00 00 00 00 00 00 00 \
             ff d0 8d 70 ff 89 73 7c c7 43 74 01 00 00 00 89 f9 31 d2 48 b8 00 00 00 00 00 00 00 00 ff d0 89 43 \
             6c 01 f0 89 43 70 4c 8b 43 50 89 f9 48 89 da 48 b8 00 00 00 00 00 00 00 00 ff d0 89 43 78 03 43 6c \
             89 43 68 48 83 c4 20 5f 5e 5b c3",
            &[(0x19, TEST_HOST.row_count), (0x36, TEST_HOST.row_text), (0x53, TEST_HOST.row_get)],
            STUB_GET - STUB_COUNT,
        );
        check(
            &stub_get(TEST_BASE, &TEST_HOST),
            "53 56 57 48 83 ec 20 48 89 cb 48 89 d6 48 b8 00 00 00 00 00 00 00 00 ff d0 48 8b 43 40 48 8b 40 08 \
             8b 78 18 4c 8b 43 50 89 f9 48 89 da 48 b8 00 00 00 00 00 00 00 00 ff d0 89 c7 89 c2 03 53 6c 48 8d \
             4b 68 49 89 f0 41 b9 11 30 e5 f4 48 b8 00 00 00 00 00 00 00 00 ff d0 89 fa 48 8d 4b 78 49 89 f0 41 \
             b9 f4 f2 bc 3d 48 b8 00 00 00 00 00 00 00 00 ff d0 8b 53 70 2b 53 6c 48 8d 4b 7c 49 89 f0 41 b9 f2 \
             f4 90 37 48 b8 00 00 00 00 00 00 00 00 ff d0 48 83 c4 20 5f 5e 5b c3",
            &[
                (0x0f, game(WIDGET_STATE)),
                (0x2f, TEST_HOST.row_get),
                (0x4f, game(BIND)),
                (0x6a, game(BIND)),
                (0x89, game(BIND)),
            ],
            STUB_SET - STUB_GET,
        );
        check(
            &stub_set(TEST_BASE, &TEST_HOST),
            "53 56 57 48 83 ec 20 48 8d 59 a0 48 8b 43 40 48 8b 40 08 8b 78 18 4c 8b 4b 50 89 f9 48 89 da 44 8b \
             43 68 44 2b 43 6c 48 b8 00 00 00 00 00 00 00 00 ff d0 48 8b 4b 50 48 b8 00 00 00 00 00 00 00 00 ff \
             d0 48 83 c4 20 5f 5e 5b c3",
            &[(0x29, TEST_HOST.row_set), (0x39, game(NOTIFY))],
            VTABLES - STUB_SET,
        );
    }

    /// The labels cave is this code (checked by a disassembler round trip):
    /// its `lea` aimed at the table, the tail it displaces the stock one.
    /// The table is pc_text's keys, ended by zeros.
    #[test]
    fn rows_without_a_label_get_pc_texts_keys() {
        let mut code = cave_labels(TEST_PAGE + LABELS, TEST_PAGE + LABEL_TABLE);
        assert_eq!(rel_target(&code, 25, 29, TEST_PAGE + LABELS), TEST_PAGE + LABEL_TABLE);
        code[25..29].fill(0);
        let design: Vec<u8> = "83 7e 1c 00 75 33 48 8b 46 40 48 85 c0 74 2a 48 8b 40 08 8b 40 18 48 8d 0d 00 00 00 00 8b 11 85 \
             d2 74 16 39 c2 74 06 48 83 c1 0c eb f0 8b 51 04 89 56 1c 8b 51 08 89 56 20 48 89 f0 48 83 c4 20 5e c3"
            .split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect();
        assert_eq!(code, design);
        assert!(code.len() <= LABEL_TABLE - LABELS);
        let site = ROWS.iter().find(|s| s.rva == WIDGET_CTOR_TAIL).unwrap();
        assert_eq!(check_site(site, Some(&code[code.len() - site.len..])), Ok(()), "the tail it displaces");
        let (caves, _) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), None);
        let entries: Vec<[u32; 3]> = caves[LABEL_TABLE..PAGE_USED]
            .chunks_exact(LABEL_ENTRY)
            .map(|e| std::array::from_fn(|i| u32::from_le_bytes(e[4 * i..4 * i + 4].try_into().unwrap())))
            .collect();
        let want: Vec<[u32; 3]> = pc_text::LABELS.iter().map(|&(m, l, d)| [m, l, d]).chain([[0; 3]]).collect();
        assert_eq!(entries, want);
        assert!(pc_text::LABELS.iter().all(|&(member, _, _)| member != 0), "a zero name hash would end the table");
    }

    /// The rows' vtables are the u32 widget's, with its count, get and set
    /// slots the stubs'.
    #[test]
    fn the_rows_vtables_are_the_widgets_with_the_stubs() {
        let (caves, _) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), None);
        let slots: Vec<usize> = caves[VTABLES..VTABLES + VT_SLOTS * 8]
            .chunks_exact(8)
            .map(|b| u64::from_le_bytes(b.try_into().unwrap()) as usize)
            .collect();
        assert_eq!(slots.len(), VT_SLOTS);
        for (slot, value) in slots.iter().enumerate() {
            let stub = match slot {
                COUNT_SLOT => Some(STUB_COUNT),
                GET_SLOT => Some(STUB_GET),
                SET_SLOT => Some(STUB_SET),
                _ => None,
            };
            let want = stub.map_or(TEST_BASE + STOCK_SLOTS[slot] as usize, |stub| TEST_PAGE + stub);
            assert_eq!(*value, want, "slot {slot}");
        }
        // The slots taken are the stock count, get and set.
        assert_eq!([STOCK_SLOTS[COUNT_SLOT], STOCK_SLOTS[GET_SLOT], STOCK_SLOTS[SET_SLOT]], [0x023a_4410, 0x023a_4590, 0x023a_4360]);
    }

    /// The widget's vtables are checked as the retail bytes wherever the
    /// image is mapped: their slots are moved back to the preferred base.
    #[test]
    fn widget_vtables_are_checked_where_the_image_is_mapped() {
        let base = 0x7ff7_1234_0000;
        let bytes: Vec<u8> = mapped(base).iter().flat_map(|slot| slot.to_le_bytes()).collect();
        let at = |rva: u32, len: usize| (rva == WIDGET_VTABLES && len == bytes.len()).then_some(&bytes[..]);
        assert_eq!(stock_vtables(at, base), Ok(mapped(base)));
        assert!(stock_vtables(at, base + 0x1_0000).is_err(), "slots for another base");
        assert!(stock_vtables(|_, _| None, base).is_err());
        assert!(stock_vtables(|_, _| Some(&bytes[..8]), base).is_err());
        let mut other = mapped(base);
        other[GET_SLOT] += 0x10;
        let other: Vec<u8> = other.iter().flat_map(|slot| slot.to_le_bytes()).collect();
        assert!(stock_vtables(|_, _| Some(&other[..]), base).is_err(), "another class's");
    }

    /// The text resolver's entry is the site pc_text's cave was made for:
    /// its stock bytes, all of them patched, the cave going back past them.
    #[test]
    fn the_text_hook_is_pc_texts() {
        let site_va = TEST_BASE + pc_text::TEXT_SITE_RVA as usize;
        let site = ROWS.iter().find(|s| s.rva == pc_text::TEXT_SITE_RVA).unwrap();
        assert_eq!(check_site(site, Some(pc_text::TEXT_SITE_STOCK)), Ok(()), "the bytes pc_text displaces");
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), None);
        let (_, patch) = patches.iter().find(|(rva, _)| *rva == pc_text::TEXT_SITE_RVA).unwrap();
        assert_eq!(patch.len(), pc_text::TEXT_SITE_STOCK.len());
        assert_eq!(branch_target(patch, 0, site_va), TEST_PAGE + TEXT);
        let cave = pc_text::text_cave(TEST_PAGE + TEXT, site_va, TEST_HOST.text);
        assert!(cave.len() <= STUB_COUNT - TEXT);
        assert_eq!(caves[TEXT..TEXT + cave.len()], cave[..]);
        assert_eq!(cave[cave.len() - 5], 0xe9);
        assert_eq!(branch_target(&cave, cave.len() - 5, TEST_PAGE + TEXT), site_va + patch.len(), "back past the displaced bytes");
        let host = (TEST_HOST.text as u64).to_le_bytes();
        assert!(cave.windows(10).any(|w| w[..2] == [0x48, 0xb8] && w[2..] == host), "victory_text is called");
    }

    /// Under the visibility eval's rule, with the query answering 1 for 1
    /// and 0 for 0, the struct rows' cond shows them enabled and the
    /// Monitor row's hides it; the patches write those.
    #[test]
    fn conds_show_and_hide_their_rows() {
        // The widget's state: 0 shown, 1 disabled, 2 hidden.
        let state = |[b0, b1, b2, b3]: [u8; 4]| {
            let query = |b: u8| u8::from(b == 1);
            if query(b2) != b3 { 2 } else { u8::from(query(b0) != b1) }
        };
        assert_eq!(state(SHOWN_COND), 0);
        assert_eq!(state(HIDDEN_COND), 2);
        let (_, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), None);
        for rva in [RESOLUTION_COND, REFRESH_COND] {
            assert!(patches.contains(&(rva, SHOWN_COND.to_vec())), "cond {rva:#x}");
        }
    }

    /// The page's caves sit where the hooks jump, and the hidden cond is
    /// the never-visible instance.
    #[test]
    fn hooks_jump_into_their_caves() {
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), Some((2560, 1440)));
        assert_eq!(caves[HIDDEN..HIDDEN + 4], HIDDEN_COND);
        for (rva, cave) in [
            (MONITOR_GET_TAIL, C4),
            (ACCEPT_SITE, ACCEPT),
            (TAB_SITE, TAB),
            (SETTINGS_STORE_SITE, SETTINGS),
            (BUILDER_EXIT, C2),
            (WIDGET_CTOR_TAIL, LABELS),
            (pc_text::TEXT_SITE_RVA, TEXT),
        ] {
            let (_, bytes) = patches.iter().find(|(r, _)| *r == rva).unwrap();
            assert_eq!(branch_target(bytes, 0, TEST_BASE + rva as usize), TEST_PAGE + cave, "site {rva:#x}");
            assert!(bytes[5..].iter().all(|b| *b == 0x90));
            assert_ne!(caves[cave], 0xcc, "cave for {rva:#x} written");
        }
    }

    /// The stock output path leaves the settings copy alone (its stub's
    /// legacy UI values would overflow the stock UI pool), and with the
    /// rows off only the native path's stub is written.
    #[test]
    fn the_settings_store_goes_with_the_native_output_only() {
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(false)), None);
        assert!(patches.iter().all(|(rva, _)| *rva != SETTINGS_STORE_SITE));
        assert!(caves[SETTINGS..TAB].iter().all(|b| *b == 0xcc));
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, None, Some((1920, 1080)));
        assert_eq!(patches.iter().map(|(rva, _)| *rva).collect::<Vec<_>>(), [SETTINGS_STORE_SITE]);
        assert!(caves[C2..].iter().all(|b| *b == 0xcc), "no widget, text, vtables or labels without the rows");
    }

    /// The struct rows are written with their switch only; Window Mode's
    /// widget, the labels and the text hook either way.
    #[test]
    fn struct_rows_follow_their_switch() {
        for struct_rows in [false, true] {
            let (caves, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(struct_rows)), None);
            for site in STRUCT_ROW_SITES {
                assert_eq!(patches.iter().any(|(rva, _)| *rva == site.rva), struct_rows, "site {:#x}", site.rva);
            }
            assert_eq!(caves[C1..C4].iter().any(|b| *b != 0xcc), struct_rows);
            for rva in [BUILDER_EXIT, WIDGET_CTOR_TAIL, pc_text::TEXT_SITE_RVA] {
                assert!(patches.iter().any(|(r, _)| *r == rva), "site {rva:#x}");
            }
        }
    }

    /// A site whose bytes are not the retail ones refuses.
    #[test]
    fn stock_mismatch_refuses() {
        static ZEROS: [u8; 32] = [0; 32];
        assert!(check_stock(|_, len| Some(&ZEROS[..len]), ROWS).is_err());
        assert!(check_stock(|_, _| Some(&ZEROS[..1]), ROWS).is_err());
        assert!(check_stock(|_, _| None, [&SETTINGS_STORE]).is_err());
    }

    /// Every patch covers a stock site with exactly its length, and every
    /// stock site is patched.
    #[test]
    fn patches_cover_the_stock_sites() {
        let (_, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), Some((2560, 1440)));
        let stock: Vec<&Stock> = ROWS.iter().chain(STRUCT_ROW_SITES).chain([&SETTINGS_STORE]).collect();
        assert_eq!(patches.len(), stock.len());
        for (rva, bytes) in &patches {
            let site = stock.iter().find(|s| s.rva == *rva).expect("patch without a stock site");
            assert_eq!(site.len, bytes.len(), "site {rva:#x}");
        }
    }

    /// With the retail executable named by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE`
    /// (not part of the repository): every site's stock bytes are the ones
    /// the patches were written for, and the widget's vtables the ones the
    /// tests name. Without it, nothing is checked.
    #[test]
    fn stock_bytes_match_the_retail_image() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        let image = victory_loader::prepare(&bytes).unwrap();
        let bytes_at = |rva: u32, len: usize| {
            let offset = image.info.rva_to_file_offset(rva)? as usize;
            image.bytes.get(offset..offset + len)
        };
        check_stock(bytes_at, ROWS.iter().chain(STRUCT_ROW_SITES).chain([&SETTINGS_STORE, &VTABLES_STOCK])).unwrap();
        // The file's pointers are for the preferred base.
        assert_eq!(stock_vtables(bytes_at, PREFERRED_BASE as usize), Ok(mapped(PREFERRED_BASE as usize)));
    }

    /// The saved resolution is read from the file, and only when the rows
    /// offer it.
    #[test]
    fn saved_resolution_is_one_the_rows_offer() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        assert_eq!(saved_resolution(&file), None);
        std::fs::write(&file, "vsync=1\nresolution=2560x1440\n").unwrap();
        assert_eq!(saved_resolution(&file), Some((2560, 1440)));
        std::fs::write(&file, "resolution=0x0\n").unwrap();
        assert_eq!(saved_resolution(&file), None);
        std::fs::write(&file, "resolution=7680x4320\n").unwrap();
        assert_eq!(saved_resolution(&file), None);
    }
}
