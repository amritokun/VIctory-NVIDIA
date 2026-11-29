# Native Graphics settings

VIctory adds an opt-in **Settings → Graphics** tab to the game's native settings menu. It uses the game's controller and keyboard navigation, while VIctory supplies the settings rows and their behavior.

The native tab and the **F1** overlay use the same typed graphics choices and launcher settings file. A choice made in either menu is therefore reflected in the other. Restart-required preferences are saved immediately; Frame Generation can also request a live change when the selected presenter is ready.

The implementation also carries runtime-generated display choices through the
same settings model. Windows display-output enumeration supplies connected
monitor labels for callers that need them, while the stock Monitor setter
remains isolated until its title-side value contract is verified.

This document describes the implementation in [PR #1382](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/1382). It supersedes the original one-row integration proposal in [PR #75](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/75), which was incorporated into main in commit [8fc2254](https://github.com/trustno1-coder/VIctory-NVIDIA/commit/8fc22547c81a0ae6e2e9d0669f776854016fb8a1).

## What the tab contains

| Section | Control | Choices | When it applies |
| :--- | :--- | :--- | :--- |
| **Display** | Console profile | Series X / Series S | On restart |
| **Display** | Series X picture | 2560×1440 / 1080p to 1440p / 3840×2160 | On restart |
| **Display** | Series S render resolution | 1920×1080 / 1280×720 / 1113×626 / 960×540 / 640×360 | On restart |
| **Display** | Upscaler | Auto / Title / DLSS | On restart |
| **Display** | DLSS quality | Quality / Balanced / Performance / Ultra Performance / DLAA / Off | On restart |
| **Advanced** | Frame Generation provider | Auto / DLSS / FSR 3 | On restart |
| **Advanced** | Frame Generation multiplier | Off / 2× / 3× / 4× / 5× / 6×, limited by provider and GPU | Live when the presenter is prepared; otherwise on restart |

The tab is inserted after **Display**. Its **Display** and **Advanced** groups contain seven VIctory-owned settings. The title's native list widgets provide the arrows, option labels, selection counter, help text, keyboard navigation, and controller navigation.

## Stock Graphics inventory

The upstream investigation in issue #2862 established that the hidden Graphics
page builds 77 row objects and displays 76 rows. The rows fall into these
auditable ranges:

| Rows | Meaning |
| :--- | :--- |
| G1-G19 | Ambient lighting, anisotropic filtering, target frame rate, directional shadows, AMD FSR quality, global illumination, preset, hair, lighting, local shadows, mirrors, particles, reflections, subsurface scattering, TAA, tessellation, textures, volumetrics, and water |
| G20-G34 | Async compute, alpha transmission, BVH quality, damage, decals, deep surface quality, screen-space sun shadows, FSR sharpening, fur, grass LOD, hair memory, hair simulation, LOD scale, texture streaming, and lens-flare resolution |
| G35-G44 | Motion blur, particle lighting, pedestrian textures, prop textures, parallax occlusion, ray-traced directional/local/LOD/dynamic shadows, and render scaling |
| G45-G59 | Scattering volumes, alpha and tinted shadows, grass/long/particle/soft shadows, sharpening, terrain, terrain shadows, trees, tree tessellation, imposters, and vehicle LOD |
| G60-G73 | Vehicle textures, volumetric lighting and resolution, water lighting, water reflection axes, screen-space reflections, water reflections/refraction/simulation/waves/tessellation, world-height shadows, and map MSAA |
| G74-G77 | GPU adapter, monitor, triple buffering, and VSync |

The row metadata identifies list, toggle, numeric, and slider controls, but the
stock save path can recreate render targets and has reproduced an out-of-memory
failure. The repository therefore keeps stock rows read-only while the
settings framework validates values independently. The native list adapter is
used only for VIctory-owned rows whose setter and restart semantics are known.

Monitor enumeration is implemented as a dynamic, platform-independent choice
model with a Windows display-output provider. The stock Monitor row is not wired
to it until its backing value and setter are verified. GPU adapter selection and
monitor-output selection remain separate concepts.

When a setting is unavailable, VIctory publishes its availability to the native row. The game can then show its own lock icon and greyed-out label. Availability is checked again when a choice is saved, so a disabled row cannot be bypassed by sending a commit directly.

The native stock Graphics rows are retained and their missing name/help IDs are patched in place. Their setting callbacks are disabled: stock rows are visible and read-only until each setter's save and reset behavior is verified. VIctory's own Display and Advanced controls are appended to the matching native groups rather than creating duplicate subsection groups.

The stock rows are the game's original native controls with VIctory-supplied text IDs. Their edit callbacks remain disabled until the native setter contract is verified.

## Display behavior

### Console profile and picture size

The **Console profile** selects which console-specific picture row is available:

- **Series X** exposes **Series X picture**: 2560×1440, 1080p upscaled to 1440p, or 3840×2160.
- **Series S** exposes **Series S render resolution**. The output picture remains 1920×1080 while the selected render resolution changes.

Series X resolution is unavailable while Series S is selected. Series S render resolution is available only for Series S and when the selected upscaler is not **Title**.

### Upscaler and DLSS quality

- **Auto** follows the saved DLSS preference.
- **Title** leaves the game's own upscaler in control.
- **DLSS** explicitly selects DLSS. If the saved DLSS preference was Off, selecting DLSS uses Quality.

The DLSS quality row is available only when DLSS is selected. In Auto mode, the saved DLSS choice determines whether the row is available; explicit DLSS enables it, and Title disables it.

The availability rule is shared by the native Graphics row and the F1 settings backend:

~~~rust
/// Auto follows the saved DLSS mode. Explicit DLSS uses Quality when that mode was Off.
fn dlss_selected(upscaler: &str, dlss: &str) -> bool {
    match upscaler {
        "dlss" => true,
        "title" => false,
        _ => matches!(
            dlss,
            "quality"
                | "balanced"
                | "performance"
                | "ultraperformance"
                | "dlaa"
        ),
    }
}
~~~

### Series S resolution and DLSS pairing

The Series S render resolutions use these DLSS modes:

| Render resolution | DLSS mode |
| :--- | :--- |
| 1920×1080 | DLAA |
| 1280×720 | Quality, or the game's own rendering path when DLSS is Off |
| 1113×626 | Balanced |
| 960×540 | Performance |
| 640×360 | Ultra Performance |

Changing the Series S resolution updates its corresponding DLSS mode. Changing DLSS quality updates the corresponding Series S resolution. The 720p special case preserves the game's own rendering path when DLSS is Off.

The mapping is represented in one table:

~~~rust
const S_MODES: [(&str, &str); 5] = [
    ("1080", "dlaa"),
    ("720", "quality"),
    ("626", "balanced"),
    ("540", "performance"),
    ("360", "ultraperformance"),
];
~~~

Both directions resolve through the same mapping. The 720p exception is kept explicit so an Off DLSS preference does not get silently changed to Quality:

~~~rust
fn series_s_size(dlss: &str) -> &'static str {
    S_MODES
        .iter()
        .find(|(_, mode)| *mode == dlss)
        .map_or("720", |(size, _)| *size)
}

fn series_s_mode(size: &str, dlss: &str) -> Option<&'static str> {
    if size == "720" && matches!(dlss, "" | "off") {
        return None;
    }

    S_MODES
        .iter()
        .find(|(resolution, _)| *resolution == size)
        .map(|(_, mode)| *mode)
}

fn series_s_companion(
    key: &str,
    value: &str,
    dlss: &str,
) -> Option<(&'static str, &'static str)> {
    match key {
        DLSS => Some((S_RES, series_s_size(value))),
        S_RES => series_s_mode(value, dlss).map(|mode| (DLSS, mode)),
        _ => None,
    }
}
~~~

## Advanced behavior

### Frame Generation provider

- **Auto** uses DLSS Frame Generation when supported by the active presenter; otherwise it uses FSR 3.
- **DLSS** selects NVIDIA DLSS Frame Generation.
- **FSR 3** selects AMD FidelityFX Frame Generation.

The provider selection is saved for the next start. The multiplier choices depend on the selected provider, the active presenter, and the DLSS multiplier limit reported by the driver and GPU.

FSR 3 exposes **Off** and **2×**. DLSS exposes the supported range from **Off** through the available 2×–6× choices. An explicit DLSS preference can be saved even when the current run has no DLSS presenter ready.

The option-range rule is shared by the native row and the F1 settings implementation:

~~~rust
fn option_count(
    self,
    active: Option<&str>,
    dlss_limit: usize,
) -> usize {
    match (self, active) {
        (Self::Fsr, _)
        | (Self::Auto, Some("FSR 3")) => 2,

        // Save an explicit DLSS preference for a compatible launch
        // even when DLSS is not the active presenter in this run.
        (Self::Dlss, None | Some("FSR 3")) => {
            FrameGeneration::OPTIONS.len()
        }

        _ => dlss_limit.clamp(
            2,
            FrameGeneration::OPTIONS.len(),
        ),
    }
}
~~~

### Live requests and status text

A Frame Generation selection is written to the settings file before VIctory asks the presenter to apply it. If the selected provider is ready, the request is queued for a later present. If the presenter is not prepared or does not match the selected provider, the saved preference applies on the next start.

The help text distinguishes these states:

- **Restart required:** the current run cannot apply the selected provider.
- **Ready / live request:** the presenter can receive the request on a later present.
- **Pending:** the presenter has not yet shown the requested multiplier.
- **Observed:** DLSS reports the selected multiplier.
- **FSR 3 configured:** FidelityFX generation is configured; this status does not count generated presents.
- **Unavailable:** the saved multiplier is outside the provider or GPU-supported range.
- **Save failed:** the previous selection remains selected.

The save-before-apply path is deliberately small:

~~~rust
fn save_frame_generation(
    choice: FrameGeneration,
    state: &mut Option<FrameGeneration>,
    path: &std::path::Path,
    apply: Option<impl FnOnce(u32)>,
) -> std::io::Result<FrameGenerationChange> {
    write_settings(
        path,
        std::iter::once((FRAMEGEN, choice.value())),
    )?;

    *state = Some(choice);

    if let Some(apply) = apply {
        apply(choice.multiplier());
        Ok(FrameGenerationChange::Queued)
    } else {
        Ok(FrameGenerationChange::RestartRequired)
    }
}
~~~

## Shared typed settings

The native Graphics page does not maintain a second set of labels, values, or saved preferences. Both menus use the same typed choices.

The core `Choice` interface associates each enum value with its stored spelling and display label. It also provides the conversions used by the menu rows:

~~~rust
pub struct Opt<C> {
    pub value: C,
    pub stored: &'static str,
    pub label: &'static str,
}

pub trait Choice: Copy + Eq + Default + Send + Sync + 'static {
    const KEY: &'static str;
    const NAME: Text;
    const OPTIONS: &'static [Opt<Self>];

    fn index(self) -> Option<usize> {
        Self::OPTIONS
            .iter()
            .position(|option| option.value == self)
    }

    fn from_index(index: usize) -> Option<Self> {
        Self::OPTIONS
            .get(index)
            .map(|option| option.value)
    }

    fn from_stored(stored: &str) -> Option<Self> {
        Self::OPTIONS
            .iter()
            .find(|option| option.stored == stored)
            .map(|option| option.value)
    }

    fn stored(self) -> Option<&'static str> {
        self.index()
            .map(|index| Self::OPTIONS[index].stored)
    }
}
~~~

Restart-required settings use the `restart_choices!` declaration. Each entry supplies the config key, display name, default, stored values, labels, and any dependencies. The macro generates the fieldless enum, its `Choice` implementation, the `GraphicsChoice` dependency declaration, and the value list used by F1.

~~~rust
restart_choices! {
    ConsoleProfile {
        key: CONSOLE,
        name: ("victory_console_profile", "Console profile"),
        #[default]
        SeriesX => ("series-x", "SERIES X"),
        SeriesS => ("series-s", "SERIES S (FASTER)"),
    }

    #[depends_on(Requirement::IsNot(CONSOLE, "series-s"))]
    SeriesXResolution {
        key: X_RES,
        name: ("victory_series_x_picture", "Series X picture"),
        #[default]
        Native1440 => ("1440", "2560X1440"),
        Upscaled1440 => ("1080to1440", "1080P TO 1440P"),
        Native4k => ("4k", "3840X2160"),
    }

    #[depends_on(
        Requirement::Is(CONSOLE, "series-s"),
        Requirement::IsNot(UPSCALER, "title")
    )]
    SeriesSResolution {
        key: S_RES,
        name: ("victory_series_s_resolution", "Series S render resolution"),
        #[default]
        Native1080 => ("1080", "1920X1080 (DLAA)"),
        Render720 => ("720", "1280X720 (THE GAME)"),
        Render626 => ("626", "1113X626"),
        Render540 => ("540", "960X540 (FASTEST)"),
        Render360 => ("360", "640X360 (FASTEST)"),
    }

    GraphicsUpscaler {
        key: UPSCALER,
        name: ("victory_upscaler", "Upscaler"),
        #[default]
        Auto => ("auto", "AUTO"),
        Title => ("title", "TITLE"),
        Dlss => ("dlss", "DLSS"),
    }

    #[depends_on(Requirement::DlssUpscaler)]
    DlssQuality {
        key: DLSS,
        name: ("victory_dlss_quality", "DLSS quality"),
        #[default]
        Quality => ("quality", "QUALITY"),
        Balanced => ("balanced", "BALANCED"),
        Performance => ("performance", "PERFORMANCE"),
        UltraPerformance => ("ultraperformance", "ULTRA PERFORMANCE"),
        Dlaa => ("dlaa", "DLAA (NATIVE)"),
        Off => ("off", "OFF"),
    }

    FrameGenProvider {
        key: FG_TYPE,
        name: ("victory_fg_provider", "Frame generation provider"),
        #[default]
        Auto => ("auto", "AUTO"),
        Dlss => ("dlss", "DLSS"),
        Fsr => ("fsr", "FSR 3"),
    }
}
~~~

`GraphicsChoice` adapts those types to the shared launcher preference store. A requirement can compare another saved setting or use the DLSS-specific rule:

~~~rust
pub enum Requirement {
    Is(&'static str, &'static str),
    IsNot(&'static str, &'static str),
    DlssUpscaler,
}

impl Requirement {
    fn met(&self, shared: &SharedSettings) -> bool {
        match *self {
            Self::Is(key, value) => {
                shared.restart_value(key) == value
            }
            Self::IsNot(key, value) => {
                shared.restart_value(key) != value
            }
            Self::DlssUpscaler => dlss_selected(
                &shared.restart_value(UPSCALER),
                &shared.restart_value(DLSS),
            ),
        }
    }
}
~~~

The save path checks the dependency again, writes the setting and any Series S companion value, and only then updates the shared in-memory preference:

~~~rust
fn save(self) -> std::io::Result<()> {
    let value = self
        .stored()
        .ok_or_else(|| std::io::Error::other("invalid graphics choice"))?;

    let mut shared = lock_settings();

    if !requirements_met::<Self>(&shared) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "this option is unavailable with the selected graphics settings",
        ));
    }

    let mut edits = vec![(Self::KEY, value)];

    if shared.restart_value(CONSOLE) == "series-s"
        && let Some(companion) = series_s_companion(
            Self::KEY,
            value,
            &shared.restart_value(DLSS),
        )
    {
        edits.push(companion);
    }

    write_settings(
        &settings_path()?,
        edits.iter().copied(),
    )?;

    shared.update_restart(&edits);
    Ok(())
}
~~~

Frame Generation has a dynamic option range and a live-apply path, so it implements the same `Choice` interface with its own `GraphicsChoice` behavior rather than using the restart-choice macro.

## Native list integration

The tab uses the game's own group and button helpers to create native groups and pooled rows. VIctory adopts each new row as a native list row and binds it to a typed `ListSetting`.

The two section tables are registered explicitly:

~~~rust
pub(super) static DISPLAY: &[ListSetting] = &[
    ListSetting::of::<ConsoleProfile>(),
    ListSetting::of::<SeriesXResolution>(),
    ListSetting::of::<SeriesSResolution>(),
    ListSetting::of::<GraphicsUpscaler>(),
    ListSetting::of::<DlssQuality>(),
];

pub(super) static ADVANCED: &[ListSetting] = &[
    ListSetting::of::<FrameGenProvider>(),
    ListSetting::of::<FrameGeneration>().with_help(
        &[
            RESTART,
            READY,
            PENDING,
            OBSERVED,
            FSR_CONFIGURED,
            FG_UNAVAILABLE,
            SAVE_FAILED,
        ],
        frame_generation_help,
    ),
];
~~~

`ListSetting::of::<T>()` adapts each typed setting to the native row table. The adapter supplies its name, option labels, current selection, option range, availability check, save callback, and help text:

~~~rust
pub(super) const fn of<C: GraphicsChoice>() -> Self {
    Self {
        name: C::NAME,
        labels: labels_of::<C>,
        selection: selection_of::<C>,
        available: C::available,
        save: save_choice::<C>,
        follow_navigation: C::FOLLOW_NAVIGATION,
        help_texts: &[STARTUP, UNAVAILABLE, SAVE_FAILED],
        status_help: || STARTUP,
    }
}
~~~

The native row uses these function-table slots:

| Slot | Native role | VIctory behavior |
| :--- | :--- | :--- |
| 7 | Refresh | Update selected value, option range, and help |
| 8 | Enabled | Evaluate the setting dependency and publish availability |
| 9 | Publish | Send value, index, range, and availability to the UI |
| 11 | Commit | Validate and save the selected option |

Slot 2 remains the title's original quality-list implementation so the row keeps the native left/right arrow presentation.

The row's refresh callback gets the selected index and last available index from the setting descriptor, then updates the native row fields and help text:

~~~rust
extern "win64" fn refresh(row: usize) {
    let Some(bound) = ROWS.get(row) else {
        return;
    };

    let (chosen, last) = bound.setting.selection();

    unsafe {
        put(
            row,
            field::HELP,
            bound.setting.help(bound.save_failed).id(),
        );

        put(row, field::MIN, 0u32);
        put(row, field::MAX, last as u32);
        put(row, field::STEP, 1u32);
        put(row, field::VALUE, chosen as u32);
        put(row, field::INDEX, chosen as u32);
        put(row, field::RANGE, last as u32);
    }
}
~~~

The commit path refuses unavailable settings before calling the typed save function:

~~~rust
pub(super) fn choose(&self, raw: i32) -> anyhow::Result<()> {
    anyhow::ensure!(
        self.enabled(),
        "this setting is unavailable"
    );

    (self.save)(usize::try_from(raw)?)
}
~~~

Frame Generation follows the actual left/right navigation direction and wraps within the provider's current option range:

~~~rust
fn step_choice(
    chosen: usize,
    last: usize,
    direction: HorizontalNavigation,
) -> usize {
    match direction {
        HorizontalNavigation::Left => {
            chosen.checked_sub(1).unwrap_or(last)
        }
        HorizontalNavigation::Right => {
            if chosen < last {
                chosen + 1
            } else {
                0
            }
        }
    }
}
~~~

## Try it

Run a diagnostics build with the native menu enabled:

~~~powershell
victory play "<path-to-title.exe>" --res 4k --set VICTORY_MENU_GRAPHICS=1
~~~

Open **Settings → Graphics**. Check the Display and Advanced groups, switch between Series X and Series S, change the upscaler and DLSS quality, and check that the matching rows unlock. Open **F1** to confirm that the same saved choices appear there.

### In-game checks

**Confirmed on the previous in-game build:**

- [x] Display and Advanced subsection headings appeared.
- [x] Series X graphics controls were checked in-game.
- [x] Series S graphics controls were checked in-game.
- [x] 77 stock captions and seven VIctory controls loaded together.
- [x] Native help text was readable in the 4K build.
- [x] Unavailable controls showed the native lock icon and greyed-out label.
- [x] DLSS multiplier reached 5× without reopening Graphics.
- [x] FSR 3 navigation wrapped between Off and 2×.
- [x] Added the typed `ChoiceSetting` and `DynamicChoice` setting abstractions.
- [x] Added the Windows connected-monitor enumerator and its UTF-16 label test.

**Still to verify on the latest branch head:**

- [ ] Recheck Series S 640×360 following its restoration.
- [ ] Verify Series S resolution and DLSS quality synchronization.
- [ ] Verify saved choices after reopening Graphics and F1.
- [ ] Recheck provider-dependent multiplier limits.
- [ ] Verify pending and active Frame Generation help states.
- [ ] Complete reset/save verification on a copied profile.
- [ ] Wire detected monitor choices to the title's stock Monitor setter.

### Rust tests and build checks

- [x] 29 focused Rust tests passed on the earlier diagnostic build, including hook detection against the local retail image, provider dependencies, and save-before-apply.
- [x] The rebased branch passed the diagnostics compile check, including test targets.
- [x] 47 focused Rust tests passed on the typed-choice refactor before the latest restoration commit.
- [x] Restored Series S 640×360 and DLSS Ultra Performance.
- [x] Added regression tests for both restored values and their Series S pairing.
- [ ] Re-run focused Rust tests on the latest branch head.
- [ ] Re-run diagnostics compilation on the latest branch head.

## Scope and follow-ups

The stock Graphics catalogue is read-only; this change does not replace the game's stock Graphics editor. Live quality and render-resolution changes are also outside this implementation: those preferences are saved for restart.

FG4 development is tracked separately in [draft PR #1106](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/1106).

[Original proposal #75](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/75) · [Implementation PR #1382](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/1382) · [F1 menu implementation](../crates/victory-gpu/src/host/menu.rs) · [Native Graphics integration](../apps/victory/src/menu_trace.rs) · [NVIDIA fork DLL setup](dlss.md#setup) · [Upstream prototype](https://github.com/Marvisak/VIctory/pull/2863) · [Upstream design discussion](https://github.com/Marvisak/VIctory/issues/2862)
