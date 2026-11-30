//! VIctory's Upscaling section in Settings → Graphics: a heading and one
//! native ◀ ▶ row per entry of [`ROWS`], with VIctory's own text.
//!
//! The title's group helper makes the heading and its button helper appends
//! a pooled row, which [`NativeList::adopt`] turns into a list row for the
//! setting. What each setting is lives in `victory_core::settings`.

use victory_core::settings::Text;
use victory_loader::{LoadedImage, read_memory};

use super::native_list::NativeList;
use super::settings_list::{ADVANCED, DISPLAY, ListSetting};
use crate::title_pattern::find_once;

pub(super) const GRAPHICS_TAB: Text = Text::title(0x9a46_cdb1, "Graphics");
const DISPLAY_GROUP: Text = Text::own("victory_graphics_display", "Display");
const ADVANCED_GROUP: Text = Text::own("victory_graphics_advanced", "Advanced");
const GROUPS: [(Text, &[ListSetting]); 2] =
    [(DISPLAY_GROUP, DISPLAY), (ADVANCED_GROUP, ADVANCED)];

// Native helpers the title itself uses for programmatically added rows.
const GROUP_ENTRY: &str = "56 57 53 48 83 EC 20 48 85 D2 74 0B 48 89 D0 8B 12 \
                           44 8B 40 04 EB 05 31 D2 45 31 C0 4C 8B 89 20 02 00 00";
const BUTTON_ENTRY: &str = "41 57 41 56 56 57 55 53 48 83 EC 28 48 89 CE 48 8B 0D ?? ?? ?? ?? \
                            44 8B BC 24 80 00 00 00 44 89 C7 44 89 CD 89 D3";

/// Where the section sorts among the tab's groups.
const GROUP_ORDER: u32 = 255;

#[repr(C)]
struct GroupKey {
    label: u32,
    order: u32,
}

type GetGroup = unsafe extern "win64" fn(usize, *const GroupKey) -> usize;
type AddButton = unsafe extern "win64" fn(usize, u32, u32, u32, u32);

pub(super) struct UpscalingSection {
    group: GetGroup,
    button: AddButton,
    list: &'static NativeList,
}

impl UpscalingSection {
    pub(super) fn locate(image: &LoadedImage) -> Option<Self> {
        let group = find_once(image, "native settings group", GROUP_ENTRY)?;
        let button = find_once(image, "native settings button", BUTTON_ENTRY)?;
        let list = NativeList::locate(image)?;
        // Before Settings first opens: its text map is noticed as it loads.
        super::menu_text::watch();
        // SAFETY: both entries and their native calling conventions were
        // checked. The mapped title lives for the duration of the process.
        Some(unsafe {
            Self {
                group: std::mem::transmute::<usize, GetGroup>(image.base() + group),
                button: std::mem::transmute::<usize, AddButton>(image.base() + button),
                list,
            }
        })
    }

    /// Every text the section shows, for the menu's text table.
    pub(super) fn texts() -> Vec<Text> {
        let mut texts = vec![GRAPHICS_TAB];
        for (heading, rows) in GROUPS {
            texts.push(heading);
            for setting in rows {
                texts.push(setting.name());
                texts.extend_from_slice(setting.helps());
                texts.extend(setting.labels());
            }
        }
        texts
    }

    pub(super) fn clear_rows(&self) {
        self.list.clear_rows();
    }

    /// Adds the section's text to the menu's text table. Cheap once in.
    pub(super) fn provide_text(&self, image_base: usize) -> bool {
        let texts: Vec<(u32, &'static str)> = Self::texts()
            .iter()
            .map(|t| (t.id(), t.english()))
            .collect();
        super::menu_text::provide(image_base, &texts) == texts.len()
    }

    /// Adds the two missing native subsection titles before the larger stock catalogue.
    /// Their availability must not depend on whether every unrelated stock string fits.
    pub(super) fn provide_stock_headings(&self, image_base: usize) -> bool {
        use victory_core::settings::stock_labels::headings_for_locale;
        let locale = std::env::var("VICTORY_LOCALE").unwrap_or_default();
        let texts: Vec<_> = headings_for_locale(&locale)
            .iter()
            .map(|entry| (entry.heading.id(), entry.heading.english()))
            .collect();
        super::menu_text::provide(image_base, &texts) == texts.len()
    }

    /// Adds stock row names and help text. The subsection titles are inserted separately first.
    pub(super) fn provide_stock_text(&self, image_base: usize) -> bool {
        use victory_core::settings::stock_labels as stock;
        let locale = std::env::var("VICTORY_LOCALE").unwrap_or_default();
        let texts: Vec<_> = stock::for_locale(&locale).iter().flat_map(|label| label.texts())
            .chain(stock::unnamed_for_locale(&locale).iter().flat_map(|row| [row.name, row.help]))
            .chain(stock::extra_help_for_locale(&locale).iter().map(|entry| entry.help))
            .map(|text| (text.id(), text.english()))
            .collect();
        let held = super::menu_text::provide(image_base, &texts);
        tracing::info!(target: "menu_trace", held, total = texts.len(), "stock Graphics text entries provided");
        held == texts.len()
    }

    /// Appends the section to the live Settings contents.
    ///
    /// # Safety
    /// `owner` is the owner in the Graphics row visitor's context, on the
    /// menu thread, after the title visited the descriptors.
    pub(super) unsafe fn append(&self, owner: usize) {
        for (index, (heading, rows)) in GROUPS.into_iter().enumerate() {
            let key = GroupKey {
                label: heading.id(),
                order: GROUP_ORDER - index as u32,
            };
            // SAFETY: the owner is live on the menu thread, as required by append.
            unsafe { self.append_group(owner, &key, rows) };
        }
    }

    /// Appends VIctory's Display and Advanced controls to the matching native
    /// stock groups. It never creates a second group or changes the native order.
    ///
    /// # Safety
    /// owner is the live Graphics owner on the menu thread, before finalization.
    pub(super) unsafe fn append_stock_groups(&self, owner: usize) {
        use victory_core::settings::stock_labels::headings_for_locale;
        let locale = std::env::var("VICTORY_LOCALE").unwrap_or_default();
        for (heading, (_, rows)) in headings_for_locale(&locale).iter().zip(GROUPS) {
            if let Some(group) = stock_group(owner, heading.holds) {
                // SAFETY: the group is owned by this live menu and was found by a member row.
                unsafe { self.append_rows(group, rows) };
            } else {
                tracing::warn!(target: "menu_trace", holds = heading.holds,
                    "native stock Graphics group not found; VIctory rows not merged");
            }
        }
    }

    pub(super) fn combined_row_count() -> u32 {
        GROUPS.iter().map(|(_, rows)| rows.len() as u32).sum()
    }

    unsafe fn append_group(
        &self,
        owner: usize,
        key: &GroupKey,
        rows: impl IntoIterator<Item = &'static ListSetting>,
    ) {
        // SAFETY: the caller's live menu owner on its own thread; the title
        // reads the key at once and owns the returned group.
        let group = unsafe { (self.group)(owner, key) };
        // SAFETY: the title owns this group for the duration of the menu visit.
        unsafe { self.append_rows(group, rows) };
    }

    /// Appends custom rows to an already existing native group.
    ///
    /// # Safety
    /// group is a live group owned by the title on the menu thread.
    unsafe fn append_rows(
        &self,
        group: usize,
        rows: impl IntoIterator<Item = &'static ListSetting>,
    ) {
        if group == 0 {
            return;
        }
        let mut added = 0;
        for setting in rows {
            let Some(option_type) = NativeList::option_type(setting) else {
                tracing::warn!(target: "menu_trace", "custom option names are unavailable");
                continue;
            };
            // SAFETY: the helper allocates a pooled row and appends it to
            // this group; the action ID is empty and runs nothing.
            // SAFETY: a live group starts with {cap: u32, count: u32, rows}.
            let before = unsafe { std::ptr::read_unaligned((group + 4) as *const u32) };
            // SAFETY: as above; the helper appends a pooled row and runs nothing.
            unsafe { (self.button)(group, 0, 0, setting.name().id(), setting.help(false).id()) };
            // SAFETY: as above.
            let after = unsafe { std::ptr::read_unaligned((group + 4) as *const u32) };
            if after != before.wrapping_add(1) {
                tracing::warn!(target: "menu_trace", before, after, "row not appended, not adopted");
                continue;
            }
            // SAFETY: a live group whose last row was just appended.
            if let Some(row) = unsafe { last_row(group) }.filter(|&row| row != 0) {
                // SAFETY: a pooled settings row, just appended, not shown.
                unsafe { self.list.adopt(row, setting, option_type) };
                added += 1;
            }
        }
        tracing::info!(target: "menu_trace", rows = added, group, "appended VIctory Graphics rows to group");
    }
}

/// Finds the native group containing a row that identifies one stock subsection.
fn stock_group(owner: usize, holds: u32) -> Option<usize> {
    const MAX_GROUPS: usize = 128;
    const MAX_ROWS: usize = 128;
    let vector = read_memory(owner + 0x218, 16)?;
    let (groups, count) = group_vector(&vector, MAX_GROUPS)?;
    let records = read_memory(groups, count * 0x20)?;
    for (index, group) in records.chunks_exact(0x20).enumerate() {
        let Some((rows, row_count)) = group_vector(group, MAX_ROWS) else { continue };
        if row_count == 0 {
            continue;
        }
        let Some(row_bytes) = read_memory(rows, row_count * size_of::<usize>()) else { continue };
        let contains = row_bytes.as_chunks::<8>().0.iter().any(|row| {
            let row = usize::from_le_bytes(*row);
            row.checked_add(0x1c)
                .and_then(|at| read_memory(at, 4))
                .is_some_and(|bytes| u32::from_le_bytes(bytes[..4].try_into().unwrap()) == holds)
        });
        if contains {
            return Some(groups + index * 0x20);
        }
    }
    None
}

/// Supplies missing stock group titles based on a known member. The title's
/// group label starts at zero; it is not inferred from the group's position.
pub(super) fn name_stock_groups(owner: usize) {
    use victory_core::settings::stock_labels::headings_for_locale;
    let locale = std::env::var("VICTORY_LOCALE").unwrap_or_default();
    for heading in headings_for_locale(&locale) {
        let Some(group) = stock_group(owner, heading.holds) else { continue };
        let Some(bytes) = read_memory(group + 0x10, 4) else { continue };
        let label = u32::from_le_bytes(bytes.try_into().unwrap());
        if label != 0 && super::menu_text::contains_known(label) != Some(false) {
            continue;
        }
        let replacement = heading.heading.id();
        if super::menu_text::contains_known(replacement) != Some(true) {
            continue;
        }
        // SAFETY: the caller's live owner, before the title finalizes its groups.
        unsafe { std::ptr::write_unaligned((group + 0x10) as *mut u32, replacement) };
        tracing::debug!(target: "menu_trace", holds = heading.holds, label, replacement,
                        "bound missing stock Graphics title");
    }
}

/// Reads the counted group vector used by the title's group helper.
pub(super) fn trace_groups(owner: usize, tab: u32, stage: &str) {
    const MAX_GROUPS: usize = 128;
    const MAX_ROWS: usize = 128;
    const GROUP_BYTES: usize = 0x20;

    let Some(vector) = read_memory(owner + 0x218, 16) else {
        return;
    };
    let Some((groups, count)) = group_vector(&vector, MAX_GROUPS) else {
        tracing::warn!(target: "menu_trace", tab, stage, "invalid settings group vector");
        return;
    };
    tracing::debug!(target: "menu_trace", tab = %format_args!("{tab:08x}"), stage, count,
                    "native settings group count");
    if count == 0 {
        return;
    }
    let Some(records) = read_memory(groups, count * GROUP_BYTES) else {
        return;
    };
    for (index, group) in records.chunks_exact(GROUP_BYTES).enumerate() {
        let Some((rows, count)) = group_vector(group, MAX_ROWS) else {
            tracing::warn!(target: "menu_trace", tab, stage, index, "invalid settings row vector");
            continue;
        };
        let label = u32::from_le_bytes(group[0x10..0x14].try_into().unwrap());
        let order = u32::from_le_bytes(group[0x14..0x18].try_into().unwrap());
        let flags = group[0x18];
        let names = (count != 0)
            .then(|| read_memory(rows, count * size_of::<usize>()))
            .flatten()
            .map(|rows| {
                rows.as_chunks::<8>()
                    .0
                    .iter()
                    .map(|row| {
                        usize::from_le_bytes(*row)
                            .checked_add(0x1c)
                            .and_then(|at| read_memory(at, 4))
                            .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()))
                    })
                    .collect::<Vec<_>>()
            });
        let text_in_menu_map = super::menu_text::contains_known(label);
        tracing::debug!(target: "menu_trace", tab = %format_args!("{tab:08x}"), stage, index,
                        label = %format_args!("{label:08x}"), order, flags, rows = count,
                        names = %format_args!("{names:08x?}"), ?text_in_menu_map,
                        "native settings group");
    }
}

fn group_vector(bytes: &[u8], limit: usize) -> Option<(usize, usize)> {
    let capacity = u32::from_le_bytes(bytes[..4].try_into().ok()?) as usize;
    let count = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    let items = usize::from_le_bytes(bytes[8..16].try_into().ok()?);
    (count <= capacity && count <= limit && (count == 0 || items != 0)).then_some((items, count))
}

/// The last row of `group`'s row list.
///
/// # Safety
/// `group` is a live settings group.
unsafe fn last_row(group: usize) -> Option<usize> {
    // SAFETY: the caller's guarantee; a group starts with its row list
    // {cap: u32, count: u32, rows: *const usize}.
    unsafe {
        let count = std::ptr::read_unaligned((group + 4) as *const u32) as usize;
        let rows = std::ptr::read_unaligned((group + 8) as *const usize);
        (count != 0 && rows != 0)
            .then(|| std::ptr::read_unaligned((rows + (count - 1) * 8) as *const usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_supplies_every_text_it_shows() {
        let ids: Vec<u32> = UpscalingSection::texts().iter().map(|t| t.id()).collect();
        assert!(ids.contains(&GRAPHICS_TAB.id()));
        for (heading, rows) in GROUPS {
            assert!(ids.contains(&heading.id()));
            for setting in rows {
                assert!(ids.contains(&setting.name().id()));
                assert!(setting.helps().iter().all(|text| ids.contains(&text.id())));
            }
        }
    }

    #[test]
    fn no_text_is_empty() {
        assert!(
            UpscalingSection::texts()
                .iter()
                .all(|t| !t.english().is_empty())
        );
    }

    #[test]
    fn stock_headings_match_the_custom_groups_in_native_order() {
        use victory_core::settings::stock_labels::EN_HEADINGS;
        assert_eq!(EN_HEADINGS.len(), GROUPS.len());
        for (stock, (custom, rows)) in EN_HEADINGS.iter().zip(GROUPS) {
            assert_eq!(stock.heading.english(), custom.english());
            assert!(!rows.is_empty());
        }
    }

}
