//! The game-side half of the PC Settings > DISPLAY rows: the data patches
//! that move the video rows and VIctory's five onto the Display tab and
//! make the adapterIndex row Window Mode's, the near-page caves that make
//! Accept apply the graphics and video rows, register the ninth (Graphics)
//! tab and build the bool and enum rows as steppers (BOOL_GATE, the enum
//! gate), and the two patches that keep the game itself from acting on
//! adapterIndex. The Resolution, Refresh Rate, Window Mode, VSync, Triple
//! Buffering, DLSS Frame Generation, Frame Generation Type, DLSS Model,
//! Console, Series X Picture, Series S Render Resolution, Upscaler and DLSS
//! Quality rows are the title's u32 stepper with VIctory's vtables: C1 lets
//! the widget factory build one for the two struct members, BOOL_GATE for
//! the four bools (the DLSS Model, Triple Buffering, Upscaler and DLSS
//! Quality rows' members), the enum gate for the three enums (the Console
//! and the two picture rows'), C2 swaps the vtables in (and the plain
//! Stepper template) as the u32 builder finishes, and their count, get and
//! set slots are value stubs calling
//! `victory_gpu::pc_rows`. The stepper shows its Value looked up as a text
//! key, so the stubs step through the keys of the row's value names. The
//! title's text resolver asks `victory_gpu::pc_text` first, which names the
//! rows, their values and the tab. On the native output path (`native_1440p`)
//! the settings-store stub that path needs is written here too, and with
//! the rows what changes the output live: the menu's apply makes the size
//! the Resolution row put in its working copy the output (APPLY), so that
//! the game's own SetSettings resets the device for it; the stub writes
//! that output into every store, the temporal pass takes its scale from
//! the page (TEMPORAL), and the reset's callback makes the output targets
//! again for a new size (TARGETS). All of it is written after the image is
//! mapped, like `victory_loader::frame_rate::apply`, before any of the
//! title runs.
//!
//! The menu's revert (NO to keeping its changes) and close (leaving it)
//! are hooked too, so that the choices the rows keep host-side follow the
//! menu (`victory_gpu::pc_rows`): the Resolution row's where the output
//! does not change live, the Refresh Rate, Window Mode, VSync and Triple
//! Buffering rows' and the launcher rows', saved when the menu is left and
//! dropped by a NO.
//!
//! Before SetSettings is handed anything, VIctory looks at it
//! (`victory_gpu::settings_accept`): at Accept, through the GUARD cave the
//! ACCEPT cave calls, and at the menu's apply — which hands the working copy
//! itself over when the menu is left and the copy still differs from the
//! current settings — through the APPLY_GUARD cave the APPLY cave calls.
//! Every field the working copy changes is logged, the stock Graphics tab's
//! rows are put back — without `VICTORY_LIVE_RESETS=1` at every output, and
//! VIctory keeps the changes for the next start
//! (`victory_gpu::stock_rows`: saved to its settings file when the menu is
//! left, and at the next start written into every copy the title makes of
//! its settings collection by the STORE cave's host call from the
//! settings-store stub, before the title makes its device of the copy) —
//! and the render-scaling row is never handed over with a scene past
//! 2560x1440.
//!
//! Every site is checked against the retail build's stock bytes (length +
//! BLAKE3; no title bytes are kept here) before anything is written, and so
//! are the widget vtables the rows' are copied from; one mismatch — or no
//! near page — skips the rows with a single log line. The caves, the
//! vtables and the stubs live in one VIctory-allocated RWX page within
//! `rel32` reach of the image; the cached patched image stays
//! build-identical because no absolute address is ever baked into it.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use victory_gpu::{pc_rows, pc_text, settings_accept, stock_rows};

use crate::run::native_1440p::{self, Scene};

/// VIctory's own settings file in its home folder: `key=value` lines,
/// `resolution=WxH` (the Resolution row's, `victory_gpu::pc_rows`), the
/// Refresh Rate, Window Mode, VSync and Triple Buffering rows'
/// (`victory_gpu::display_settings`).
pub(crate) const FILE: &str = "pc-settings.txt";

/// The Resolution and Refresh Rate rows (C1, their conditions, Refresh
/// Rate's kind). Off, those two stay hidden as the console has them; the
/// Window Mode, VSync and launcher rows are VIctory's either way.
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
/// The widget factory's (`0x23A1050`) default path — the parser types it
/// builds no widget class for, bools among them: `test eax, eax; jnz` the
/// NULL return (`eax` the type). uiOverlay (the DLSS Model row's member),
/// tripleBuffered (the Triple Buffering row's) and the two hidden bools of
/// the Display structure (the Upscaler and DLSS Quality rows') are sent to
/// the u32 widget builder instead, as C1 sends the two struct members;
/// every other bool is built as the toggle it was. Past the test is the
/// toggle's build (`0x23A12E0`).
const BOOL_GATE_SITE: u32 = 0x023a_12d8;
const BOOL_GATE_NEXT: u32 = 0x023a_12e0;
/// The tab component values of frameRateLimit (the Frame Generation Type
/// row's member) and uiOverlay (the DLSS Model row's): joaat_cs "Internal"
/// `0x8ad58210`, the tab that is never registered — the rows' members
/// belong to the video group, which the VIDEO_TAB patch already moves.
const FG_TYPE_TAB: u32 = 0x06c5_a2e0;
const MODEL_TAB: u32 = 0x06c5_a24c;
/// The tab component values of VIctory's five rows' members and of the two
/// groups two pairs of them sit in, the same joaat_cs "Internal": the video
/// group's quality preset (the Console row's member), the graphics
/// settings' group D7DA0CC0 (the two picture rows' enums) and the Display
/// structure's group 1B683F81 (the Upscaler and DLSS Quality rows' bools).
/// A struct member with a tab of its own is walked on that tab only, so the
/// groups' tabs move with the leaves'.
const CONSOLE_TAB: u32 = 0x06c5_a31c;
const PICTURES_TAB: u32 = 0x06c5_a384;
const UPSCALING_TAB: u32 = 0x06c5_9814;
/// Their label and description attribute values, which become the five
/// rows' keys (VID_CONSOLE, ..._DESC, VID_SERIES_X_PICTURE, ...), as
/// adapterIndex's became Window Mode's.
const CONSOLE_LABEL: u32 = 0x06c5_a30c;
const CONSOLE_DESC: u32 = 0x06c5_a314;
const X_PICTURE_LABEL: u32 = 0x06c5_762c;
const X_PICTURE_DESC: u32 = 0x06c5_7634;
const S_PICTURE_LABEL: u32 = 0x06c5_7640;
const S_PICTURE_DESC: u32 = 0x06c5_7648;
const UPSCALER_LABEL: u32 = 0x06c5_95c8;
const UPSCALER_DESC: u32 = 0x06c5_95d0;
const DLSS_QUALITY_LABEL: u32 = 0x06c5_95dc;
const DLSS_QUALITY_DESC: u32 = 0x06c5_95e4;
/// outputIndex's label and description attribute values (VID_MONITOR,
/// VID_MONITOR_DESC), which become the DLSS Frame Generation row's keys,
/// and frameRateLimit's (VID_FRAMERATE_LIMIT, ..._DESC), the Frame
/// Generation Type row's — as adapterIndex's became Window Mode's.
const FRAMEGEN_LABEL: u32 = 0x06c5_a268;
const FRAMEGEN_DESC: u32 = 0x06c5_a270;
const FG_TYPE_LABEL: u32 = 0x06c5_a2d0;
const FG_TYPE_DESC: u32 = 0x06c5_a2d8;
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
/// jmp rcx`: its entries are i32 offsets from the table itself), its entry
/// for type 12 (struct), stock the factory's NULL return, and its entry for
/// type 14 (enum), stock the factory's enum builder (`0x23A13A0`, the
/// quality rows' dropdowns).
const FACTORY_TABLE: u32 = 0x0674_d3ac;
const FACTORY_STRUCT_ENTRY: u32 = 0x0674_d3c8;
const FACTORY_ENUM_ENTRY: u32 = 0x0674_d3d0;
const ENUM_BUILDER: u32 = 0x023a_13a0;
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

// The menu's places.
/// The menu's revert (`0x23A7180`, the controller in `rcx`: NO to keeping
/// its changes puts the snapshot back in the working copy and applies it),
/// its prologue, and past it.
const MENU_REVERT: u32 = 0x023a_7180;
const MENU_REVERT_NEXT: u32 = 0x023a_7189;
/// The menu's close (`0x23A59A0`, the controller in `rcx`, kept in `rsi`):
/// its tail jump, and where it goes. At the tail jump `rcx` is the
/// controller `+0x19b0` (`add rsi, 0x19b0; mov rcx, rsi`, `0x23A5A36`), the
/// argument of the place it goes to — so the working copy, the controller
/// `+0x10` ([`CTRL_WORKING`], the `lea rcx, [rsi+0x10]` of its comparison
/// at `0x23A59D8`), is `rcx - 0x19a0` there.
const MENU_CLOSE_TAIL: u32 = 0x023a_5a46;
const MENU_CLOSE_NEXT: u32 = 0x023a_5a90;
/// What the close's tail jump adds to the controller for `rcx`.
const CTRL_CLOSE_ARG: u32 = 0x19b0;
/// The menu's open (`0x23A5490`, the controller in `rsi`): after the two
/// copies that make the working copy — the snapshot (`+0x708`) from the
/// current settings, then the working copy (`+0x10`) from the snapshot,
/// both through `0x1D70750` — the load of the holder (7 bytes), and past
/// it. There the copy shows what the current settings hold; the stock
/// Graphics rows' kept choices go into it (OPEN).
const MENU_OPEN_SITE: u32 = 0x023a_54cd;
const MENU_OPEN_NEXT: u32 = 0x023a_54d4;
/// The menu's apply of its working copy (`0x23A5A50`, the controller in
/// `rcx`), and where the controller keeps that working copy. The apply is
/// what hands SetSettings the copy itself: the menu's close calls it when
/// the copy still differs from the current settings (`0x23A59EB`), and it
/// ends in `0x23A5B40`, which puts five fields of the current settings back
/// into the copy and jumps to the service's SetSettings.
const MENU_APPLY: u32 = 0x023a_5a50;
const CTRL_WORKING: u8 = 0x10;

// The page's own places.
/// The settings page's per-tab build (`0x239D470`, the tab's owner in
/// `rsi`): after its descriptor visit returns and before it counts the
/// tab's rows, the call to `0x239E0A0` with `rcx` the owner — where the
/// page's untitled groups get VIctory's heading keys (GROUPS). Past it the
/// call's return value is all that is read.
const GROUPS_SITE: u32 = 0x0239_d631;
const GROUPS_NEXT: u32 = 0x0239_d636;
/// The settings row pool's creation (`0x5B03840`): the call to its
/// constructor (`0x16CBE00`, `rcx` the pool, `edx` the capacity the
/// 0xB74AE5DD tunable gave, `r8d` the 0x90 slot size), 5 bytes. Only the
/// call is taken: the instruction after it (`0x5B038BF`) is where the
/// function's `je` lands when the pool's allocation failed, so it stays as
/// it is. POOL adds [`POOL_EXTRA`] rows to the capacity.
const POOL_SITE: u32 = 0x05b0_38ba;
const POOL_SITE_LEN: usize = 5;
const POOL_NEXT: u32 = POOL_SITE + POOL_SITE_LEN as u32;
const POOL_TARGET: u32 = 0x016c_be00;
/// The rows POOL adds to the widget pool's capacity: the rows VIctory's
/// members make beyond the stock page's (the relabelled and the new ones,
/// with room to spare).
const POOL_EXTRA: u32 = 16;

// The live output's places (the native output path with the rows).
/// Past the menu's apply's prologue (`MENU_APPLY`: `push rsi; push rdi;
/// sub rsp, 0x28`, 6 bytes). The apply — the menu's close calls it when the
/// copy still differs from the current settings, and so does the Apply
/// command — hands the copy (the controller `+0x10`) to SetSettings. (A
/// NO's revert calls SetSettings itself, with the snapshot put back.)
const MENU_APPLY_NEXT: u32 = 0x023a_5a56;
/// resolutionFullscreen (`{w, h}`) in a settings object.
const RES_FS: usize = 0x654;
/// The temporal pass's scale setter (`0x28F1E70`, the pass in `rcx`): its
/// store of the scale (`mov dword [rcx+0x90], imm32`, 10 bytes, the
/// immediate `native_1440p::TEMPORAL_SCALE`), and past it. The device reset
/// sets the scale again (through `0x7E92F0`, the output-size callback's)
/// before it sizes the scene with it.
const SCALE_STORE: u32 = 0x028f_1e78;
const SCALE_STORE_NEXT: u32 = 0x028f_1e82;
/// The device reset's callback that makes the output targets again
/// (`0x248D810`, through the UI setup `0x247AD10`): its copy of the output
/// size they are made at (`call 0x5EB24F0`: `0x75E6FE0` := nWidth|nHeight,
/// `0xA9438CC`) and its load of the legacy UI targets (`mov rax,
/// [0xA9439B8]`), 12 bytes; past them its look at whether the legacy UI
/// flag changed (`cmp qword [rax], 0`), and its making them again.
const TARGETS_SITE: u32 = 0x0248_d816;
const TARGETS_FLAG_LOOK: u32 = 0x0248_d822;
const TARGETS_MAKE: u32 = 0x0248_d835;
const TARGET_SIZE_COPY: u32 = 0x05eb_24f0;
const TARGET_SIZE: u32 = 0x075e_6fe0;
const OUTPUT_SIZE: u32 = 0x0a94_38cc;
const LEGACY_TARGETS: u32 = 0x0a94_39b8;
/// Its skip of freeing the legacy UI surfaces while the legacy UI flag is
/// set (`cmp byte [flag], 0; jnz`, 9 bytes): the UI pool goes back with the
/// first of them, so they are freed for a new output size too. It becomes
/// a 9-byte NOP ([`NOP9`]); when the flag has just been set their list is
/// still empty, and an empty slot is freed as nothing.
const LEGACY_FREE: u32 = 0x0248_d8c1;
const NOP9: [u8; 9] = [0x66, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00];

// Cave offsets inside the page.
const C1: usize = 0x000; // widget factory's type-12 name gate
const BOOL_GATE: usize = 0x040; // factory default path: uiOverlay and tripleBuffered built as u32s
const ACCEPT: usize = 0x080; // Accept applies the graphics and video rows
const SETTINGS: usize = 0x0e0; // settings-store stub (native output path)
const TAB: usize = 0x120; // ninth (Graphics) tab registration
const C2: usize = 0x160; // u32 builder exit: the rows' vtables and template
const TEXT: usize = 0x1e0; // text resolver entry: VIctory's text first
const STUB_COUNT: usize = 0x220; // the rows' count slot
const STUB_GET: usize = 0x290; // their get slot
const STUB_SET: usize = 0x360; // their set slot
const VTABLES: usize = 0x3b0; // their vtables: the u32 widget's, with the stubs
/// One entry of [`LABEL_TABLE`], three dwords; a zero name hash ends it.
const LABEL_ENTRY: usize = 12;
/// One entry of [`HELP_TABLE`], two dwords; a zero label key ends it.
const HELP_ENTRY: usize = 8;
/// The table as [`label_table`] writes it: [`pc_text::LABELS`], then the
/// entry of zeros.
const LABEL_TABLE_END: usize = LABEL_TABLE + (pc_text::LABELS.len() + 1) * LABEL_ENTRY;
const REVERT: usize = 0x5a0; // the menu's revert: the choices dropped
const CLOSE: usize = 0x5d0; // the menu's close: a choice still pending saved
// The live output's part of the page, clear of the rows' above.
const OUTPUT: usize = 0x600; // a qword: the output size every settings store writes (w | h << 32)
const SCALE: usize = 0x608; // a dword: the temporal scene scale (f32)
const TEMPORAL: usize = 0x610; // the temporal pass's scale setter: the scale from SCALE
const APPLY: usize = 0x630; // the menu's apply: the Resolution row's size made the output
const TARGETS: usize = 0x660; // the device reset's output targets: made again for another size
/// The rows' member name hashes as dwords, [`WIDGET_ROWS`] then a zero:
/// what C2, BOOL_GATE and the enum gate look a widget's member up in.
const ROW_TABLE: usize = 0x6a0;
/// One entry of [`ROW_TABLE`]: a member name hash.
const ROW_ENTRY: usize = 4;
/// The entries [`ROW_TABLE`] has room for, the ending zero aside; with it
/// the table fills the 64 bytes the Accept's guard had.
const ROW_ROOM: usize = 15;
/// The widget factory's type-14 (enum) name gate, after the table.
const ENUM_GATE: usize = 0x6e0;
/// The Accept's guard, the rows' with them: the host's look at what Accept
/// applies, after the live output's caves and the rows' table and gate.
const GUARD: usize = 0x720;
/// The menu's apply's guard, the rows' with them too: the host's look at
/// what the apply hands SetSettings, the working copy in place.
const APPLY_GUARD: usize = 0x760;
/// The settings store's host call, the rows' with the native output path:
/// the stock Graphics rows' kept choices go into the copy's destination
/// ([`cave_store`]), called from the SETTINGS cave; it ends with the
/// `vzeroupper` the site displaced and a return.
const STORE: usize = 0x7a0;
/// The menu's open ([`cave_open`]), the rows' with: the stock Graphics
/// rows' kept choices go into the working copy just made.
const OPEN: usize = 0x800;
/// The text and pool part of the page, after the guards' room: LABELS'
/// slot holds the widget-ctor tail's two caves (the label keys, then the
/// extra help it falls through to), GROUPS and POOL the page's own, and the
/// two tables after them.
const LABELS_CAVE: usize = 0x8b0;
const HELP: usize = 0x920;
const GROUPS: usize = 0x960;
const POOL: usize = 0x9a0;
const LABEL_TABLE: usize = 0x9e0;
const HELP_TABLE: usize = 0xab0;
const PAGE_USED: usize = HELP_TABLE + 0x30;
const _: () = assert!(TARGETS + 0x40 <= ROW_TABLE, "the output targets cave runs into the rows' table");
const _: () = assert!(GUARD + 0x40 <= APPLY_GUARD, "the Accept's guard runs into the apply's");
const _: () = assert!(APPLY_GUARD + 0x40 <= STORE && STORE + 0x40 <= OPEN && OPEN + 0x30 <= LABELS_CAVE, "the store's or the open's host call runs into its neighbours");
const _: () = assert!(ROW_TABLE + (ROW_ROOM + 1) * ROW_ENTRY <= ENUM_GATE, "the rows' table runs into the enum gate");
const _: () = assert!(WIDGET_ROWS.len() <= ROW_ROOM, "the rows' table has no room for every row");
const _: () = assert!(CLOSE + 0x30 <= OUTPUT, "the rows' caves run into the live output's");
const _: () = assert!(LABEL_TABLE_END <= HELP_TABLE, "the label table runs into the help table");
const _: () = assert!(VTABLES + VT_SLOTS * 8 <= LABELS_CAVE, "the rows' vtables run into the labels cave");
const _: () = assert!(POOL + 0x40 <= LABEL_TABLE && HELP_TABLE + 0x30 <= PAGE_USED, "the text caves run past the page");
const _: () = assert!(HELP_TABLE + (pc_text::EXTRA_HELP.len() + 1) * HELP_ENTRY <= PAGE_USED, "the help table runs past the page");
const PAGE_LEN: usize = 0x1000;

/// A cond instance `[b0, b1, b2, b3]` (the visibility eval `0x23A36D0`)
/// hides its row unless `query(b2) == b3`, and disables it unless
/// `query(b0) == b1`. The query (`0x2243190`) answers 1 for 1 and 0 for 0
/// whatever else holds, so this one shows its row, enabled.
const SHOWN_COND: [u8; 4] = [0x00, 0x00, 0x00, 0x00];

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
    Stock { rva: BOOL_GATE_SITE, len: 8, hash: "52b31290b024a725c3f9a069f0d1b3a6bcba67c848af34f8cbedaf8de4f66e8d" },
    Stock { rva: ACCEPT_SITE, len: 19, hash: "d41644dc1dbd9893c6ce734035b22585b16ca04cbf19845e4ba3efcd2bcbfbba" },
    Stock { rva: TAB_SITE, len: 5, hash: "78e9aa857f5b24c85338482043dc070076c7e399bc30a8129be88f1825ea669c" },
    Stock { rva: VIDEO_TAB, len: 4, hash: "d01d70e328a7b2faa5c7cea1d7f52f0ff6f52f9bcddf44606ab623b30d4eee09" },
    Stock { rva: WINDOW_MODE_LABEL, len: 4, hash: "f6637ce0b5e92c292ab749b0ab6d3d73cf7a61e3e4a1b85e7368460ebc48235b" },
    Stock { rva: WINDOW_MODE_DESC, len: 4, hash: "d41e0fd8920cc4cf367b08df85c0aec10aed3dc0e5cc07ce7b474c52915f8230" },
    Stock { rva: FRAMEGEN_LABEL, len: 4, hash: "0c65d6d22b9c20a64fb9d6b9ec567b9c9c1b3ade291f15c3c01f569695cc0db4" },
    Stock { rva: FRAMEGEN_DESC, len: 4, hash: "eea5215c2ca7380dfcd14901897f49b6f135e8d0fe221de7e4f3b99a5f19a5ba" },
    Stock { rva: FG_TYPE_LABEL, len: 4, hash: "bcd09516eceb3e05120cb219f136ad7cb8acc5a0eee4d6fa228909e53e09c28a" },
    Stock { rva: FG_TYPE_DESC, len: 4, hash: "10d7cd22d6aa104056a83d8fc055b6d608dca7b3f8ad1648636cb6ba06b16dc7" },
    Stock { rva: FG_TYPE_TAB, len: 4, hash: "05713ad653af7e072dfc47f8c3664a1e81eeb1ea7d36047f5539b8ac823995d5" },
    Stock { rva: MODEL_TAB, len: 4, hash: "05713ad653af7e072dfc47f8c3664a1e81eeb1ea7d36047f5539b8ac823995d5" },
    Stock { rva: CONSOLE_TAB, len: 4, hash: "05713ad653af7e072dfc47f8c3664a1e81eeb1ea7d36047f5539b8ac823995d5" },
    Stock { rva: CONSOLE_LABEL, len: 4, hash: "ea4071a8b08dc2c3ac7e24a3e06b3c1ec5173ff722586b356fb96e58569b1ec6" },
    Stock { rva: CONSOLE_DESC, len: 4, hash: "a5f69659eb0f93aba9fc054d102049afd84d7620d66df6b44ee67e9345384044" },
    Stock { rva: PICTURES_TAB, len: 4, hash: "05713ad653af7e072dfc47f8c3664a1e81eeb1ea7d36047f5539b8ac823995d5" },
    Stock { rva: X_PICTURE_LABEL, len: 4, hash: "1d72363bdf06974991c1d40856cf78ab82407cc62f58b1b8d7501fe1073a80d6" },
    Stock { rva: X_PICTURE_DESC, len: 4, hash: "17b821247647aec99c1f3dce1b52772d14ae1b1d62f2ea688eead439295f7e8c" },
    Stock { rva: S_PICTURE_LABEL, len: 4, hash: "55362ac8ab3459a7daf41f1872fd8116f97f521bef34ee01ca829f7b1331b940" },
    Stock { rva: S_PICTURE_DESC, len: 4, hash: "a8b3c00f78835d71cb68f65f6850d8df3ab940501b327bc8f78e7bcf3e024741" },
    Stock { rva: UPSCALING_TAB, len: 4, hash: "05713ad653af7e072dfc47f8c3664a1e81eeb1ea7d36047f5539b8ac823995d5" },
    Stock { rva: UPSCALER_LABEL, len: 4, hash: "9767c12aacd5972b87cdb12ce8226ecb08ca41578dc185a8c4ee665b626f2420" },
    Stock { rva: UPSCALER_DESC, len: 4, hash: "7f5c0a0d513dc0e2c61191cb8c71c6fd0ff1750d18a01ba3e1daad80a2d8abc7" },
    Stock { rva: DLSS_QUALITY_LABEL, len: 4, hash: "da4699ca0b92bcae56a0d17e911e7dbe44e4f874ea1976840aa63b4be8141102" },
    Stock { rva: DLSS_QUALITY_DESC, len: 4, hash: "075c1d0e1fec29fbd51b722b2fd3d7a6f3efac1bae076611cb11a4f3b2cdf19b" },
    Stock { rva: FACTORY_ENUM_ENTRY, len: 4, hash: "a8a5f102c273102d09cc9f60ac92de570f3127e01ac5f44e9c74f1c48feb63d9" },
    Stock { rva: BUILDER_EXIT, len: 5, hash: "413090130a3576dd0d7686ecfa0d3cde1a04dc2328154cb06276d736e86ebb0b" },
    Stock { rva: WIDGET_CTOR_TAIL, len: 9, hash: "e04be83d35ccc460435e5ce851d7ad9a5f5568d6126f95c37f4d41fcc67a0c59" },
    Stock {
        rva: pc_text::TEXT_SITE_RVA,
        len: pc_text::TEXT_SITE_STOCK.len(),
        hash: "183c2e9371bdb2479ec808a3091bdc67e0d41f3d7299f28b4d4df551ded062f5",
    },
    Stock { rva: MENU_REVERT, len: 9, hash: "d38a245da1555c686a0e497fce4506c1046419aa125fc9ee2bc5f004506746ab" },
    Stock { rva: MENU_CLOSE_TAIL, len: 5, hash: "482868dbf3990dbd48100bc7f5d8a03d96ef791747aefc2463300857a237bf11" },
    Stock { rva: MENU_OPEN_SITE, len: 5, hash: "56fb38af7808fe0cfb6bf945dbf320dce1a747d178acb7798904b89acd5d3209" },
    Stock { rva: GROUPS_SITE, len: 5, hash: "41a7db404d14b337af5666dea704ac2e804bda1b41e92936063915295c0c9b19" },
    Stock { rva: POOL_SITE, len: POOL_SITE_LEN, hash: "c95b73460333649f4c3de99d6fd3111f0a878b8c109d70d649987353eef24a01" },
];

/// The menu's layout the close's and the open's caves go by, as the retail
/// build has it; checked with the rows' sites, never patched.
const MENU_EVIDENCE: &[Stock] = &[
    // The open: the working copy is the controller's `+0x10`, made from
    // the snapshot (`rdi`) through the settings copy (`0x23A54C1`).
    Stock { rva: 0x023a_54c1, len: 12, hash: "4eddd6d8fe1b8d02c5aa38213b9402a1c47bdd6e44e37abd7ded2e566a06e63c" },
    // The close: its controller argument kept in `rsi` (`0x23A59AD`), the
    // working copy it compares at `+0x10` (`0x23A59D8`), and the
    // `+0x19b0` it hands the tail jump's target in `rcx` (`0x23A5A36`).
    Stock { rva: 0x023a_59ad, len: 3, hash: "4c626ee5bd282cd3f6dff6cb12d2b34ce671e82a88ed5c8df47bdf458bb0beb5" },
    Stock { rva: 0x023a_59d8, len: 5, hash: "b757f5c883349dd8bec301f8b0df5b33ddc244ff847c8961882f0519d2e3bf57" },
    Stock { rva: 0x023a_5a36, len: 9, hash: "0a7546980c0e582c82ad96012298d998c713ead3e1cc5e3e1adf3ced7ce404f8" },
];

/// Every site the rows are gated on: [`ROWS`]' (each patched), the menu's
/// layout ([`MENU_EVIDENCE`]) and the struct rows'.
fn rows_sites() -> impl Iterator<Item = &'static Stock> {
    ROWS.iter().chain(MENU_EVIDENCE).chain(STRUCT_ROW_SITES.iter().filter(|_| STRUCT_ROWS))
}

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

/// tripleBuffered's member record as the retail build has it: the name hash
/// [`pc_rows::TRIPLE_BUFFERED`] names, then the parser type, bool (0) — what
/// sends the Triple Buffering row to the gate. Not patched; the stock test
/// named by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE` checks it.
#[cfg(test)]
const TRIPLE_MEMBER: Stock =
    Stock { rva: 0x06c3_8a9d, len: 5, hash: "377d353e609efdf0d6b58ddf27704f2fb4975193c09008f92339a8b2b82da465" };

/// The header key of the Display structure's group 1B683F81 as the retail
/// build holds it: the one [`pc_text::UPSCALING_HEADER`] answers, so the
/// section the Upscaler and DLSS Quality rows make is named. Not patched;
/// the stock test named by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE` checks it.
#[cfg(test)]
const UPSCALING_HEADER_SITE: Stock =
    Stock { rva: 0x06c5_980c, len: 4, hash: "90c52ca3971449953f748e2f1a666db98c4d2937cd98d827318de3f4a059a6b9" };

/// The retail build's descriptors of the three settings structs the Accept
/// copies — the graphics one, the advanced graphics one and the video one:
/// each its members' pointer, name hash, size, and every member's offset
/// but the first's (`+0x10`) — with the arrays that order their members (a
/// count, then each member record's distance) and scalingMode's record head
/// (its name hash, its type). What `victory_gpu::settings_accept` goes by:
/// the stock Graphics rows' offsets, scalingMode's; what [`stock_members`]
/// reads the stock rows' members from, checked first. The stock test named
/// by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE` checks them.
const LAYOUT: &[Stock] = &[
    Stock { rva: 0x06c3_7018, len: 0x82, hash: "f86c07a1a623a89a393cb1f3b78b08eeaeb6aa8557d79903c6bf0f598a220c0f" },
    Stock { rva: 0x06c3_8588, len: 0x152, hash: "5ac1737b384e29bddd276ef2c7c288ed16bcac3c6f46b0bcd9148827617a1140" },
    Stock { rva: 0x06c3_8b18, len: 0x36, hash: "ee67704f913593f503c34515b43e1afdc017fa9afe45c72bf768019588d92e2c" },
    Stock { rva: 0x06c3_6978, len: 0x3b, hash: "32454ec8c22bf9d3de39f2b5a4dce3519d1dd393f1178880967db245587ae4dd" },
    Stock { rva: 0x06c3_7318, len: 0xa3, hash: "069cc5589fcadfbcfcd9622eab6dcbf75038ab46a5589de2f91bafc3ce576b7b" },
    Stock { rva: 0x06c3_8888, len: 0x15, hash: "429c5f2c7530d84ac3533b82c6f18e1ee622b50c6b957720db3f3d501fcbf62b" },
    Stock { rva: 0x06c3_7e15, len: 0x1e, hash: "953e2a7d8374db1d20286b26347586f1ef08b34721c6f422b8bb0b2040a7c286" },
];

/// The menu's apply's prologue as the retail build has it (`push rsi; push
/// rdi; sub rsp, 0x28`): the site of the apply's guard, hooked with the rows
/// wherever it is the retail bytes, so checked on its own; and one of the
/// live output's sites.
const APPLY_SITE: Stock =
    Stock { rva: MENU_APPLY, len: 6, hash: "f66cd1c11b5a3cd775838060b59ad9ad32ab5b989b885dc10615c1ae28800a22" };

/// The live output's sites: the menu's apply's prologue, the temporal
/// scale's store up to its immediate (which `native_1440p` patched before
/// mapping: the session's starting scale), the output-target callback's
/// copy and load, and its skip of the legacy surfaces' freeing.
const LIVE_SITES: &[Stock] = &[
    APPLY_SITE,
    Stock { rva: SCALE_STORE, len: 6, hash: "2d1732df2dcd8489b8f03fd983cd090251aa9f30a660a85d044f0aeef7e535f3" },
    Stock { rva: TARGETS_SITE, len: 12, hash: "2f353043a01da862bcb6451f0bb3afb31abf5113368667f2f83f322a436ed9f8" },
    Stock { rva: LEGACY_FREE, len: 9, hash: "92f8e765d0fd568e203ab055e5c9efa3367df46e5e5528cb89d1d2daf63af808" },
];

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
    /// The menu's revert and close: `victory_gpu::pc_rows`' reverted and
    /// closed.
    settings_reverted: usize,
    settings_closed: usize,
    /// The Accept's guard:
    /// `victory_gpu::settings_accept::victory_settings_accept`.
    settings_accept: usize,
    /// The menu's apply's guard:
    /// `victory_gpu::settings_accept::victory_settings_apply`.
    settings_apply: usize,
    /// The untitled groups' headings: `victory_stock_groups`.
    settings_groups: usize,
    /// The settings store's: `victory_stock_store`.
    settings_store: usize,
    /// The menu's open's: `victory_stock_opened`.
    settings_opened: usize,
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
            settings_reverted: pc_rows::victory_settings_reverted as *const () as usize,
            settings_closed: pc_rows::victory_settings_closed as *const () as usize,
            settings_accept: settings_accept::victory_settings_accept as *const () as usize,
            settings_apply: settings_accept::victory_settings_apply as *const () as usize,
            settings_groups: victory_stock_groups as *const () as usize,
            settings_store: victory_stock_store as *const () as usize,
            settings_opened: victory_stock_opened as *const () as usize,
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
    /// Whether the menu's apply ([`MENU_APPLY`], [`APPLY_SITE`]) is hooked,
    /// for its guard: without it the guard runs at Accept only.
    apply_hook: bool,
}

/// What [`apply`] writes.
#[derive(Clone, Debug)]
pub(crate) struct Parts {
    /// The Settings > DISPLAY rows.
    pub(crate) rows: bool,
    /// The native output path's starting size, which its settings-store
    /// stub keeps in resFS until the Resolution row changes it live (with
    /// the rows), and how its scene follows the output. None on the stock
    /// output path, whose settings copy is left as it is: the stub's legacy
    /// UI values would overflow the stock UI pool (`int3` at `0x56A2AFD`).
    pub(crate) native_output: Option<((u32, u32), Scene)>,
    /// The scene the rows' choices can change live
    /// ([`native_1440p::SceneLive`]): the title's FidelityFX path patched
    /// in — Series X's with the native output path, Series S's always —
    /// with the rows. None where no live scene apply is possible.
    pub(crate) scene_live: Option<native_1440p::SceneLive>,
    /// VIctory's settings file (`pc-settings.txt`), where the stock
    /// Graphics rows' kept choices are (`stock=`), with the rows. None
    /// without them: nothing is kept then.
    pub(crate) settings_file: Option<PathBuf>,
}

/// The live output's words in the page, and how the scene follows the
/// output; set once their caves are written.
struct LiveOutput {
    /// [`OUTPUT`]: the size every settings store writes into resFS.
    output: &'static AtomicU64,
    /// [`SCALE`]: the temporal scene scale's bits.
    scale: &'static AtomicU32,
    scene: Scene,
}

static LIVE_OUTPUT: OnceLock<LiveOutput> = OnceLock::new();


/// APPLY's call, as the menu applies `settings` — its working copy, which it
/// hands SetSettings next — on the title's UI thread. A resolutionFullscreen
/// the Resolution row put there that is not the output becomes it: the size
/// every settings store writes from now on (the copy SetSettings keeps for
/// its device reset among them), with its scene's share as the temporal
/// scale, which the reset sets before it sizes the scene. SetSettings then
/// finds a new output size, resets the device for it, and the reset makes
/// the output targets (TARGETS) and the scene's again at that size. A size
/// the row does not offer (none it writes) is put back to the output.
///
/// # Safety
/// `settings` is a settings object, resolutionFullscreen at [`RES_FS`],
/// this thread's to read and write.
unsafe extern "win64" fn victory_output_apply(settings: *mut u8) {
    let Some(live) = LIVE_OUTPUT.get() else {
        return;
    };
    // SAFETY: the caller's promise.
    let field = unsafe { settings.add(RES_FS) }.cast::<u64>();
    let output = live.output.load(Ordering::Relaxed);
    // SAFETY: the caller's promise.
    let asked = unsafe { field.read_unaligned() };
    if asked == output {
        return;
    }
    let size = (asked as u32, (asked >> 32) as u32);
    if !victory_gpu::display_settings::modes().contains(&size) {
        pc_rows::output_refused(size);
        // SAFETY: the caller's promise.
        unsafe { field.write_unaligned(output) };
        return;
    }
    live.scale.store(live.scene.scale(size.0, size.1).to_bits(), Ordering::Relaxed);
    live.output.store(asked, Ordering::Relaxed);
    pc_rows::output_applied(size);
}

/// Names the stock groups that carry no title of their own: those whose
/// rows are the ones [`pc_text::HEADINGS`] names (a row holding one of a
/// heading's row label key is its group — the Display group's scale and
/// preset rows, the Advanced group's frame generation and v-sync rows) get
/// the heading's key in their label field (`+0x10`), which the page then
/// draws as the group's title. A group already titled — the label key set
/// to text the game's `victory_text` answers — is left as it is; so is a
/// group whose rows no heading names. As #1382's `name_stock_groups` does,
/// for the GROUPS cave on the menu thread.
///
/// # Safety
/// `owner` is the settings page's owner object, as the GROUPS site's `rcx`:
/// its groups are the counted vector at `+0x218` (capacity, count, items —
/// `+0x21c` and `+0x220`), each a `0x20`-byte record of rows (a counted
/// vector of row pointers at `+0`, label key `+0x10`) and a row's label key
/// is at the row `+0x1c`. Only walked, never grown; a count that does not
/// fit its capacity is skipped, and the label keys written are ones the
/// page's text answers.
unsafe extern "win64" fn victory_stock_groups(owner: *mut u8) {
    use victory_core::settings::stock_labels::headings_for_locale;
    let headings = headings_for_locale("");
    if headings.is_empty() {
        return;
    }
    // SAFETY: the caller's promise — the owner is the built page's. A
    // counted vector is `{capacity u32, count u32, items *const T}`; a
    // count over its capacity (or a bound) is not one to walk.
    unsafe {
        let capacity = owner.add(0x218).cast::<u32>().read_unaligned() as usize;
        let count = owner.add(0x21c).cast::<u32>().read_unaligned() as usize;
        let items = owner.add(0x220).cast::<*mut u8>().read_unaligned();
        if count > capacity || count > 128 || (count != 0 && items.is_null()) {
            return;
        }
        for group in 0..count {
            let group = items.add(group * 0x20);
            let label = group.add(0x10).cast::<u32>().read_unaligned();
            if label != 0 && !pc_text::victory_text(label).is_null() {
                continue;
            }
            let row_capacity = group.cast::<u32>().read_unaligned() as usize;
            let row_count = group.add(4).cast::<u32>().read_unaligned() as usize;
            let rows = group.add(8).cast::<*const *const u8>().read_unaligned();
            if row_count > row_capacity || row_count > 128 || (row_count != 0 && rows.is_null()) {
                continue;
            }
            'rows: for row in 0..row_count {
                let row = rows.add(row).read_unaligned();
                if row.is_null() {
                    continue;
                }
                let row_label = row.add(0x1c).cast::<u32>().read_unaligned();
                if row_label == 0 {
                    continue;
                }
                for heading in headings {
                    if heading.holds == row_label {
                        group.add(0x10).cast::<u32>().write_unaligned(heading.heading.id());
                        break 'rows;
                    }
                }
            }
        }
    }
}

/// The settings store's host call (the STORE cave, from SETTINGS at the
/// settings-collection copy's last store): the stock Graphics rows' kept
/// choices go into the collection the title just copied — before the title
/// applies the video settings of it and makes its device
/// (`victory_gpu::stock_rows::store`, where the order is set out). Nothing
/// without an installed start.
///
/// # Safety
///
/// `collection` is the copy's destination, the title's on this thread:
/// `RANGE` bytes at `VIDEO` of it writable.
unsafe extern "win64" fn victory_stock_store(collection: *mut u8) {
    // SAFETY: the caller's promise.
    unsafe { stock_rows::store(collection) };
}

/// The menu's open's host call (the OPEN cave, after the copy that makes
/// the working copy): the stock Graphics rows' kept choices go into the
/// copy, so the rows show what the next start applies
/// (`victory_gpu::stock_rows::opened`). Nothing without an installed
/// start.
///
/// # Safety
///
/// `working` is the menu's working copy, just copied from the current
/// settings: `VIDEO + RANGE` bytes from its base writable, this thread's.
unsafe extern "win64" fn victory_stock_opened(working: *mut u8) {
    // SAFETY: the caller's promise.
    unsafe { stock_rows::opened(working) };
}

/// Where the graphics struct and the advanced graphics struct sit in the
/// settings collection (`victory_gpu::settings_accept::RANGE`): the
/// graphics struct's own members from its `+0x10`, the Advanced Graphics
/// struct at `+0x90`.
const GRAPHICS_STRUCT: usize = 0x10;
const ADVANCED_STRUCT: usize = 0x90;

/// One settings struct's members as its descriptor names them: `(offset in
/// the struct, the hash of the member's name, its type)`, in the
/// descriptor's order. The descriptor is `[pointer to the members' array:
/// u64][name hash: u32][size: u32][flags: u16][offsets: u32...]`, the first
/// member's `+0x10` among the offsets; the array is `[tag: u8][count: u16]
/// [distances: u16...]`, each distance from the array's start to the
/// member's record, and a record `[...][name hash at +0x18][type at +0x1c]`.
/// `image_base` is the base the pointer is written for. A count that does
/// not match the offsets, a pointer or a record outside the image, or a
/// type no stock row has is the error.
fn descriptor_members<'a>(
    image_base: usize,
    bytes_at: impl Fn(u32, usize) -> Option<&'a [u8]>,
    descriptor: &Stock,
) -> Result<Vec<(usize, u32, stock_rows::Kind)>, String> {
    use victory_gpu::stock_rows::Kind;
    let u16_at = |bytes: &[u8], at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().expect("two bytes"));
    let u32_at = |bytes: &[u8], at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"));
    let bytes = bytes_at(descriptor.rva, descriptor.len).ok_or_else(|| format!("site {:#x} is outside the image", descriptor.rva))?;
    let pointer = u64::from_le_bytes(bytes[..8].try_into().expect("eight bytes"));
    let array = usize::try_from(pointer).ok().and_then(|pointer| pointer.checked_sub(image_base)).and_then(|rva| u32::try_from(rva).ok()).ok_or_else(|| format!("the descriptor at {:#x} names its members' array outside the image", descriptor.rva))?;
    let offsets = (18..descriptor.len).step_by(4).map(|at| u32_at(bytes, at) as usize).collect::<Vec<_>>();
    let head = bytes_at(array, 3).ok_or_else(|| format!("the members' array at {array:#x} is outside the image"))?;
    let count = u16_at(head, 1) as usize;
    if count != offsets.len() {
        return Err(format!("the descriptor at {:#x} has {} offsets and its array {count} members", descriptor.rva, offsets.len()));
    }
    let distances = bytes_at(array + 3, 2 * count).ok_or_else(|| format!("the members' array at {array:#x} is outside the image"))?;
    offsets
        .iter()
        .enumerate()
        .map(|(at, &offset)| {
            let distance = u16_at(distances, 2 * at) as usize;
            let record = bytes_at(array + distance as u32, 0x1e).ok_or_else(|| format!("a member record of the descriptor at {:#x} is outside the image", descriptor.rva))?;
            let kind = Kind::of_type(record[0x1c]).ok_or_else(|| format!("the member at {offset:#x} of the descriptor at {:#x} is of type {:#x}, which no stock row has", descriptor.rva, record[0x1c]))?;
            Ok((offset, u32_at(record, 0x18), kind))
        })
        .collect()
}

/// The stock Graphics rows' members as the retail build's descriptors name
/// them ([`LAYOUT`], checked first): the graphics struct's rows from
/// ambientLightingQuality on and every member of the advanced graphics
/// struct, each where it is in the settings collection, with the hash of
/// its name and its type (`victory_gpu::stock_rows::Member`). A descriptor
/// that is not the retail bytes, or a member not where the guard's rows
/// have it, is the error; then nothing is kept. `image_base` is the base
/// the descriptors' pointers are written for: the mapped image's at the
/// start, the preferred one in a test's copy.
fn stock_members<'a>(
    image_base: usize,
    bytes_at: impl Fn(u32, usize) -> Option<&'a [u8]>,
) -> Result<Vec<stock_rows::Member>, String> {
    use victory_gpu::settings_accept::{ADVANCED_ROWS, GRAPHICS_ROWS};
    use victory_gpu::stock_rows::Member;
    check_stock(&bytes_at, LAYOUT)?;
    let mut members = Vec::new();
    for (descriptor, base) in [&LAYOUT[0], &LAYOUT[1]].into_iter().zip([GRAPHICS_STRUCT, ADVANCED_STRUCT]) {
        for (offset, hash, kind) in descriptor_members(image_base, &bytes_at, descriptor)? {
            let at = base + offset;
            // The graphics struct's first nine members are the console's
            // Display rows, which go through as they did.
            if GRAPHICS_ROWS.contains(&at) || ADVANCED_ROWS.contains(&at) {
                members.push(Member { offset: at, hash, kind });
            }
        }
    }
    stock_rows::check(&members)?;
    Ok(members)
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
/// copy, restore the protection, flush the instruction cache. A failed
/// protection change, restore or flush is an error, not a shrug: the
/// caller's site check then names the place that could not be written.
#[cfg(windows)]
pub(crate) fn write_site(at: usize, bytes: &[u8]) -> Result<(), String> {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    write_site_with(
        at,
        bytes,
        PAGE_EXECUTE_READWRITE,
        |at, bytes| {
            // SAFETY: the page was made writable by `write_site_with`'s
            // protect call; `at` is inside the mapped image and its stock
            // bytes were verified first, and nothing of the title runs
            // yet.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) }
        },
        |at, len, protect, old| unsafe { VirtualProtect(at as *const _, len, protect, old) } != 0,
        |at, len| unsafe { FlushInstructionCache(GetCurrentProcess(), at as *const _, len) } != 0,
    )
}

/// [`write_site`]'s work over the calls it makes, as values so the tests
/// can fail any of them: `writable` is the protection the write is made
/// under, `store` is the copy itself, `protect` is `VirtualProtect` (`at`,
/// `len`, the new protection, where the old goes; whether it succeeded)
/// and `flush` is `FlushInstructionCache` (`at`, `len`; whether it
/// succeeded). The protection is always put back and the cache always
/// flushed once the write is made writable, and a failure of either is
/// reported with the write's own.
#[cfg(any(windows, test))]
fn write_site_with(
    at: usize,
    bytes: &[u8],
    writable: u32,
    mut store: impl FnMut(usize, &[u8]),
    mut protect: impl FnMut(usize, usize, u32, &mut u32) -> bool,
    mut flush: impl FnMut(usize, usize) -> bool,
) -> Result<(), String> {
    let mut old = 0;
    if !protect(at, bytes.len(), writable, &mut old) {
        return Err(format!("VirtualProtect({at:#x}) failed: {}", std::io::Error::last_os_error()));
    }
    store(at, bytes);
    let mut errors = Vec::new();
    if !protect(at, bytes.len(), old, &mut old) {
        errors.push(format!("the protection of {at:#x} could not be restored: {}", std::io::Error::last_os_error()));
    }
    if !flush(at, bytes.len()) {
        errors.push(format!("the instruction cache of {at:#x} could not be flushed: {}", std::io::Error::last_os_error()));
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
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

/// The lookup the row caves and LABELS share ([`cave_c2`],
/// [`cave_bool_gate`], [`cave_enum_gate`], [`cave_labels`]): the member's
/// name hash is in `eax`. Appends a loop over the table of `entry`-byte
/// records at `table`, whose first dword is a name hash and whose end is a
/// zero (`rcx` walks it, `edx` the record), and answers the offsets of its
/// two jumps out: the one taken at the table's end — the member is none of
/// the table's — and the one taken on a match; the caller aims both
/// (`short`). Clobbers `rcx` and `edx`, which no place the caves jump to
/// reads: the factory's builders and its return set them before they read
/// them, and the enum builder reads `rbx` only.
fn table_lookup(c: &mut Vec<u8>, cave: usize, table: usize, entry: u8) -> (usize, usize) {
    c.extend([0x48, 0x8d, 0x0d]); // lea rcx, [rip+table]
    c.extend(rel32(cave + c.len() + 4, table).expect("cave out of rel32 reach"));
    let next = c.len();
    c.extend([0x8b, 0x11, 0x85, 0xd2]); // .next: mov edx, [rcx]; test edx, edx
    let end = c.len();
    c.extend([0x74, 0x00, 0x39, 0xc2]); // jz .end  ; the table's end; cmp edx, eax
    let found = c.len();
    c.extend([0x74, 0x00]); // je .found
    c.extend([0x48, 0x83, 0xc1, entry]); // add rcx, entry
    let back = i8::try_from(next as isize - (c.len() + 2) as isize).expect("short jump out of reach");
    c.extend([0xeb, back as u8]); // jmp .next
    (end, found)
}

/// BOOL_GATE: the widget factory's default path, at the `test eax, eax`
/// that ends it (`eax` the parser type, `rsi` the factory's argument,
/// `rdi` 0 for the NULL return; the flags of the site's test are dead —
/// the cave makes its own). The bools among the rows — uiOverlay (the DLSS
/// Model row's member), tripleBuffered (the Triple Buffering row's) and the
/// Display structure's two hidden ones (the Upscaler and DLSS Quality
/// rows'), bools the console build shows as toggles — go to the u32 widget
/// builder (`U32_BUILDER`, as C1 sends the two struct members there), so
/// their rows are the steppers the row stubs serve; they are found in the
/// table of [`WIDGET_ROWS`] at `table` ([`table_lookup`]). Everything else
/// is built as it was, the type saved in `r11d` for the replay (dead at
/// both places the gate jumps to). Clobbers `rax`, `rcx`, `rdx` and the
/// flags, which the paths it jumps to do not read.
fn cave_bool_gate(image_base: usize, cave: usize, table: usize) -> Vec<u8> {
    let mut c = vec![
        0x41, 0x89, 0xc3, // mov r11d, eax     ; the parser type, for the replay
        0x48, 0x8b, 0x06, // mov rax, [rsi]    ; parMember
        0x48, 0x85, 0xc0, // test rax, rax
    ];
    let jz = c.len();
    c.extend([0x74, 0x00]); // jz .replay
    c.extend([
        0x48, 0x8b, 0x40, 0x08, // mov rax, [rax+8]   ; its data record
        0x8b, 0x40, 0x18, // mov eax, [rax+0x18]       ; name hash
    ]);
    let (end, found) = table_lookup(&mut c, cave, table, ROW_ENTRY as u8);
    let replay = c.len();
    c.extend([0x45, 0x85, 0xdb, 0x0f, 0x85]); // test r11d, r11d; jnz .null
    c.extend(rel32(cave + replay + 9, image_base + FACTORY_RETURN as usize).expect("cave out of rel32 reach"));
    c.extend(jmp(cave + c.len(), image_base + BOOL_GATE_NEXT as usize).expect("cave out of rel32 reach"));
    let build = c.len();
    c.extend(jmp(cave + build, image_base + U32_BUILDER as usize).expect("cave out of rel32 reach"));
    short(&mut c, jz, replay);
    short(&mut c, end, replay);
    short(&mut c, found, build);
    c
}

/// The enum gate: the widget factory's type-14 jump-table target, stock the
/// enum builder (`ENUM_BUILDER`: the quality rows' dropdowns). The enums
/// among the rows — the video group's quality preset (the Console row's
/// member) and the graphics settings' two hidden enums (the picture rows') —
/// go to the u32 widget builder instead, found in the table of
/// [`WIDGET_ROWS`] at `table` as BOOL_GATE finds its bools; every other
/// type-14 node, a NULL parMember among them, goes to the enum builder as
/// before. `[rsi]` is the parMember, read as C1 reads it. Clobbers `rax`,
/// `rcx`, `rdx` and the flags, which neither builder reads (the enum
/// builder's parMember is in `rbx`, untouched).
fn cave_enum_gate(image_base: usize, cave: usize, table: usize) -> Vec<u8> {
    let mut c = vec![
        0x48, 0x8b, 0x06, // mov rax, [rsi]        ; parMember
        0x48, 0x85, 0xc0, // test rax, rax
    ];
    let jz = c.len();
    c.extend([0x74, 0x00]); // jz .stock
    c.extend([
        0x48, 0x8b, 0x40, 0x08, // mov rax, [rax+8]   ; its data record
        0x8b, 0x40, 0x18, // mov eax, [rax+0x18]       ; name hash
    ]);
    let (end, found) = table_lookup(&mut c, cave, table, ROW_ENTRY as u8);
    let build = c.len();
    c.extend(jmp(cave + build, image_base + U32_BUILDER as usize).expect("cave out of rel32 reach"));
    let stock = c.len();
    c.extend(jmp(cave + stock, image_base + ENUM_BUILDER as usize).expect("cave out of rel32 reach"));
    short(&mut c, jz, stock);
    short(&mut c, end, stock);
    short(&mut c, found, build);
    c
}

/// [`ROW_TABLE`]'s bytes: [`WIDGET_ROWS`] as dwords, then the zero that
/// ends them.
fn row_table() -> Vec<u8> {
    WIDGET_ROWS.iter().copied().chain([0]).flat_map(u32::to_le_bytes).collect()
}

/// ACCEPT: makes Accept apply the graphics, advanced graphics and video
/// rows. Accept builds the object it hands to SetSettings (`newobj`, at
/// `rsp+0x20`) from the current settings (`rbx`, GetCurrent()) and copies
/// only the Display-tab fields from the menu's working copy (`ctrl+0x10`,
/// `rsi` = ctrl), so every other edit was dropped. This copies the working
/// copy's whole obj +0x450..0x667 (536 bytes: the video settings collection
/// — the graphics, advanced graphics and video structs, plain data with the
/// same sub-struct vtables) over newobj's — `r14` is newobj + 0x668 here —
/// then puts back what the rows must not change from the current settings:
/// the legacy UI flag and UI size (+0x638..+0x643) and resolutionFullscreen
/// (+0x654), the session's output size (the native path's stub keeps it in
/// every store; the stock path's is the title's own), so Accept never hands
/// SetSettings another output size. Then the guard is called ([`cave_guard`],
/// `victory_gpu::settings_accept`: the changed fields logged, the stock
/// Graphics rows put back at a 3840x2160 output), `rsp` as at the site, and
/// the four instructions the detour displaced (the service's load, re-aimed
/// from here) run before the jump back to the call. `rsi` is kept (used
/// after the call); `rdi` and `rcx` are dead or reloaded.
fn cave_accept(image_base: usize, cave: usize, guard: usize) -> Vec<u8> {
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
    ];
    c.extend(call(cave + c.len(), guard).expect("guard out of rel32 reach")); // call the guard
    c.extend([0x48, 0x8b, 0x05]); // mov rax, [rip+holder]  (displaced)
    c.extend(rel32(cave + c.len() + 4, image_base + SETTINGS_HOLDER as usize).expect("cave out of rel32 reach"));
    c.extend([
        0x48, 0x8d, 0x54, 0x24, 0x20, // lea rdx, [rsp+0x20]  ; newobj
        0x48, 0x8b, 0x48, 0x08, // mov rcx, [rax+8]          ; the service
        0x48, 0x8b, 0x01, // mov rax, [rcx]
    ]);
    c.extend(jmp(cave + c.len(), image_base + ACCEPT_CALL as usize).expect("cave out of rel32 reach")); // call [rax+0x40]
    c
}

/// GUARD: the Accept's guard, called from ACCEPT (`call rel32`, so `rsp` is
/// as at a callee's entry) with `rsi` the controller, `rbx` the current
/// settings and `r14` newobj + 0x668. `victory_settings_accept` gets the
/// working copy (`rsi+0x10`), the current settings, newobj and the output,
/// `w | h << 32`: the page's OUTPUT qword (`Some`) on the native output
/// path, which the menu's apply has already made the Resolution row's pick;
/// else (`None`) the current settings' resolutionFullscreen, the stock
/// path's output, which never changes. The call's `rsp` is 16-aligned with
/// its shadow space; only the volatile registers change, which the code
/// after the site does not read (the displaced instructions set `rax`,
/// `rcx` and `rdx` again).
fn cave_guard(cave: usize, host: usize, output: Option<usize>) -> Vec<u8> {
    let mut c = vec![0x48, 0x83, 0xec, 0x28]; // sub rsp, 0x28
    c.extend([0x48, 0x8d, 0x4e, 0x10]); // lea rcx, [rsi+0x10]  ; the working copy
    c.extend([0x48, 0x89, 0xda]); // mov rdx, rbx             ; the current settings
    c.extend([0x4d, 0x8d, 0x86, 0x98, 0xf9, 0xff, 0xff]); // lea r8, [r14-0x668]  ; newobj
    match output {
        Some(word) => branch(&mut c, cave, &[0x4c, 0x8b, 0x0d], word), // mov r9, [rip+output]
        None => c.extend([0x4c, 0x8b, 0x8b, 0x54, 0x06, 0x00, 0x00]), // mov r9, [rbx+0x654]
    }
    call_abs(&mut c, host);
    c.extend([0x48, 0x83, 0xc4, 0x28, 0xc3]); // add rsp, 0x28; ret
    c
}

/// SETTINGS: the settings-collection copy's last store, as the near-page
/// version of the in-image cave the native path had (upstream #541).
/// Replays the overwritten store, writes the legacy UI flag and UI size as
/// Series S's preset has them — what the native path's UI pool is sized
/// for — and the output size kept at `output` (OUTPUT, which only the
/// menu's apply changes) into resFS on every store; then, with the rows,
/// calls `store` ([`cave_store`]: the stock Graphics rows' kept choices
/// into the copy, then the `vzeroupper`), and jumps back itself. `rsi` is
/// the destination collection; only `rax` and the flags change (`rcx`/`rdx`
/// are the next call's arguments, which the store keeps).
fn cave_settings(image_base: usize, cave: usize, output: usize, store: Option<usize>) -> Vec<u8> {
    let mut c = vec![0xc5, 0xfc, 0x11, 0x86, 0x38, 0x06, 0x00, 0x00]; // vmovups [rsi+0x638], ymm0 (the stock store)
    c.extend([0xc6, 0x86, 0x38, 0x06, 0x00, 0x00, 0x01]); // mov byte [rsi+0x638], 1 (legacy UI flag)
    c.extend([0x48, 0xb8]); // mov rax, legacy UI size
    c.extend(pair(LEGACY_UI_WIDTH, LEGACY_UI_HEIGHT));
    c.extend([0x48, 0x89, 0x86, 0x3c, 0x06, 0x00, 0x00]); // mov [rsi+0x63c], rax
    branch(&mut c, cave, &[0x48, 0x8b, 0x05], output); // mov rax, [rip+output]
    c.extend([0x48, 0x89, 0x86, 0x54, 0x06, 0x00, 0x00]); // mov [rsi+0x654], rax (resFS)
    match store {
        Some(store) => c.extend(call(cave + c.len(), store).expect("the store's cave out of rel32 reach")),
        None => c.extend([0xc5, 0xf8, 0x77]), // vzeroupper
    }
    c.extend(jmp(cave + c.len(), image_base + SETTINGS_STORE_NEXT as usize).expect("cave out of rel32 reach"));
    c
}

/// STORE: the settings store's host call, called from SETTINGS (`call
/// rel32`, so `rsp` is as at a callee's entry) with `rsi` the copy's
/// destination. The two arguments of the call after the site (`rcx`, `rdx`,
/// set before it and live) are pushed, the host gets the collection in
/// `rcx` and writes the stock Graphics rows' kept choices into it
/// ([`victory_stock_store`]), the arguments are popped, then the
/// `vzeroupper` the site displaced and a return to SETTINGS, which jumps
/// back. `rsi` and `rdi` are non-volatile, what the code after the site
/// reads; `rax` is dead there. The two pushes and 0x28 leave the host call
/// 16-aligned with its shadow space, and nothing above `rsp` is read.
fn cave_store(host: usize) -> Vec<u8> {
    let mut c = vec![0x51, 0x52, 0x48, 0x83, 0xec, 0x28]; // push rcx; push rdx; sub rsp, 0x28
    c.extend([0x48, 0x89, 0xf1]); // mov rcx, rsi  ; the copy's destination
    call_abs(&mut c, host);
    c.extend([0x48, 0x83, 0xc4, 0x28, 0x5a, 0x59]); // add rsp, 0x28; pop rdx; pop rcx
    c.extend([0xc5, 0xf8, 0x77, 0xc3]); // vzeroupper; ret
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
/// Refresh Rate (built through C1), Window Mode (adapterIndex), VSync, the
/// bools (through BOOL_GATE): Triple Buffering, DLSS Model (uiOverlay) and
/// the Display structure's two (Upscaler, DLSS Quality); the enums (through
/// the enum gate): Console (the video group's quality preset) and the two
/// pictures (the graphics settings' hidden enums); and the launcher's DLSS
/// Frame Generation (outputIndex) and Frame Generation Type
/// (frameRateLimit). [`ROW_TABLE`] holds them for the caves' lookups.
const WIDGET_ROWS: [u32; 13] = [
    pc_rows::RESOLUTION,
    pc_rows::REFRESH_RATE,
    pc_rows::WINDOW_MODE,
    pc_rows::VSYNC,
    pc_rows::TRIPLE_BUFFERED,
    pc_rows::FRAMEGEN,
    pc_rows::FG_TYPE,
    pc_rows::DLSS_MODEL,
    pc_rows::CONSOLE,
    pc_rows::X_PICTURE,
    pc_rows::S_PICTURE,
    pc_rows::UPSCALER,
    pc_rows::DLSS_QUALITY,
];

/// C2: the u32 builder's exit (`jmp` to the factory's return of `rdi`, the
/// finished widget). The rows' widgets ([`WIDGET_ROWS`]) get the page's
/// vtables at `vtables` (main, then the `+0x60` one), whose count, get and
/// set slots are the value stubs, and the Stepper template (`+0x34`) with
/// its param (`+0x58`) cleared: the ctor gave the struct members the
/// struct template and VSync its kind's. The name hash is read as C1
/// reads it and looked up in the table at `table` ([`table_lookup`]); a
/// NULL parMember, or a member that is none of the rows', is left as built.
/// Clobbers `rax`, `rcx`, `rdx` and the flags, which the factory's return
/// does not read.
fn cave_c2(image_base: usize, cave: usize, vtables: usize, table: usize) -> Vec<u8> {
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
    let (end, found) = table_lookup(&mut c, cave, table, ROW_ENTRY as u8);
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
    short(&mut c, end, done);
    short(&mut c, found, swap);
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
/// `mov r8, [rbx+0x50]` (the member), `mov ecx, edi`, `mov rdx, rbx`. The
/// caller sets `r9`, the binding context `victory_row_get` takes.
const GET_ARGS: [u8; 9] = [0x4c, 0x8b, 0x43, 0x50, 0x89, 0xf9, 0x48, 0x89, 0xda];
/// `mov r9, rsi` (the binding context the get was called with) for the
/// `victory_row_get` call; `xor r9d, r9d` where there is none.
const CTX_RSI: [u8; 3] = [0x49, 0x89, 0xf1];
const CTX_NONE: [u8; 3] = [0x45, 0x31, 0xc9];

/// The count slot (main slot 7, `rcx` the widget; the row builder calls it
/// right after the factory), filling the widget's fields as the stock
/// count fills them from the member, without binds. Value steps through
/// the text keys of the row's `n` value names (`victory_row_count`), which
/// follow each other from the first (`victory_row_text` of index 0):
/// Minimum is the first key, Maximum the last, Step 1. Value is the key of
/// the value shown (`victory_row_get`), Index that value's index and
/// RangeSize `n - 1`, which the stepper shows as `Index + 1 / n` (the get
/// widens it where the value shown is past the ones the row offers).
fn stub_count(host: &Host) -> Vec<u8> {
    let mut c = STUB_ENTER.to_vec();
    c.extend([0x48, 0x89, 0xcb]); // mov rbx, rcx  ; the widget
    c.extend(NAME_HASH);
    c.extend([0x89, 0xf9]); // mov ecx, edi
    call_abs(&mut c, host.row_count);
    c.extend([0x8d, 0x70, 0xff]); // lea esi, [rax-1]  ; n - 1
    c.extend([0x89, 0x73, RANGE_FIELD]); // mov [rbx+range], esi
    c.extend([0x6a, 0x01, 0x58, 0x89, 0x43, STEP_FIELD]); // push 1; pop rax; mov [rbx+step], eax — the dword imm form is a byte longer than the cave has room for
    c.extend([0x89, 0xf9, 0x31, 0xd2]); // mov ecx, edi; xor edx, edx
    call_abs(&mut c, host.row_text);
    c.extend([0x89, 0x43, MIN_FIELD]); // mov [rbx+min], eax  ; the first key
    c.extend([0x01, 0xf0, 0x89, 0x43, MAX_FIELD]); // add eax, esi; mov [rbx+max], eax  ; the last
    c.extend(GET_ARGS);
    c.extend(CTX_NONE); // the count has no binding context
    call_abs(&mut c, host.row_get);
    c.extend([0x89, 0x43, INDEX_FIELD]); // mov [rbx+index], eax
    c.extend([0x03, 0x43, MIN_FIELD, 0x89, 0x43, VALUE_FIELD]); // add eax, [rbx+min]; mov [rbx+value], eax
    c.extend(STUB_LEAVE);
    c
}

/// The get slot (main slot 9; `rcx` the widget, `rdx` the binding
/// context), binding as the stock get does: the widget's enabled/state
/// binds, then the value shown (`victory_row_get`) as Value — its key,
/// Minimum plus the index — its index and RangeSize: the range the count
/// set, or the index where the value shown is past the ones the row offers
/// (DLSS Frame Generation's stored value can be), so the stepper counts it
/// too. The binder stores each field itself, so a change is announced.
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
    c.extend(CTX_RSI); // the binding context the get was called with
    call_abs(&mut c, host.row_get);
    c.extend([0x89, 0xc7]); // mov edi, eax  ; the index (the name hash is done with)
    c.extend([0x89, 0xc2, 0x03, 0x53, MIN_FIELD]); // mov edx, eax; add edx, [rbx+min]
    bind_to(&mut c, VALUE_FIELD, VALUE);
    c.extend([0x89, 0xfa]); // mov edx, edi
    bind_to(&mut c, INDEX_FIELD, INDEX);
    c.extend([0x8b, 0x53, MAX_FIELD, 0x2b, 0x53, MIN_FIELD]); // mov edx, [rbx+max]; sub edx, [rbx+min]
    c.extend([0x39, 0xd7, 0x0f, 0x47, 0xd7]); // cmp edi, edx; cmova edx, edi  ; the larger of index and range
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
/// keys, then falls through to HELP (the extra help for the rows whose
/// attributes name no description); HELP ends in the tail the jump
/// displaced, which returns the widget. `rsi` is the widget; only the
/// volatile `rax`, `rcx`, `rdx` and the flags change, which the ctor's
/// callers do not read past its return.
fn cave_labels(cave: usize, table: usize, help: usize) -> Vec<u8> {
    let mut c = vec![0x83, 0x7e, 0x1c, 0x00]; // cmp dword [rsi+0x1c], 0  ; a label already?
    let has_label = c.len();
    c.extend([0x75, 0x00]); // jne .done
    c.extend([0x48, 0x8b, 0x46, 0x40, 0x48, 0x85, 0xc0]); // mov rax, [rsi+0x40]; test rax, rax  ; parMember
    let no_member = c.len();
    c.extend([0x74, 0x00]); // jz .done
    c.extend([
        0x48, 0x8b, 0x40, 0x08, // mov rax, [rax+8]               ; its data record
        0x8b, 0x40, 0x18, // mov eax, [rax+0x18]                   ; name hash
    ]);
    let (end, found) = table_lookup(&mut c, cave, table, LABEL_ENTRY as u8);
    let set = c.len();
    c.extend([
        0x8b, 0x51, 0x04, 0x89, 0x56, 0x1c, // mov edx, [rcx+4]; mov [rsi+0x1c], edx  ; the label key
        0x8b, 0x51, 0x08, 0x89, 0x56, 0x20, // mov edx, [rcx+8]; mov [rsi+0x20], edx  ; the description key
    ]);
    let done = c.len();
    c.extend(jmp(cave + c.len(), help).expect("labels out of rel32 reach HELP"));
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

/// HELP: the widget ctor's tail again, chained after [`cave_labels`] (the
/// hook enters LABELS_CAVE, which falls through here). A widget whose
/// description key (`+0x20`) is still 0 — the attributes named none — and
/// whose label key (`+0x1C`) is in the table at `table` ([`help_table`]:
/// the stock rows' label key and VIctory's help key) gets that help key.
/// The tail the jump displaced ends it, as LABELS' does. `rsi` is the
/// widget; only the volatile `rax`, `rcx`, `rdx` and the flags change.
fn cave_help(cave: usize, table: usize) -> Vec<u8> {
    let mut c = vec![0x83, 0x7e, 0x20, 0x00]; // cmp dword [rsi+0x20], 0  ; a description already?
    let has_desc = c.len();
    c.extend([0x75, 0x00]); // jne .done
    c.extend([0x8b, 0x46, 0x1c, 0x85, 0xc0]); // mov eax, [rsi+0x1c]; test eax, eax  ; the label key
    let no_label = c.len();
    c.extend([0x74, 0x00]); // jz .done
    let (end, found) = table_lookup(&mut c, cave, table, HELP_ENTRY as u8);
    let set = c.len();
    c.extend([
        0x8b, 0x51, 0x04, 0x89, 0x56, 0x20, // mov edx, [rcx+4]; mov [rsi+0x20], edx  ; the help key
    ]);
    let done = c.len();
    c.extend([0x48, 0x89, 0xf0, 0x48, 0x83, 0xc4, 0x20, 0x5e, 0xc3]); // mov rax, rsi; add rsp, 0x20; pop rsi; ret
    short(&mut c, has_desc, done);
    short(&mut c, no_label, done);
    short(&mut c, end, done);
    short(&mut c, found, set);
    c
}

/// [`cave_help`]'s table: [`pc_text::EXTRA_HELP`] as dwords (label key,
/// help key), then an entry of zeros.
fn help_table() -> Vec<u8> {
    let entries = pc_text::EXTRA_HELP.iter().flat_map(|&(label, help)| [label, help]);
    entries.chain([0; 2]).flat_map(u32::to_le_bytes).collect()
}

/// The per-tab build's call the GROUPS site displaces (`0x239E0A0`, the
/// tab's row count): `rcx` the owner, `rdx` a stack dword it zeroes.
const GROUPS_CALL: u32 = 0x0239_e0a0;

/// GROUPS: the settings page's per-tab build, at its call to
/// [`GROUPS_CALL`] with `rcx` the tab's owner (`rsi`) and `rdx` the count
/// it adds to (`[rsp+0x34]`). The owner's groups are built by the
/// descriptor visit that just ran; `victory_stock_groups` gives the
/// untitled ones VIctory's heading keys ([`pc_text::HEADINGS`], as #1382's
/// `name_stock_groups` does), then the displaced call runs with both
/// arguments as they were and the cave jumps back past the site. Only the
/// volatile registers change, which the code after the site does not read.
fn cave_groups(image_base: usize, cave: usize, host: usize) -> Vec<u8> {
    // At the site rsp is 16-aligned (the caller's pre-call state); the two
    // pushes keep it so, and sub rsp,0x20 leaves the host call its 32 bytes
    // of shadow space, aligned.
    let mut c = vec![0x51, 0x52, 0x48, 0x83, 0xec, 0x20]; // push rcx; push rdx; sub rsp, 0x20
    call_abs(&mut c, host);
    c.extend([0x48, 0x83, 0xc4, 0x20, 0x5a, 0x59]); // add rsp, 0x20; pop rdx; pop rcx
    call_abs(&mut c, image_base + GROUPS_CALL as usize);
    c.extend(jmp(cave + c.len(), image_base + GROUPS_NEXT as usize).expect("cave out of rel32 reach"));
    c
}

/// POOL: the settings row pool's creation, at its call to the pool
/// constructor ([`POOL_TARGET`]: `rcx` the pool, `edx` the capacity the
/// tunable gave, `r8d` the slot size). The capacity is raised by
/// [`POOL_EXTRA`] — the rows VIctory's members add — then the displaced
/// call runs with its other arguments as they were, and the cave jumps back
/// to the instruction after it. Only the volatile registers change.
fn cave_pool(image_base: usize, cave: usize) -> Vec<u8> {
    // Frameless: at the site rsp is 16-aligned and the caller's own 32-byte
    // shadow space sits under it, exactly as the stock call had it, so the
    // constructor runs under the stock stack conditions. It takes its
    // arguments in rcx/rdx/r8d and reads no incoming stack slots (its
    // prologue saves registers and subs rsp,0xa8; every [rsp+X] it touches
    // is inside that frame or the shadow space), so nothing above
    // rsp+0x20 is read and no frame is needed.
    let mut c = vec![0x83, 0xc2, u8::try_from(POOL_EXTRA).expect("pool extra fits a byte")]; // add edx, POOL_EXTRA
    call_abs(&mut c, image_base + POOL_TARGET as usize);
    c.extend(jmp(cave + c.len(), image_base + POOL_NEXT as usize).expect("cave out of rel32 reach"));
    c
}

/// Appends `op` and the rel32 from the end of the instruction (the
/// operand last) to `to`, for code being written at `cave`.
fn branch(c: &mut Vec<u8>, cave: usize, op: &[u8], to: usize) {
    c.extend(op);
    c.extend(rel32(cave + c.len() + 4, to).expect("cave out of rel32 reach"));
}

/// REVERT: the menu's revert, at its entry (`rcx` the controller): tells
/// `reverted` (the choices the rows keep host-side are dropped), then the
/// prologue the jump displaced and on past it.
fn cave_revert(image_base: usize, cave: usize, reverted: usize) -> Vec<u8> {
    let mut c = vec![0x51, 0x48, 0x83, 0xec, 0x20]; // push rcx; sub rsp, 0x20
    call_abs(&mut c, reverted);
    c.extend([0x48, 0x83, 0xc4, 0x20, 0x59]); // add rsp, 0x20; pop rcx
    c.extend([0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8d, 0x71, 0x10]); // push rsi; sub rsp, 0x20; lea rsi, [rcx+0x10]
    branch(&mut c, cave, &[0xe9], image_base + MENU_REVERT_NEXT as usize);
    c
}

/// CLOSE: the menu's close, at its tail jump (`rcx` the controller
/// `+0x19b0` ([`CTRL_CLOSE_ARG`]), the argument of the place the jump goes
/// to; `rsp` as at the close's entry): tells `closed`, with the working
/// copy — the controller `+0x10` ([`CTRL_WORKING`]), `rcx - 0x19a0` here —
/// in `rcx`, then the tail jump with `rcx` as it was.
fn cave_close(image_base: usize, cave: usize, closed: usize) -> Vec<u8> {
    let mut c = vec![0x51, 0x48, 0x83, 0xec, 0x20]; // push rcx; sub rsp, 0x20
    c.extend([0x48, 0x8d, 0x89]); // lea rcx, [rcx-0x19a0] ; the working copy
    c.extend((i32::from(CTRL_WORKING) - CTRL_CLOSE_ARG as i32).to_le_bytes());
    call_abs(&mut c, closed);
    c.extend([0x48, 0x83, 0xc4, 0x20, 0x59]); // add rsp, 0x20; pop rcx
    branch(&mut c, cave, &[0xe9], image_base + MENU_CLOSE_NEXT as usize);
    c
}

/// OPEN: the menu's open, after the copy that makes the working copy
/// (`rsi` the controller; `rsp` 16-aligned there, in the function's own
/// frame): tells `opened`, with the working copy — the controller `+0x10`
/// — in `rcx`, then the load the jump displaced (the holder, re-aimed from
/// here) and on past it. The volatile registers are dead across the copy
/// the site follows, and the code after it sets `rcx` and `rdx` anew;
/// `rax` is the load's.
fn cave_open(image_base: usize, cave: usize, opened: usize) -> Vec<u8> {
    let mut c = vec![0x48, 0x83, 0xec, 0x20]; // sub rsp, 0x20
    c.extend([0x48, 0x8d, 0x4e, CTRL_WORKING]); // lea rcx, [rsi+0x10] ; the working copy
    call_abs(&mut c, opened);
    c.extend([0x48, 0x83, 0xc4, 0x20]); // add rsp, 0x20
    branch(&mut c, cave, &[0x48, 0x8b, 0x05], image_base + SETTINGS_HOLDER as usize); // mov rax, [rip+holder] (displaced)
    branch(&mut c, cave, &[0xe9], image_base + MENU_OPEN_NEXT as usize);
    c
}

/// TEMPORAL: the temporal pass's scale setter, at its store of the scale
/// (`rcx` the pass): the scale kept at `scale` (SCALE) instead of the
/// immediate, so the scale a live output change sets is the one the device
/// reset sizes the scene with. `eax` is free: the setter's next call
/// answers in `xmm0`.
fn cave_temporal(image_base: usize, cave: usize, scale: usize) -> Vec<u8> {
    let mut c = Vec::new();
    branch(&mut c, cave, &[0x8b, 0x05], scale); // mov eax, [rip+scale]
    c.extend([0x89, 0x81, 0x90, 0x00, 0x00, 0x00]); // mov [rcx+0x90], eax
    branch(&mut c, cave, &[0xe9], image_base + SCALE_STORE_NEXT as usize);
    c
}

/// APPLY: the menu's apply, at its entry (`rcx` the controller, its working
/// copy at `+0x10`), which hands the copy itself to SetSettings (`0x23A5B40`,
/// the service's SetSettings): where the session's output follows the
/// Resolution row, `apply` ([`victory_output_apply`]) first takes the copy's
/// resolutionFullscreen as the output; then the guard ([`cave_apply_guard`])
/// looks at the copy, in place. Then the prologue the jump displaced and on
/// past it. `rsp` at the entry is as at any function's (the return address on
/// top); the frame taken leaves both calls 16-aligned with their shadow
/// space, and only `rcx` is live at the entry, saved.
fn cave_apply(image_base: usize, cave: usize, apply: Option<usize>, guard: usize) -> Vec<u8> {
    let mut c = vec![0x51, 0x48, 0x83, 0xec, 0x20]; // push rcx; sub rsp, 0x20
    if let Some(apply) = apply {
        c.extend([0x48, 0x8d, 0x49, CTRL_WORKING]); // lea rcx, [rcx+working]
        call_abs(&mut c, apply);
    }
    c.extend(call(cave + c.len(), guard).expect("guard out of rel32 reach")); // call the guard
    c.extend([0x48, 0x83, 0xc4, 0x20, 0x59]); // add rsp, 0x20; pop rcx
    c.extend([0x56, 0x57, 0x48, 0x83, 0xec, 0x28]); // push rsi; push rdi; sub rsp, 0x28 (displaced)
    branch(&mut c, cave, &[0xe9], image_base + MENU_APPLY_NEXT as usize);
    c
}

/// APPLY_GUARD: the menu's apply's guard, called from APPLY (`call rel32`,
/// so `rsp` is as at a callee's entry) with the controller where APPLY saved
/// it, `[rsp+0x50]` here. The current settings are had as the apply has them
/// first — `GetCurrent`, the holder's vtable's ninth slot, through the
/// holder ([`SETTINGS_HOLDER`]) — then `victory_settings_apply` gets the
/// working copy (`ctrl+0x10`), the current settings and the output,
/// `w | h << 32` ([`cave_guard`]'s two sources), and puts what it puts back
/// into the copy itself. Both calls find `rsp` 16-aligned with their shadow
/// space; the volatile registers are dead at the apply's entry, which reads
/// `rcx` only, and APPLY saved it.
fn cave_apply_guard(image_base: usize, cave: usize, host: usize, output: Option<usize>) -> Vec<u8> {
    let mut c = vec![0x48, 0x83, 0xec, 0x28]; // sub rsp, 0x28
    branch(&mut c, cave, &[0x48, 0x8b, 0x05], image_base + SETTINGS_HOLDER as usize); // mov rax, [rip+holder]
    c.extend([
        0x48, 0x89, 0xc1, // mov rcx, rax          ; the holder
        0x48, 0x8b, 0x01, // mov rax, [rcx]        ; its vtable
        0xff, 0x50, 0x48, // call qword [rax+0x48] ; GetCurrent() -> the current settings
        0x48, 0x89, 0xc2, // mov rdx, rax          ; the current settings
        0x48, 0x8b, 0x4c, 0x24, 0x50, // mov rcx, [rsp+0x50]  ; the controller, APPLY's push
        0x48, 0x8d, 0x49, CTRL_WORKING, // lea rcx, [rcx+working] ; the working copy
    ]);
    match output {
        Some(word) => branch(&mut c, cave, &[0x4c, 0x8b, 0x05], word), // mov r8, [rip+output]
        None => c.extend([0x4c, 0x8b, 0x82, 0x54, 0x06, 0x00, 0x00]), // mov r8, [rdx+0x654]
    }
    call_abs(&mut c, host);
    c.extend([0x48, 0x83, 0xc4, 0x28, 0xc3]); // add rsp, 0x28; ret
    c
}

/// TARGETS: the device reset's output-target callback (`0x248D810`), at its
/// copy of the output size the targets are made at (`rsp` as aligned as at
/// the call it displaces; `rdi` the caller's, saved by the prologue and set
/// before its own use). The stock callback makes the targets again only
/// when the legacy UI flag changed; this one also when the output size the
/// settings' apply set (nWidth|nHeight) is not the one they were made at —
/// the copy's last value, read before the copy runs again. Then the copy,
/// and the stock look at the flag or the making again.
fn cave_targets(image_base: usize, cave: usize) -> Vec<u8> {
    let at = |rva: u32| image_base + rva as usize;
    let mut c = Vec::new();
    branch(&mut c, cave, &[0x48, 0x8b, 0x05], at(TARGET_SIZE)); // mov rax, [rip+target size]
    c.extend([0x31, 0xff]); // xor edi, edi
    branch(&mut c, cave, &[0x48, 0x3b, 0x05], at(OUTPUT_SIZE)); // cmp rax, [rip+output size]
    c.extend([0x40, 0x0f, 0x95, 0xc7]); // setne dil
    branch(&mut c, cave, &[0xe8], at(TARGET_SIZE_COPY)); // call: target size := output size (displaced)
    c.extend([0x85, 0xff]); // test edi, edi
    let resized = c.len();
    c.extend([0x75, 0x00]); // jnz .make
    branch(&mut c, cave, &[0x48, 0x8b, 0x05], at(LEGACY_TARGETS)); // mov rax, [rip+legacy targets] (displaced)
    branch(&mut c, cave, &[0xe9], at(TARGETS_FLAG_LOOK)); // jmp the look at the flag
    let make = c.len();
    branch(&mut c, cave, &[0xe9], at(TARGETS_MAKE)); // .make: jmp the making again
    short(&mut c, resized, make);
    c
}

/// Copies `code` into the page image at `offset`.
fn put(caves: &mut [u8], offset: usize, code: &[u8]) {
    caves[offset..offset + code.len()].copy_from_slice(code);
}

/// The native output's part of the page: the size it starts at, and with
/// the rows what changes it live.
#[derive(Clone, Copy, Debug)]
struct Native {
    size: (u32, u32),
    live: Option<Live>,
}

/// What a live output change needs besides the image's addresses.
#[derive(Clone, Copy, Debug)]
struct Live {
    /// The temporal scale the session starts at (an `f32`'s bits): the
    /// immediate `native_1440p` patched in before mapping.
    scale: u32,
    /// [`victory_output_apply`]'s address.
    apply: usize,
}

/// The page's bytes and the site patches (RVA, bytes, in the order they
/// are written) for an image mapped at `image_base` with its caves at
/// `page`: the rows' with `rows`, the native output's settings-store stub
/// and live change with `native`. The game's adapterIndex consumers are
/// neutralised before the row that sets it is shown, the caves are in the
/// page before any jump to them, the text hook, the widgets' vtable swap
/// and their labels come before the rows that need them, the factory's
/// entry after the rows it builds, and the menu's apply that changes the
/// output after what carries a change; the two guards take the page's output
/// word where the native output path writes one. The apply is hooked with
/// the rows ([`Rows::apply_hook`]) for its guard, and calls the output apply
/// only where the output changes live. Pure: the tests call it with chosen
/// addresses.
fn build(image_base: usize, page: usize, rows: Option<&Rows>, native: Option<Native>, scene_live: Option<native_1440p::SceneLive>) -> (Vec<u8>, Vec<(u32, Vec<u8>)>) {
    let mut caves = vec![0xcc; PAGE_USED];
    let mut patches = Vec::new();
    let hook = |rva: u32, cave: usize, len: usize| (rva, jump_patch(image_base + rva as usize, page + cave, len));
    // The OUTPUT word the guards read: the native output path's, and the
    // scene apply's on Series S, where there is no native output.
    let output_word = (native.is_some() || scene_live.is_some()).then_some(page + OUTPUT);
    if let Some(rows) = rows {
        let text_site = image_base + pc_text::TEXT_SITE_RVA as usize;
        put(&mut caves, BOOL_GATE, &cave_bool_gate(image_base, page + BOOL_GATE, page + ROW_TABLE));
        put(&mut caves, ACCEPT, &cave_accept(image_base, page + ACCEPT, page + GUARD));
        put(
            &mut caves,
            GUARD,
            &cave_guard(page + GUARD, rows.host.settings_accept, output_word),
        );
        put(&mut caves, TAB, &cave_tab(image_base, page + TAB));
        put(&mut caves, C2, &cave_c2(image_base, page + C2, page + VTABLES, page + ROW_TABLE));
        put(&mut caves, TEXT, &pc_text::text_cave(page + TEXT, text_site, rows.host.text));
        put(&mut caves, STUB_COUNT, &stub_count(&rows.host));
        put(&mut caves, STUB_GET, &stub_get(image_base, &rows.host));
        put(&mut caves, STUB_SET, &stub_set(image_base, &rows.host));
        put(&mut caves, VTABLES, &row_vtables(&rows.vtables, page));
        put(&mut caves, LABELS_CAVE, &cave_labels(page + LABELS_CAVE, page + LABEL_TABLE, page + HELP));
        put(&mut caves, HELP, &cave_help(page + HELP, page + HELP_TABLE));
        put(&mut caves, LABEL_TABLE, &label_table());
        put(&mut caves, HELP_TABLE, &help_table());
        put(&mut caves, GROUPS, &cave_groups(image_base, page + GROUPS, rows.host.settings_groups));
        put(&mut caves, POOL, &cave_pool(image_base, page + POOL));
        put(&mut caves, REVERT, &cave_revert(image_base, page + REVERT, rows.host.settings_reverted));
        put(&mut caves, CLOSE, &cave_close(image_base, page + CLOSE, rows.host.settings_closed));
        put(&mut caves, OPEN, &cave_open(image_base, page + OPEN, rows.host.settings_opened));
        if rows.apply_hook {
            // The apply's guard, on the working copy the apply hands
            // SetSettings; the output apply only where the output changes
            // live.
            put(
                &mut caves,
                APPLY,
                &cave_apply(image_base, page + APPLY, native.and_then(|native| native.live).map(|live| live.apply), page + APPLY_GUARD),
            );
            put(
                &mut caves,
                APPLY_GUARD,
                &cave_apply_guard(image_base, page + APPLY_GUARD, rows.host.settings_apply, output_word),
            );
        }
        put(&mut caves, ROW_TABLE, &row_table());
        put(&mut caves, ENUM_GATE, &cave_enum_gate(image_base, page + ENUM_GATE, page + ROW_TABLE));
        patches.extend([
            // The game must not act on the Window Mode value: the
            // apply-time setter becomes `xor ecx, ecx`, the packed
            // adapter|output copy `xor rax, rax` (output 0 too — the row
            // that member carries now, DLSS Frame Generation, never writes
            // it).
            (ADAPTER_SETTER, vec![0x31, 0xc9, 0x90, 0x90, 0x90, 0x90]),
            (ADAPTER_COPY, vec![0x48, 0x31, 0xc0, 0x90, 0x90, 0x90, 0x90]),
            // The rows' text, and their widgets (Window Mode's, VSync's and
            // the launcher rows' u32 members are built as the u32s they are,
            // the bools through BOOL_GATE and the enums through the enum
            // gate, both looking their members up in ROW_TABLE; the rows
            // built without a label get keys of VIctory's).
            hook(pc_text::TEXT_SITE_RVA, TEXT, pc_text::TEXT_SITE_STOCK.len()),
            hook(BUILDER_EXIT, C2, 5),
            hook(BOOL_GATE_SITE, BOOL_GATE, 8),
            hook(WIDGET_CTOR_TAIL, LABELS_CAVE, 9),
            hook(ACCEPT_SITE, ACCEPT, 19),
            hook(TAB_SITE, TAB, 5),
            // The untitled groups' headings, and the widget pool's room
            // for the rows VIctory's members add.
            hook(GROUPS_SITE, GROUPS, 5),
            hook(POOL_SITE, POOL, POOL_SITE_LEN),
            // The video rows onto the Display tab (joaat_cs "Display");
            // adapterIndex's label and description become Window Mode's
            // (joaat "vid_window_mode", "vid_window_mode_desc"), outputIndex's
            // and frameRateLimit's the DLSS Frame Generation and Frame
            // Generation Type rows', and frameRateLimit's and uiOverlay's tab
            // the Display tab, where the video group already is.
            (VIDEO_TAB, 0x8cb1_18f1_u32.to_le_bytes().to_vec()),
            (WINDOW_MODE_LABEL, pc_text::joaat("vid_window_mode").to_le_bytes().to_vec()),
            (WINDOW_MODE_DESC, pc_text::joaat("vid_window_mode_desc").to_le_bytes().to_vec()),
            (FRAMEGEN_LABEL, pc_text::joaat("vid_framegen").to_le_bytes().to_vec()),
            (FRAMEGEN_DESC, pc_text::joaat("vid_framegen_desc").to_le_bytes().to_vec()),
            (FG_TYPE_LABEL, pc_text::joaat("vid_fg_type").to_le_bytes().to_vec()),
            (FG_TYPE_DESC, pc_text::joaat("vid_fg_type_desc").to_le_bytes().to_vec()),
            (FG_TYPE_TAB, 0x8cb1_18f1_u32.to_le_bytes().to_vec()),
            (MODEL_TAB, 0x8cb1_18f1_u32.to_le_bytes().to_vec()),
            // VIctory's five rows: their members' tabs, and their two
            // groups', the Display tab; their labels and descriptions
            // Console, Series X Picture, Series S Render Resolution,
            // Upscaler and DLSS Quality (joaat "vid_console", ...).
            (CONSOLE_TAB, 0x8cb1_18f1_u32.to_le_bytes().to_vec()),
            (PICTURES_TAB, 0x8cb1_18f1_u32.to_le_bytes().to_vec()),
            (UPSCALING_TAB, 0x8cb1_18f1_u32.to_le_bytes().to_vec()),
            (CONSOLE_LABEL, pc_text::joaat("vid_console").to_le_bytes().to_vec()),
            (CONSOLE_DESC, pc_text::joaat("vid_console_desc").to_le_bytes().to_vec()),
            (X_PICTURE_LABEL, pc_text::joaat("vid_series_x_picture").to_le_bytes().to_vec()),
            (X_PICTURE_DESC, pc_text::joaat("vid_series_x_picture_desc").to_le_bytes().to_vec()),
            (S_PICTURE_LABEL, pc_text::joaat("vid_series_s_resolution").to_le_bytes().to_vec()),
            (S_PICTURE_DESC, pc_text::joaat("vid_series_s_resolution_desc").to_le_bytes().to_vec()),
            (UPSCALER_LABEL, pc_text::joaat("vid_upscaler").to_le_bytes().to_vec()),
            (UPSCALER_DESC, pc_text::joaat("vid_upscaler_desc").to_le_bytes().to_vec()),
            (DLSS_QUALITY_LABEL, pc_text::joaat("vid_dlss_quality").to_le_bytes().to_vec()),
            (DLSS_QUALITY_DESC, pc_text::joaat("vid_dlss_quality_desc").to_le_bytes().to_vec()),
            // The choices the rows keep host-side follow the menu's revert
            // and close.
            hook(MENU_REVERT, REVERT, 9),
            hook(MENU_CLOSE_TAIL, CLOSE, 5),
            // The stock Graphics rows show their kept choices at the open.
            hook(MENU_OPEN_SITE, OPEN, 5),
        ]);
        // The menu's apply: its guard, where its site is the retail bytes.
        if rows.apply_hook {
            patches.push(hook(MENU_APPLY, APPLY, 6));
        }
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
        // The factory's enum entry is an offset from the jump table too.
        let enum_entry = i32::try_from((page + ENUM_GATE) as i64 - (image_base + FACTORY_TABLE as usize) as i64)
            .expect("cave out of jump-table reach");
        patches.push((FACTORY_ENUM_ENTRY, enum_entry.to_le_bytes().to_vec()));
    }
    if let Some(native) = native {
        put(&mut caves, OUTPUT, &pair(native.size.0, native.size.1));
        // With the rows, the store calls the host that writes the stock
        // Graphics rows' kept choices into the copy.
        let store = rows.map(|rows| {
            put(&mut caves, STORE, &cave_store(rows.host.settings_store));
            page + STORE
        });
        put(&mut caves, SETTINGS, &cave_settings(image_base, page + SETTINGS, page + OUTPUT, store));
        patches.push(hook(SETTINGS_STORE_SITE, SETTINGS, 11));
    }
    // The scene apply's words: OUTPUT on Series S too (the guards' output
    // source, the scene pick's size), SCALE the temporal scale it writes —
    // the starting one, `live`'s where the Resolution row's live change
    // has it, the session mode's otherwise.
    if native.is_none() && scene_live.is_some() {
        // Series S's output is its preset's; the scene apply reads the
        // settings' own resFS, but the guards' word is the same size.
        put(&mut caves, OUTPUT, &pair(native_1440p::SERIES_S_OUTPUT.0, native_1440p::SERIES_S_OUTPUT.1));
    }
    if let Some(live_scene) = scene_live {
        let scale = native.and_then(|n| n.live).map(|live| live.scale).unwrap_or_else(|| live_scene.mode.map_or(0, |mode| mode.scale().to_bits()));
        put(&mut caves, SCALE, &scale.to_le_bytes());
    }
    if let Some(native) = native {
        // The live change is the Resolution row's: it exists with the rows
        // only (the apply's `live` is had so), whatever the test's `Native`
        // says.
        if let (Some(live), true) = (native.live, rows.is_some()) {
            put(&mut caves, SCALE, &live.scale.to_le_bytes());
            put(&mut caves, TEMPORAL, &cave_temporal(image_base, page + TEMPORAL, page + SCALE));
            put(&mut caves, TARGETS, &cave_targets(image_base, page + TARGETS));
            // The scene's scale from the page; the output targets made
            // again for a new size, the legacy surfaces (and the pool
            // with the first of them) freed for it too.
            patches.extend([hook(SCALE_STORE, TEMPORAL, 10), (LEGACY_FREE, NOP9.to_vec()), hook(TARGETS_SITE, TARGETS, 12)]);
        }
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
/// is the error. Its live change comes with the Resolution row, and is
/// left out with one log line when a site of its own is not the retail
/// bytes, or when the scene is DLAA's full-size one, which the title has no
/// room for past its own 2560x1440: the output then stays the one the
/// session starts at, and a Resolution pick waits for the next start.
/// The menu's apply is hooked with the rows wherever its own site is the
/// retail bytes, so its guard runs; else one log line, and the guard runs at
/// Accept only.
#[cfg(windows)]
pub(crate) fn apply(image_base: usize, size: usize, parts: Parts) -> anyhow::Result<bool> {
    // The rows' availability publish goes through the image's own
    // property function; the rows remember the base for it.
    pc_rows::set_image_base(image_base);
    let bytes_at = |rva: u32, len: usize| -> Option<&'static [u8]> {
        let start = image_base.checked_add(rva as usize)?;
        (start.checked_add(len)? <= image_base + size)
            // SAFETY: inside the mapped image (bounds checked), which stays
            // mapped; the bytes are only read.
            .then(|| unsafe { std::slice::from_raw_parts(start as *const u8, len) })
    };
    let rows = if parts.rows {
        let sites = rows_sites();
        match check_stock(bytes_at, sites).and_then(|()| stock_vtables(bytes_at, image_base)) {
            Ok(vtables) => {
                let apply_hook = match check_stock(bytes_at, [&APPLY_SITE]) {
                    Ok(()) => true,
                    Err(why) => {
                        println!("display        the menu's apply is not hooked, its guard runs at Accept only: {why}");
                        false
                    }
                };
                Some(Rows { struct_rows: STRUCT_ROWS, host: Host::victory(), vtables, apply_hook })
            }
            Err(why) => {
                println!("pc settings    skipped: {why}");
                None
            }
        }
    } else {
        None
    };
    if let Some(((w, h), _)) = parts.native_output {
        check_stock(bytes_at, [&SETTINGS_STORE])
            .map_err(|why| anyhow::anyhow!("the {w}x{h} output's settings-store stub: {why}"))?;
    }
    // The live output, the live scene and the stock Graphics rows' live
    // apply go through the game's device reset, which hung in game: only
    // with `VICTORY_LIVE_RESETS=1` (experimental). Without it the
    // Resolution and scene rows save their choice for the next start, and
    // the stock rows' choices are kept for it (`stock_rows`).
    let live_resets = settings_accept::live_resets();
    let live = match (parts.native_output, &rows) {
        (Some(_), Some(rows)) if rows.struct_rows && !live_resets => {
            println!("display        the Resolution row applies at the next start (VICTORY_LIVE_RESETS=1: live, experimental)");
            None
        }
        (Some((_, scene)), Some(rows)) if rows.struct_rows && scene.full_size() => {
            println!("display        the output stays the one the session starts at: DLAA's scene is the output's full size");
            None
        }
        (Some(_), Some(rows)) if rows.struct_rows => match check_stock(bytes_at, LIVE_SITES) {
            Ok(()) => bytes_at(native_1440p::TEMPORAL_SCALE, 4)
                .and_then(|scale| scale.try_into().ok())
                .map(|scale| Live { scale: u32::from_le_bytes(scale), apply: victory_output_apply as *const () as usize }),
            Err(why) => {
                println!("display        the output stays the one the session starts at: {why}");
                None
            }
        },
        _ => None,
    };
    // The scene rows' live apply: where the title's FidelityFX path was
    // patched in (`scene` is an upscaler's share) and the rows are in —
    // Series X's with the native output path, Series S's with none (its
    // output is the preset's). A full-size scene (DLAA's, Ultra
    // Performance's 1/3 aside) has no room past the output's own size, as
    // `live` above says; the rows' choices then wait for the next start.
    let scene_live = match (rows.is_some(), parts.scene_live) {
        // The title's own temporal pass (`mode` None) writes the page's
        // SCALE word, which only the temporal cave feeds — the Resolution
        // row's live change's (`live`); without it there is no live scene.
        (true, Some(_)) if !live_resets => None,
        (true, Some(l)) if l.mode.is_none() && live.is_none() => None,
        (true, Some(live)) if !live.scene.full_size() => Some(live),
        (true, Some(_)) => {
            println!("display        the scene stays the one the session starts at: a full-size scene has no room past the output's own size");
            None
        }
        _ => None,
    };
    if rows.is_none() && parts.native_output.is_none() {
        return Ok(false);
    }
    let Some(page) = near(image_base) else {
        if let Some(((w, h), _)) = parts.native_output {
            anyhow::bail!("no memory within rel32 reach of the image for the {w}x{h} output's settings-store stub");
        }
        println!("pc settings    skipped: no RWX page within reach of the image");
        return Ok(false);
    };
    // The stock Graphics rows' kept choices: with the rows and the native
    // output path, whose settings-store stub writes them into every copy,
    // unless live. Their members come from the retail build's descriptors
    // of the image; a descriptor that is not the retail bytes, or a member
    // not where the guard's rows have it, leaves the rows read-only with one
    // line — nothing is kept then, and their descriptions say so.
    let stock = match (&rows, &parts.native_output, live_resets) {
        (Some(_), Some((output, _)), false) => match stock_members(image_base, bytes_at) {
            Ok(members) => {
                // The entries are fitted for the output the session runs at —
                // the native output path's size, what the store's stub keeps
                // in resFS and the title sizes its scene from — never for a
                // copy's own resolutionFullscreen.
                stock_rows::install(members, parts.settings_file.as_deref(), *output);
                // A kept render-scaling value the start applied at another
                // share than the one saved: its row's description says so,
                // set before the descriptions are built below.
                if let Some((saved, runs)) = stock_rows::fitted_scaling() {
                    pc_text::stock_scaling_fitted(saved, runs);
                }
                println!(
                    "display        the stock Graphics rows' choices are kept in {} and written into every settings store, a render scaling too large for the {}x{} output fitted to it",
                    parts.settings_file.as_ref().map_or_else(|| "memory only".to_string(), |file| file.display().to_string()),
                    output.0,
                    output.1
                );
                true
            }
            Err(why) => {
                println!("display        the stock Graphics rows are read-only: their members are not read from this build ({why})");
                false
            }
        },
        (Some(_), None, false) => {
            println!("display        the stock Graphics rows are read-only without the native output path: a change is not kept");
            false
        }
        _ => false,
    };
    if rows.is_some() {
        pc_text::stock_rows(if live_resets {
            pc_text::StockRows::Live
        } else if stock {
            pc_text::StockRows::NextStart
        } else {
            pc_text::StockRows::ReadOnly
        });
    }
    let native = parts.native_output.map(|(size, _)| Native { size, live });
    let (caves, patches) = build(image_base, page, rows.as_ref(), native, scene_live);
    if let (Some(_), Some((_, scene))) = (live, parts.native_output) {
        // SAFETY: the page's own words, aligned (OUTPUT to 8, SCALE to 4),
        // which stay for the life of the process; the title reads them with
        // plain loads.
        let words = unsafe { (&*((page + OUTPUT) as *const AtomicU64), &*((page + SCALE) as *const AtomicU32)) };
        let _ = LIVE_OUTPUT.set(LiveOutput { output: words.0, scale: words.1, scene });
    }
    if let Some(scene) = scene_live {
        // SAFETY: as above; the scene apply's words are the page's own.
        let words = unsafe { &*((page + SCALE) as *const AtomicU32) };
        native_1440p::set_scene_apply_words(words, scene, image_base);
        settings_accept::set_scene_apply(native_1440p::victory_scene_apply);
        println!("display        the DLSS Quality, Series S Render Resolution and Series X Picture rows change the scene live, through the settings' device reset");
    }
    // SAFETY: our own fresh RWX page, written before anything can run it.
    unsafe { std::ptr::copy_nonoverlapping(caves.as_ptr(), page as *mut u8, caves.len()) };
    for (rva, bytes) in &patches {
        write_site(image_base + *rva as usize, bytes).map_err(|e| anyhow::anyhow!("pc settings: site {rva:#x} could not be written: {e}"))?;
    }
    if let Some(rows) = &rows {
        let names = if rows.struct_rows {
            "Resolution, Refresh Rate, Window Mode, VSync, Triple Buffering, DLSS Frame Generation, Frame Generation Type, DLSS Model, Console, Series X Picture, Series S Render Resolution, Upscaler, DLSS Quality"
        } else {
            "Window Mode, VSync, Triple Buffering, DLSS Frame Generation, Frame Generation Type, DLSS Model, Console, Series X Picture, Series S Render Resolution, Upscaler, DLSS Quality"
        };
        println!("pc settings    Display rows ({names}) and their text, Graphics tab (caves at {page:#x})");
    }
    if let Some(((w, h), _)) = parts.native_output {
        println!(
            "display        every settings store keeps the output, {w}x{h} to start, and the legacy UI (stub at {:#x})",
            page + SETTINGS
        );
    }
    if live.is_some() {
        pc_rows::follow_output_live();
        println!("display        the Resolution row changes the output live, through the game's device reset");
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
        settings_reverted: 0x7ff6_1000_0060,
        settings_closed: 0x7ff6_1000_0070,
        settings_accept: 0x7ff6_1000_0080,
        settings_apply: 0x7ff6_1000_0090,
        settings_groups: 0x7ff6_1000_00a0,
        settings_store: 0x7ff6_1000_00b0,
        settings_opened: 0x7ff6_1000_00c0,
    };

    /// The menu's revert and close caves are this code: every branch and
    /// call aimed at its place, each cave fitting its room, and what each
    /// displaces the stock bytes of its site (its jump rebuilt from the
    /// place it goes to). The decoded comparison is `cave_dump`, checked
    /// by `tools/cave-decode`.
    #[test]
    fn the_revert_and_close_caves_are_the_designed_code() {
        let game = |rva: u32| TEST_BASE + rva as usize;
        // rel32 operands (offset, instruction end, target) and imm64 calls
        // (offset, target) are checked, then zeroed for the design.
        let check = |code: &[u8], cave: usize, rels: &[(usize, usize, usize)], calls: &[(usize, usize)], design: &str, room: usize| {
            let mut zeroed = code.to_vec();
            for &(at, end, target) in rels {
                assert_eq!(rel_target(code, at, end, TEST_PAGE + cave), target, "the rel32 at {at:#x} of {cave:#x}");
                zeroed[at..at + 4].fill(0);
            }
            for &(at, target) in calls {
                assert_eq!(imm64(code, at), target, "the call at {at:#x} of {cave:#x}");
                zeroed[at..at + 8].fill(0);
            }
            let design: Vec<u8> = design.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
            assert_eq!(zeroed, design, "cave {cave:#x}");
            assert!(code.len() <= room, "cave {cave:#x}");
        };
        let stock = |rva: u32| ROWS.iter().find(|s| s.rva == rva).unwrap();
        let jmp_to = |site: u32, to: u32| [&[0xe9][..], &(to - (site + 5)).to_le_bytes()].concat();

        let revert = cave_revert(TEST_BASE, TEST_PAGE + REVERT, TEST_HOST.settings_reverted);
        check(
            &revert,
            REVERT,
            &[(32, 36, game(MENU_REVERT_NEXT))],
            &[(7, TEST_HOST.settings_reverted)],
            "51 48 83 ec 20 48 b8 00 00 00 00 00 00 00 00 ff d0 48 83 c4 20 59 56 48 83 ec 20 48 8d 71 10 e9 00 00 00 00",
            CLOSE - REVERT,
        );
        assert_eq!(MENU_REVERT_NEXT, MENU_REVERT + 9);
        assert_eq!(check_site(stock(MENU_REVERT), Some(&revert[22..31])), Ok(()), "the prologue it displaces");

        // The close's tail jump has the controller `+0x19b0` in `rcx`: the
        // host gets the working copy, the controller `+0x10`.
        let close = cave_close(TEST_BASE, TEST_PAGE + CLOSE, TEST_HOST.settings_closed);
        check(
            &close,
            CLOSE,
            &[(30, 34, game(MENU_CLOSE_NEXT))],
            &[(14, TEST_HOST.settings_closed)],
            "51 48 83 ec 20 48 8d 89 60 e6 ff ff 48 b8 00 00 00 00 00 00 00 00 ff d0 48 83 c4 20 59 e9 00 00 00 00",
            OUTPUT - CLOSE,
        );
        assert_eq!(check_site(stock(MENU_CLOSE_TAIL), Some(&jmp_to(MENU_CLOSE_TAIL, MENU_CLOSE_NEXT))), Ok(()));
        assert_eq!((CTRL_WORKING as i32 - CTRL_CLOSE_ARG as i32).to_le_bytes(), [0x60, 0xe6, 0xff, 0xff], "rcx - 0x19a0");
        // The evidence the cave goes by: the open's hook takes the load
        // right after the working copy's copy, and the close's `add rsi,
        // 0x19b0; mov rcx, rsi` ends at the epilogue before the tail jump.
        let evidence = |rva: u32| MENU_EVIDENCE.iter().find(|s| s.rva == rva).unwrap();
        assert_eq!(
            (evidence(0x023a_54c1).rva as usize + evidence(0x023a_54c1).len, evidence(0x023a_5a36).rva as usize + evidence(0x023a_5a36).len),
            (MENU_OPEN_SITE as usize, MENU_CLOSE_TAIL as usize - 7)
        );

        // The open: the host gets the working copy, the controller `+0x10`
        // in `rsi`; the load the jump displaced is replayed, re-aimed.
        let open = cave_open(TEST_BASE, TEST_PAGE + OPEN, TEST_HOST.settings_opened);
        check(
            &open,
            OPEN,
            &[(27, 31, game(SETTINGS_HOLDER)), (32, 36, game(MENU_OPEN_NEXT))],
            &[(10, TEST_HOST.settings_opened)],
            "48 83 ec 20 48 8d 4e 10 48 b8 00 00 00 00 00 00 00 00 ff d0 48 83 c4 20 48 8b 05 00 00 00 00 e9 00 00 00 00",
            LABELS_CAVE - OPEN,
        );
        assert_eq!(MENU_OPEN_NEXT, MENU_OPEN_SITE + 7);
        let load = [
            &[0x48, 0x8b, 0x05][..],
            &i32::try_from(SETTINGS_HOLDER as i64 - (MENU_OPEN_SITE + 7) as i64).unwrap().to_le_bytes(),
        ]
        .concat();
        assert_eq!(check_site(stock(MENU_OPEN_SITE), Some(&load[..5])), Ok(()), "the load it displaces, rebuilt from the site");

        let (caves, _) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), None, None);
        assert_eq!(caves.len(), PAGE_USED);
        assert_ne!(caves[OPEN], 0xcc, "the open's cave is written with the rows");
    }

    /// The Accept cave is this code: the copy from the working copy into
    /// newobj, the fields put back from the current settings, the guard
    /// called before the displaced load, and the jump back to the call;
    /// what it displaces is the site's stock bytes (the service's load,
    /// rebuilt from where it reaches). The decoded comparison is
    /// `cave_dump`, checked by `tools/cave-decode`.
    #[test]
    fn the_accept_cave_is_the_designed_code() {
        let code = cave_accept(TEST_BASE, TEST_PAGE + ACCEPT, TEST_PAGE + GUARD);
        let mut zeroed = code.clone();
        for (at, end, target) in [
            (56, 60, TEST_PAGE + GUARD),
            (63, 67, TEST_BASE + SETTINGS_HOLDER as usize),
            (80, 84, TEST_BASE + ACCEPT_CALL as usize),
        ] {
            assert_eq!(rel_target(&code, at, end, TEST_PAGE + ACCEPT), target, "the rel32 at {at:#x}");
            zeroed[at..at + 4].fill(0);
        }
        let design: Vec<u8> = "56 48 8d b6 60 04 00 00 49 8d be e8 fd ff ff b9 18 02 00 00 f3 a4 5e 48 8b 83 38 06 00 00 \
             49 89 46 d0 8b 83 40 06 00 00 41 89 46 d8 48 8b 83 54 06 00 00 49 89 46 ec e8 00 00 00 00 48 8b 05 00 00 \
             00 00 48 8d 54 24 20 48 8b 48 08 48 8b 01 e9 00 00 00 00"
            .split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect();
        assert_eq!(zeroed, design);
        assert!(code.len() <= SETTINGS - ACCEPT);
        let site = [
            &[0x48, 0x8b, 0x05][..],
            &i32::try_from(SETTINGS_HOLDER as i64 - (ACCEPT_SITE + 7) as i64).unwrap().to_le_bytes(),
            &[0x48, 0x8d, 0x54, 0x24, 0x20, 0x48, 0x8b, 0x48, 0x08, 0x48, 0x8b, 0x01],
        ]
        .concat();
        let stock = ROWS.iter().find(|s| s.rva == ACCEPT_SITE).unwrap();
        assert_eq!(check_site(stock, Some(&site)), Ok(()));
    }

    /// The guard is this code: the host called with the working copy, the
    /// current settings, newobj and the output — the page's word, or on
    /// the stock output path the current settings' resolutionFullscreen —
    /// on a 16-aligned `rsp` with its shadow space. The builder writes it
    /// with the rows only, the page's word where the native output path
    /// is, and ACCEPT calls it. The decoded comparison is `cave_dump`,
    /// checked by `tools/cave-decode`.
    #[test]
    fn the_accept_guard_calls_the_host() {
        let host = TEST_HOST.settings_accept;
        let guard_word = cave_guard(TEST_PAGE + GUARD, host, Some(TEST_PAGE + OUTPUT));
        let mut zeroed = guard_word.clone();
        assert_eq!(rel_target(&guard_word, 21, 25, TEST_PAGE + GUARD), TEST_PAGE + OUTPUT, "the page's output word");
        zeroed[21..25].fill(0);
        let guard_current = cave_guard(TEST_PAGE + GUARD, host, None);
        assert_eq!(&guard_current[18..25], &[0x4c, 0x8b, 0x8b, 0x54, 0x06, 0x00, 0x00], "mov r9, [rbx+0x654]: the current settings' resolutionFullscreen");
        assert_eq!(&guard_current[..18], &guard_word[..18], "the frame and the first three arguments");
        assert_eq!(&guard_current[25..], &guard_word[25..], "the call and the return");
        assert_eq!((guard_word.len(), guard_current.len()), (42, 42));
        assert!(guard_word.len() <= PAGE_USED - GUARD);
        assert_eq!((imm64(&guard_word, 27), imm64(&guard_current, 27)), (host, host));
        zeroed[27..35].fill(0);
        let design: Vec<u8> = "48 83 ec 28 48 8d 4e 10 48 89 da 4d 8d 86 98 f9 ff ff 4c 8b 0d 00 00 00 00 \
             48 b8 00 00 00 00 00 00 00 00 ff d0 48 83 c4 28 c3"
            .split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect();
        assert_eq!(zeroed, design);
        // 0x28 taken at a callee's entry (rsp 8 past 16-alignment there)
        // leaves the call 16-aligned, with 32 bytes of shadow space.
        assert_eq!([guard_word[3], guard_word[40]], [0x28, 0x28]);

        let with_struct_rows = rows(true);
        for (with_rows, with_native, page_word) in
            [(true, false, false), (true, true, true), (false, false, false), (false, true, false)]
        {
            let (caves, _) = build(
                TEST_BASE,
                TEST_PAGE,
                with_rows.then_some(&with_struct_rows),
                with_native.then_some(native(true)),
                None,
            );
            let want = cave_guard(TEST_PAGE + GUARD, host, page_word.then_some(TEST_PAGE + OUTPUT));
            if with_rows {
                assert_eq!(caves[GUARD..GUARD + want.len()], want[..]);
                assert_eq!(
                    branch_target(&caves[ACCEPT..SETTINGS], 55, TEST_PAGE + ACCEPT),
                    TEST_PAGE + GUARD,
                    "ACCEPT calls the guard"
                );
            } else {
                assert!(caves[GUARD..APPLY_GUARD].iter().all(|b| *b == 0xcc), "no guard without the rows");
            }
            assert!(caves[GUARD + want.len()..APPLY_GUARD].iter().all(|b| *b == 0xcc), "nothing past the guard in its room");
        }
    }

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
        Rows { struct_rows, host: TEST_HOST, vtables: mapped(TEST_BASE), apply_hook: true }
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

        let s = cave_settings(base, TEST_PAGE + SETTINGS, TEST_PAGE + OUTPUT, None);
        assert_eq!(&s[..8], &[0xc5, 0xfc, 0x11, 0x86, 0x38, 0x06, 0x00, 0x00], "the replayed stock store");
        assert_eq!(s[s.len() - 5], 0xe9);
        assert_eq!(branch_target(&s, s.len() - 5, TEST_PAGE + SETTINGS), at(SETTINGS_STORE_NEXT));
        let imm: Vec<usize> = s.windows(2).enumerate().filter_map(|(i, w)| (w == [0x48, 0xb8]).then_some(i + 2)).collect();
        assert_eq!(imm.len(), 1);
        assert_eq!(s[imm[0]..imm[0] + 8], pair(LEGACY_UI_WIDTH, LEGACY_UI_HEIGHT));
        // The output size is the page's word, into resFS.
        let load = s.windows(3).position(|w| w == [0x48, 0x8b, 0x05]).unwrap();
        assert_eq!(rel_target(&s, load + 3, load + 7, TEST_PAGE + SETTINGS), TEST_PAGE + OUTPUT);
        assert_eq!(&s[load + 7..load + 14], &[0x48, 0x89, 0x86, 0x54, 0x06, 0x00, 0x00], "mov [rsi+0x654], rax");
        assert_eq!(&s[s.len() - 8..s.len() - 5], &[0xc5, 0xf8, 0x77], "vzeroupper before the jump back");
        assert!(s.len() <= TAB - SETTINGS);

        // With the rows, the store cave is called in the vzeroupper's place
        // and returns to the cave's own jump back: the host call with the
        // copy's destination, between the site's live arguments pushed and
        // popped.
        let s = cave_settings(base, TEST_PAGE + SETTINGS, TEST_PAGE + OUTPUT, Some(TEST_PAGE + STORE));
        // The 46 bytes before the `vzeroupper` are the plain cave's.
        assert_eq!(&s[..46], &cave_settings(base, TEST_PAGE + SETTINGS, TEST_PAGE + OUTPUT, None)[..46]);
        assert_eq!(s[46], 0xe8, "call rel32 to the store");
        assert_eq!(branch_target(&s, 46, TEST_PAGE + SETTINGS), TEST_PAGE + STORE);
        assert_eq!(s[51], 0xe9, "the cave's own jump back, live once the store returns");
        assert_eq!(s.len(), 56, "the call, then the cave's own jump back");
        assert_eq!(branch_target(&s, s.len() - 5, TEST_PAGE + SETTINGS), at(SETTINGS_STORE_NEXT), "the jump back past the site");
        let store = cave_store(TEST_HOST.settings_store);
        assert_eq!(&store[..9], &[0x51, 0x52, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xf1], "push rcx; push rdx; sub rsp, 28h; mov rcx, rsi");
        assert_eq!(imm64(&store, 11), TEST_HOST.settings_store);
        assert_eq!(&store[19..27], &[0xff, 0xd0, 0x48, 0x83, 0xc4, 0x28, 0x5a, 0x59], "call rax; add rsp, 28h; pop rdx; pop rcx");
        assert_eq!(&store[27..], &[0xc5, 0xf8, 0x77, 0xc3], "vzeroupper; ret");
        assert_eq!(store.len(), 31);
        assert!(store.len() <= LABELS_CAVE - STORE);

        let a = cave_accept(base, TEST_PAGE + ACCEPT, TEST_PAGE + GUARD);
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
        assert!(c1.len() <= BOOL_GATE - C1);

        let gate = cave_bool_gate(base, TEST_PAGE + BOOL_GATE, TEST_PAGE + ROW_TABLE);
        assert_eq!(&gate[..9], &[0x41, 0x89, 0xc3, 0x48, 0x8b, 0x06, 0x48, 0x85, 0xc0], "the type saved in r11d, then the name hash read");
        assert_eq!(&gate[11..18], &[0x48, 0x8b, 0x40, 0x08, 0x8b, 0x40, 0x18], "the name hash is in the data record");
        assert_eq!(rel_target(&gate, 21, 25, TEST_PAGE + BOOL_GATE), TEST_PAGE + ROW_TABLE, "the rows' table");
        let (end, found, replay) = (29, 33, 41);
        let as_u32 = gate.len() - 5;
        assert_eq!(
            [short_target(&gate, 9), short_target(&gate, end)],
            [replay, replay],
            "NULL parMember, or a member that is none of the rows': replayed"
        );
        assert_eq!(short_target(&gate, found), as_u32, "one of the rows': built as a u32");
        assert_eq!(
            &gate[25..replay],
            &[0x8b, 0x11, 0x85, 0xd2, 0x74, 0x0a, 0x39, 0xc2, 0x74, 0x14, 0x48, 0x83, 0xc1, 0x04, 0xeb, 0xf0],
            "the walk down the table, 4 bytes a row, back to the next"
        );
        assert_eq!(&gate[replay..replay + 5], &[0x45, 0x85, 0xdb, 0x0f, 0x85], "the replayed test, then jnz");
        assert_eq!(rel_target(&gate, replay + 5, replay + 9, TEST_PAGE + BOOL_GATE), at(FACTORY_RETURN), "a non-zero type: the NULL return");
        assert_eq!(branch_target(&gate, replay + 9, TEST_PAGE + BOOL_GATE), at(BOOL_GATE_NEXT), "the toggle's build goes on");
        assert_eq!(branch_target(&gate, as_u32, TEST_PAGE + BOOL_GATE), at(U32_BUILDER), "the bools among the rows: the u32 widget builder");
        assert!(gate.len() <= ACCEPT - BOOL_GATE);

        let enum_gate = cave_enum_gate(base, TEST_PAGE + ENUM_GATE, TEST_PAGE + ROW_TABLE);
        let stock = enum_gate.len() - 5;
        assert_eq!(&enum_gate[..8], &[0x48, 0x8b, 0x06, 0x48, 0x85, 0xc0, 0x74, (stock - 8) as u8], "NULL parMember: the enum builder's, as before");
        assert_eq!(&enum_gate[8..15], &[0x48, 0x8b, 0x40, 0x08, 0x8b, 0x40, 0x18], "the name hash is in the data record");
        assert_eq!(rel_target(&enum_gate, 18, 22, TEST_PAGE + ENUM_GATE), TEST_PAGE + ROW_TABLE, "the rows' table");
        assert_eq!(short_target(&enum_gate, 26), stock, "the table's end: the enum builder");
        assert_eq!(short_target(&enum_gate, 30), 38, "one of the rows': built as a u32");
        assert_eq!(&enum_gate[32..38], &[0x48, 0x83, 0xc1, 0x04, 0xeb, 0xf0], "the walk down the table, 4 bytes a row, back to the next");
        assert_eq!(branch_target(&enum_gate, 38, TEST_PAGE + ENUM_GATE), at(U32_BUILDER), "the enums among the rows: the u32 widget builder");
        assert_eq!(branch_target(&enum_gate, stock, TEST_PAGE + ENUM_GATE), at(ENUM_BUILDER), "every other: the enum builder");
        assert!(enum_gate.len() <= GUARD - ENUM_GATE);

        let t = cave_tab(base, TEST_PAGE + TAB);
        let call_at = 34; // 3+5+6+6+6+8 bytes before it
        assert_eq!(t[call_at], 0xe8);
        assert_eq!(branch_target(&t, call_at, TEST_PAGE + TAB), at(ADD_TAB));
        assert_eq!(&t[t.len() - 7..], &[0x48, 0x83, 0xc4, 0x58, 0x5f, 0x5e, 0xc3]);
        assert!(t.len() <= C2 - TAB);

        let c2 = cave_c2(base, TEST_PAGE + C2, TEST_PAGE + VTABLES, TEST_PAGE + ROW_TABLE);
        let done = c2.len() - 5;
        assert_eq!(&c2[..7], &[0x48, 0x8b, 0x47, 0x40, 0x48, 0x85, 0xc0]);
        assert_eq!((c2[7], short_target(&c2, 7)), (0x74, done), "NULL parMember: left as built");
        assert_eq!(&c2[9..16], &[0x48, 0x8b, 0x40, 0x08, 0x8b, 0x40, 0x18], "the name hash is in the data record");
        assert_eq!(rel_target(&c2, 19, 23, TEST_PAGE + C2), TEST_PAGE + ROW_TABLE, "the rows' table");
        let swap = 39;
        assert_eq!((c2[27], short_target(&c2, 27)), (0x74, done), "the table's end, a member that is none of the rows': left as built");
        assert_eq!((c2[31], short_target(&c2, 31)), (0x74, swap), "one of the rows': its vtables swapped in");
        assert_eq!(&c2[33..39], &[0x48, 0x83, 0xc1, 0x04, 0xeb, 0xf0], "the walk down the table, 4 bytes a row, back to the next");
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

        // The factory's entries are offsets from the jump table itself.
        let (_, patches) = build(base, TEST_PAGE, Some(&rows(true)), Some(native(false)), None);
        for (entry, cave) in [(FACTORY_STRUCT_ENTRY, C1), (FACTORY_ENUM_ENTRY, ENUM_GATE)] {
            let (_, bytes) = patches.iter().find(|(rva, _)| *rva == entry).unwrap();
            let offset = i32::from_le_bytes(bytes[..].try_into().unwrap());
            assert_eq!(at(FACTORY_TABLE).wrapping_add_signed(offset as isize), TEST_PAGE + cave, "{entry:#x}");
        }
    }

    /// The rows' table is the rows' members' name hashes, then the zero that
    /// ends it, where the caves' lookups read it, and comes with the rows only.
    #[test]
    fn the_rows_table_lists_the_rows_and_ends() {
        let (caves, _) = build(TEST_BASE, TEST_PAGE, Some(&rows(false)), None, None);
        let table: Vec<u32> = caves[ROW_TABLE..ROW_TABLE + (WIDGET_ROWS.len() + 1) * ROW_ENTRY]
            .chunks_exact(ROW_ENTRY)
            .map(|entry| u32::from_le_bytes(entry.try_into().unwrap()))
            .collect();
        assert_eq!(table, WIDGET_ROWS.iter().copied().chain([0]).collect::<Vec<_>>());
        assert_eq!(row_table().len(), (WIDGET_ROWS.len() + 1) * ROW_ENTRY);
        assert!(caves[ROW_TABLE + table.len() * ROW_ENTRY..ENUM_GATE].iter().all(|b| *b == 0xcc), "the table's spare room");
        assert!(WIDGET_ROWS.iter().all(|row| *row != 0), "a zero name hash would end the table early");
        let (caves, _) = build(TEST_BASE, TEST_PAGE, None, Some(native(true)), None);
        assert!(caves[ROW_TABLE..GUARD].iter().all(|b| *b == 0xcc), "no rows' table or enum gate without the rows");
    }

    /// The value stubs are this code, every `mov rax, imm64` aimed at its
    /// function, and each fits its place in the page. The decoded
    /// comparison is `cave_dump`, checked by `tools/cave-decode`.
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
             ff d0 8d 70 ff 89 73 7c 6a 01 58 89 43 74 89 f9 31 d2 48 b8 00 00 00 00 00 00 00 00 ff d0 89 43 \
             6c 01 f0 89 43 70 4c 8b 43 50 89 f9 48 89 da 45 31 c9 48 b8 00 00 00 00 00 00 00 00 ff d0 89 43 78 \
             03 43 6c 89 43 68 48 83 c4 20 5f 5e 5b c3",
            &[(0x19, TEST_HOST.row_count), (0x35, TEST_HOST.row_text), (0x55, TEST_HOST.row_get)],
            STUB_GET - STUB_COUNT,
        );
        check(
            &stub_get(TEST_BASE, &TEST_HOST),
            "53 56 57 48 83 ec 20 48 89 cb 48 89 d6 48 b8 00 00 00 00 00 00 00 00 ff d0 48 8b 43 40 48 8b 40 08 \
             8b 78 18 4c 8b 43 50 89 f9 48 89 da 49 89 f1 48 b8 00 00 00 00 00 00 00 00 ff d0 89 c7 89 c2 03 53 6c \
             48 8d 4b 68 49 89 f0 41 b9 11 30 e5 f4 48 b8 00 00 00 00 00 00 00 00 ff d0 89 fa 48 8d 4b 78 49 89 f0 \
             41 b9 f4 f2 bc 3d 48 b8 00 00 00 00 00 00 00 00 ff d0 8b 53 70 2b 53 6c 39 d7 0f 47 d7 48 8d 4b 7c 49 \
             89 f0 41 b9 f2 f4 90 37 48 b8 00 00 00 00 00 00 00 00 ff d0 48 83 c4 20 5f 5e 5b c3",
            &[
                (0x0f, game(WIDGET_STATE)),
                (0x32, TEST_HOST.row_get),
                (0x52, game(BIND)),
                (0x6d, game(BIND)),
                (0x91, game(BIND)),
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

    /// The labels and help caves are this code: LABELS' `lea` aimed at
    /// the label table, its end the jump into HELP, whose `lea` is aimed
    /// at the help table and whose end is the tail the ctor's jump
    /// displaced. The tables are pc_text's keys, each ended by zeros. The
    /// decoded comparison is `cave_dump`, checked by `tools/cave-decode`.
    #[test]
    fn rows_without_a_label_get_pc_texts_keys() {
        let help = cave_help(TEST_PAGE + HELP, TEST_PAGE + HELP_TABLE);
        let mut code = cave_labels(TEST_PAGE + LABELS_CAVE, TEST_PAGE + LABEL_TABLE, TEST_PAGE + HELP);
        assert_eq!(rel_target(&code, 25, 29, TEST_PAGE + LABELS_CAVE), TEST_PAGE + LABEL_TABLE);
        // LABELS ends in `jmp HELP`: its rel32, from the instruction's end.
        let jmp_at = code.len() - 5;
        assert_eq!(code[jmp_at], 0xe9);
        assert_eq!(rel_target(&code, jmp_at + 1, jmp_at + 5, TEST_PAGE + LABELS_CAVE), TEST_PAGE + HELP);
        code[25..29].fill(0);
        code[jmp_at + 1..jmp_at + 5].fill(0);
        let design: Vec<u8> = "83 7e 1c 00 75 33 48 8b 46 40 48 85 c0 74 2a 48 8b 40 08 8b 40 18 48 8d 0d 00 00 00 00 8b 11 85 \
             d2 74 16 39 c2 74 06 48 83 c1 0c eb f0 8b 51 04 89 56 1c 8b 51 08 89 56 20 e9 00 00 00 00"
            .split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect();
        assert_eq!(code, design);
        assert!(jmp_at + 5 <= HELP - LABELS_CAVE);
        // HELP is this code; its tail is the stock one the ctor's jump displaced.
        let site = ROWS.iter().find(|s| s.rva == WIDGET_CTOR_TAIL).unwrap();
        assert_eq!(check_site(site, Some(&help[help.len() - site.len..])), Ok(()), "the tail HELP ends in");
        let (caves, _) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), None, None);
        let entries: Vec<[u32; 3]> = caves[LABEL_TABLE..LABEL_TABLE_END]
            .chunks_exact(LABEL_ENTRY)
            .map(|e| std::array::from_fn(|i| u32::from_le_bytes(e[4 * i..4 * i + 4].try_into().unwrap())))
            .collect();
        let want: Vec<[u32; 3]> = pc_text::LABELS.iter().map(|&(m, l, d)| [m, l, d]).chain([[0; 3]]).collect();
        assert_eq!(entries, want);
        let help_entries: Vec<[u32; 2]> = caves[HELP_TABLE..HELP_TABLE + 0x30]
            .chunks_exact(HELP_ENTRY)
            .map(|e| std::array::from_fn(|i| u32::from_le_bytes(e[4 * i..4 * i + 4].try_into().unwrap())))
            .collect();
        let want_help: Vec<[u32; 2]> = pc_text::EXTRA_HELP.iter().map(|&(l, h)| [l, h]).chain([[0; 2]]).collect();
        assert_eq!(help_entries, want_help);
        assert!(pc_text::LABELS.iter().all(|&(member, _, _)| member != 0), "a zero name hash would end the table");
    }

    /// The groups and pool caves are this code: GROUPS keeps the displaced
    /// call's two arguments across the host call, then makes the displaced
    /// call and jumps back; POOL adds the extra rows to the capacity,
    /// calls the displaced constructor and jumps back. The decoded
    /// comparison is `cave_dump`, checked by `tools/cave-decode`.
    #[test]
    fn the_groups_and_pool_caves_are_the_designed_code() {
        let base = TEST_BASE;
        let at = |rva: u32| base + rva as usize;

        let groups = cave_groups(base, TEST_PAGE + GROUPS, TEST_HOST.settings_groups);
        // push rcx; push rdx; sub rsp,0x20; the host call; add rsp,0x20; pop rdx; pop rcx;
        // the displaced call; jmp back.
        assert_eq!(&groups[..6], &[0x51, 0x52, 0x48, 0x83, 0xec, 0x20]);
        let host_call = 6;
        assert_eq!(imm64(&groups, host_call + 2), TEST_HOST.settings_groups);
        assert_eq!((groups[host_call + 10], groups[host_call + 11]), (0xff, 0xd0), "call rax");
        assert_eq!(&groups[host_call + 12..host_call + 18], &[0x48, 0x83, 0xc4, 0x20, 0x5a, 0x59], "add rsp,0x20; pop rdx; pop rcx");
        let displaced = host_call + 18;
        assert_eq!(imm64(&groups, displaced + 2), at(GROUPS_CALL));
        assert_eq!((groups[displaced + 10], groups[displaced + 11]), (0xff, 0xd0), "call rax");
        assert_eq!(branch_target(&groups, groups.len() - 5, TEST_PAGE + GROUPS), at(GROUPS_NEXT));
        assert!(groups.len() <= POOL - GROUPS);

        let pool = cave_pool(base, TEST_PAGE + POOL);
        assert_eq!(&pool[..3], &[0x83, 0xc2, POOL_EXTRA as u8], "add edx, POOL_EXTRA");
        // Frameless: the constructor call runs under the stock stack
        // conditions, then the jump back to the instruction after the call.
        let ctor = 3;
        assert_eq!(imm64(&pool, ctor + 2), at(POOL_TARGET));
        assert_eq!((pool[ctor + 10], pool[ctor + 11]), (0xff, 0xd0), "call rax");
        assert_eq!(pool.len(), ctor + 12 + 5, "nothing between the call and the jump back");
        assert_eq!(branch_target(&pool, pool.len() - 5, TEST_PAGE + POOL), at(POOL_NEXT));
        assert!(pool.len() <= LABEL_TABLE - POOL);
    }

    /// The rows' vtables are the u32 widget's, with its count, get and set
    /// slots the stubs'.
    #[test]
    fn the_rows_vtables_are_the_widgets_with_the_stubs() {
        let (caves, _) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), None, None);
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
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), None, None);
        let (_, patch) = patches.iter().find(|(rva, _)| *rva == pc_text::TEXT_SITE_RVA).unwrap();
        assert_eq!(patch.len(), pc_text::TEXT_SITE_STOCK.len());
        assert_eq!(branch_target(patch, 0, site_va), TEST_PAGE + TEXT);
        let cave = pc_text::text_cave(TEST_PAGE + TEXT, site_va, TEST_HOST.text);
        assert_eq!(caves[TEXT..TEXT + cave.len()], cave[..]);
        assert_eq!(cave[cave.len() - 5], 0xe9);
        assert_eq!(branch_target(&cave, cave.len() - 5, TEST_PAGE + TEXT), site_va + patch.len(), "back past the displaced bytes");
        let host = (TEST_HOST.text as u64).to_le_bytes();
        assert!(cave.windows(10).any(|w| w[..2] == [0x48, 0xb8] && w[2..] == host), "victory_text is called");
    }

    /// Under the visibility eval's rule, with the query answering 1 for 1
    /// and 0 for 0, the struct rows' cond shows them enabled; the patches
    /// write it.
    #[test]
    fn conds_show_their_rows() {
        // The widget's state: 0 shown, 1 disabled, 2 hidden.
        let state = |[b0, b1, b2, b3]: [u8; 4]| {
            let query = |b: u8| u8::from(b == 1);
            if query(b2) != b3 { 2 } else { u8::from(query(b0) != b1) }
        };
        assert_eq!(state(SHOWN_COND), 0);
        let (_, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), None, None);
        for rva in [RESOLUTION_COND, REFRESH_COND] {
            assert!(patches.contains(&(rva, SHOWN_COND.to_vec())), "cond {rva:#x}");
        }
    }

    /// The native output's part as the builder tests take it: 2560x1440 to
    /// start, with or without the live change (its scale 1.0, its apply a
    /// chosen host address).
    fn native(live: bool) -> Native {
        Native { size: (2560, 1440), live: live.then_some(Live { scale: 1.0f32.to_bits(), apply: 0x7ff6_1000_00a0 }) }
    }

    /// The live output's caves are this code: every rip-relative operand,
    /// branch and call aimed at its place, each fitting its room, and what
    /// each displaces the stock bytes of its site (rebuilt from the places
    /// they reach), or past them where the hook jumps back.
    #[test]
    fn the_live_output_caves_are_the_designed_code() {
        let game = |rva: u32| TEST_BASE + rva as usize;
        let check = |code: &[u8], cave: usize, rels: &[(usize, usize, usize)], calls: &[(usize, usize)], design: &str, room: usize| {
            let mut zeroed = code.to_vec();
            for &(at, end, target) in rels {
                assert_eq!(rel_target(code, at, end, TEST_PAGE + cave), target, "the rel32 at {at:#x} of {cave:#x}");
                zeroed[at..at + 4].fill(0);
            }
            for &(at, target) in calls {
                assert_eq!(imm64(code, at), target, "the call at {at:#x} of {cave:#x}");
                zeroed[at..at + 8].fill(0);
            }
            let design: Vec<u8> = design.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
            assert_eq!(zeroed, design, "cave {cave:#x}");
            assert!(code.len() <= room, "cave {cave:#x}");
        };
        let stock = |rva: u32| LIVE_SITES.iter().find(|s| s.rva == rva).unwrap();
        let rel = |from: u32, to: u32| to.wrapping_sub(from).to_le_bytes();

        let temporal = cave_temporal(TEST_BASE, TEST_PAGE + TEMPORAL, TEST_PAGE + SCALE);
        check(
            &temporal,
            TEMPORAL,
            &[(2, 6, TEST_PAGE + SCALE), (13, 17, game(SCALE_STORE_NEXT))],
            &[],
            "8b 05 00 00 00 00 89 81 90 00 00 00 e9 00 00 00 00",
            APPLY - TEMPORAL,
        );
        // The store it takes over, up to its immediate (the session's scale).
        assert_eq!(check_site(stock(SCALE_STORE), Some(&[0xc7, 0x81, 0x90, 0x00, 0x00, 0x00])), Ok(()));
        assert_eq!((SCALE_STORE + 6, SCALE_STORE_NEXT), (native_1440p::TEMPORAL_SCALE, SCALE_STORE + 10));

        let apply = cave_apply(TEST_BASE, TEST_PAGE + APPLY, Some(0x7ff6_1000_00a0), TEST_PAGE + APPLY_GUARD);
        check(
            &apply,
            APPLY,
            &[(22, 26, TEST_PAGE + APPLY_GUARD), (38, 42, game(MENU_APPLY_NEXT))],
            &[(11, 0x7ff6_1000_00a0)],
            "51 48 83 ec 20 48 8d 49 10 48 b8 00 00 00 00 00 00 00 00 ff d0 e8 00 00 00 00 48 83 c4 20 59 \
             56 57 48 83 ec 28 e9 00 00 00 00",
            TARGETS - APPLY,
        );
        assert_eq!(check_site(stock(MENU_APPLY), Some(&apply[31..37])), Ok(()), "the prologue it displaces");
        assert_eq!(MENU_APPLY_NEXT, MENU_APPLY + 6);
        // Without the live change, the guard alone.
        let plain = cave_apply(TEST_BASE, TEST_PAGE + APPLY, None, TEST_PAGE + APPLY_GUARD);
        check(
            &plain,
            APPLY,
            &[(6, 10, TEST_PAGE + APPLY_GUARD), (22, 26, game(MENU_APPLY_NEXT))],
            &[],
            "51 48 83 ec 20 e8 00 00 00 00 48 83 c4 20 59 56 57 48 83 ec 28 e9 00 00 00 00",
            TARGETS - APPLY,
        );
        assert_eq!(check_site(stock(MENU_APPLY), Some(&plain[15..21])), Ok(()), "the prologue it displaces");

        let targets = cave_targets(TEST_BASE, TEST_PAGE + TARGETS);
        check(
            &targets,
            TARGETS,
            &[
                (3, 7, game(TARGET_SIZE)),
                (12, 16, game(OUTPUT_SIZE)),
                (21, 25, game(TARGET_SIZE_COPY)),
                (32, 36, game(LEGACY_TARGETS)),
                (37, 41, game(TARGETS_FLAG_LOOK)),
                (42, 46, game(TARGETS_MAKE)),
            ],
            &[],
            "48 8b 05 00 00 00 00 31 ff 48 3b 05 00 00 00 00 40 0f 95 c7 e8 00 00 00 00 85 ff 75 0c \
             48 8b 05 00 00 00 00 e9 00 00 00 00 e9 00 00 00 00",
            ROW_TABLE - TARGETS,
        );
        // The call and the load it displaces, rebuilt from where they reach.
        let site = [
            &[0xe8][..],
            &rel(TARGETS_SITE + 5, TARGET_SIZE_COPY),
            &[0x48, 0x8b, 0x05],
            &rel(TARGETS_SITE + 12, LEGACY_TARGETS),
        ]
        .concat();
        assert_eq!(check_site(stock(TARGETS_SITE), Some(&site)), Ok(()));
        assert_eq!(TARGETS_FLAG_LOOK, TARGETS_SITE + 12);
        // The legacy surfaces' skip: `cmp byte [uiOverlay], 0; jnz` past
        // their freeing (the flag at 0xA9438F4, the freeing's end 0x248D92B).
        let skip = [&[0x80, 0x3d][..], &rel(LEGACY_FREE + 7, 0x0a94_38f4), &[0x00, 0x75], &[(0x0248_d92b - (LEGACY_FREE + 9)) as u8]].concat();
        assert_eq!(check_site(stock(LEGACY_FREE), Some(&skip)), Ok(()));

        // The words start as the session's output and scale.
        let (caves, _) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), Some(native(true)), None);
        assert_eq!(caves[OUTPUT..OUTPUT + 8], pair(2560, 1440));
        assert_eq!(caves[SCALE..SCALE + 4], 1.0f32.to_le_bytes());
        assert_eq!(OUTPUT % 8 + SCALE % 4, 0, "the words are aligned for the atomics that write them");
    }

    /// The apply's guard is this code: the current settings had through
    /// the holder as the apply has them, then the host called with the
    /// working copy, the current settings and the output — the page's
    /// word, or on the stock output path the current settings'
    /// resolutionFullscreen — on a 16-aligned `rsp` with its shadow space.
    /// The builder writes it and the apply's hook with the rows only and
    /// where the apply's site is the retail bytes, the page's word where
    /// the native output path is, the output-apply call in APPLY only
    /// with the live change, and APPLY calls it. The decoded comparison is
    /// `cave_dump`, checked by `tools/cave-decode`.
    #[test]
    fn the_apply_guard_calls_the_host() {
        let game = |rva: u32| TEST_BASE + rva as usize;
        let host = TEST_HOST.settings_apply;
        let guard_word = cave_apply_guard(TEST_BASE, TEST_PAGE + APPLY_GUARD, host, Some(TEST_PAGE + OUTPUT));
        let mut zeroed = guard_word.clone();
        for (at, end, target) in [(7, 11, game(SETTINGS_HOLDER)), (35, 39, TEST_PAGE + OUTPUT)] {
            assert_eq!(rel_target(&guard_word, at, end, TEST_PAGE + APPLY_GUARD), target, "the rel32 at {at:#x}");
            zeroed[at..at + 4].fill(0);
        }
        assert_eq!(imm64(&guard_word, 41), host);
        zeroed[41..49].fill(0);
        let design: Vec<u8> = "48 83 ec 28 48 8b 05 00 00 00 00 48 89 c1 48 8b 01 ff 50 48 48 89 c2 48 8b 4c 24 50 \
             48 8d 49 10 4c 8b 05 00 00 00 00 48 b8 00 00 00 00 00 00 00 00 ff d0 48 83 c4 28 c3"
            .split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect();
        assert_eq!(zeroed, design);
        assert_eq!(guard_word.len(), 56);
        assert!(guard_word.len() <= PAGE_USED - APPLY_GUARD);
        // The controller APPLY pushed sits at [rsp+0x50] once the frame is
        // taken: APPLY's `push rcx; sub rsp, 0x20`, the call, then 0x28. And
        // 0x28 at a callee's entry (rsp 8 past 16-alignment there) leaves
        // both calls 16-aligned, with 32 bytes of shadow space.
        assert_eq!((&guard_word[23..28], &guard_word[51..56]), (&[0x48, 0x8b, 0x4c, 0x24, 0x50][..], &[0x48, 0x83, 0xc4, 0x28, 0xc3][..]));
        assert_eq!([guard_word[3], guard_word[54]], [0x28, 0x28]);
        let guard_current = cave_apply_guard(TEST_BASE, TEST_PAGE + APPLY_GUARD, host, None);
        assert_eq!(&guard_current[32..39], &[0x4c, 0x8b, 0x82, 0x54, 0x06, 0x00, 0x00], "mov r8, [rdx+0x654]: the current settings' resolutionFullscreen");
        assert_eq!((&guard_current[..32], &guard_current[39..]), (&guard_word[..32], &guard_word[39..]));

        let with_struct_rows = rows(true);
        for (with_native, live, page_word) in [(false, false, false), (true, false, true), (true, true, true)] {
            let native = Native { size: (2560, 1440), live: live.then_some(Live { scale: 1.0f32.to_bits(), apply: 0x7ff6_1000_00a0 }) };
            let (caves, patches) = build(TEST_BASE, TEST_PAGE, Some(&with_struct_rows), with_native.then_some(native), None);
            let want = cave_apply_guard(TEST_BASE, TEST_PAGE + APPLY_GUARD, host, page_word.then_some(TEST_PAGE + OUTPUT));
            assert_eq!(caves[APPLY_GUARD..APPLY_GUARD + want.len()], want[..]);
            assert!(caves[APPLY_GUARD + want.len()..STORE].iter().all(|b| *b == 0xcc), "nothing past the apply's guard, before the store's call");
            let store = cave_store(TEST_HOST.settings_store);
            if with_native {
                assert_eq!(&caves[STORE..STORE + store.len()], &store[..], "the store's host call, the native output's with the rows");
            } else {
                assert!(caves[STORE..STORE + store.len()].iter().all(|b| *b == 0xcc), "no store's host call without the native output");
            }
            assert!(caves[STORE + store.len()..OPEN].iter().all(|b| *b == 0xcc), "nothing past the store's call, before the open's");
            let open = cave_open(TEST_BASE, TEST_PAGE + OPEN, TEST_HOST.settings_opened);
            assert_eq!(&caves[OPEN..OPEN + open.len()], &open[..], "the open's host call, the rows' with the native output or without it");
            assert!(caves[OPEN + open.len()..LABELS_CAVE].iter().all(|b| *b == 0xcc), "nothing past the open's call, before the text caves");
            let apply = cave_apply(TEST_BASE, TEST_PAGE + APPLY, live.then_some(0x7ff6_1000_00a0), TEST_PAGE + APPLY_GUARD);
            assert_eq!(caves[APPLY..APPLY + apply.len()], apply[..]);
            assert!(caves[APPLY + apply.len()..TARGETS].iter().all(|b| *b == 0xcc), "nothing past the apply cave");
            let (_, hook) = patches.iter().find(|(rva, _)| *rva == MENU_APPLY).expect("the apply is hooked with the rows");
            assert_eq!(branch_target(hook, 0, game(MENU_APPLY)), TEST_PAGE + APPLY);
            assert_eq!(branch_target(&caves[APPLY..TARGETS], if live { 21 } else { 5 }, TEST_PAGE + APPLY), TEST_PAGE + APPLY_GUARD, "APPLY calls its guard");
        }
        // Without the rows, or where the apply's site is not the retail
        // bytes: no hook and no guard; Accept's guard is written still.
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, None, Some(native(true)), None);
        assert!(patches.iter().all(|(rva, _)| *rva != MENU_APPLY));
        let bad: Vec<(usize, u8)> = caves[APPLY..].iter().enumerate().filter(|(_, b)| **b != 0xcc).map(|(i, b)| (APPLY + i, *b)).collect();
        assert!(bad.is_empty(), "no apply cave without the rows: {bad:?}");
        let mut unhooked = rows(true);
        unhooked.apply_hook = false;
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, Some(&unhooked), Some(native(true)), None);
        assert!(patches.iter().all(|(rva, _)| *rva != MENU_APPLY), "the apply is hooked only where its site is the retail bytes");
        assert!(caves[APPLY..TARGETS].iter().all(|b| *b == 0xcc), "no apply cave without its hook");
        assert!(caves[APPLY_GUARD..STORE].iter().all(|b| *b == 0xcc), "nor its guard");
        let store = cave_store(TEST_HOST.settings_store);
        assert_eq!(&caves[STORE..STORE + store.len()], &store[..], "the store's host call is written with the rows");
        assert!(caves[STORE + store.len()..OPEN].iter().all(|b| *b == 0xcc), "nothing past it, before the open's");
        let open = cave_open(TEST_BASE, TEST_PAGE + OPEN, TEST_HOST.settings_opened);
        assert_eq!(&caves[OPEN..OPEN + open.len()], &open[..], "the open's host call is written with the rows still");
        assert!(caves[OPEN + open.len()..LABELS_CAVE].iter().all(|b| *b == 0xcc), "nothing past it, before the text caves");
        assert_ne!(caves[GUARD], 0xcc, "Accept's guard is written still");
    }

    /// The page's caves sit where the hooks jump.
    #[test]
    fn hooks_jump_into_their_caves() {
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), Some(native(true)), None);
        for (rva, cave) in [
            (BOOL_GATE_SITE, BOOL_GATE),
            (ACCEPT_SITE, ACCEPT),
            (TAB_SITE, TAB),
            (SETTINGS_STORE_SITE, SETTINGS),
            (BUILDER_EXIT, C2),
            (WIDGET_CTOR_TAIL, LABELS_CAVE),
            (GROUPS_SITE, GROUPS),
            (POOL_SITE, POOL),
            (pc_text::TEXT_SITE_RVA, TEXT),
            (MENU_REVERT, REVERT),
            (MENU_CLOSE_TAIL, CLOSE),
            (MENU_OPEN_SITE, OPEN),
            (SCALE_STORE, TEMPORAL),
            (TARGETS_SITE, TARGETS),
            (MENU_APPLY, APPLY),
        ] {
            let (_, bytes) = patches.iter().find(|(r, _)| *r == rva).unwrap();
            assert_eq!(branch_target(bytes, 0, TEST_BASE + rva as usize), TEST_PAGE + cave, "site {rva:#x}");
            assert!(bytes[5..].iter().all(|b| *b == 0x90));
            assert_ne!(caves[cave], 0xcc, "cave for {rva:#x} written");
        }
    }

    /// The stock output path leaves the settings copy alone (its stub's
    /// legacy UI values would overflow the stock UI pool), with the rows off
    /// only the native path's stub (and its output word) is written, and
    /// the live change only with it asked for. With the rows and no native
    /// output the apply is hooked still, for its guard, without the output
    /// apply.
    #[test]
    fn the_settings_store_goes_with_the_native_output_only() {
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(false)), None, None);
        assert!(patches.iter().all(|(rva, _)| *rva != SETTINGS_STORE_SITE));
        assert!(caves[SETTINGS..TAB].iter().all(|b| *b == 0xcc));
        let plain = cave_apply(TEST_BASE, TEST_PAGE + APPLY, None, TEST_PAGE + APPLY_GUARD);
        assert!(patches.contains(&(MENU_APPLY, jump_patch(TEST_BASE + MENU_APPLY as usize, TEST_PAGE + APPLY, 6))));
        assert_eq!(caves[APPLY..APPLY + plain.len()], plain[..], "the apply's guard, no output apply");
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, None, Some(native(false)), None);
        assert_eq!(patches.iter().map(|(rva, _)| *rva).collect::<Vec<_>>(), [SETTINGS_STORE_SITE]);
        assert!(caves[C2..OUTPUT].iter().all(|b| *b == 0xcc), "no widget, text, vtables or labels without the rows");
        assert!(caves[ROW_TABLE..].iter().all(|b| *b == 0xcc), "no rows' table, enum gate or guard without the rows");
        assert_eq!(caves[OUTPUT..OUTPUT + 8], pair(2560, 1440));
        assert!(caves[SCALE..].iter().all(|b| *b == 0xcc), "no live change without it");
        // The live change is the Resolution row's: `apply` hads it with the
        // rows only, so a `Native` that says otherwise writes nothing past
        // the settings stub.
        let (caves, patches) = build(TEST_BASE, TEST_PAGE, None, Some(native(true)), None);
        let live: Vec<u32> = patches.iter().map(|(rva, _)| *rva).filter(|rva| *rva != SETTINGS_STORE_SITE).collect();
        assert_eq!(live, [] as [u32; 0], "the live change is the rows' only");
        assert!(caves[APPLY..].iter().all(|b| *b == 0xcc), "no apply cave without the rows");
        // The store's host call is the rows' too: with them and the native
        // output, the settings cave calls it and it ends the site's code;
        // without the rows the settings cave ends itself.
        let plain = cave_settings(TEST_BASE, TEST_PAGE + SETTINGS, TEST_PAGE + OUTPUT, None);
        assert_eq!(&caves[SETTINGS..SETTINGS + plain.len()], &plain[..], "no store's call without the rows");
        let (caves, _) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), Some(native(false)), None);
        let store = cave_store(TEST_HOST.settings_store);
        assert_eq!(&caves[STORE..STORE + store.len()], &store[..], "the store's host call with the rows");
        assert!(caves[STORE + store.len()..OPEN].iter().all(|b| *b == 0xcc), "the store fits its room");
        let with = cave_settings(TEST_BASE, TEST_PAGE + SETTINGS, TEST_PAGE + OUTPUT, Some(TEST_PAGE + STORE));
        assert_eq!(&caves[SETTINGS..SETTINGS + with.len()], &with[..], "the settings cave calls it");
        assert_eq!(branch_target(&caves[SETTINGS..], 46, TEST_PAGE + SETTINGS), TEST_PAGE + STORE);
        let (caves, _) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), None, None);
        assert!(caves[STORE..OPEN].iter().all(|b| *b == 0xcc), "no store's call without the native output");
        let open = cave_open(TEST_BASE, TEST_PAGE + OPEN, TEST_HOST.settings_opened);
        assert_eq!(&caves[OPEN..OPEN + open.len()], &open[..], "the open's host call is the rows', without the native output too");
        assert!(caves[OPEN + open.len()..LABELS_CAVE].iter().all(|b| *b == 0xcc), "nothing past it, before the text caves");
        assert!(caves[SETTINGS..TAB].iter().all(|b| *b == 0xcc), "nor a settings cave");
    }

    /// The struct rows are written with their switch only; Window Mode's
    /// widget, the labels and the text hook either way.
    #[test]
    fn struct_rows_follow_their_switch() {
        for struct_rows in [false, true] {
            let (caves, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(struct_rows)), None, None);
            for site in STRUCT_ROW_SITES {
                assert_eq!(patches.iter().any(|(rva, _)| *rva == site.rva), struct_rows, "site {:#x}", site.rva);
            }
            assert_eq!(caves[C1..BOOL_GATE].iter().any(|b| *b != 0xcc), struct_rows);
            assert_ne!(caves[BOOL_GATE], 0xcc, "the uiOverlay gate is written either way");
            assert_ne!(caves[ENUM_GATE], 0xcc, "the enum gate is written either way");
            assert!(patches.iter().any(|(rva, _)| *rva == FACTORY_ENUM_ENTRY), "the enum entry is aimed at it either way");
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

    /// Every patch covers a stock site with exactly its length (the
    /// temporal scale's store also its immediate, which `native_1440p`
    /// patched), and every stock site is patched.
    #[test]
    fn patches_cover_the_stock_sites() {
        let (_, patches) = build(TEST_BASE, TEST_PAGE, Some(&rows(true)), Some(native(true)), None);
        let stock: Vec<&Stock> = ROWS.iter().chain(STRUCT_ROW_SITES).chain([&SETTINGS_STORE]).chain(LIVE_SITES).collect();
        assert_eq!(patches.len(), stock.len());
        for (rva, bytes) in &patches {
            let site = stock.iter().find(|s| s.rva == *rva).expect("patch without a stock site");
            let len = if *rva == SCALE_STORE { site.len + 4 } else { site.len };
            assert_eq!(len, bytes.len(), "site {rva:#x}");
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
        let sites = rows_sites().chain([&SETTINGS_STORE, &VTABLES_STOCK]).chain(LIVE_SITES);
        check_stock(bytes_at, sites).unwrap();
        // The member BOOL_GATE takes by its name hash is a bool's record in
        // the retail build.
        check_stock(bytes_at, [&TRIPLE_MEMBER]).unwrap();
        check_stock(bytes_at, LAYOUT).unwrap();
        // The section the Upscaler and DLSS Quality rows make shows the key
        // pc_text answers.
        check_stock(bytes_at, [&UPSCALING_HEADER_SITE]).unwrap();
        assert_eq!(
            bytes_at(UPSCALING_HEADER_SITE.rva, 4),
            Some(&pc_text::UPSCALING_HEADER.to_le_bytes()[..])
        );
        // The file's pointers are for the preferred base.
        assert_eq!(stock_vtables(bytes_at, PREFERRED_BASE as usize), Ok(mapped(PREFERRED_BASE as usize)));
    }


    /// With the retail executable named by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE`:
    /// the stock Graphics rows' members as the descriptors name them — the
    /// Graphics tab's 19 rows and the Advanced Graphics struct's 80, every
    /// u32 of the two stock blocks a member's start (the second bool of a
    /// field aside), each where the guard's rows have it, with the type it
    /// is kept under; the file's pointers are for the preferred base.
    /// Without it, nothing is checked.
    #[test]
    fn stock_members_come_from_the_retail_descriptors() {
        use victory_gpu::settings_accept::{ADVANCED_ROWS, GRAPHICS_ROWS};
        use victory_gpu::stock_rows::Kind;
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        let image = victory_loader::prepare(&bytes).unwrap();
        let bytes_at = |rva: u32, len: usize| {
            let offset = image.info.rva_to_file_offset(rva)? as usize;
            image.bytes.get(offset..offset + len)
        };
        let members = stock_members(PREFERRED_BASE as usize, bytes_at).unwrap();
        assert_eq!(members.len(), 99, "the Graphics tab's 19 rows and the Advanced Graphics struct's 80 members");
        for at in GRAPHICS_ROWS.clone().chain(ADVANCED_ROWS.clone()).step_by(4) {
            assert!(members.iter().any(|member| member.offset == at), "{at:#x}: no member of the stock rows starts here");
        }
        // Every member is at a 4-byte offset of the blocks, or the second
        // bool of one (its first beside it).
        for member in &members {
            let first = member.offset % 4 == 0 && (GRAPHICS_ROWS.contains(&member.offset) || ADVANCED_ROWS.contains(&member.offset));
            let second = member.kind == Kind::Bool && member.offset % 4 == 1 && members.iter().any(|other| other.offset + 1 == member.offset && other.kind == Kind::Bool);
            assert!(first || second, "{member:?}");
        }
        // Members the guard and the rows go by.
        for (offset, hash, kind) in [
            (0x44, 0x1d63_b691, Kind::Enum),    // ambientLightingQuality
            (0x48, 0xc46a_b757, Kind::Uint),    // anisotropicFiltering
            (0x5c, 0x6fa3_00dc, Kind::Float),   // graphicsQualityPreset
            (0x84, 0x8605_863e, Kind::Enum),    // textureQuality
            (0x8c, 0xfbba_0e4b, Kind::Enum),    // waterQuality
            (0xa0, 0x2fce_5d4f, Kind::Bool),    // asyncComputeEnabled
            (0x140, 0x513d_0a6c, Kind::Bool),   // rtLODLightShadows
            (0x141, 0xf8d9_e6c0, Kind::Bool),   // rtDynamicShadows
            (0x144, 0x56d2_5a85, Kind::Enum),   // scalingMode
            (0x1a0, 0xe63a_6729, Kind::Int),    // waterReflectionResX
            (0x1d0, 0xc017_3716, Kind::Float),  // manualMipBias
        ] {
            assert!(members.contains(&stock_rows::Member { offset, hash, kind }), "{offset:#x} {hash:#x}");
            assert!(victory_gpu::settings_accept::GRAPHICS_ROWS.contains(&offset) || ADVANCED_ROWS.contains(&offset));
        }
        // Not the console's Display rows, before the Graphics tab's.
        assert!(members.iter().all(|member| member.offset >= 0x44));
        // The mapped image's base works the same: the pointers move with it.
        let shifted = |rva: u32, len: usize| bytes_at(rva, len);
        assert_eq!(stock_members(PREFERRED_BASE as usize, shifted).unwrap(), members);
    }

    /// A descriptor is read as the retail build lays it out, and a count
    /// that does not match the offsets, a pointer or a record outside the
    /// image, or a type no stock row has is the error; a site that is not
    /// the retail bytes keeps [`stock_members`] from reading anything.
    #[test]
    fn stock_members_are_read_from_the_descriptors() {
        use victory_gpu::stock_rows::Kind;
        // A small image with one descriptor of three members — hdr,
        // hdrIntensity and rtDynamicShadows' records as the retail build
        // has them — at 0x100, its members' array at 0x200 and the records
        // at 0x240, 0x280 and 0x2c0.
        let mut image = vec![0u8; 0x400];
        image[0x100..0x108].copy_from_slice(&(PREFERRED_BASE + 0x200).to_le_bytes());
        image[0x108..0x10c].copy_from_slice(&0x299f_3ebeu32.to_le_bytes()); // the struct's name hash
        image[0x10c..0x110].copy_from_slice(&0x80u32.to_le_bytes()); // its size
        for (at, offset) in [0x10u32, 0x14, 0xb1].into_iter().enumerate() {
            image[0x112 + 4 * at..0x116 + 4 * at].copy_from_slice(&offset.to_le_bytes());
        }
        image[0x200] = 5;
        image[0x201..0x203].copy_from_slice(&3u16.to_le_bytes());
        for at in 0..3 {
            image[0x203 + 2 * at..0x205 + 2 * at].copy_from_slice(&((0x40 + 0x40 * at) as u16).to_le_bytes());
            let record = 0x240 + 0x40 * at;
            image[record + 0x18..record + 0x1c].copy_from_slice(&[0xe656_83e1u32, 0x374d_a11d, 0xf8d9_e6c0][at].to_le_bytes());
            image[record + 0x1c] = [0x00, 0x06, 0x00][at];
        }
        let descriptor = Stock { rva: 0x100, len: 0x1e, hash: "" };
        fn read(image: &[u8], base: usize, descriptor: &Stock) -> Result<Vec<(usize, u32, Kind)>, String> {
            descriptor_members(base, |rva, len| image.get(rva as usize..rva as usize + len), descriptor)
        }
        assert_eq!(
            read(&image, PREFERRED_BASE as usize, &descriptor).unwrap(),
            [(0x10, 0xe656_83e1, Kind::Bool), (0x14, 0x374d_a11d, Kind::Uint), (0xb1, 0xf8d9_e6c0, Kind::Bool)]
        );
        // The pointer is for another base: outside the image.
        assert!(read(&image, PREFERRED_BASE as usize + 0x1000, &descriptor).unwrap_err().contains("outside the image"));
        // A count that does not match the offsets.
        image[0x201..0x203].copy_from_slice(&2u16.to_le_bytes());
        assert!(read(&image, PREFERRED_BASE as usize, &descriptor).unwrap_err().contains("3 offsets and its array 2 members"));
        image[0x201..0x203].copy_from_slice(&3u16.to_le_bytes());
        // A record outside the image.
        image[0x205..0x207].copy_from_slice(&0xf000u16.to_le_bytes());
        assert!(read(&image, PREFERRED_BASE as usize, &descriptor).unwrap_err().contains("a member record"));
        image[0x205..0x207].copy_from_slice(&0x80u16.to_le_bytes());
        // A type no stock row has.
        image[0x240 + 0x1c] = 0x0c;
        assert!(read(&image, PREFERRED_BASE as usize, &descriptor).unwrap_err().contains("type 0xc"));
        // A descriptor that is not the retail bytes: nothing is read.
        static ZEROS: [u8; 0x100] = [0; 0x100];
        let zeros = |rva: u32, len: usize| -> Option<&[u8]> {
            let _ = rva;
            ZEROS.get(..len)
        };
        let err = stock_members(PREFERRED_BASE as usize, zeros).unwrap_err();
        assert!(err.contains("not the retail bytes"), "{err}");
        let none = |rva: u32, len: usize| -> Option<&[u8]> {
            let _ = (rva, len);
            None
        };
        let err = stock_members(PREFERRED_BASE as usize, none).unwrap_err();
        assert!(err.contains("outside the image"), "{err}");
    }

    /// With the retail executable named by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE`:
    /// the stock get our stub replaces (`STOCK_SLOTS[GET_SLOT]`, `0x023A4590`)
    /// is the shape the stub takes — it publishes the widget's state first
    /// (`WIDGET_STATE`, as `stub_get` calls it with the widget and the
    /// binding context), then binds Value, Index and RangeSize through
    /// `BIND` with the same property keys, in the same order, the key in
    /// `r9d` as `bind_to` sets it. Read from the image's bytes, not a
    /// transcription; without it, nothing is checked.
    #[test]
    fn the_stock_get_binds_as_the_stub_does() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        let image = victory_loader::prepare(&bytes).unwrap();
        let rva = STOCK_SLOTS[GET_SLOT];
        let offset = image.info.rva_to_file_offset(rva).expect("the stock get is in the image") as usize;
        // The stock get runs 0x1423A4590..0x1423A4681.
        let stock = image.bytes.get(offset..offset + 0xf1).expect("the stock get is in the image");
        // The events the stub mirrors, in order: a direct call to the state
        // publish or the binder (an `e8` whose rel32 lands on it — a byte
        // that only looks like one names itself in the failure), and a
        // `mov r9d, imm32` of one of the three property keys.
        #[derive(Debug, PartialEq)]
        enum Event {
            State,
            Key(u32),
            Bind,
        }
        let mut events = Vec::new();
        for i in 0..stock.len() {
            if stock[i] == 0xe8 && i + 5 <= stock.len() {
                let rel = i32::from_le_bytes(stock[i + 1..i + 5].try_into().unwrap());
                let target = (rva + i as u32 + 5).wrapping_add_signed(rel);
                if target == WIDGET_STATE {
                    events.push(Event::State);
                } else if target == BIND {
                    events.push(Event::Bind);
                }
            }
            if i + 6 <= stock.len() && stock[i] == 0x41 && stock[i + 1] == 0xb9 {
                let key = u32::from_le_bytes(stock[i + 2..i + 6].try_into().unwrap());
                if key == VALUE || key == INDEX || key == RANGE_SIZE {
                    events.push(Event::Key(key));
                }
            }
        }
        let want = [
            Event::State,
            Event::Key(VALUE),
            Event::Bind,
            Event::Key(INDEX),
            Event::Bind,
            Event::Key(RANGE_SIZE),
            Event::Bind,
        ];
        // The stock get does these in this order (other calls and keys it
        // makes are not the stub's); the stub's binds are the same three.
        let mut at = 0;
        for event in &events {
            if at < want.len() && event == &want[at] {
                at += 1;
            }
        }
        assert_eq!(at, want.len(), "the stock get's events: {events:?}");
    }

    /// With the retail executable named by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE`:
    /// every place a cave jumps back to, calls, or reads and writes is inside
    /// the image — code in an executable section, data in another — and no
    /// branch of the function holding a code site (its `.pdata` extent), from
    /// outside the site, lands inside the site past its first byte, where the
    /// patch's jump would be cut in half. The pool cave once stored to an RVA
    /// past the image's end, over a site holding such a branch's target.
    /// Without the image, nothing is checked.
    #[test]
    fn cave_places_and_sites_fit_the_retail_image() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        let info = victory_loader::prepare(&bytes).unwrap().info;
        const EXECUTE: u32 = 0x2000_0000;
        let section = |rva: u32| {
            info.sections.iter().find(|s| rva >= s.rva && rva < s.rva + s.virtual_size.max(s.file_size))
        };
        let code = [
            BOOL_GATE_NEXT, ACCEPT_CALL, SETTINGS_STORE_NEXT, ADD_TAB, ENUM_BUILDER, U32_BUILDER, FACTORY_RETURN,
            WIDGET_STATE, BIND, NOTIFY, MENU_REVERT_NEXT, MENU_CLOSE_NEXT, MENU_OPEN_NEXT, MENU_APPLY_NEXT, GROUPS_NEXT, GROUPS_CALL,
            POOL_NEXT, POOL_TARGET, SCALE_STORE_NEXT, TARGETS_FLAG_LOOK, TARGETS_MAKE, TARGET_SIZE_COPY,
            pc_text::TEXT_SITE_RVA,
        ];
        for rva in code {
            let s = section(rva).unwrap_or_else(|| panic!("code place {rva:#x} is outside the image"));
            assert_ne!(s.characteristics & EXECUTE, 0, "code place {rva:#x} is in {}, not code", s.name);
        }
        for rva in [SETTINGS_HOLDER, TARGET_SIZE, OUTPUT_SIZE, LEGACY_TARGETS, FACTORY_TABLE, WIDGET_VTABLES] {
            let s = section(rva).unwrap_or_else(|| panic!("data place {rva:#x} is outside the image"));
            assert_eq!(s.characteristics & EXECUTE, 0, "data place {rva:#x} is in {}, code", s.name);
        }

        let at = |rva: u32| info.rva_to_file_offset(rva).map(|o| o as usize);
        let pdata = info.sections.iter().find(|s| s.name == ".pdata").expect("the image has .pdata");
        let table = &bytes[pdata.file_offset as usize..][..pdata.virtual_size.min(pdata.file_size) as usize];
        let functions: Vec<(u32, u32)> = table
            .chunks_exact(12)
            .map(|e| (u32::from_le_bytes(e[0..4].try_into().unwrap()), u32::from_le_bytes(e[4..8].try_into().unwrap())))
            .filter(|(begin, _)| *begin != 0)
            .collect();
        // The patched sites only: a branch into the middle of one the hook
        // would cut; the menu's evidence is never patched.
        let sites = ROWS.iter().chain(STRUCT_ROW_SITES).chain([&SETTINGS_STORE]).chain(LIVE_SITES);
        let mut checked = 0;
        for site in sites.filter(|s| section(s.rva).is_some_and(|sec| sec.characteristics & EXECUTE != 0)) {
            let (begin, end) = *functions
                .iter()
                .find(|(b, e)| (*b..*e).contains(&site.rva))
                .unwrap_or_else(|| panic!("site {:#x} is in no .pdata function", site.rva));
            let inside = site.rva + 1..site.rva + site.len as u32;
            let base = at(begin).unwrap();
            let body = &bytes[base..base + (end - begin) as usize];
            // Every encoding of a relative jump, conditional jump or call
            // in the function (a byte scan: a false hit is a byte that only
            // looks like one, and would name itself here).
            for i in 0..body.len() {
                let from = begin + i as u32;
                if (site.rva..site.rva + site.len as u32).contains(&from) {
                    continue; // the site's own instructions, which its cave replays
                }
                let rel8 = |n: usize| body.get(i + n).map(|b| (from + n as u32 + 1).wrapping_add_signed(i32::from(*b as i8)));
                let rel32 = |n: usize| {
                    body.get(i + n..i + n + 4)
                        .map(|b| (from + n as u32 + 4).wrapping_add_signed(i32::from_le_bytes(b.try_into().unwrap())))
                };
                let target = match body[i] {
                    0x70..=0x7f | 0xeb => rel8(1),
                    0xe8 | 0xe9 => rel32(1),
                    0x0f if body.get(i + 1).is_some_and(|b| (0x80..=0x8f).contains(b)) => rel32(2),
                    _ => None,
                };
                if let Some(t) = target {
                    assert!(!inside.contains(&t), "{from:#x} branches to {t:#x}, inside site {:#x} (+{})", site.rva, site.len);
                }
            }
            checked += 1;
        }
        assert!(checked >= 15, "only {checked} code sites checked");

        // The apply's guard has the current settings as the apply has them:
        // the retail apply calls GetCurrent through the holder's vtable
        // (`mov rax, [rdi]; mov rcx, rdi; call [rax+0x48]` at 0x23A5A60), and
        // the guard makes the same call through `rax` (once through `rcx`,
        // the holder itself, which jumped to whatever its +0x48 field held).
        let call_at = at(MENU_APPLY + 0x16).unwrap();
        assert_eq!(&bytes[call_at..call_at + 3], &[0xff, 0x50, 0x48], "the retail apply's GetCurrent call");
        let guard = cave_apply_guard(TEST_BASE, TEST_PAGE + APPLY_GUARD, TEST_HOST.settings_apply, None);
        assert!(guard.windows(6).any(|w| w == [0x48, 0x8b, 0x01, 0xff, 0x50, 0x48]), "the guard calls GetCurrent as the apply does");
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

    /// `write_site_with` writes through its store and reports every
    /// failure it is given: a refused protection change is an error and
    /// nothing is stored; a failed restore or flush is an error too, and
    /// both are still attempted.
    #[test]
    fn write_site_reports_what_fails() {
        let bytes = [0x90u8; 8];
        let mut stored = Vec::new();
        // Everything works.
        assert_eq!(
            write_site_with(
                0x1000,
                &bytes,
                0x40,
                |_, b| stored.extend_from_slice(b),
                |_, _, _, _| true,
                |_, _| true,
            ),
            Ok(())
        );
        assert_eq!(stored, bytes);
        // The first protect fails: an error, and nothing is stored.
        stored.clear();
        let err = write_site_with(
            0x1000,
            &bytes,
            0x40,
            |_, b| stored.extend_from_slice(b),
            |_, _, _, _| false,
            |_, _| true,
        )
        .unwrap_err();
        assert!(err.contains("VirtualProtect"), "{err}");
        assert!(stored.is_empty());
        // The restore fails but the flush runs: both attempted, both named.
        let mut protect_calls = 0;
        let mut flushed = false;
        let err = write_site_with(
            0x1000,
            &bytes,
            0x40,
            |_, _| {},
            |_, _, _, _| {
                protect_calls += 1;
                protect_calls == 1 // writable, then restore fails
            },
            |_, _| {
                flushed = true;
                false // flush fails too
            },
        )
        .unwrap_err();
        assert_eq!(protect_calls, 2, "restore attempted after the copy");
        assert!(flushed, "flush attempted after the restore");
        assert!(err.contains("could not be restored"), "{err}");
        assert!(err.contains("could not be flushed"), "{err}");
        // The store runs between the writable and the restore.
        let order = std::cell::RefCell::new(Vec::new());
        let _ = write_site_with(
            0x1000,
            &bytes,
            0x40,
            |_, b| order.borrow_mut().extend_from_slice(b),
            |_, _, _, _| {
                order.borrow_mut().push(b'p');
                true
            },
            |_, _| {
                order.borrow_mut().push(b'f');
                true
            },
        );
        let mut want = vec![b'p'];
        want.extend_from_slice(&bytes);
        want.extend_from_slice(b"pf");
        assert_eq!(order.into_inner(), want);
    }

    /// Writes every cave's bytes and expected insns, plus the retail sites
    /// the caves replay, to the file `VICTORY_CAVE_DUMP` names, for the
    /// standalone `tools/cave-decode` disassembler check. Does nothing
    /// without that variable, so plain `cargo test` never writes files.
    #[test]
    fn cave_dump() {
        fn block(out: &mut String, kind: &str, name: &str, addr: usize, bytes: &[u8], expect: Option<&str>) {
            out.push_str(&format!("{kind} {name} {addr:x}\n"));
            out.push_str("bytes ");
            for (i, b) in bytes.iter().enumerate() {
                if i != 0 {
                    out.push(' ');
                }
                out.push_str(&format!("{b:02x}"));
            }
            out.push('\n');
            if let Some(expect) = expect {
                out.push_str("expect\n");
                out.push_str(expect);
                out.push('\n');
            }
            out.push_str("end\n");
        }

        let Some(path) = std::env::var_os("VICTORY_CAVE_DUMP") else {
            return;
        };
        let mut out = String::new();
        let page = TEST_PAGE;

        block(&mut out, "cave", "revert", page + REVERT, &cave_revert(TEST_BASE, page + REVERT, TEST_HOST.settings_reverted), Some(r#"push rcx
sub rsp, 20h
mov rax, 7ff610000060h
call rax
add rsp, 20h
pop rcx
push rsi
sub rsp, 20h
lea rsi, [rcx+10h]
jmp"#));
        block(&mut out, "cave", "close", page + CLOSE, &cave_close(TEST_BASE, page + CLOSE, TEST_HOST.settings_closed), Some(r#"push rcx
sub rsp, 20h
lea rcx, [rcx-19a0h]
mov rax, 7ff610000070h
call rax
add rsp, 20h
pop rcx
jmp"#));
        block(&mut out, "cave", "open", page + OPEN, &cave_open(TEST_BASE, page + OPEN, TEST_HOST.settings_opened), Some(r#"sub rsp, 20h
lea rcx, [rsi+10h]
mov rax, 7ff6100000c0h
call rax
add rsp, 20h
mov rax, [14aad3ce0h]
jmp"#));
        block(&mut out, "cave", "accept", page + ACCEPT, &cave_accept(TEST_BASE, page + ACCEPT, page + GUARD), Some(r#"push rsi
lea rsi, [rsi+460h]
lea rdi, [r14-218h]
mov ecx, 218h
rep movsb byte ptr [rdi], byte ptr [rsi]
pop rsi
mov rax, [rbx+638h]
mov [r14-30h], rax
mov eax, [rbx+640h]
mov [r14-28h], eax
mov rax, [rbx+654h]
mov [r14-14h], rax
call
mov rax, [14aad3ce0h]
lea rdx, [rsp+20h]
mov rcx, [rax+8]
mov rax, [rcx]
jmp"#));
        block(&mut out, "cave", "guard_word", page + GUARD, &cave_guard(page + GUARD, TEST_HOST.settings_accept, Some(page + OUTPUT)), Some(r#"sub rsp, 28h
lea rcx, [rsi+10h]
mov rdx, rbx
lea r8, [r14-668h]
mov r9, [150000600h]
mov rax, 7ff610000080h
call rax
add rsp, 28h
ret"#));
        block(&mut out, "cave", "guard_current", page + GUARD, &cave_guard(page + GUARD, TEST_HOST.settings_accept, None), Some(r#"sub rsp, 28h
lea rcx, [rsi+10h]
mov rdx, rbx
lea r8, [r14-668h]
mov r9, [rbx+654h]
mov rax, 7ff610000080h
call rax
add rsp, 28h
ret"#));
        block(&mut out, "cave", "settings", page + SETTINGS, &cave_settings(TEST_BASE, page + SETTINGS, page + OUTPUT, None), Some(r#"vmovups [rsi+638h], ymm0
mov [rsi+638h], 1
mov rax, 87000000f00h
mov [rsi+63ch], rax
mov rax, [150000600h]
mov [rsi+654h], rax
vzeroupper
jmp"#));
        // With the rows: the store's host call in the vzeroupper's place.
        block(&mut out, "cave", "settings_rows", page + SETTINGS, &cave_settings(TEST_BASE, page + SETTINGS, page + OUTPUT, Some(page + STORE)), Some(r#"vmovups [rsi+638h], ymm0
mov [rsi+638h], 1
mov rax, 87000000f00h
mov [rsi+63ch], rax
mov rax, [150000600h]
mov [rsi+654h], rax
call
jmp"#));
        block(&mut out, "cave", "store", page + STORE, &cave_store(TEST_HOST.settings_store), Some(r#"push rcx
push rdx
sub rsp, 28h
mov rcx, rsi
mov rax, 7ff6100000b0h
call rax
add rsp, 28h
pop rdx
pop rcx
vzeroupper
ret"#));
        block(&mut out, "cave", "c1", page + C1, &cave_c1(TEST_BASE, page + C1), Some(r#"mov rax, [rsi]
test rax, rax
je
mov rax, [rax+8]
mov eax, [rax+18h]
cmp eax, 0d556d2eah
je
cmp eax, 0f4df495eh
jne
jmp
jmp"#));
        block(&mut out, "cave", "bool_gate", page + BOOL_GATE, &cave_bool_gate(TEST_BASE, page + BOOL_GATE, page + ROW_TABLE), Some(r#"mov r11d, eax
mov rax, [rsi]
test rax, rax
je
mov rax, [rax+8]
mov eax, [rax+18h]
lea rcx, [1500006a0h]
mov edx, [rcx]
test edx, edx
je
cmp edx, eax
je
add rcx, 4
jmp
test r11d, r11d
jne
jmp
jmp"#));
        block(&mut out, "cave", "enum_gate", page + ENUM_GATE, &cave_enum_gate(TEST_BASE, page + ENUM_GATE, page + ROW_TABLE), Some(r#"mov rax, [rsi]
test rax, rax
je
mov rax, [rax+8]
mov eax, [rax+18h]
lea rcx, [1500006a0h]
mov edx, [rcx]
test edx, edx
je
cmp edx, eax
je
add rcx, 4
jmp
jmp
jmp"#));
        block(&mut out, "cave", "tab", page + TAB, &cave_tab(TEST_BASE, page + TAB), Some(r#"mov rcx, rsi
lea rdx, [rsp+2ch]
mov [rdx], 7a62ca2dh
mov r8d, 0bc098ed9h
mov r9d, 9a46cdb1h
mov [rsp+20h], 0e4df46d5h
call
add rsp, 58h
pop rdi
pop rsi
ret"#));
        block(&mut out, "cave", "c2", page + C2, &cave_c2(TEST_BASE, page + C2, page + VTABLES, page + ROW_TABLE), Some(r#"mov rax, [rdi+40h]
test rax, rax
je
mov rax, [rax+8]
mov eax, [rax+18h]
lea rcx, [1500006a0h]
mov edx, [rcx]
test edx, edx
je
cmp edx, eax
je
add rcx, 4
jmp
lea rax, [1500003b0h]
mov [rdi], rax
lea rax, [150000400h]
mov [rdi+60h], rax
mov [rdi+34h], 0e87016bdh
mov [rdi+58h], 0
jmp"#));
        block(&mut out, "cave", "stub_count", page + STUB_COUNT, &stub_count(&TEST_HOST), Some(r#"push rbx
push rsi
push rdi
sub rsp, 20h
mov rbx, rcx
mov rax, [rbx+40h]
mov rax, [rax+8]
mov edi, [rax+18h]
mov ecx, edi
mov rax, 7ff610000010h
call rax
lea esi, [rax-1]
mov [rbx+7ch], esi
push 1
pop rax
mov [rbx+74h], eax
mov ecx, edi
xor edx, edx
mov rax, 7ff610000040h
call rax
mov [rbx+6ch], eax
add eax, esi
mov [rbx+70h], eax
mov r8, [rbx+50h]
mov ecx, edi
mov rdx, rbx
xor r9d, r9d
mov rax, 7ff610000020h
call rax
mov [rbx+78h], eax
add eax, [rbx+6ch]
mov [rbx+68h], eax
add rsp, 20h
pop rdi
pop rsi
pop rbx
ret"#));
        block(&mut out, "cave", "stub_get", page + STUB_GET, &stub_get(TEST_BASE, &TEST_HOST), Some(r#"push rbx
push rsi
push rdi
sub rsp, 20h
mov rbx, rcx
mov rsi, rdx
mov rax, 1423a3870h
call rax
mov rax, [rbx+40h]
mov rax, [rax+8]
mov edi, [rax+18h]
mov r8, [rbx+50h]
mov ecx, edi
mov rdx, rbx
mov r9, rsi
mov rax, 7ff610000020h
call rax
mov edi, eax
mov edx, eax
add edx, [rbx+6ch]
lea rcx, [rbx+68h]
mov r8, rsi
mov r9d, 0f4e53011h
mov rax, 1423a38e0h
call rax
mov edx, edi
lea rcx, [rbx+78h]
mov r8, rsi
mov r9d, 3dbcf2f4h
mov rax, 1423a38e0h
call rax
mov edx, [rbx+70h]
sub edx, [rbx+6ch]
cmp edi, edx
cmova edx, edi
lea rcx, [rbx+7ch]
mov r8, rsi
mov r9d, 3790f4f2h
mov rax, 1423a38e0h
call rax
add rsp, 20h
pop rdi
pop rsi
pop rbx
ret"#));
        block(&mut out, "cave", "stub_set", page + STUB_SET, &stub_set(TEST_BASE, &TEST_HOST), Some(r#"push rbx
push rsi
push rdi
sub rsp, 20h
lea rbx, [rcx-60h]
mov rax, [rbx+40h]
mov rax, [rax+8]
mov edi, [rax+18h]
mov r9, [rbx+50h]
mov ecx, edi
mov rdx, rbx
mov r8d, [rbx+68h]
sub r8d, [rbx+6ch]
mov rax, 7ff610000030h
call rax
mov rcx, [rbx+50h]
mov rax, 1423a3420h
call rax
add rsp, 20h
pop rdi
pop rsi
pop rbx
ret"#));
        block(&mut out, "cave", "labels", page + LABELS_CAVE, &cave_labels(page + LABELS_CAVE, page + LABEL_TABLE, page + HELP), Some(r#"cmp [rsi+1ch], 0
jne
mov rax, [rsi+40h]
test rax, rax
je
mov rax, [rax+8]
mov eax, [rax+18h]
lea rcx, [1500009e0h]
mov edx, [rcx]
test edx, edx
je
cmp edx, eax
je
add rcx, 0ch
jmp
mov edx, [rcx+4]
mov [rsi+1ch], edx
mov edx, [rcx+8]
mov [rsi+20h], edx
jmp"#));
        block(&mut out, "cave", "help", page + HELP, &cave_help(page + HELP, page + HELP_TABLE), Some(r#"cmp [rsi+20h], 0
jne
mov eax, [rsi+1ch]
test eax, eax
je
lea rcx, [150000ab0h]
mov edx, [rcx]
test edx, edx
je
cmp edx, eax
je
add rcx, 8
jmp
mov edx, [rcx+4]
mov [rsi+20h], edx
mov rax, rsi
add rsp, 20h
pop rsi
ret"#));
        block(&mut out, "cave", "groups", page + GROUPS, &cave_groups(TEST_BASE, page + GROUPS, TEST_HOST.settings_groups), Some(r#"push rcx
push rdx
sub rsp, 20h
mov rax, 7ff6100000a0h
call rax
add rsp, 20h
pop rdx
pop rcx
mov rax, 14239e0a0h
call rax
jmp"#));
        block(&mut out, "cave", "pool", page + POOL, &cave_pool(TEST_BASE, page + POOL), Some(r#"add edx, 10h
mov rax, 1416cbe00h
call rax
jmp"#));
        let text_site = TEST_BASE + pc_text::TEXT_SITE_RVA as usize;
        block(&mut out, "cave", "text", page + TEXT, &pc_text::text_cave(page + TEXT, text_site, TEST_HOST.text), Some(r#"push rcx
push rdx
push r8
sub rsp, 20h
mov ecx, edx
mov rax, 7ff610000050h
call rax
add rsp, 20h
pop r8
pop rdx
pop rcx
test rax, rax
je
ret
push rsi
push rdi
push rbx
sub rsp, 40h
jmp"#));
        block(&mut out, "cave", "temporal", page + TEMPORAL, &cave_temporal(TEST_BASE, page + TEMPORAL, page + SCALE), Some(r#"mov eax, [150000608h]
mov [rcx+90h], eax
jmp"#));
        block(&mut out, "cave", "apply_live", page + APPLY, &cave_apply(TEST_BASE, page + APPLY, Some(0x7ff6_1000_00a0), page + APPLY_GUARD), Some(r#"push rcx
sub rsp, 20h
lea rcx, [rcx+10h]
mov rax, 7ff6100000a0h
call rax
call
add rsp, 20h
pop rcx
push rsi
push rdi
sub rsp, 28h
jmp"#));
        block(&mut out, "cave", "apply_plain", page + APPLY, &cave_apply(TEST_BASE, page + APPLY, None, page + APPLY_GUARD), Some(r#"push rcx
sub rsp, 20h
call
add rsp, 20h
pop rcx
push rsi
push rdi
sub rsp, 28h
jmp"#));
        block(&mut out, "cave", "targets", page + TARGETS, &cave_targets(TEST_BASE, page + TARGETS), Some(r#"mov rax, [1475e6fe0h]
xor edi, edi
cmp rax, [14a9438cch]
setne dil
call
test edi, edi
jne
mov rax, [14a9439b8h]
jmp
jmp"#));
        block(&mut out, "cave", "apply_guard_word", page + APPLY_GUARD, &cave_apply_guard(TEST_BASE, page + APPLY_GUARD, TEST_HOST.settings_apply, Some(page + OUTPUT)), Some(r#"sub rsp, 28h
mov rax, [14aad3ce0h]
mov rcx, rax
mov rax, [rcx]
call [rax+48h]
mov rdx, rax
mov rcx, [rsp+50h]
lea rcx, [rcx+10h]
mov r8, [150000600h]
mov rax, 7ff610000090h
call rax
add rsp, 28h
ret"#));
        block(&mut out, "cave", "apply_guard_current", page + APPLY_GUARD, &cave_apply_guard(TEST_BASE, page + APPLY_GUARD, TEST_HOST.settings_apply, None), Some(r#"sub rsp, 28h
mov rax, [14aad3ce0h]
mov rcx, rax
mov rax, [rcx]
call [rax+48h]
mov rdx, rax
mov rcx, [rsp+50h]
lea rcx, [rcx+10h]
mov r8, [rdx+654h]
mov rax, 7ff610000090h
call rax
add rsp, 28h
ret"#));

        // The retail sites the caves replay, read from the test image when
        // VICTORY_DISPLAY_PROFILE_TEST_IMAGE names it; each mirror line
        // gives the cave insn range (start inclusive, end exclusive) that
        // must decode equal to the site's.
        if let Some(image) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") {
            let bytes = std::fs::read(image).unwrap();
            let info = victory_loader::prepare(&bytes).unwrap().info;
            let site = |rva: u32, len: usize| {
                let at = info.rva_to_file_offset(rva).expect("site outside the image") as usize;
                bytes[at..at + len].to_vec()
            };
            let sites: &[(&str, u32, usize, &[(&str, usize, usize)])] = &[
                ("accept_site", ACCEPT_SITE, 19, &[("accept", 13, 17)]),
                ("settings_store", SETTINGS_STORE_SITE, 8, &[("settings", 0, 1), ("settings_rows", 0, 1)]),
                // The `vzeroupper` after the store: the settings cave's own
                // without the rows, the store's with them.
                ("settings_upper", SETTINGS_STORE_SITE + 8, 3, &[("settings", 6, 7), ("store", 9, 10)]),
                ("apply_site", MENU_APPLY, 6, &[("apply_live", 8, 11), ("apply_plain", 5, 8)]),
                ("menu_revert", MENU_REVERT, 9, &[("revert", 6, 9)]),
                ("menu_close", MENU_CLOSE_TAIL, 5, &[("close", 7, 8)]),
                // The open's load, replayed re-aimed from the cave.
                ("menu_open", MENU_OPEN_SITE, 7, &[("open", 5, 6)]),
                ("ctor_tail", WIDGET_CTOR_TAIL, 9, &[("help", 15, 19)]),
                ("text_site", pc_text::TEXT_SITE_RVA, pc_text::TEXT_SITE_STOCK.len(), &[("text", 14, 18)]),
            ];
            for &(name, rva, len, mirrors) in sites {
                block(&mut out, "site", name, rva as usize, &site(rva, len), None);
                for &(cave, start, end) in mirrors {
                    out.push_str(&format!("mirror {name} {cave} {start} {end}\n"));
                }
            }
        }

        std::fs::write(path, out).unwrap();
    }
}
