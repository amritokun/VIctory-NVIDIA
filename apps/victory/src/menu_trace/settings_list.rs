//! Typed native Graphics rows and their current title bindings.

use std::sync::Mutex;

use victory_core::settings::{ChoiceSetting, Text};
use victory_gpu::graphics_settings::{
    self, ConsoleProfile, DlssQuality, FrameGenProvider, FrameGeneration,
    FrameGenerationActivity, GraphicsChoice, GraphicsUpscaler, SeriesSResolution,
    SeriesXResolution, frame_generation_state,
};
use victory_hle::modules::gameinput::{HorizontalNavigation, horizontal_navigation};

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
        &[RESTART, READY, PENDING, OBSERVED, FSR_CONFIGURED, FG_UNAVAILABLE, SAVE_FAILED],
        frame_generation_help,
    ),
];

const RESTART: Text = Text::own(
    "victory_fg_restart",
    "Saved for restart. The selected provider and GPU must support this multiplier.",
);
const READY: Text = Text::own(
    "victory_fg_live",
    "Changes are requested on the next present. The driver limits the available multiplier.",
);
const PENDING: Text = Text::own(
    "victory_fg_pending",
    "The presenter has yet to show this multiplier. The driver may limit it.",
);
const OBSERVED: Text = Text::own(
    "victory_fg_observed",
    "DLSS reports the selected multiplier.",
);
const FSR_CONFIGURED: Text = Text::own(
    "victory_fg_fsr_configured",
    "FidelityFX generation is configured. This status does not count generated presents.",
);

const STARTUP: Text = Text::own(
    "victory_graphics_startup",
    "This choice is saved for the next start.",
);
const UNAVAILABLE: Text = Text::own(
    "victory_graphics_unavailable",
    "This option is unavailable for the selected upscaler or console profile.",
);
const FG_UNAVAILABLE: Text = Text::own(
    "victory_fg_unavailable",
    "The saved multiplier is unavailable with this provider or GPU.",
);
const SAVE_FAILED: Text = Text::own(
    "victory_graphics_save_failed",
    "Could not save this choice. The previous value is still selected.",
);

/// One typed choice with its type erased for the title's row table.
pub(super) struct ListSetting {
    name: Text,
    labels: fn() -> Vec<Text>,
    selection: fn() -> (usize, usize),
    available: fn() -> bool,
    save: fn(usize) -> anyhow::Result<()>,
    follow_navigation: bool,
    help_texts: &'static [Text],
    status_help: fn() -> Text,
}

impl ListSetting {
    pub(super) const fn of<C: GraphicsChoice>() -> Self {
        let typed = ChoiceSetting::<C>::new();
        Self {
            name: typed.name(),
            labels: labels_of::<C>,
            selection: selection_of::<C>,
            available: C::available,
            save: save_choice::<C>,
            follow_navigation: C::FOLLOW_NAVIGATION,
            help_texts: &[STARTUP, UNAVAILABLE, SAVE_FAILED],
            status_help: || STARTUP,
        }
    }

    const fn with_help(mut self, texts: &'static [Text], help: fn() -> Text) -> Self {
        self.help_texts = texts;
        self.status_help = help;
        self
    }

    pub(super) fn name(&self) -> Text {
        self.name
    }

    pub(super) fn labels(&self) -> Vec<Text> {
        (self.labels)()
    }

    pub(super) fn helps(&self) -> &'static [Text] {
        self.help_texts
    }

    pub(super) fn enabled(&self) -> bool {
        (self.available)()
    }

    pub(super) fn help(&self, save_failed: bool) -> Text {
        if save_failed {
            SAVE_FAILED
        } else if !self.enabled() {
            UNAVAILABLE
        } else {
            (self.status_help)()
        }
    }

    /// Index and last option sent together to the title's row and counter.
    pub(super) fn selection(&self) -> (usize, usize) {
        (self.selection)()
    }

    pub(super) fn choose(&self, raw: i32) -> anyhow::Result<()> {
        anyhow::ensure!(self.enabled(), "this setting is unavailable");
        (self.save)(usize::try_from(raw)?)
    }

    pub(super) fn choice_from_input(&self, raw: i32, chosen: usize, last: usize) -> i32 {
        if !self.follow_navigation {
            return raw;
        }
        // The title can wrap the arrow using the range cached on tab entry.
        horizontal_navigation().map_or(raw, |direction| step_choice(chosen, last, direction) as i32)
    }
}

fn labels_of<C: GraphicsChoice>() -> Vec<Text> {
    C::OPTIONS.iter().map(|option| {
        Text::title(super::option_labels::text_id(option.label), option.label)
    }).collect()
}

fn selection_of<C: GraphicsChoice>() -> (usize, usize) {
    let last = C::option_count().saturating_sub(1);
    // Keep a saved out-of-range request, while displaying a valid cursor.
    let index = C::current().index().filter(|&index| index <= last).unwrap_or(0);
    (index, last)
}

fn save_choice<C: GraphicsChoice>(index: usize) -> anyhow::Result<()> {
    let choice = C::from_index(index).ok_or_else(|| anyhow::anyhow!("invalid option {index}"))?;
    if choice != C::current() {
        choice.save()?;
    }
    Ok(())
}

fn frame_generation_help() -> Text {
    let state = frame_generation_state();
    if state.requested as usize >= graphics_settings::frame_generation_option_count() {
        return FG_UNAVAILABLE;
    }
    if !graphics_settings::frame_generation_provider_ready() {
        return RESTART;
    }
    match state.activity {
        FrameGenerationActivity::Unprepared => RESTART,
        FrameGenerationActivity::Dlss {
            reported_per_rendered,
        } if state.requested.multiplier() == reported_per_rendered => OBSERVED,
        FrameGenerationActivity::Dlss {
            reported_per_rendered: 1,
        }
        | FrameGenerationActivity::Fsr {
            configured: false, ..
        } if state.requested == FrameGeneration::Off => READY,
        FrameGenerationActivity::Fsr {
            configured: true, ..
        } if state.requested == FrameGeneration::X2 => FSR_CONFIGURED,
        _ => PENDING,
    }
}

fn step_choice(chosen: usize, last: usize, direction: HorizontalNavigation) -> usize {
    match direction {
        HorizontalNavigation::Left => chosen.checked_sub(1).unwrap_or(last),
        HorizontalNavigation::Right => if chosen < last { chosen + 1 } else { 0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_generation_steps_and_wraps_in_the_current_provider_range() {
        use HorizontalNavigation::{Left, Right};
        assert_eq!(step_choice(1, 5, Right), 2);
        assert_eq!(step_choice(5, 5, Right), 0);
        assert_eq!(step_choice(0, 5, Left), 5);
        assert_eq!(step_choice(1, 1, Right), 0);
        assert_eq!(step_choice(0, 1, Left), 1);
    }
}

/// Which setting each native row shows. Rows come from the title's pool, so an address is reused: binding
/// it again replaces the old entry.
pub(super) struct Rows(Mutex<Vec<Bound>>);

#[derive(Clone, Copy)]
pub(super) struct Bound {
    pub(super) setting: &'static ListSetting,
    row: usize,
    pub(super) save_failed: bool,
}

impl Rows {
    pub(super) const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    pub(super) fn bind(&self, row: usize, setting: &'static ListSetting) {
        let mut rows = self.0.lock().unwrap_or_else(|e| e.into_inner());
        rows.retain(|b| b.row != row);
        rows.push(Bound {
            setting,
            row,
            save_failed: false,
        });
    }

    pub(super) fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub(super) fn result(&self, row: usize, failed: bool) {
        let mut rows = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(bound) = rows.iter_mut().find(|b| b.row == row) {
            bound.save_failed = failed;
        }
    }

    pub(super) fn get(&self, row: usize) -> Option<Bound> {
        let rows = self.0.lock().unwrap_or_else(|e| e.into_inner());
        rows.iter().find(|b| b.row == row).copied()
    }
}
