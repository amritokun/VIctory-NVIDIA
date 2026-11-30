//! The host half of the Resolution, Refresh Rate, Window Mode, VSync, Triple
//! Buffering, DLSS Frame Generation, Frame Generation Type and DLSS Model
//! rows of the game's Settings > DISPLAY page, and of VIctory's five more:
//! Console, Series X Picture, Series S Render Resolution, Upscaler and DLSS
//! Quality. The last three of the game's and the five are the launcher's
//! own choices ([`graphics_choices`]), on members the console build leaves
//! unused — outputIndex, frameRateLimit and uiOverlay — or hides: its
//! quality preset, two hidden enums of the graphics settings and two hidden
//! bools of the Display structure.
//! The widgets are the title's u32 steppers with VIctory's vtables
//! (`apps/victory/src/pc_settings.rs`, cave C2): the count, get and set
//! slots are stubs in VIctory's near page that call the four functions here
//! by address, on the title's UI thread.
//!
//! A row is named by its member's name hash (joaat_cs of the member's
//! name). The Resolution row keeps its choice for the next start and never
//! writes the settings: the game's device reset, which a live change needs,
//! hung in game. Only with `VICTORY_LIVE_RESETS=1` (experimental, for
//! investigating that hang; [`crate::settings_accept::live_resets`]) does it
//! edit its member in
//! the menu's working copy — the `field` the stubs pass (`[widget+0x50]`)
//! is resolutionFullscreen's `{w, h}` — where the session's output can
//! follow it live (the native output path with the rows, Series X:
//! [`follow_output_live`]): the menu's apply then makes the size the
//! output, and the game resets its device to it ([`output_applied`], which
//! also saves it for the next start).
//!
//! The Refresh Rate, Window Mode, VSync and Triple Buffering rows never
//! write their members (`field`: refreshRate's `{num, den}`, adapterIndex's
//! u32, vSync's and tripleBuffered's). A row that writes no title member
//! never hands the title a changed setting. (The reset is triggered by the
//! title's settings-change detector — vSync, refreshRate, tripleBuffered,
//! outputIndex, resolution and graphics fields; 2 of 3 observed resets at
//! a 3840x2160 output hung, both same-size; the hang's own cause is not
//! identified — the title's settings apply never reads vSync.) Each row
//! keeps its choice host-side until the menu is
//! left, which saves it ([`victory_settings_closed`]) and the layer applies
//! from its next look ([`display_settings`]), or reverts its changes, which
//! drops it ([`victory_settings_reverted`]). Refresh Rate and Window Mode
//! read their members only where they were never chosen: what an earlier
//! session committed stays until then.
//!
//! The stepper shows its value looked up as a text key, so the stubs step
//! through keys: a row's value at an index is shown as the key
//! [`victory_row_text`] answers for it ([`pc_text::value_key`]: the row's
//! first key plus the index), under which its name is registered with
//! [`pc_text::register`] at the first call.
//!
//! Eight rows are the launcher's own choices: the three above and Console,
//! Series X Picture, Series S Render Resolution, Upscaler and DLSS Quality.
//! None writes its member: each keeps its choice until the menu is left,
//! which writes it to the launcher's settings file — the F1 menu's, which
//! shows the same values ([`save_launcher_rows`], [`launcher_settings`]) —
//! or drops it ([`victory_settings_reverted`]). Frame generation and the DLSS
//! model are asked of the run at once ([`apply_launcher`]); the rest run at
//! the next start, as their descriptions say: the title reads the console
//! type once, at its start, and the renderer and Streamline are set up
//! before it. One choice the session takes as well: where the output follows
//! the Resolution row live, the Series X picture's 2560x1440 or 3840x2160
//! goes into the menu's working copy as a Resolution pick does, and the
//! menu's apply makes it the output ([`step_series_x_picture`]). A row whose
//! conditions do not hold — the Series X picture on Series S, the Series S
//! render resolution anywhere else, or with the title's upscaler — shows its
//! value and ignores its steps.
//!
//! None of them panics or unwinds into the title: every index is bounded,
//! every lookup checked, a file that cannot be written logged.

use std::collections::BTreeMap;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, Once};

use crate::display_settings::{self, WINDOW_MODE_NAMES};
use crate::graphics_choices::{
    self, ConsoleProfile, DlssModel, DlssQuality, FrameGenProvider, FrameGeneration, GraphicsChoice, GraphicsUpscaler,
    SeriesSResolution, SeriesXResolution,
};
use crate::launcher_settings;
use crate::pc_text;
use crate::streamline::Mode;
use victory_core::settings::Choice;

/// resolutionFullscreen's name hash: the Resolution row.
pub const RESOLUTION: u32 = 0xd556_d2ea;
/// refreshRate's: the Refresh Rate row.
pub const REFRESH_RATE: u32 = 0xf4df_495e;
/// adapterIndex's: the Window Mode row.
pub const WINDOW_MODE: u32 = 0x7c9e_4cac;
/// vSync's: the VSync row.
pub const VSYNC: u32 = 0xe9e6_7b25;
/// tripleBuffered's: the Triple Buffering row.
pub const TRIPLE_BUFFERED: u32 = 0x492f_95e8;
/// outputIndex's name hash: the DLSS Frame Generation row (the Monitor
/// row's member, relabelled — its value is never read or written).
pub const FRAMEGEN: u32 = 0xe666_7002;
/// frameRateLimit's: the Frame Generation Type row (likewise).
pub const FG_TYPE: u32 = 0x72a4_5e99;
/// uiOverlay's: the DLSS Model row (likewise).
pub const DLSS_MODEL: u32 = 0x091f_9f90;

/// quality's name hash: the Console profile row (the video group's quality
/// preset, relabelled — its value is never read or written).
pub const CONSOLE: u32 = 0x0ba0_0192e;
/// 1D87D273's: the Series X picture row (a hidden enum of the graphics
/// settings, likewise).
pub const X_PICTURE: u32 = 0x1d87_d273;
/// 1B79FB20's: the Series S render resolution row (the enum beside it).
pub const S_PICTURE: u32 = 0x1b79_fb20;
/// 074C2278's: the Upscaler row (a hidden bool of the Display structure).
pub const UPSCALER: u32 = 0x074c_2278;
/// 3854FFE5's: the DLSS quality row (the bool beside it).
pub const DLSS_QUALITY: u32 = 0x3854_ffe5;

/// The VSync row's values, the game's vSync 0..=2.
const VSYNC_NAMES: [&str; 3] = ["Off", "Every Refresh", "Every Second Refresh"];
/// The Triple Buffering row's values: the swap chain's buffer count, two or
/// eight ([`display_settings::triple_buffered`]).
const TRIPLE_NAMES: [&str; 2] = ["Off", "On"];

/// A host-side row's choice, not saved yet: the row's value, or
/// [`NO_CHOICE`]. Saved when the menu is left ([`victory_settings_closed`])
/// or dropped when it reverts its changes ([`victory_settings_reverted`]).
/// Only the title's UI thread touches it, from the row stubs and the menu's
/// close and revert hooks.
struct Pending(AtomicU32);

/// No choice in a [`Pending`].
const NO_CHOICE: u32 = u32::MAX;

/// The VSync row's choice not saved yet, a vSync value.
static VSYNC_CHOSEN: Pending = Pending::new();
/// The Refresh Rate row's, a rate in Hz that
/// [`display_settings::refresh_rates`] offers.
static REFRESH_CHOSEN: Pending = Pending::new();
/// The Window Mode row's, a window mode 0..=2.
static WINDOW_CHOSEN: Pending = Pending::new();
/// The Triple Buffering row's, 0 or 1.
static TRIPLE_CHOSEN: Pending = Pending::new();

/// The Resolution row's member as its stubs last passed it (`[widget+0x50]`:
/// resolutionFullscreen in the menu's working copy), or null: what the
/// Series X picture row writes its output size through, as the Resolution
/// row writes its pick. Set at each of the Resolution row's count and get
/// (the page's walk builds the Video section's rows before the graphics
/// settings' own, where the picture rows are) and cleared when the menu is
/// left ([`victory_settings_closed`]), so it is null or the working copy's
/// for as long as a picture row can be stepped. Only the title's UI thread
/// touches it.
static RESOLUTION_FIELD: AtomicPtr<u8> = AtomicPtr::new(ptr::null_mut());

/// The output sizes of the Series X picture's values that a session takes
/// where it follows the Resolution row live: 2560x1440 and 3840x2160. The
/// third, 1080p to 1440p, changes what the title draws, at the next start.
const X_PICTURE_LIVE: [(&str, (u32, u32)); 2] = [("1440", (2560, 1440)), ("4k", (3840, 2160))];
/// The rows that are offered under a condition ([`requirements_hold`]), in the order
/// [`IGNORED`] and [`NOT_OFFERED`] speak of them.
const PICTURE_ROWS: [Row; 2] = [Row::SeriesXPicture, Row::SeriesSPicture];
/// Why each of [`PICTURE_ROWS`] is not offered, for its line in the log.
const NOT_OFFERED: [&str; 2] =
    ["the Console row is Series S", "the Console row is not Series S, or the Upscaler row is Title"];
/// Whether the step each of [`PICTURE_ROWS`] ignored was logged: once a run.
static IGNORED: [AtomicBool; PICTURE_ROWS.len()] = [const { AtomicBool::new(false) }; PICTURE_ROWS.len()];

/// Whether the DLSS Quality row's ignored step was logged: once a run, as
/// [`IGNORED`] is for the picture rows.
static DLSS_IGNORED: AtomicBool = AtomicBool::new(false);

/// The image's preferred base, set at the start
/// ([`set_image_base`]): what the widget-state publish is called through.
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);

/// Remembers the image's base for the availability publish
/// ([`publish_availability`]); `apps/victory`'s `pc_settings` calls it when
/// the image's patches go in.
pub fn set_image_base(base: usize) {
    IMAGE_BASE.store(base, Ordering::Relaxed);
}

/// The widgets the rows' stubs have bound, by address: the row each is and
/// the binding context its get was passed, so a choice in one row can
/// repaint the availability of the others ([`repaint_availability`]). Only
/// the title's UI thread touches it.
static WIDGETS: Mutex<BTreeMap<usize, (Row, usize)>> = Mutex::new(BTreeMap::new());

/// The u32 widget's state byte: 0 shown and enabled, 1 shown and disabled
/// (the greyed look), 2 hidden (`sub_1423A36D0` writes it; our rows are
/// never hidden).
const WIDGET_STATE_DISABLED: u8 = 1;
/// The widget's "visible" presentation byte (`+0x39`), published under
/// [`PUBLISH_VISIBLE`].
const WIDGET_VISIBLE: usize = 0x39;
/// The widget's "editable" presentation byte (`+0x3A`), published under
/// [`PUBLISH_ENABLED`].
const WIDGET_EDITABLE: usize = 0x3a;
/// The title's property publish (`sub_14239EEE0`): the field's address,
/// the value, the binding context and the property's key.
const PUBLISH: u32 = 0x0239_eee0;
/// The key the editable byte is published under (`key::ENABLED` of #1382).
const PUBLISH_ENABLED: u32 = 0x654f_7df1;
/// The key the visible byte is published under (`key::VISIBLE` of #1382).
const PUBLISH_VISIBLE: u32 = 0x769b_5cd3;

impl Pending {
    const fn new() -> Pending {
        Pending(AtomicU32::new(NO_CHOICE))
    }

    /// The choice, if there is one.
    fn get(&self) -> Option<u32> {
        let value = self.0.load(Ordering::Relaxed);
        (value != NO_CHOICE).then_some(value)
    }

    /// Keeps `value` as the choice, or none (`None`).
    fn set(&self, value: Option<u32>) {
        self.0.store(value.unwrap_or(NO_CHOICE), Ordering::Relaxed);
    }

    /// Takes the choice, if there is one: none from now on.
    fn take(&self) -> Option<u32> {
        let value = self.0.swap(NO_CHOICE, Ordering::Relaxed);
        (value != NO_CHOICE).then_some(value)
    }
}

/// The resolution chosen in the row and not saved yet, packed `w | h << 32`
/// (0: none): saved with the menu's settings ([`save_resolution`]) or
/// dropped when the menu reverts them ([`victory_settings_reverted`]).
static CHOSEN: AtomicU64 = AtomicU64::new(0);
/// The resolution the next start runs at as far as this session knows,
/// packed (0: none saved — the session's own): `resolution=` in VIctory's
/// settings file, read at the first look when the row offers it, then each
/// one saved.
static SAVED: LazyLock<AtomicU64> = LazyLock::new(|| {
    let saved = display_settings::settings_file()
        .and_then(|file| display_settings::parse_size(&display_settings::saved_value(file, "resolution")?))
        .filter(|size| display_settings::modes().contains(size));
    AtomicU64::new(saved.map_or(0, pack))
});
/// Whether the session's output follows the Resolution row live
/// ([`follow_output_live`]).
static LIVE: AtomicBool = AtomicBool::new(false);

/// A launcher row's values: the choices of its typed choice in
/// [`graphics_choices`], in menu order — the value the launcher takes for
/// it (`victory-settings.txt`, [`launcher_settings`]), the same one the F1
/// menu saves, and the name the row shows for it.
#[derive(Clone, Copy)]
struct Values {
    /// How many values there are ([`graphics_choices::option_count`]).
    len: usize,
    /// The value at an index ([`choice`]); None past the values.
    at: fn(usize) -> Option<(&'static str, &'static str)>,
}

impl Values {
    /// `C`'s choices, as [`graphics_choices::values`] lists them.
    const fn of<C: Choice>() -> Values {
        Values { len: graphics_choices::option_count::<C>(), at: choice::<C> }
    }

    /// The value at `index`: how the launcher stores it, and the row's
    /// name for it. None past the values.
    fn get(self, index: usize) -> Option<(&'static str, &'static str)> {
        (self.at)(index)
    }

    /// The values in menu order.
    fn iter(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        (0..self.len).filter_map(move |index| self.get(index))
    }
}

/// `C`'s choice at `index`, as [`graphics_choices::values`] lists its
/// choices: how it is stored, and its label. None past them.
fn choice<C: Choice>(index: usize) -> Option<(&'static str, &'static str)> {
    graphics_choices::values::<C>().nth(index)
}

/// The launcher rows, in the order [`PENDING`] holds their choices.
const LAUNCHER_ROWS: [Row; 8] = [
    Row::FrameGen,
    Row::FgType,
    Row::DlssModel,
    Row::Console,
    Row::SeriesXPicture,
    Row::SeriesSPicture,
    Row::Upscaler,
    Row::DlssQuality,
];

/// The choice made in one of the launcher's rows and not saved yet, as the
/// value the launcher takes (`None`: none): saved when the menu is left
/// ([`save_launcher_rows`]) or dropped when the menu reverts its changes
/// ([`victory_settings_reverted`]). Only the title's UI thread touches it,
/// from the row stubs and the menu's close and revert hooks.
static PENDING: [Mutex<Option<String>>; LAUNCHER_ROWS.len()] = [const { Mutex::new(None) }; LAUNCHER_ROWS.len()];

/// The choice pending in `row`, if it is one of the launcher's.
fn pending(row: Row) -> Option<String> {
    LAUNCHER_ROWS
        .iter()
        .position(|r| *r == row)
        .and_then(|at| PENDING[at].lock().unwrap_or_else(|e| e.into_inner()).clone())
}

/// Keeps `value` as `row`'s choice until the settings are saved or
/// reverted; no choice when it is what the launcher setting holds already.
fn choose(row: Row, value: &str) {
    let Some(at) = LAUNCHER_ROWS.iter().position(|r| *r == row) else { return };
    let held = row.launcher().expect("a launcher row").0;
    let same = launcher_settings::value(held) == value;
    *PENDING[at].lock().unwrap_or_else(|e| e.into_inner()) = (!same).then(|| value.to_owned());
}

/// One of the rows; its value is its member's name hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Row {
    Resolution = RESOLUTION,
    RefreshRate = REFRESH_RATE,
    WindowMode = WINDOW_MODE,
    VSync = VSYNC,
    TripleBuffering = TRIPLE_BUFFERED,
    FrameGen = FRAMEGEN,
    FgType = FG_TYPE,
    DlssModel = DLSS_MODEL,
    Console = CONSOLE,
    SeriesXPicture = X_PICTURE,
    SeriesSPicture = S_PICTURE,
    Upscaler = UPSCALER,
    DlssQuality = DLSS_QUALITY,
}

impl Row {
    const ALL: [Row; LAUNCHER_ROWS.len() + 5] =
        [Row::Resolution, Row::RefreshRate, Row::WindowMode, Row::VSync, Row::TripleBuffering, Row::FrameGen, Row::FgType, Row::DlssModel, Row::Console, Row::SeriesXPicture, Row::SeriesSPicture, Row::Upscaler, Row::DlssQuality];

    /// The launcher setting this row is, with the values it takes and the
    /// names the row shows for them ([`Values`]); None for the game's own rows.
    fn launcher(self) -> Option<(&'static str, Values)> {
        match self {
            Row::FrameGen => Some((FrameGeneration::KEY, Values::of::<FrameGeneration>())),
            Row::FgType => Some((FrameGenProvider::KEY, Values::of::<FrameGenProvider>())),
            Row::DlssModel => Some((DlssModel::KEY, Values::of::<DlssModel>())),
            Row::Console => Some((ConsoleProfile::KEY, Values::of::<ConsoleProfile>())),
            Row::SeriesXPicture => Some((SeriesXResolution::KEY, Values::of::<SeriesXResolution>())),
            Row::SeriesSPicture => Some((SeriesSResolution::KEY, Values::of::<SeriesSResolution>())),
            Row::Upscaler => Some((GraphicsUpscaler::KEY, Values::of::<GraphicsUpscaler>())),
            Row::DlssQuality => Some((DlssQuality::KEY, Values::of::<DlssQuality>())),
            _ => None,
        }
    }

    /// The row whose member's name hash is `name_hash`, if it is one of ours.
    fn of(name_hash: u32) -> Option<Row> {
        Row::ALL.into_iter().find(|row| *row as u32 == name_hash)
    }

    /// How many values the stepper steps through: the offered sizes and
    /// rates ([`display_settings::modes`],
    /// [`display_settings::refresh_rates`]), the three window modes, the
    /// three vSyncs, two buffer counts, the launcher rows' choices
    /// ([`Values`]) — but DLSS Frame Generation's as many as the run offers
    /// ([`frame_generation_options`]) — and no more than a row's keys leave
    /// room for ([`pc_text::ROW_VALUES`]).
    fn count(self) -> usize {
        let count = match self {
            Row::Resolution => display_settings::modes().len(),
            Row::RefreshRate => display_settings::refresh_rates().len(),
            Row::WindowMode => WINDOW_MODE_NAMES.len(),
            Row::VSync => VSYNC_NAMES.len(),
            Row::TripleBuffering => TRIPLE_NAMES.len(),
            Row::FrameGen => frame_generation_options(),
            row => row.launcher().map_or(1, |(_, values)| values.len),
        };
        count.min(pc_text::ROW_VALUES as usize)
    }

    /// How many values it has, offered or not: as many as it steps through,
    /// but DLSS Frame Generation's all, since a value stored past the ones
    /// the run offers stays what it is and is shown by its name.
    fn values(self) -> usize {
        if self == Row::FrameGen { graphics_choices::option_count::<FrameGeneration>() } else { self.count() }
    }

    /// The name of its value at `index` ("2560 x 1440", "120 Hz",
    /// "Borderless", "Every Refresh", "On"), or None past its values.
    fn value_name(self, index: usize) -> Option<String> {
        match self {
            Row::Resolution => display_settings::modes().get(index).map(|(w, h)| format!("{w} x {h}")),
            Row::RefreshRate => display_settings::refresh_rates().get(index).map(|hz| format!("{hz} Hz")),
            Row::WindowMode => WINDOW_MODE_NAMES.get(index).map(|name| (*name).to_owned()),
            Row::VSync => VSYNC_NAMES.get(index).map(|name| (*name).to_owned()),
            Row::TripleBuffering => TRIPLE_NAMES.get(index).map(|name| (*name).to_owned()),
            row => row.launcher().and_then(|(_, values)| values.get(index).map(|(_, name)| (*name).to_owned())),
        }
    }

    /// Its name in the log.
    fn title(self) -> &'static str {
        match self {
            Row::Resolution => "Resolution",
            Row::RefreshRate => "Refresh Rate",
            Row::WindowMode => "Window Mode",
            Row::VSync => "VSync",
            Row::TripleBuffering => "Triple Buffering",
            Row::FrameGen => "DLSS Frame Generation",
            Row::FgType => "Frame Generation Type",
            Row::DlssModel => "DLSS Model",
            Row::Console => "Console",
            Row::SeriesXPicture => "Series X Picture",
            Row::SeriesSPicture => "Series S Render Resolution",
            Row::Upscaler => "Upscaler",
            Row::DlssQuality => "DLSS Quality",
        }
    }

    /// The name of a host-side row's value as the layer takes it
    /// ([`Self::value_name`] of its index: a rate's among the offered ones).
    fn host_name(self, value: u32) -> String {
        let index = if self == Row::RefreshRate { rate_index(value) } else { value as usize };
        self.value_name(index).unwrap_or_default()
    }

    /// The index of the value it shows for its member at `field`.
    /// Resolution: where the output follows it live, the member —
    /// resolutionFullscreen in the working copy, the output or the size
    /// picked and not applied yet; elsewhere the size chosen and not saved
    /// yet, else the one saved for the next start ([`shown_resolution`]),
    /// else the session's own, the member (which the native output path's
    /// settings-store stub keeps at the output size and the stock path
    /// starts at the reported display size). Refresh Rate: the choice not
    /// saved yet, else the rate the layer applies
    /// ([`display_settings::refresh`]), else — the row never chosen — the
    /// offered rate nearest the member's, which is only read, so that a
    /// rate committed in an earlier session stays ([`refresh_now`]).
    /// Window Mode: likewise its choice, else the mode the layer applies
    /// ([`display_settings::mode`]), else the member, a value past the
    /// three shown as Windowed ([`window_now`]). VSync: the choice not
    /// saved yet, else the one the layer presents with, else Off
    /// ([`vsync_now`]). Triple Buffering: the choice, else the one the swap
    /// chain's buffer count follows, else On ([`triple_now`]) — never the
    /// member, either. The launcher's rows: the choice not saved yet, else
    /// what the launcher setting holds — never the member, which the game
    /// keeps for itself.
    ///
    /// # Safety
    ///
    /// `field` is the row's member: 8 readable bytes for Resolution and
    /// Refresh Rate, 4 for Window Mode. VSync, Triple Buffering and the
    /// launcher's rows read nothing of it.
    unsafe fn shown(self, field: *const u8) -> usize {
        match self {
            Row::Resolution => {
                // SAFETY: the caller's promise.
                let member = || unsafe { read_pair(field) };
                let size = if LIVE.load(Ordering::Relaxed) { member() } else { shown_resolution().unwrap_or_else(member) };
                resolution_index(&display_settings::modes(), size)
            }
            Row::RefreshRate => {
                // SAFETY: the caller's promise; read only.
                let (num, den) = unsafe { read_pair(field) };
                refresh_now(chosen_refresh(), display_settings::refresh(), (num, den))
            }
            Row::WindowMode => {
                window_now(
                    chosen_window_mode(),
                    display_settings::mode(),
                    // SAFETY: the caller's promise; read only.
                    unsafe { field.cast::<u32>().read_unaligned() },
                )
            }
            Row::VSync => vsync_now(chosen_vsync(), display_settings::vsync()) as usize,
            Row::TripleBuffering => triple_now(chosen_triple(), display_settings::triple_buffered()) as usize,
            // The choice pending, else the launcher setting's value; a
            // value it does not take (a run started without the launcher's
            // choices) shows as the first. DLSS Frame Generation's stored
            // value can be past the ones the run offers: shown as it is.
            row => {
                let (var, values) = row.launcher().expect("a launcher row");
                let value = pending(row).unwrap_or_else(|| launcher_settings::value(var));
                values.iter().position(|(v, _)| v == value.as_str()).unwrap_or(0)
            }
        }
    }

    /// Whether the row is offered now: always for the game's own rows and
    /// the launcher's unconditional ones; for the conditioned ones, its
    /// [`GraphicsChoice::DEPENDS_ON`] over the launcher settings as this
    /// menu holds them ([`requirements_hold`]). A row not offered still
    /// shows its value; it is drawn greyed ([`victory_row_get`]) and its
    /// steps are ignored.
    fn offered(self) -> bool {
        match self {
            Row::SeriesXPicture => requirements_hold::<SeriesXResolution>(),
            Row::SeriesSPicture => requirements_hold::<SeriesSResolution>(),
            Row::DlssQuality => requirements_hold::<DlssQuality>(),
            _ => true,
        }
    }
}

/// The count slot (main slot 7): how many values the row named
/// `name_hash` steps through, `n`: the stepper's range becomes the row's
/// first key to that plus `n - 1` ([`victory_row_text`]). At least 1; 1
/// for a row that is not ours. DLSS Frame Generation's is as many as the
/// run offers; a value of its stored past them is still shown
/// ([`Row::shown`]).
pub extern "win64" fn victory_row_count(name_hash: u32) -> u32 {
    let count = Row::of(name_hash).map_or(1, |row| {
        register_names();
        u32::try_from(row.count()).unwrap_or(u32::MAX).max(1)
    });
    #[cfg(feature = "diagnostics")]
    trace("count", name_hash, count);
    count
}

/// The get (main slots 7 and 9): the index of the value the row named
/// `name_hash` shows ([`Row::shown`]). 0 for a row that is not ours.
///
/// `ctx` is the binding context the stub was called with (its `rdx`); the
/// widget is registered so its availability is repainted when another
/// row's choice changes it ([`publish_availability`]).
///
/// # Safety
///
/// `field` is null or the row's member as the stubs pass it: 8 readable
/// bytes for Resolution and Refresh Rate, 4 for Window Mode. VSync, Triple
/// Buffering and the launcher's rows read nothing of it. `widget` is the
/// live widget's address, or null.
pub unsafe extern "win64" fn victory_row_get(name_hash: u32, widget: *const u8, field: *const u8, ctx: usize) -> u32 {
    let row = Row::of(name_hash).filter(|_| !field.is_null());
    if row == Some(Row::Resolution) {
        // A cast only: the member is kept for the Series X picture row's
        // writes, not read here.
        RESOLUTION_FIELD.store(field.cast_mut(), Ordering::Relaxed);
    }
    // SAFETY: the caller's promise. The index is below the row's count.
    let index = row.map_or(0, |row| unsafe { row.shown(field) as u32 });
    if let Some(row) = row {
        // SAFETY: the caller's promise: `widget` is null or a live u32
        // widget of the title's, as the get's caller passed it; its
        // availability bytes are its own.
        if let Some(widget) = unsafe { widget.as_ref() } {
            WIDGETS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(widget as *const u8 as usize, (row, ctx));
            publish_availability(widget as *const u8 as usize, row, ctx);
        }
    }
    #[cfg(feature = "diagnostics")]
    trace("get", name_hash, index);
    index
}

/// The set (slot 1 of the table at `widget+0x60`): the row named
/// `name_hash` was stepped to `index` (past its values: its last). The
/// Resolution row writes its member, the working copy the menu saves, where
/// the output follows it live. Refresh Rate, Window Mode, VSync and Triple
/// Buffering never write theirs: a row that writes no title member never
/// hands the title a changed setting. They keep their choice until the menu
/// is left or reverts its changes ([`choose_refresh`],
/// [`choose_window_mode`], [`choose_vsync`], [`choose_triple_buffering`]);
/// Refresh Rate and Window Mode read the member, to weigh the choice
/// against what the row shows. Resolution elsewhere and the launcher's rows
/// keep theirs ([`choose_resolution`], [`choose`],
/// [`step_series_x_picture`]) and leave the settings alone; on Series S the
/// render resolution and the DLSS mode follow each other
/// ([`pair_series_s`]), and a row not offered ignores the step
/// ([`requirements_hold`]). Nothing for a row that is not ours. `widget` is only
/// logged.
///
/// # Safety
///
/// `field` is null or the row's member as for [`victory_row_get`], and
/// writable.
pub unsafe extern "win64" fn victory_row_set(name_hash: u32, widget: *mut u8, index: u32, field: *mut u8) {
    let Some(row) = Row::of(name_hash) else {
        return;
    };
    if field.is_null() {
        return;
    }
    if row == Row::Resolution {
        RESOLUTION_FIELD.store(field, Ordering::Relaxed);
    }
    let index = (index as usize).min(row.count().saturating_sub(1));
    match row {
        Row::Resolution => {
            if let Some(&size) = display_settings::modes().get(index) {
                // SAFETY: the caller's promise.
                let member = unsafe { read_pair(field) };
                if !LIVE.load(Ordering::Relaxed) {
                    choose_resolution(size, member);
                } else if member != size {
                    // SAFETY: the caller's promise.
                    unsafe { write_pair(field, size) };
                }
            }
        }
        Row::RefreshRate => {
            // SAFETY: the caller's promise; read only.
            let member = unsafe { read_pair(field) };
            if let Some(&hz) = display_settings::refresh_rates().get(index) {
                choose_refresh(hz, member);
            }
        }
        Row::WindowMode => {
            // SAFETY: the caller's promise; read only.
            let member = unsafe { field.cast::<u32>().read_unaligned() };
            choose_window_mode(index as u32, member)
        }
        // vSync is never written: the row sets only the layer's presents.
        Row::VSync => choose_vsync(index as u32),
        // tripleBuffered is never written: the row sets only the swap chain's
        // buffer count.
        Row::TripleBuffering => choose_triple_buffering(index as u32),
        // The launcher's rows keep their choice host-side: the members they
        // came with are the game's own (an output index, a frame-rate
        // limit, a UI flag, a quality preset, two enums, two bools) and are
        // never written. A row its conditions do not offer shows its value
        // greyed and ignores the step.
        Row::SeriesXPicture | Row::SeriesSPicture if !row.offered() => ignored(row),
        Row::DlssQuality if !row.offered() => {
            if !DLSS_IGNORED.swap(true, Ordering::Relaxed) {
                tracing::info!("settings rows: DLSS Quality is not offered now, DLSS is not the upscaler in use: the step is ignored");
            }
        }
        Row::FrameGen | Row::FgType | Row::DlssModel | Row::Console | Row::Upscaler | Row::DlssQuality | Row::SeriesXPicture | Row::SeriesSPicture => {
            if let Some(value) = row.launcher().and_then(|(_, values)| values.get(index).map(|(v, _)| v)) {
                if row == Row::SeriesXPicture {
                    step_series_x_picture(value);
                } else {
                    choose(row, value);
                }
                pair_series_s(row, value);
            }
        }
    }
    // A choice in one row can change what the others' conditions offer
    // (Console, the upscaler, the DLSS mode): repaint their greyed state.
    repaint_availability();
    tracing::info!(
        ?widget,
        "settings rows: {row:?} set to {}",
        row.value_name(index).unwrap_or_default()
    );
}

/// The count slot's first key and the stepper's values: the text key under
/// which [`pc_text::victory_text`] answers the name of the value at
/// `index` of the row `name_hash` — the row's first key plus the index, for
/// every value the row has ([`Row::values`]), offered or not — or 0 for a
/// row or an index that is not ours.
pub extern "win64" fn victory_row_text(name_hash: u32, index: u32) -> u32 {
    let key = Row::of(name_hash).map_or(0, |row| {
        register_names();
        if (index as usize) < row.values() { pc_text::value_key(name_hash, index) } else { 0 }
    });
    #[cfg(feature = "diagnostics")]
    trace("text", name_hash, key);
    key
}

/// Diagnostics: logs what a row function answered for the member named
/// `name_hash` — each count, and a get or text when its answer for that
/// member changes (the get runs at every bind).
#[cfg(feature = "diagnostics")]
fn trace(call: &'static str, name_hash: u32, answer: u32) {
    use std::sync::{Mutex, PoisonError};
    static LAST: Mutex<Vec<(&str, u32, u32)>> = Mutex::new(Vec::new());
    if call != "count" {
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        match last.iter_mut().find(|(c, h, _)| *c == call && *h == name_hash) {
            Some((_, _, seen)) if *seen == answer => return,
            Some((_, _, seen)) => *seen = answer,
            None => last.push((call, name_hash, answer)),
        }
    }
    tracing::info!("settings rows: {call} for {name_hash:#010x} ({:?}): {answer:#x}", Row::of(name_hash));
}

/// Registers the name of every value every row has with [`pc_text`] under
/// its [`pc_text::value_key`], once: the rows' lists are fixed for the
/// session.
fn register_names() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for row in Row::ALL {
            for index in 0..row.values() {
                if let Some(name) = row.value_name(index) {
                    pc_text::register(pc_text::value_key(row as u32, index as u32), name);
                }
            }
        }
        tracing::info!(
            resolutions = display_settings::modes().len(),
            refresh_rates = display_settings::refresh_rates().len(),
            "settings rows: the rows' values are named"
        );
    });
}

/// The size the Resolution row shows when it is not the session's: chosen
/// and not saved yet, else saved for the next start. None: the session's
/// own size is shown.
fn shown_resolution() -> Option<(u32, u32)> {
    unpack(CHOSEN.load(Ordering::Relaxed)).or_else(|| unpack(SAVED.load(Ordering::Relaxed)))
}

/// Keeps `size` as the Resolution row's choice until the settings are
/// saved or reverted; no choice when it is the size the next start runs at
/// already (the saved one, else `session`, the session's own).
fn choose_resolution(size: (u32, u32), session: (u32, u32)) {
    let next_start = unpack(SAVED.load(Ordering::Relaxed)).unwrap_or(session);
    CHOSEN.store(if size == next_start { 0 } else { pack(size) }, Ordering::Relaxed);
}

/// Saves the Resolution row's choice, when there is one (only where the
/// output does not follow the row live): shown as the saved size from now
/// on, and the output size of the next start.
fn save_resolution() {
    let Some(size) = unpack(CHOSEN.swap(0, Ordering::Relaxed)) else {
        return;
    };
    save_size(size, "the next start runs at it");
}

/// Writes `size` as `resolution=WxH`, the output size of the next start
/// (Series X), with `then` in the log line. Logged, not fatal, when the
/// file cannot be written.
fn save_size((w, h): (u32, u32), then: &str) {
    SAVED.store(pack((w, h)), Ordering::Relaxed);
    let Some(file) = display_settings::settings_file() else {
        return;
    };
    match display_settings::save_value(file, "resolution", &format!("{w}x{h}")) {
        Ok(()) => tracing::info!("settings rows: Resolution {w}x{h} saved; {then}"),
        Err(error) => {
            tracing::warn!(%error, path = %file.display(), "settings rows: the resolution choice was not saved");
        }
    }
}

/// The session's output follows the Resolution row live from now on
/// (`apps/victory`'s native output path, with the rows): the row edits
/// resolutionFullscreen in the menu's working copy, as the other rows edit
/// theirs, and the menu's apply makes it the output ([`output_applied`]).
pub fn follow_output_live() {
    LIVE.store(true, Ordering::Relaxed);
}

/// The menu's apply made `size` the session's output, before it hands its
/// working copy to the game's SetSettings, whose device reset makes the
/// output at that size; saved for the next start too.
pub fn output_applied(size: (u32, u32)) {
    save_size(size, "the game resets its device to it now");
}

/// The menu's apply found a resolutionFullscreen the Resolution row does
/// not offer in its working copy (none the row writes): the output stays.
pub fn output_refused((w, h): (u32, u32)) {
    tracing::warn!("settings rows: the menu applied a resolution of {w}x{h}, which the Resolution row does not offer: the output stays");
}

/// The VSync row's value as shown, and the one a choice is weighed
/// against: `chosen`, the choice not saved yet, else `followed`, the one
/// the layer presents with ([`display_settings::vsync`]), else 0 — Off,
/// which the stock presents are (at once, tearing where allowed).
fn vsync_now(chosen: Option<u32>, followed: Option<u32>) -> u32 {
    chosen.or(followed).unwrap_or(0)
}

/// The Refresh Rate row's, as an index into the offered rates: `chosen`,
/// else `held`, the rate the layer applies ([`display_settings::refresh`]),
/// else — the row never chosen — the offered rate nearest the committed
/// refreshRate `member`, which is only read: a rate committed in an earlier
/// session stays.
fn refresh_now(chosen: Option<u32>, held: Option<u32>, member: (u32, u32)) -> usize {
    chosen
        .or(held)
        .map_or_else(|| refresh_index(&display_settings::refresh_rates(), member.0, member.1), rate_index)
}

/// The Window Mode row's: `chosen`, else `held`, the mode the layer applies
/// ([`display_settings::mode`]), else — never chosen — the committed
/// adapterIndex `member`, only read; a value past the three shows as
/// Windowed.
fn window_now(chosen: Option<u32>, held: Option<u32>, member: u32) -> usize {
    window_mode_index(chosen.or(held).unwrap_or(member))
}

/// The Triple Buffering row's: `chosen`, else `held`, the value the swap
/// chain's buffer count follows ([`display_settings::triple_buffered`]),
/// else 1 — On, which keeps the swap chain's own eight buffers.
fn triple_now(chosen: Option<u32>, held: Option<u32>) -> u32 {
    chosen.or(held).unwrap_or(1)
}

/// The VSync row's choice not saved yet, if there is one.
fn chosen_vsync() -> Option<u32> {
    VSYNC_CHOSEN.get()
}

/// The Refresh Rate row's ([`chosen_vsync`]).
fn chosen_refresh() -> Option<u32> {
    REFRESH_CHOSEN.get()
}

/// The Window Mode row's.
fn chosen_window_mode() -> Option<u32> {
    WINDOW_CHOSEN.get()
}

/// The Triple Buffering row's.
fn chosen_triple() -> Option<u32> {
    TRIPLE_CHOSEN.get()
}

/// Keeps `value` as the VSync row's choice until the menu is left or
/// reverts its changes; no choice when it is what the layer presents with
/// already.
fn choose_vsync(value: u32) {
    VSYNC_CHOSEN.set((value != vsync_now(None, display_settings::vsync())).then_some(value));
}

/// Keeps `hz` (an offered rate) as the Refresh Rate row's choice until the
/// menu is left or reverts its changes; no choice when it is the rate the
/// row shows already (`member`: the row's).
fn choose_refresh(hz: u32, member: (u32, u32)) {
    let shown = refresh_now(None, display_settings::refresh(), member);
    REFRESH_CHOSEN.set((rate_index(hz) != shown).then_some(hz));
}

/// Keeps `mode` as the Window Mode row's choice until the menu is left or
/// reverts its changes; no choice when it is the mode the row shows already
/// (`member`: the row's).
fn choose_window_mode(mode: u32, member: u32) {
    let shown = window_now(None, display_settings::mode(), member);
    WINDOW_CHOSEN.set((mode as usize != shown).then_some(mode));
}

/// Keeps `value` (0 or 1) as the Triple Buffering row's choice until the
/// menu is left or reverts its changes; no choice when it is what the swap
/// chain's buffer count follows already.
fn choose_triple_buffering(value: u32) {
    TRIPLE_CHOSEN.set((value != triple_now(None, display_settings::triple_buffered())).then_some(value));
}

/// Saves the VSync row's choice, when there is one: the layer presents with
/// it from its next look at the settings (a few times a second), and later
/// starts from their first frame ([`display_settings::set_vsync`]).
fn save_vsync() {
    let Some(value) = VSYNC_CHOSEN.take() else {
        return;
    };
    display_settings::set_vsync(value);
    let name = Row::VSync.host_name(value);
    tracing::info!("settings rows: VSync saved as {name}; the presents take it now");
}

/// Saves the Refresh Rate row's choice, when there is one: Fullscreen
/// switches its monitor to it from the layer's next look, and later starts
/// from their first frame ([`display_settings::set_refresh`]).
fn save_refresh() {
    let Some(hz) = REFRESH_CHOSEN.take() else {
        return;
    };
    display_settings::set_refresh(hz);
    let name = Row::RefreshRate.host_name(hz);
    tracing::info!("settings rows: Refresh Rate saved as {name}; Fullscreen switches its monitor to it");
}

/// Saves the Window Mode row's choice, when there is one: the window takes
/// the mode from the layer's next look, and later starts from their first
/// frame ([`display_settings::set_mode`]).
fn save_window_mode() {
    let Some(value) = WINDOW_CHOSEN.take() else {
        return;
    };
    display_settings::set_mode(value);
    let name = Row::WindowMode.host_name(value);
    tracing::info!("settings rows: Window Mode saved as {name}; the window takes it from the layer's next look");
}

/// Saves the Triple Buffering row's choice, when there is one: the swap
/// chain's buffer count follows it from the layer's next look, and later
/// starts from their first frame ([`display_settings::set_triple_buffered`]).
fn save_triple_buffering() {
    let Some(value) = TRIPLE_CHOSEN.take() else {
        return;
    };
    display_settings::set_triple_buffered(value);
    let name = Row::TripleBuffering.host_name(value);
    tracing::info!("settings rows: Triple Buffering saved as {name}; the swap chain takes it from the layer's next look");
}

/// Takes the launcher rows' choices, when there are any: what both menus
/// show from now on ([`launcher_settings::set`]), and what
/// [`save_launcher_rows`] writes and applies. A choice whose row's
/// conditions no longer offer it — the run's console, upscaler or DLSS mode
/// moved under a pending pick — is refused or clamped ([`validated`]): the
/// launcher setting keeps its held value, nothing is saved for it, and the
/// row shows that value again.
fn take_launcher_choices() -> Vec<(&'static str, String)> {
    let mut saved = Vec::new();
    for (at, &row) in LAUNCHER_ROWS.iter().enumerate() {
        let Some(value) = PENDING[at].lock().unwrap_or_else(|e| e.into_inner()).take() else {
            continue;
        };
        let Some(value) = validated(row, value) else {
            continue;
        };
        let (var, _) = row.launcher().expect("a launcher row");
        launcher_settings::set(var, &value);
        let when = taken(
            row,
            crate::streamline::framegen_live(),
            crate::streamline::fg_type_live(&value),
            crate::streamline::upscaling(),
            SCENE_LIVE_KEYS.lock().unwrap_or_else(|e| e.into_inner()).contains(&var),
        );
        tracing::info!("settings rows: {:?} saved as {value:?}; {when}", row);
        saved.push((var, value));
    }
    saved
}

/// A pending choice checked against what the run offers now: `Some` the
/// value to save — the choice's own, or for DLSS Frame Generation clamped
/// to the most frames this run's frame generation and driver allow
/// ([`frame_generation_options`], as the F1 menu's `offered` counts them) —
/// `None` when the row is no longer offered and the choice is refused. A
/// refusal or a clamp leaves the launcher setting's held value in place,
/// so the row shows it again.
fn validated(row: Row, value: String) -> Option<String> {
    if !row.offered() {
        tracing::warn!("settings rows: {:?} is not offered now: the pending choice {value:?} is refused", row);
        return None;
    }
    if row != Row::FrameGen {
        return Some(value);
    }
    let Ok(times) = value.parse::<u32>() else {
        tracing::warn!("settings rows: Frame Generation's choice {value:?} is no level: refused");
        return None;
    };
    let offered = u32::try_from(frame_generation_options()).unwrap_or(u32::MAX);
    if times <= offered {
        return Some(value);
    }
    tracing::warn!(
        "settings rows: Frame Generation's choice {times} is past the {offered} this run offers: clamped"
    );
    Some(offered.to_string())
}

/// When a launcher row's saved choice runs, for its line in the log: what [`apply_launcher`] has
/// the run take at once — frame generation's level where frame generation was loaded at the start
/// (`framegen_live`), its type as well unless it is to or from experimental FSR 4 (`type_live`),
/// the DLSS model where DLSS upscales (`dlss_live`) — and anything else at the next start.
fn taken(row: Row, framegen_live: bool, type_live: bool, dlss_live: bool, scene_live: bool) -> &'static str {
    match row {
        Row::FrameGen if framegen_live => "this run takes it at the next presents",
        Row::FgType if framegen_live && type_live => "this run takes it at the next presents",
        Row::DlssModel if dlss_live => "DLSS takes it from the next upscaling",
        _ if scene_live => "this run takes it at the device reset the settings' apply triggers",
        _ => "the next start runs it",
    }
}

/// Saves the launcher rows' choices, when there are any
/// ([`take_launcher_choices`]): written to the launcher's settings file —
/// the same one the F1 menu writes — and applied where the run can take
/// them at once ([`apply_launcher`]). Logged, not fatal, when the file
/// cannot be written.
fn save_launcher_rows() {
    let saved = take_launcher_choices();
    if saved.is_empty() {
        return;
    }
    match launcher_settings::save(&saved) {
        Ok(Some(path)) => {
            tracing::info!(path = %path.display(), "settings rows: the launcher's rows are saved with its settings")
        }
        Ok(None) => tracing::warn!("settings rows: no settings file is known for the launcher: the choices hold for this run"),
        Err(error) => tracing::warn!(%error, "settings rows: the launcher's settings file was not written: the choices hold for this run"),
    }
    apply_launcher(&saved);
}

/// Applies what the run can take at once of the launcher rows' saved
/// choices: the frame generation both rows name together — its level with
/// its type, the swap chain remade as the kind needs (experimental FSR 4's
/// type only at the next start, [`crate::streamline::fg_kind_for`]) — and
/// the DLSS model, which Streamline takes from the next upscaling on. What a
/// run cannot take holds for its next start, which the file says.
fn apply_launcher(saved: &[(&'static str, String)]) {
    if saved.iter().any(|(var, _)| *var == launcher_settings::FRAMEGEN || *var == launcher_settings::FG_TYPE) {
        // The level the run takes is what this run offers, as the F1 menu's
        // `offered` and the row's save both count them: past them, the most
        // offered — a file another run wrote can hold more.
        let offered = u32::try_from(frame_generation_options()).unwrap_or(u32::MAX);
        let times = launcher_settings::value(launcher_settings::FRAMEGEN)
            .parse()
            .unwrap_or(0)
            .min(offered);
        let kind = crate::streamline::fg_kind_for(&launcher_settings::value(launcher_settings::FG_TYPE));
        crate::streamline::request_framegen(times, kind);
    }
    if saved.iter().any(|(var, _)| *var == launcher_settings::DLSS_PRESET)
        && let Some(preset) = crate::streamline::plan::preset(&launcher_settings::value(launcher_settings::DLSS_PRESET))
    {
        crate::streamline::set_dlss_preset(preset);
    }
}

/// How many of the DLSS Frame Generation row's values are offered, as the
/// F1 menu offers them (`host::menu`'s `offered`): from Off, two at the
/// least, up to what the frame generation this run's swap chain is made for
/// can change and to the most frames the card's driver reported for each
/// one rendered ([`FrameGenProvider::option_count`]; #1382). The type is
/// the row's choice pending, else the launcher setting's.
fn frame_generation_options() -> usize {
    let all = graphics_choices::option_count::<FrameGeneration>();
    let kind = FrameGenProvider::from_stored(&held_now(launcher_settings::FG_TYPE)).unwrap_or_default();
    kind.option_count(crate::streamline::framegen_kind(), crate::streamline::dlss_framegen_multiplier_limit()).clamp(2, all)
}

/// The launcher setting `key` as this menu holds it now: the choice pending
/// in its row, else what the launcher setting holds.
fn held_now(key: &str) -> String {
    LAUNCHER_ROWS
        .into_iter()
        .find(|row| row.launcher().is_some_and(|(var, _)| var == key))
        .and_then(pending)
        .unwrap_or_else(|| launcher_settings::value(key))
}

/// Whether `C`'s conditions hold now, as the F1 menu offers the choice:
/// its [`GraphicsChoice::DEPENDS_ON`] ([`graphics_choices::requirements_met`])
/// over the launcher settings as this menu holds them ([`held_now`]), a
/// choice pending in a row counting at once — Console picked Series S, and
/// the Series X picture is not offered from then on, the Series S render
/// resolution is.
fn requirements_hold<C: GraphicsChoice>() -> bool {
    let held: Vec<(&'static str, String)> = LAUNCHER_ROWS
        .iter()
        .filter_map(|row| row.launcher().map(|(var, _)| (var, pending(*row).unwrap_or_else(|| launcher_settings::value(var)))))
        .collect();
    graphics_choices::requirements_met::<C>(&|key| held.iter().find(|(var, _)| *var == key).map_or("", |(_, value)| value.as_str()))
}

/// The row is one [`requirements_hold`] does not offer now: its step is ignored, said
/// once a run.
fn ignored(row: Row) {
    let at = PICTURE_ROWS.iter().position(|r| *r == row).expect("a picture row");
    if !IGNORED[at].swap(true, Ordering::Relaxed) {
        tracing::info!("settings rows: {} is not offered now, {}: the step is ignored", row.title(), NOT_OFFERED[at]);
    }
}

/// Writes `row`'s availability into the widget at `widget` and publishes
/// it: the state byte greyed or not, the visible and editable bytes, and
/// the two properties the title's own get publishes
/// (`sub_1423A3870`): ENABLED on the editable byte, VISIBLE on the visible
/// one. `ctx` is the binding context the get was passed; the publish is
/// skipped without one or before the image's base is known.
fn publish_availability(widget: usize, row: Row, ctx: usize) {
    let offered = row.offered();
    // SAFETY: `widget` is a live u32 widget of the title's, as its get
    // passed it; the three bytes are the widget's own state and
    // presentation fields.
    unsafe {
        let at = widget as *mut u8;
        *at.add(0x38) = if offered { 0 } else { WIDGET_STATE_DISABLED };
        *at.add(WIDGET_VISIBLE) = offered as u8;
        *at.add(WIDGET_EDITABLE) = offered as u8;
        let base = IMAGE_BASE.load(Ordering::Relaxed);
        if base != 0 && ctx != 0 {
            // SAFETY: the title's property publish (`sub_14239EEE0`), on
            // the title's UI thread as the get it follows ran; the field
            // addresses are the widget's own bytes just written.
            let publish: unsafe extern "win64" fn(*mut u8, u8, usize, u32) =
                std::mem::transmute(base + PUBLISH as usize);
            publish(at.add(WIDGET_EDITABLE), offered as u8, ctx, PUBLISH_ENABLED);
            publish(at.add(WIDGET_VISIBLE), offered as u8, ctx, PUBLISH_VISIBLE);
        }
    }
}

/// Repaints the availability of every widget the rows have bound: a
/// choice in one row can change what the others' conditions offer —
/// Console, the upscaler, the DLSS mode.
fn repaint_availability() {
    let widgets: Vec<(usize, Row, usize)> = WIDGETS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(&widget, &(row, ctx))| (widget, row, ctx))
        .collect();
    for (widget, row, ctx) in widgets {
        publish_availability(widget, row, ctx);
    }
}

/// Keeps `value` as the Series X picture row's choice ([`choose`]) and,
/// where the session's output follows the Resolution row live
/// ([`follow_output_live`]), puts the output size of the 1440 and 4k
/// pictures ([`X_PICTURE_LIVE`]) into the menu's working copy as the
/// Resolution row puts its pick, through the member the Resolution row's
/// stubs passed ([`RESOLUTION_FIELD`]): the menu counts it as a change, and
/// its apply makes it the output ([`output_applied`], which saves it for
/// the next start too). 1080p to 1440p changes what the title draws, and is
/// the next start's — as every choice is where the output does not follow
/// live, or the Resolution row's member is not known.
fn step_series_x_picture(value: &str) {
    choose(Row::SeriesXPicture, value);
    let Some(&(_, size)) = X_PICTURE_LIVE.iter().find(|(stored, _)| *stored == value) else {
        return;
    };
    if !LIVE.load(Ordering::Relaxed) {
        return;
    }
    let field = RESOLUTION_FIELD.load(Ordering::Relaxed);
    if !field.is_null() {
        // SAFETY: the Resolution row's member, as its stubs passed it while
        // the menu is open: 8 writable bytes.
        unsafe { write_pair(field, size) };
    }
}

/// On Series S the scene's size and the DLSS mode are one choice, as the F1
/// menu keeps them (`host::menu`'s `match_series_s`): once a launcher row
/// kept `value` as its choice, with the console Series S as held now, the
/// other of the two follows it — the size of the DLSS mode, the mode of the
/// size ([`graphics_choices::series_s_companion`]) — and DLAA, which the
/// Series S title cannot run, is the game's 720 at quality with it.
fn pair_series_s(changed: Row, value: &str) {
    if held_now(graphics_choices::CONSOLE) != "series-s" {
        return;
    }
    if held_now(graphics_choices::DLSS) == "dlaa" {
        choose(Row::DlssQuality, "quality");
        choose(Row::SeriesSPicture, "720");
        return;
    }
    let Some((key, _)) = changed.launcher() else { return };
    let Some((key, value)) = graphics_choices::series_s_companion(key, value, &held_now(graphics_choices::DLSS)) else {
        return;
    };
    if let Some(row) = LAUNCHER_ROWS.into_iter().find(|row| row.launcher().is_some_and(|(var, _)| var == key)) {
        choose(row, value);
    }
}

/// What the scene rows' choice comes to at the menu's apply, as
/// `apps/victory`'s `pc_settings` applies it: the DLSS Quality, Series S
/// Render Resolution and Series X Picture rows' picks together name the
/// scene the title draws ([`scene_pick`]). `Live` is a scene the running
/// title takes at its next device reset — the settings' apply the menu's
/// Apply and Accept hand SetSettings triggers one same-size — with the
/// DLSS mode whose scale and FidelityFX mode it takes (`None`: the
/// title's own path, the 1080p-to-1440p picture); `NextStart` is a choice
/// only the next start runs.
/// The scene a live pick names, as `apps/victory`'s `pc_settings` writes
/// it into the image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LiveScene {
    /// The title's FidelityFX path at the mode's scale and FidelityFX mode
    /// (the scale literal and mode byte the scene apply writes).
    Ffx(Mode),
    /// The title's own temporal pass, its scene at `render_1080p`'s rule
    /// (Series X's 1080p-to-1440p picture flips it to 1080 lines): the
    /// temporal scale the scene apply writes.
    Temporal(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScenePick {
    /// No scene row's choice changes what the title draws.
    None,
    /// The scene the title takes at the device reset its settings' apply
    /// triggers.
    Live(LiveScene),
    /// The choice runs at the next start only.
    NextStart,
}

/// The scene the rows' choices ask for at `output` (`w`, `h`), where
/// `fidelityfx` says the title renders through its FidelityFX path (the
/// upscaler was patched in: DLSS upscaling or the title's own FidelityFX
/// at a scale) and `render_1080p` whether the session's temporal scene is
/// the 1080-line one. The launcher settings as the menu holds them — a
/// choice pending in a row counting at once, as [`requirements_hold`] reads them.
///
/// Without `VICTORY_LIVE_RESETS=1` ([`crate::settings_accept::live_resets`])
/// every scene choice is the next start's, at every output. With it, the
/// live apply needs the same-size device reset the settings' change
/// detector triggers, which is risky at a 3840x2160 output (2 of 3 observed
/// resets there hung, both same-size): there every scene choice is the
/// next start's, unless `VICTORY_STOCK_GRAPHICS_4K=1`. DLAA's full-size
/// scene fits the render-target heap only up to 2560x1440's pixels, and
/// needs DLSS upscaling, not the title's own path: with FSR 3 frame
/// generation running it is refused (the next start's as well, since the
/// choice stays saved). With no FidelityFX path the scene is the title's
/// own temporal pass's, which the Series X picture's 1080p-to-1440p flips
/// to 1080 lines, where it differs from the session's; the output sizes
/// are the Resolution row's own change. With the title's own upscaler the
/// FidelityFX scene is fixed, and no scene row's choice changes it.
pub fn scene_pick(output: (u32, u32), fidelityfx: bool, render_1080p: bool) -> ScenePick {
    scene_pick_for(
        output,
        fidelityfx,
        render_1080p,
        &held_now(graphics_choices::CONSOLE),
        &held_now(graphics_choices::UPSCALER),
        &held_now(graphics_choices::DLSS),
        &held_now(graphics_choices::S_RES),
        &held_now(graphics_choices::X_RES),
        crate::streamline::framegen_kind() == Some("FSR 3"),
        crate::settings_accept::live_resets(),
    )
    .0
}

/// [`scene_pick`]'s decision over the launcher settings as strings (what
/// [`held_now`] answers) and whether FSR 3 frame generation runs — the
/// arguments as values so the tests set them. See [`scene_pick`] for the
/// rules, and `live_resets` `VICTORY_LIVE_RESETS`'s value (a parameter so
/// the tests set it). The second answer is the launcher keys whose pending
/// choice the live pick ran on (for [`taken`]'s line), empty for a
/// next-start or no pick.
#[allow(clippy::too_many_arguments)] // the launcher settings as values, for the tests
pub fn scene_pick_for(
    output: (u32, u32),
    fidelityfx: bool,
    render_1080p: bool,
    console: &str,
    upscaler: &str,
    dlss: &str,
    s_res: &str,
    x_res: &str,
    fsr3_fg: bool,
    live_resets: bool,
) -> (ScenePick, Vec<&'static str>) {
    if console == "series-s" {
        // The scene's size and the DLSS mode are one choice
        // ([`pair_series_s`]): the size names the mode, 720 with DLSS off
        // or unset the title's own 2/3 (quality). Series S's scene is the
        // FidelityFX path's always.
        if !fidelityfx || upscaler == "title" {
            return (ScenePick::None, Vec::new());
        }
        let mode = graphics_choices::series_s_mode(s_res, dlss)
            .and_then(Mode::from_name)
            .unwrap_or(Mode::Quality);
        return (live_or_next(output, ScenePick::Live(LiveScene::Ffx(mode)), live_resets), vec![graphics_choices::S_RES, graphics_choices::DLSS]);
    }
    if !fidelityfx {
        // No FidelityFX path: the title's own temporal pass, whose scene
        // the Series X picture's 1080p-to-1440p flips to 1080 lines — live
        // where it differs from the session's.
        let want = x_res == "1080to1440";
        return if want != render_1080p {
            (live_or_next(output, ScenePick::Live(LiveScene::Temporal(want)), live_resets), vec![graphics_choices::X_RES])
        } else {
            (ScenePick::None, Vec::new())
        };
    }
    if !graphics_choices::dlss_selected(upscaler, dlss) {
        // The title's own FidelityFX path at its scale: no scene row's
        // choice changes what it draws live.
        return (ScenePick::None, Vec::new());
    }
    let mode = match dlss {
        "off" => return (ScenePick::None, Vec::new()),
        "dlaa" => {
            // DLAA is DLSS as anti-aliasing at the picture's full size:
            // frame generation's FSR 3 needs DLSS upscaling, which it is
            // not, so with FSR 3 running the choice is refused — it stays
            // the next start's, which refuses it the same way.
            if fsr3_fg {
                tracing::info!("settings rows: DLAA is not applied while FSR 3 frame generation runs: it needs DLSS upscaling");
                return (ScenePick::NextStart, Vec::new());
            }
            Mode::Dlaa
        }
        "balanced" => Mode::Balanced,
        "performance" => Mode::Performance,
        "ultraperformance" => Mode::UltraPerformance,
        _ => Mode::Quality,
    };
    let keys = if upscaler == "title" { vec![graphics_choices::DLSS] } else { vec![graphics_choices::DLSS, graphics_choices::UPSCALER] };
    (live_or_next(output, ScenePick::Live(LiveScene::Ffx(mode)), live_resets), keys)
}

/// `pick` where the session takes scene choices live, else the next start's:
/// without `live_resets` at every output; with it everywhere but at a
/// 3840x2160 output without `VICTORY_STOCK_GRAPHICS_4K=1` (the reset is
/// the risky one there, see [`scene_pick`]) and for a DLAA scene past
/// 2560x1440's pixels.
fn live_or_next(output: (u32, u32), pick: ScenePick, live_resets: bool) -> ScenePick {
    let dlaa_too_big = matches!(pick, ScenePick::Live(LiveScene::Ffx(Mode::Dlaa)))
        && u64::from(output.0) * u64::from(output.1) > 2560 * 1440;
    if !live_resets || (output == (3840, 2160) && !through_4k()) || dlaa_too_big { ScenePick::NextStart } else { pick }
}

/// `VICTORY_STOCK_GRAPHICS_4K=1`: the stock Graphics rows apply at a
/// 3840x2160 output too (`settings_accept`'s), so the same-size reset's
/// live gate lifts with it.
fn through_4k() -> bool {
    static THROUGH_4K: LazyLock<bool> =
        LazyLock::new(|| std::env::var("VICTORY_STOCK_GRAPHICS_4K").is_ok_and(|v| v.trim() == "1"));
    *THROUGH_4K
}

/// The launcher keys whose pending choice the last live scene pick ran
/// on, for [`taken`]'s line; empty where none did.
static SCENE_LIVE_KEYS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Records what [`scene_pick`] answered at the settings' apply, for
/// [`taken`]'s line; `apps/victory`'s scene apply calls it.
pub fn note_scene_pick(pick: ScenePick) {
    let mut keys = SCENE_LIVE_KEYS.lock().unwrap_or_else(|e| e.into_inner());
    keys.clear();
    if !matches!(pick, ScenePick::Live(_)) {
        return;
    }
    // The rows whose pending choice differs from what the launcher setting
    // holds are the ones the pick ran on; the Console row's own change is
    // never live (the title reads it once, at its start).
    for row in LAUNCHER_ROWS {
        let Some((var, _)) = row.launcher() else { continue };
        if var == graphics_choices::CONSOLE {
            continue;
        }
        if pending(row).is_some_and(|value| value != launcher_settings::value(var)) {
            keys.push(var);
        }
    }
}

/// A host-side row's `choice`, not saved yet, goes with the menu's other
/// changes.
fn reverted(row: Row, choice: Option<u32>) {
    if let Some(value) = choice {
        tracing::info!("settings rows: the {} choice {} is dropped with the menu's other changes", row.title(), row.host_name(value));
    }
}

/// The menu reverts its changes (NO to keeping them): the choices the rows
/// keep host-side — the Resolution row's, the Refresh Rate, Window Mode,
/// VSync and Triple Buffering rows', the launcher rows' and the stock
/// Graphics rows' ([`crate::stock_rows`]) — go with them.
pub extern "win64" fn victory_settings_reverted() {
    if let Some((w, h)) = unpack(CHOSEN.swap(0, Ordering::Relaxed)) {
        tracing::info!("settings rows: the Resolution choice {w}x{h} is dropped with the menu's other changes");
    }
    reverted(Row::RefreshRate, REFRESH_CHOSEN.take());
    reverted(Row::WindowMode, WINDOW_CHOSEN.take());
    reverted(Row::VSync, VSYNC_CHOSEN.take());
    reverted(Row::TripleBuffering, TRIPLE_CHOSEN.take());
    for &row in &LAUNCHER_ROWS {
        if let Some(value) = pending(row) {
            let at = LAUNCHER_ROWS.iter().position(|r| *r == row).expect("a launcher row");
            *PENDING[at].lock().unwrap_or_else(|e| e.into_inner()) = None;
            tracing::info!("settings rows: a choice of {:?} ({value:?}) is dropped with the menu's other changes", row);
        }
    }
    SCENE_LIVE_KEYS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    crate::stock_rows::revert();
}

/// The menu closes: a choice still pending — the Resolution row's, the
/// Refresh Rate, Window Mode, VSync or Triple Buffering row's, one of the
/// launcher's, or the stock Graphics rows' as their keeper reads them from
/// the working copy `working` ([`crate::stock_rows::close`]) — is saved, as
/// the game saves its own settings when the menu is left (and a NO has
/// dropped it already); and the Resolution row's member, which the Series X
/// picture row wrote through, is forgotten.
///
/// # Safety
///
/// `working` is the menu's working copy as it stands at the close, the
/// settings object the controller keeps at `+0x10`: readable, this
/// thread's.
pub unsafe extern "win64" fn victory_settings_closed(working: *const u8) {
    save_resolution();
    save_refresh();
    save_window_mode();
    save_vsync();
    save_triple_buffering();
    save_launcher_rows();
    // SAFETY: the caller's promise.
    unsafe { crate::stock_rows::close(working) };
    RESOLUTION_FIELD.store(ptr::null_mut(), Ordering::Relaxed);
}

/// `(w, h)` as one qword, `w | h << 32`.
fn pack((w, h): (u32, u32)) -> u64 {
    u64::from(w) | u64::from(h) << 32
}

/// [`pack`] undone; None for 0 (no size).
fn unpack(packed: u64) -> Option<(u32, u32)> {
    (packed != 0).then_some((packed as u32, (packed >> 32) as u32))
}

/// The index of the entry of `list` nearest by `distance` (the first of
/// equals); 0 for an empty list.
fn nearest<T: Copy>(list: &[T], distance: impl Fn(T) -> u64) -> usize {
    list.iter().enumerate().min_by_key(|&(_, &value)| distance(value)).map_or(0, |(index, _)| index)
}

/// The index of the size in `modes` nearest `(w, h)`.
fn resolution_index(modes: &[(u32, u32)], (w, h): (u32, u32)) -> usize {
    nearest(modes, |(mw, mh)| u64::from(mw.abs_diff(w)) + u64::from(mh.abs_diff(h)))
}

/// The index of the rate in `rates` nearest `num / den` Hz (`den` 0 taken
/// as 1): the rate the row shows, and the one Fullscreen takes
/// (`crate::window_mode`).
pub(crate) fn refresh_index(rates: &[u32], num: u32, den: u32) -> usize {
    let den = u64::from(den.max(1));
    nearest(rates, |hz| (u64::from(hz) * den).abs_diff(u64::from(num)))
}

/// The Window Mode row's index for a window mode: Windowed past the three.
fn window_mode_index(value: u32) -> usize {
    if (value as usize) < WINDOW_MODE_NAMES.len() { value as usize } else { 0 }
}

/// The index of the rate `hz` among those offered
/// ([`display_settings::refresh_rates`]; the first, were it not offered).
fn rate_index(hz: u32) -> usize {
    display_settings::refresh_rates().iter().position(|&rate| rate == hz).unwrap_or(0)
}

/// The `{u32, u32}` member at `field`.
///
/// # Safety
///
/// `field` points to 8 readable bytes.
unsafe fn read_pair(field: *const u8) -> (u32, u32) {
    let field = field.cast::<u32>();
    // SAFETY: the caller's promise; no alignment is assumed.
    unsafe { (field.read_unaligned(), field.add(1).read_unaligned()) }
}

/// Writes the `{u32, u32}` member at `field`.
///
/// # Safety
///
/// `field` points to 8 writable bytes.
unsafe fn write_pair(field: *mut u8, (a, b): (u32, u32)) {
    let field = field.cast::<u32>();
    // SAFETY: the caller's promise; no alignment is assumed.
    unsafe {
        field.write_unaligned(a);
        field.add(1).write_unaligned(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null, null_mut};

    /// A working copy for the menu's close: a settings object's worth of
    /// zero bytes.
    static WORKING: [u8; crate::settings_accept::VIDEO + crate::settings_accept::RANGE] =
        [0; crate::settings_accept::VIDEO + crate::settings_accept::RANGE];

    /// The menu's close, over `WORKING`.
    fn menu_closed() {
        // SAFETY: `WORKING` is VIDEO + RANGE bytes, this thread's.
        unsafe { victory_settings_closed(WORKING.as_ptr()) };
    }

    /// The rows are their members' name hashes (joaat_cs of the names);
    /// every other member is not a row.
    #[test]
    fn rows_are_named_by_their_members() {
        assert_eq!(Row::of(0xd556_d2ea), Some(Row::Resolution));
        assert_eq!(Row::of(0xf4df_495e), Some(Row::RefreshRate));
        assert_eq!(Row::of(0x7c9e_4cac), Some(Row::WindowMode));
        assert_eq!(Row::of(0xe9e6_7b25), Some(Row::VSync));
        assert_eq!(Row::of(TRIPLE_BUFFERED), Some(Row::TripleBuffering));
        assert_eq!(Row::of(FRAMEGEN), Some(Row::FrameGen));
        assert_eq!(Row::of(FG_TYPE), Some(Row::FgType));
        assert_eq!(Row::of(DLSS_MODEL), Some(Row::DlssModel));
        assert_eq!(Row::of(CONSOLE), Some(Row::Console));
        assert_eq!(Row::of(X_PICTURE), Some(Row::SeriesXPicture));
        assert_eq!(Row::of(S_PICTURE), Some(Row::SeriesSPicture));
        assert_eq!(Row::of(UPSCALER), Some(Row::Upscaler));
        assert_eq!(Row::of(DLSS_QUALITY), Some(Row::DlssQuality));
        assert_eq!(Row::of(0x1388_07b2), None, "uiResolution");
        assert_eq!(victory_row_count(0x1388_07b2), 1);
        assert_eq!(victory_row_text(0x1388_07b2, 0), 0);
        let mut member = [7u32, 9];
        let field = member.as_mut_ptr().cast::<u8>();
        // SAFETY: `member` is 8 bytes, readable and writable.
        unsafe {
            assert_eq!(victory_row_get(0x1388_07b2, null(), field, 0), 0);
            victory_row_set(0x1388_07b2, null_mut(), 1, field);
        }
        assert_eq!(member, [7, 9], "not ours: left alone");
    }

    /// A member's value is shown as the nearest one offered.
    #[test]
    fn members_map_to_the_nearest_value() {
        let modes = [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)];
        assert_eq!(resolution_index(&modes, (2560, 1440)), 2);
        assert_eq!(resolution_index(&modes, (2560, 1600)), 2);
        assert_eq!(resolution_index(&modes, (0, 0)), 0);
        assert_eq!(resolution_index(&[], (2560, 1440)), 0);
        let rates = [60, 120, 144];
        assert_eq!(refresh_index(&rates, 60_000, 1001), 0, "59.94 Hz");
        assert_eq!(refresh_index(&rates, 120, 1), 1);
        assert_eq!(refresh_index(&rates, 143_856, 1000), 2);
        assert_eq!(refresh_index(&rates, 0, 0), 0);
        assert_eq!(refresh_index(&rates, 90, 1), 0, "the first of equals");
        assert_eq!(refresh_index(&[], 60, 1), 0);
        assert_eq!(window_mode_index(2), 2);
        assert_eq!(window_mode_index(3), 0);
    }

    /// Window Mode never writes its member, and reads it only while the row
    /// was never chosen: it shows its choice, else the mode the layer
    /// applies, else the member's (a value past the three as Windowed), and
    /// keeps a choice until the menu is left — the window then takes it —
    /// or reverts its changes. (No settings file is bound in the tests: a
    /// saved value is only kept.)
    #[test]
    fn window_mode_keeps_its_choice_and_writes_nothing() {
        // (The menu's close and revert also take the other rows' choices.)
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(victory_row_count(WINDOW_MODE), 3);
        assert_eq!(window_now(Some(2), None, 0), 2);
        assert_eq!(window_now(None, Some(1), 0), 1);
        assert_eq!(window_now(None, None, 2), 2, "never chosen: the member's");
        assert_eq!(window_now(None, None, 7), 0, "a member past the three: Windowed");
        let mut member = 7u32;
        let field = (&raw mut member).cast::<u8>();
        let shown = || {
            // SAFETY: `member` is 4 bytes, readable and writable.
            unsafe { victory_row_get(WINDOW_MODE, null(), field, 0) }
        };
        let set = |index: u32| {
            // SAFETY: as above.
            unsafe { victory_row_set(WINDOW_MODE, null_mut(), index, field) }
        };
        display_settings::set_mode(0);
        assert_eq!((shown(), chosen_window_mode()), (0, None), "the mode the layer applies, not the member's");
        set(2);
        assert_eq!((shown(), chosen_window_mode(), display_settings::mode()), (2, Some(2), Some(0)), "chosen, not saved yet");
        set(0);
        assert_eq!((shown(), chosen_window_mode()), (0, None), "back at what the layer applies: no choice");
        set(1);
        victory_settings_reverted();
        assert_eq!((shown(), chosen_window_mode(), display_settings::mode()), (0, None, Some(0)), "reverted: dropped");
        set(1);
        menu_closed();
        assert_eq!((shown(), chosen_window_mode(), display_settings::mode()), (1, None, Some(1)), "left: the layer applies it");
        set(9);
        assert_eq!(shown(), 2, "past the values: the last");
        menu_closed();
        assert_eq!(display_settings::mode(), Some(2));
        assert_eq!(member, 7, "the member is never written");
    }

    /// VSync never writes its member (a row that writes none never hands the
    /// title a changed setting), nor reads it: it shows its choice, else
    /// what the layer presents with, else Off (the stock presents), and
    /// keeps a choice until the menu is left — the layer then presents with
    /// it — or reverts its changes. (No settings file is bound in the
    /// tests: a saved value is only kept.)
    #[test]
    fn vsync_keeps_its_choice_and_writes_nothing() {
        // (The menu's close and revert also take the other rows' choices.)
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(victory_row_count(VSYNC), 3);
        assert_eq!(vsync_now(None, None), 0, "never chosen: Off, as the stock presents are");
        assert_eq!(vsync_now(None, Some(2)), 2);
        assert_eq!(vsync_now(Some(1), Some(2)), 1);
        let mut member = 7u32;
        let field = (&raw mut member).cast::<u8>();
        let shown = || {
            // SAFETY: `member` is 4 bytes, readable and writable.
            unsafe { victory_row_get(VSYNC, null(), field, 0) }
        };
        let set = |index: u32| {
            // SAFETY: as above.
            unsafe { victory_row_set(VSYNC, null_mut(), index, field) }
        };
        display_settings::set_vsync(0);
        assert_eq!((shown(), chosen_vsync()), (0, None));
        set(2);
        assert_eq!((shown(), chosen_vsync(), display_settings::vsync()), (2, Some(2), Some(0)), "chosen, not saved yet");
        set(0);
        assert_eq!((shown(), chosen_vsync()), (0, None), "back at what the layer presents with: no choice");
        set(1);
        victory_settings_reverted();
        assert_eq!((shown(), chosen_vsync(), display_settings::vsync()), (0, None, Some(0)), "reverted: dropped");
        set(1);
        menu_closed();
        assert_eq!((shown(), chosen_vsync(), display_settings::vsync()), (1, None, Some(1)), "left: the layer presents with it");
        set(9);
        assert_eq!(shown(), 2, "past the values: the last");
        menu_closed();
        assert_eq!(display_settings::vsync(), Some(2));
        assert_eq!(member, 7, "the member is never written");
    }

    /// Triple Buffering never writes its member, nor reads it: it shows its
    /// choice, else the value the swap chain's buffer count follows, else On
    /// — which keeps the swap chain's own eight buffers, whatever the game's
    /// setting holds — and keeps a choice until the menu is left — the swap
    /// chain then follows it — or reverts its changes. (No settings file is
    /// bound in the tests: a saved value is only kept.)
    #[test]
    fn triple_buffering_keeps_its_choice_and_writes_nothing() {
        // (The menu's close and revert also take the other rows' choices.)
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(victory_row_count(TRIPLE_BUFFERED), 2);
        assert_eq!(triple_now(None, None), 1, "never chosen: On, as the swap chain's own buffers are");
        assert_eq!(triple_now(None, Some(0)), 0);
        assert_eq!(triple_now(Some(1), Some(0)), 1);
        let mut member = 0u32;
        let field = (&raw mut member).cast::<u8>();
        let shown = || {
            // SAFETY: `member` is 4 bytes, readable and writable; nothing of it is read.
            unsafe { victory_row_get(TRIPLE_BUFFERED, null(), field, 0) }
        };
        let set = |index: u32| {
            // SAFETY: as above.
            unsafe { victory_row_set(TRIPLE_BUFFERED, null_mut(), index, field) }
        };
        display_settings::set_triple_buffered(1);
        assert_eq!((shown(), chosen_triple()), (1, None), "On, which keeps the swap chain's own buffers");
        set(0);
        assert_eq!((shown(), chosen_triple(), display_settings::triple_buffered()), (0, Some(0), Some(1)), "chosen, not saved yet");
        set(1);
        assert_eq!((shown(), chosen_triple()), (1, None), "back at what the swap chain follows: no choice");
        set(0);
        victory_settings_reverted();
        assert_eq!((shown(), chosen_triple(), display_settings::triple_buffered()), (1, None, Some(1)), "reverted: dropped");
        set(0);
        menu_closed();
        assert_eq!((shown(), chosen_triple(), display_settings::triple_buffered()), (0, None, Some(0)), "left: the swap chain follows it");
        set(9);
        assert_eq!(shown(), 1, "past the values: the last");
        menu_closed();
        assert_eq!(display_settings::triple_buffered(), Some(1));
        assert_eq!(member, 0, "the member is never written");
    }

    /// The launcher's rows never touch their members and keep a choice
    /// until the menu is left or reverts their changes; what they show is the
    /// choice, else what the launcher setting holds. Leaving the menu takes
    /// the choices as [`take_launcher_choices`] does here, then writes the
    /// launcher's file and asks the layer for them: neither is done in the
    /// tests. (The type is DLSS's, whose level row offers all six whatever
    /// the card: its range is `frame_generation_range_follows_the_run...`'s.)
    #[test]
    fn launcher_rows_keep_their_choice_and_write_nothing() {
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let held = |var: &str| launcher_settings::value(var);
        let was = [held(launcher_settings::FRAMEGEN), held(launcher_settings::FG_TYPE), held(launcher_settings::DLSS_PRESET)];
        launcher_settings::set(launcher_settings::FG_TYPE, "dlss");
        // No held level: another test's saved level would be shown instead.
        launcher_settings::set(launcher_settings::FRAMEGEN, "");
        let member = [0x1234_5678u32, 0x9abc_def0];
        let field = member.as_ptr().cast::<u8>();
        let shown = |row: u32| {
            // SAFETY: `member` is 8 bytes, readable; the launcher's rows
            // read nothing of it.
            unsafe { victory_row_get(row, null(), field, 0) }
        };
        let set = |row: u32, index: u32| {
            // SAFETY: as above, and writable; nothing is written.
            unsafe { victory_row_set(row, null_mut(), index, field.cast_mut()) }
        };
        let pending_rows = || LAUNCHER_ROWS.iter().filter(|row| pending(**row).is_some()).count();
        assert_eq!((victory_row_count(FRAMEGEN), victory_row_count(FG_TYPE), victory_row_count(DLSS_MODEL)), (6, 4, 6));
        let starts = [shown(FRAMEGEN), shown(FG_TYPE), shown(DLSS_MODEL)];
        assert_eq!(starts[0], 0, "a value the launcher does not take shows as the first");
        assert_eq!(pending_rows(), 0);
        set(FRAMEGEN, 4);
        set(DLSS_MODEL, 1);
        assert_eq!((shown(FRAMEGEN), shown(DLSS_MODEL)), (4, 1));
        assert_eq!(pending_rows(), 2, "two choices not saved yet");
        set(DLSS_MODEL, 0);
        assert_eq!(shown(DLSS_MODEL), 0, "back at the held value: no choice");
        assert_eq!(pending_rows(), 1, "the other choice is still pending");
        victory_settings_reverted();
        assert_eq!(shown(FRAMEGEN), starts[0], "reverted: dropped");
        assert_eq!(pending_rows(), 0);
        set(FRAMEGEN, 2);
        set(DLSS_MODEL, 3);
        assert_eq!(
            take_launcher_choices(),
            [(launcher_settings::FRAMEGEN, "3".to_owned()), (launcher_settings::DLSS_PRESET, "j".to_owned())]
        );
        assert_eq!(
            (held(launcher_settings::FRAMEGEN), held(launcher_settings::DLSS_PRESET)),
            ("3".to_owned(), "j".to_owned()),
            "taken: shown as the launcher settings' values"
        );
        assert_eq!((shown(FRAMEGEN), shown(DLSS_MODEL)), (2, 3));
        assert_eq!(pending_rows(), 0, "taken");
        assert_eq!(member, [0x1234_5678, 0x9abc_def0], "the members are never written");
        for (var, value) in [
            (launcher_settings::FRAMEGEN, &was[0]),
            (launcher_settings::FG_TYPE, &was[1]),
            (launcher_settings::DLSS_PRESET, &was[2]),
        ] {
            launcher_settings::set(var, value);
        }
    }

    /// A saved launcher row's line in the log says when it runs: at once where the run takes it
    /// (the FrameGen row saved as "2" while frame generation ran said "the next start runs it").
    #[test]
    fn a_saved_launcher_row_says_when_it_runs() {
        let (now, upscaling, next) =
            ("this run takes it at the next presents", "DLSS takes it from the next upscaling", "the next start runs it");
        assert_eq!(taken(Row::FrameGen, true, true, true, false), now);
        assert_eq!(taken(Row::FrameGen, false, true, true, false), next, "frame generation not loaded at the start");
        assert_eq!(taken(Row::FgType, true, true, false, false), now);
        assert_eq!(taken(Row::FgType, true, false, true, false), next, "to or from experimental FSR 4");
        assert_eq!(taken(Row::FgType, false, true, true, false), next);
        assert_eq!(taken(Row::DlssModel, false, false, true, false), upscaling);
        assert_eq!(taken(Row::DlssModel, true, true, false, false), next, "no DLSS in this run");
        for row in [Row::Console, Row::SeriesXPicture, Row::SeriesSPicture, Row::Upscaler, Row::DlssQuality] {
            assert_eq!(taken(row, true, true, true, false), next, "{row:?}: the next start reads it");
            assert_eq!(
                taken(row, true, true, true, false),
                next,
                "{row:?}: a scene pick the live apply refused is the next start's"
            );
            assert_eq!(
                taken(row, true, true, true, true),
                "this run takes it at the device reset the settings' apply triggers",
                "{row:?}: a live scene pick"
            );
        }
        // A live scene pick says nothing of the launcher's own rows.
        assert_eq!(taken(Row::DlssModel, false, false, true, true), upscaling);
    }

    /// DLSS Frame Generation's range is what the run offers, as the F1
    /// menu's ([`frame_generation_options`]): with FSR 3 as the type, Off
    /// and 2X. A value stored past them — 5X — stays what it is and is shown
    /// by its name, and a step lands among the offered. A type pending in
    /// its row counts at once.
    #[test]
    fn frame_generation_range_follows_the_run_and_keeps_a_value_past_it() {
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let held = |var: &str| launcher_settings::value(var);
        let was = [held(launcher_settings::FRAMEGEN), held(launcher_settings::FG_TYPE)];
        let member = [0x1234_5678u32, 0x9abc_def0];
        let field = member.as_ptr().cast::<u8>();
        let shown = || {
            // SAFETY: `member` is 8 bytes, readable; the row reads nothing
            // of it.
            unsafe { victory_row_get(FRAMEGEN, null(), field, 0) }
        };
        let set = |row: u32, index: u32| {
            // SAFETY: as above, and writable; nothing is written.
            unsafe { victory_row_set(row, null_mut(), index, field.cast_mut()) }
        };
        launcher_settings::set(launcher_settings::FG_TYPE, "fsr");
        launcher_settings::set(launcher_settings::FRAMEGEN, "5");
        assert_eq!(victory_row_count(FRAMEGEN), 2, "FSR 3: Off and 2X");
        assert_eq!(shown(), 4, "5X stored: shown as it is, past the two offered");
        assert_ne!(victory_row_text(FRAMEGEN, 4), 0, "its name is answered");
        set(FRAMEGEN, 3);
        assert_eq!((shown(), pending(Row::FrameGen).as_deref()), (1, Some("2")), "a step back lands on the last offered");
        victory_settings_reverted();
        set(FRAMEGEN, 5);
        assert_eq!((shown(), pending(Row::FrameGen).as_deref()), (1, Some("2")), "a step on lands on the last offered");
        victory_settings_reverted();
        set(FG_TYPE, 1);
        assert_eq!(victory_row_count(FRAMEGEN), 6, "DLSS as the type, pending: all six");
        victory_settings_reverted();
        assert_eq!(victory_row_count(FRAMEGEN), 2, "reverted: FSR 3's two again");
        assert_eq!(member, [0x1234_5678, 0x9abc_def0], "the member is never written");
        for (var, value) in [launcher_settings::FRAMEGEN, launcher_settings::FG_TYPE].into_iter().zip(was) {
            launcher_settings::set(var, &value);
        }
    }

    /// The five rows of VIctory's own are the launcher's too: they never
    /// touch their members, show the choice pending, else what the launcher
    /// setting holds, and keep a choice until the menu is left or reverts
    /// its changes. The Series X picture is not offered on Series S, the
    /// Series S render resolution only on Series S and not with the title's
    /// upscaler: such a row shows its value and ignores the step. On Series S
    /// the render resolution and the DLSS mode are one choice. Where the
    /// output follows the Resolution row live, the Series X picture's 1440
    /// and 4k go into the Resolution row's member, as its pick does.
    #[test]
    fn victory_rows_keep_their_choice_and_write_nothing() {
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let held = |var: &str| launcher_settings::value(var);
        let rows = [CONSOLE, X_PICTURE, S_PICTURE, UPSCALER, DLSS_QUALITY];
        let keys = [
            graphics_choices::CONSOLE,
            graphics_choices::X_RES,
            graphics_choices::S_RES,
            graphics_choices::UPSCALER,
            graphics_choices::DLSS,
        ];
        let was: Vec<String> = keys.iter().map(|key| held(key)).collect();
        let member = [0x1234_5678u32, 0x9abc_def0];
        let field = member.as_ptr().cast::<u8>();
        let shown = |row: u32| {
            // SAFETY: `member` is 8 bytes, readable; these rows read nothing
            // of it.
            unsafe { victory_row_get(row, null(), field, 0) }
        };
        let set = |row: u32, index: u32| {
            // SAFETY: as above, and writable; nothing is written.
            unsafe { victory_row_set(row, null_mut(), index, field.cast_mut()) }
        };
        let pending_rows = || LAUNCHER_ROWS.iter().filter(|row| pending(**row).is_some()).count();
        for &key in &keys {
            launcher_settings::set(key, "");
        }
        assert_eq!(rows.map(|row| victory_row_count(row)), [2, 3, 4, 3, 6]);
        assert_eq!(rows.map(shown), [0; 5], "nothing held: each shows its first value");
        assert_eq!(pending_rows(), 0);
        // Series X: the Series X picture is offered, the Series S render
        // resolution is not.
        launcher_settings::set(graphics_choices::CONSOLE, "series-x");
        set(X_PICTURE, 2);
        assert_eq!((shown(X_PICTURE), pending(Row::SeriesXPicture).as_deref()), (2, Some("4k")));
        set(S_PICTURE, 3);
        assert_eq!((shown(S_PICTURE), pending(Row::SeriesSPicture)), (0, None), "not offered on Series X: ignored");
        assert_eq!(pending_rows(), 1);
        // Series S picked in the row: it counts at once, and the two pair.
        set(CONSOLE, 1);
        set(X_PICTURE, 1);
        assert_eq!((shown(X_PICTURE), pending(Row::SeriesXPicture).as_deref()), (2, Some("4k")), "not offered once Series S is picked: ignored, the choice kept");
        set(S_PICTURE, 3);
        assert_eq!(
            (pending(Row::SeriesSPicture).as_deref(), pending(Row::DlssQuality).as_deref(), shown(DLSS_QUALITY)),
            (Some("360"), Some("ultraperformance"), 3),
            "360 is ultra performance's size"
        );
        set(DLSS_QUALITY, 2);
        assert_eq!(
            (pending(Row::DlssQuality).as_deref(), pending(Row::SeriesSPicture).as_deref(), shown(S_PICTURE)),
            (Some("performance"), Some("540"), 2),
            "performance is 540's mode"
        );
        victory_settings_reverted();
        assert_eq!((pending_rows(), shown(S_PICTURE)), (0, 0), "reverted: dropped");
        // The title's upscaler: no DLSS, so no Series S render resolution
        // to pair; DLSS's, and it is offered.
        set(CONSOLE, 1);
        launcher_settings::set(graphics_choices::UPSCALER, "title");
        set(S_PICTURE, 2);
        assert_eq!(pending(Row::SeriesSPicture), None, "not offered with the title's upscaler: ignored");
        set(UPSCALER, 2);
        assert_eq!((shown(UPSCALER), pending(Row::Upscaler).as_deref()), (2, Some("dlss")));
        set(S_PICTURE, 2);
        assert_eq!(pending(Row::SeriesSPicture).as_deref(), Some("540"));
        victory_settings_reverted();
        // DLAA picked on Series X, then Series S in the row: quality, the
        // game's 720, as the F1 menu keeps them.
        launcher_settings::set(graphics_choices::UPSCALER, "");
        launcher_settings::set(graphics_choices::DLSS, "dlaa");
        set(CONSOLE, 1);
        assert_eq!((pending(Row::DlssQuality).as_deref(), pending(Row::SeriesSPicture).as_deref()), (Some("quality"), Some("720")));
        assert_eq!(
            take_launcher_choices(),
            [
                (graphics_choices::CONSOLE, "series-s".to_owned()),
                (graphics_choices::S_RES, "720".to_owned()),
                (graphics_choices::DLSS, "quality".to_owned()),
            ]
        );
        assert_eq!((shown(CONSOLE), shown(S_PICTURE), shown(DLSS_QUALITY)), (1, 0, 0), "taken: shown as the launcher settings' values");
        assert_eq!(pending_rows(), 0, "taken");
        // Where the output follows the Resolution row live, the picture's
        // 1440 and 4k go into the Resolution row's member as its pick does;
        // 1080p to 1440p, and every choice where it does not, do not.
        launcher_settings::set(graphics_choices::CONSOLE, "series-x");
        let mut resolution = [2560u32, 1440];
        let resolution_field = resolution.as_mut_ptr().cast::<u8>();
        // SAFETY: `resolution` is 8 bytes, readable and writable.
        unsafe { victory_row_get(RESOLUTION, null(), resolution_field, 0) };
        LIVE.store(true, Ordering::Relaxed);
        set(X_PICTURE, 2);
        assert_eq!((resolution, pending(Row::SeriesXPicture).as_deref()), ([3840, 2160], Some("4k")));
        set(X_PICTURE, 0);
        assert_eq!(resolution, [2560, 1440]);
        set(X_PICTURE, 1);
        assert_eq!((resolution, pending(Row::SeriesXPicture).as_deref()), ([2560, 1440], Some("1080to1440")), "1080p to 1440p is the next start's");
        LIVE.store(false, Ordering::Relaxed);
        set(X_PICTURE, 2);
        assert_eq!(resolution, [2560, 1440], "the output does not follow live: the member stays");
        victory_settings_reverted();
        // Leaving the menu forgets the member: a live session then keeps
        // the choice for the next start.
        menu_closed();
        LIVE.store(true, Ordering::Relaxed);
        set(X_PICTURE, 0);
        LIVE.store(false, Ordering::Relaxed);
        assert_eq!((resolution, pending(Row::SeriesXPicture).as_deref()), ([2560, 1440], Some("1440")));
        victory_settings_reverted();
        assert_eq!(member, [0x1234_5678, 0x9abc_def0], "the members are never written");
        for (key, value) in keys.into_iter().zip(was) {
            launcher_settings::set(key, &value);
        }
    }

    /// A choice pending in a row whose conditions stop holding before the
    /// menu is left is refused at the save ([`validated`]): the launcher
    /// setting keeps its held value and nothing is saved for it. DLSS
    /// Frame Generation's level is clamped to what the run offers — FSR 3
    /// offers Off and 2X, so a 4X pending goes as 2X.
    #[test]
    fn a_pending_choice_its_row_no_longer_offers_is_refused_or_clamped() {
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let keys = [
            graphics_choices::CONSOLE,
            graphics_choices::UPSCALER,
            graphics_choices::DLSS,
            launcher_settings::FRAMEGEN,
            launcher_settings::FG_TYPE,
        ];
        let was: Vec<String> = keys.iter().map(|key| launcher_settings::value(key)).collect();
        let member = [0x1234_5678u32, 0x9abc_def0];
        let field = member.as_ptr().cast::<u8>();
        let set = |row: u32, index: u32| {
            // SAFETY: `member` is 8 bytes, writable; these rows write nothing of it.
            unsafe { victory_row_set(row, null_mut(), index, field.cast_mut()) }
        };
        for &key in &keys {
            launcher_settings::set(key, "");
        }
        // DLSS Quality pending, then the Title upscaler: DLSS is not the
        // upscaler in use, so the quality's step is refused.
        launcher_settings::set(graphics_choices::DLSS, "quality");
        set(DLSS_QUALITY, 0);
        set(UPSCALER, 1); // Title, pending: DLSS is no longer the upscaler in use
        assert_eq!(take_launcher_choices(), [(graphics_choices::UPSCALER, "title".to_owned())]);
        assert_eq!(
            (launcher_settings::value(graphics_choices::DLSS), launcher_settings::value(graphics_choices::UPSCALER)),
            ("quality".to_owned(), "title".to_owned()),
            "the refused choice kept the held value; the upscaler's was saved"
        );
        // Frame Generation 4X pending with FSR 3 as the held type: offered
        // Off and 2X only, so it goes as 2X. (The row's stepper cannot reach
        // a value past the offered, so the pending choice is set as a stale
        // one would be.) The type is held, not pending: only the level is
        // saved.
        launcher_settings::set(launcher_settings::FG_TYPE, "fsr");
        *PENDING[0].lock().unwrap_or_else(|e| e.into_inner()) = Some("4".to_owned());
        assert_eq!(take_launcher_choices(), [(launcher_settings::FRAMEGEN, "2".to_owned())]);
        assert_eq!(launcher_settings::value(launcher_settings::FRAMEGEN), "2", "clamped to the most FSR 3 offers");
        for (key, value) in keys.into_iter().zip(was) {
            launcher_settings::set(key, &value);
        }
    }

    /// Refresh Rate offers 60 Hz and the host's higher rates, whatever the
    /// host's are. It never writes its member, and reads it only while the
    /// row was never chosen: it shows its choice, else the rate the layer
    /// applies, else the offered rate nearest the member's, and keeps a
    /// choice until the menu is left — Fullscreen then switches its monitor
    /// to it — or reverts its changes. (No settings file is bound in the
    /// tests: a saved value is only kept.)
    #[test]
    fn refresh_rate_keeps_its_choice_and_writes_nothing() {
        // (The menu's close and revert also take the other rows' choices.)
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let rates = display_settings::refresh_rates();
        assert_eq!(rates.first(), Some(&60), "60 Hz first, no lower rate: {rates:?}");
        assert_eq!(victory_row_count(REFRESH_RATE) as usize, rates.len());
        assert_eq!(refresh_now(Some(120), None, (60, 1)), rate_index(120));
        assert_eq!(refresh_now(None, Some(120), (60, 1)), rate_index(120));
        assert_eq!(refresh_now(None, None, (60_000, 1001)), 0, "never chosen: the member's 59.94 Hz, shown as 60");
        // A choice needs a second rate; a host that lists none above 60 Hz
        // is offered one only.
        let Some(&high) = rates.last().filter(|&&hz| hz != 60) else {
            return;
        };
        let mut member = [60_000u32, 1001];
        let field = member.as_mut_ptr().cast::<u8>();
        let shown = || {
            // SAFETY: `member` is 8 bytes, readable and writable.
            unsafe { victory_row_get(REFRESH_RATE, null(), field, 0) }
        };
        let set = |index: u32| {
            // SAFETY: as above.
            unsafe { victory_row_set(REFRESH_RATE, null_mut(), index, field) }
        };
        let (sixty, top) = (rate_index(60) as u32, rate_index(high) as u32);
        display_settings::set_refresh(60);
        assert_eq!((shown(), chosen_refresh()), (sixty, None), "59.94 Hz shown as 60, the rate the layer applies");
        set(sixty);
        assert_eq!(chosen_refresh(), None, "already 60 Hz: no choice");
        set(top);
        assert_eq!((shown(), chosen_refresh(), display_settings::refresh()), (top, Some(high), Some(60)), "chosen, not saved yet");
        set(sixty);
        assert_eq!(chosen_refresh(), None, "back at the rate the layer applies: no choice");
        set(top);
        victory_settings_reverted();
        assert_eq!((shown(), chosen_refresh(), display_settings::refresh()), (sixty, None, Some(60)), "reverted: dropped");
        set(top);
        menu_closed();
        assert_eq!((shown(), chosen_refresh(), display_settings::refresh()), (top, None, Some(high)), "left: the layer applies it");
        set(sixty);
        menu_closed();
        assert_eq!(display_settings::refresh(), Some(60));
        set(u32::MAX);
        assert_eq!(shown(), top, "past the values: the last");
        menu_closed();
        assert_eq!(display_settings::refresh(), Some(high));
        assert_eq!(member, [60_000, 1001], "the member is never written");
    }

    /// Resolution, where the output does not follow it live, shows the
    /// session's size until a choice is made, then the choice — and never
    /// writes its member. A choice is kept until the menu is left (saved,
    /// then shown as the next start's) or reverts its changes (dropped); the
    /// size the next start runs at already is none. (No settings file is
    /// bound in the tests: a saved choice is only kept.)
    #[test]
    fn resolution_keeps_its_choice_until_the_menu_is_left() {
        // (The menu's close and revert also take the launcher rows' choices.)
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let modes = display_settings::modes();
        let session = modes.iter().position(|size| *size == (2560, 1440)).unwrap() as u32;
        let last = modes.len() as u32 - 1;
        let other = if session == 0 { 1 } else { 0 };
        let mut member = [2560u32, 1440];
        let field = member.as_mut_ptr().cast::<u8>();
        let shown = || {
            // SAFETY: `member` is 8 bytes, readable and writable.
            unsafe { victory_row_get(RESOLUTION, null(), field, 0) }
        };
        let set = |index: u32| {
            // SAFETY: as above.
            unsafe { victory_row_set(RESOLUTION, null_mut(), index, field) }
        };
        let chosen = || unpack(CHOSEN.load(Ordering::Relaxed));
        let size = |index: u32| Some(modes[index as usize]);
        assert_eq!((shown(), chosen()), (session, None));
        set(last);
        assert_eq!((shown(), chosen()), (last, size(last)));
        set(u32::MAX);
        assert_eq!(shown(), last, "past the values: the last");
        set(session);
        assert_eq!((shown(), chosen()), (session, None), "back at the session's: no choice");
        set(last);
        victory_settings_reverted();
        assert_eq!((shown(), chosen()), (session, None), "reverted: dropped");
        set(last);
        menu_closed();
        assert_eq!((shown(), chosen()), (last, None), "leaving the menu saves it: shown as the next start's");
        set(session);
        assert_eq!(chosen(), size(session), "the session's size is a change from the saved one");
        set(last);
        assert_eq!(chosen(), None, "back at the saved one");
        set(other);
        menu_closed();
        assert_eq!((shown(), chosen()), (other, None), "leaving the menu saves it again");
        assert_eq!(member, [2560, 1440]);
    }

    /// Every value's name is answered under the key the stub binds. (The
    /// frame generation type is DLSS's, whose level row offers all six
    /// whatever the card.)
    #[test]
    fn value_names_are_registered_under_their_keys() {
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let was = launcher_settings::value(launcher_settings::FG_TYPE);
        launcher_settings::set(launcher_settings::FG_TYPE, "dlss");
        let name = |row: u32, index: u32| {
            let key = victory_row_text(row, index);
            assert_ne!(key, 0);
            assert_eq!(key, pc_text::value_key(row, index));
            let text = pc_text::victory_text(key);
            assert!(!text.is_null(), "{row:#x} {index}");
            // SAFETY: a NUL-terminated string that lives for the process.
            unsafe { std::ffi::CStr::from_ptr(text.cast()) }.to_str().unwrap().to_owned()
        };
        for (index, expected) in WINDOW_MODE_NAMES.iter().enumerate() {
            assert_eq!(name(WINDOW_MODE, index as u32), *expected);
        }
        for (index, expected) in VSYNC_NAMES.iter().enumerate() {
            assert_eq!(name(VSYNC, index as u32), *expected);
        }
        for (index, expected) in TRIPLE_NAMES.iter().enumerate() {
            assert_eq!(name(TRIPLE_BUFFERED, index as u32), *expected);
        }
        let (w, h) = display_settings::modes()[0];
        assert_eq!(name(RESOLUTION, 0), format!("{w} x {h}"));
        assert_eq!(name(REFRESH_RATE, 0), format!("{} Hz", display_settings::refresh_rates()[0]));
        let rows = [
            (FRAMEGEN, graphics_choices::values::<FrameGeneration>().collect::<Vec<_>>()),
            (FG_TYPE, graphics_choices::values::<FrameGenProvider>().collect::<Vec<_>>()),
            (DLSS_MODEL, graphics_choices::values::<DlssModel>().collect::<Vec<_>>()),
            (CONSOLE, graphics_choices::values::<ConsoleProfile>().collect::<Vec<_>>()),
            (X_PICTURE, graphics_choices::values::<SeriesXResolution>().collect::<Vec<_>>()),
            (S_PICTURE, graphics_choices::values::<SeriesSResolution>().collect::<Vec<_>>()),
            (UPSCALER, graphics_choices::values::<GraphicsUpscaler>().collect::<Vec<_>>()),
            (DLSS_QUALITY, graphics_choices::values::<DlssQuality>().collect::<Vec<_>>()),
        ];
        for (row, values) in rows {
            assert_eq!(victory_row_count(row) as usize, values.len(), "{row:#x}");
            for (index, (_, expected)) in values.iter().enumerate() {
                assert_eq!(name(row, index as u32), *expected);
            }
            assert_eq!(victory_row_text(row, values.len() as u32), 0, "past the values");
        }
        assert_eq!(victory_row_text(WINDOW_MODE, 3), 0, "past the values");
        assert_eq!(victory_row_text(TRIPLE_BUFFERED, 2), 0, "past the values");
        launcher_settings::set(launcher_settings::FG_TYPE, &was);
    }
    /// The scene rows' pick at the menu's apply. With
    /// `VICTORY_LIVE_RESETS=1`: the DLSS mode live below 3840x2160, the next
    /// start's there and for DLAA past 2560x1440's pixels or with FSR 3
    /// frame generation; the title's own temporal pass's 1080p-to-1440p
    /// likewise; Series S's size names its mode. Without it (the default):
    /// every one of them the next start's, at every output.
    #[test]
    fn scene_pick_decides_live_next_start_or_none() {
        let pick = |output, ffx, r1080, console, upscaler, dlss, s_res, x_res, fsr3, live| {
            scene_pick_for(output, ffx, r1080, console, upscaler, dlss, s_res, x_res, fsr3, live).0
        };
        // The three scene rows as the launcher settings name them: DLSS
        // Quality (the DLSS mode, DLSS upscaling), Series S Render
        // Resolution (Series S's size) and Series X Picture's 1080p to
        // 1440p (the title's own temporal pass).
        fn scene_row(row: usize, output: (u32, u32), live: bool) -> ScenePick {
            let pick = |ffx, r1080, console, upscaler, dlss, s_res, x_res| {
                scene_pick_for(output, ffx, r1080, console, upscaler, dlss, s_res, x_res, false, live).0
            };
            match row {
                0 => pick(true, false, "series-x", "auto", "balanced", "", ""),
                1 => pick(true, false, "series-s", "auto", "quality", "540", ""),
                _ => pick(false, false, "series-x", "title", "quality", "", "1080to1440"),
            }
        }
        // Without the switch: the next start's at every output, 4K
        // included.
        for row in 0..3 {
            for output in [(2560, 1600), (3840, 2160), (2560, 1440), (1920, 1080)] {
                assert_eq!(scene_row(row, output, false), ScenePick::NextStart, "row {row} without the switch at {output:?}");
            }
            // With it: live below 4K, the next start's at 4K.
            assert_eq!(scene_row(row, (2560, 1600), true), scene_row(row, (2560, 1440), true), "row {row} live at 2560x1600 as at 2560x1440");
            assert_ne!(scene_row(row, (2560, 1600), true), ScenePick::NextStart, "row {row} live at 2560x1600");
            assert_eq!(scene_row(row, (3840, 2160), true), ScenePick::NextStart, "row {row}: at 3840x2160 the same-size reset is the risky one, the next start's");
        }

        // Series X, DLSS upscaling: the mode is live below 4K.
        assert_eq!(pick((2560, 1440), true, false, "series-x", "auto", "quality", "", "", false, true), ScenePick::Live(LiveScene::Ffx(Mode::Quality)));
        assert_eq!(pick((2560, 1440), true, false, "series-x", "auto", "balanced", "", "", false, true), ScenePick::Live(LiveScene::Ffx(Mode::Balanced)));
        assert_eq!(pick((2560, 1440), true, false, "series-x", "auto", "performance", "", "", false, true), ScenePick::Live(LiveScene::Ffx(Mode::Performance)));
        assert_eq!(pick((2560, 1440), true, false, "series-x", "auto", "ultraperformance", "", "", false, true), ScenePick::Live(LiveScene::Ffx(Mode::UltraPerformance)));
        // DLSS off is the title's own path, the title's upscaler has no DLSS
        // mode to take: no scene row's change, live or not.
        for live in [false, true] {
            assert_eq!(pick((2560, 1440), true, false, "series-x", "dlss", "off", "", "", false, live), ScenePick::None);
            assert_eq!(pick((2560, 1440), true, false, "series-x", "title", "quality", "", "", false, live), ScenePick::None);
        }
        // DLAA: live up to 2560x1440's pixels, the next start's past them,
        // and refused while FSR 3 frame generation runs (either way).
        assert_eq!(pick((2560, 1440), true, false, "series-x", "auto", "dlaa", "", "", false, true), ScenePick::Live(LiveScene::Ffx(Mode::Dlaa)));
        assert_eq!(pick((3840, 2160), true, false, "series-x", "auto", "dlaa", "", "", false, true), ScenePick::NextStart, "4K's reset gate first");
        assert_eq!(pick((2560, 1600), true, false, "series-x", "auto", "dlaa", "", "", false, true), ScenePick::NextStart, "a DLAA past 2560x1440's pixels that is not 4K");
        for live in [false, true] {
            assert_eq!(pick((2560, 1440), true, false, "series-x", "auto", "dlaa", "", "", true, live), ScenePick::NextStart, "FSR 3 frame generation needs DLSS upscaling");
        }
        // No FidelityFX path (the title's own temporal pass): the picture
        // row's 1080p-to-1440p flips the scene to 1080 lines when it differs
        // from the session's — live with the switch, the next start's
        // without —; the FidelityFX path's own scene has no such flip.
        assert_eq!(pick((2560, 1440), false, false, "series-x", "title", "quality", "", "1080to1440", false, true), ScenePick::Live(LiveScene::Temporal(true)));
        assert_eq!(pick((2560, 1440), false, true, "series-x", "title", "quality", "", "1440", false, true), ScenePick::Live(LiveScene::Temporal(false)), "back from a 1080p scene");
        for live in [false, true] {
            assert_eq!(pick((2560, 1440), false, false, "series-x", "title", "quality", "", "1440", false, live), ScenePick::None, "already the session's scene");
            assert_eq!(pick((2560, 1440), false, true, "series-x", "title", "quality", "", "1080to1440", false, live), ScenePick::None, "already the session's scene");
            assert_eq!(pick((2560, 1440), true, true, "series-x", "title", "quality", "", "1080to1440", false, live), ScenePick::None, "the FidelityFX path's scene is not the temporal pass's");
        }
        // Series S: the size names its mode; the title upscaler or no
        // FidelityFX path leaves it.
        assert_eq!(pick((1920, 1080), true, false, "series-s", "auto", "quality", "540", "", false, true), ScenePick::Live(LiveScene::Ffx(Mode::Performance)));
        assert_eq!(pick((1920, 1080), true, false, "series-s", "auto", "", "720", "", false, true), ScenePick::Live(LiveScene::Ffx(Mode::Quality)), "720 with DLSS unset is quality's 2/3");
        for live in [false, true] {
            assert_eq!(pick((1920, 1080), true, false, "series-s", "title", "quality", "540", "", false, live), ScenePick::None);
            assert_eq!(pick((1920, 1080), false, false, "series-s", "auto", "quality", "540", "", false, live), ScenePick::None);
        }
    }
}
