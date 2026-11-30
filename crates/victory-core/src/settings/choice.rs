//! Typed menu choices. NVIDIA stores them as launcher preferences.

use super::Text;

/// A value, its stored spelling, and the label shared by both menus.
#[derive(Clone, Copy)]
pub struct Opt<C> {
    /// The choice.
    pub value: C,
    /// How the launcher's settings spell it.
    pub stored: &'static str,
    /// What the menus show for it.
    pub label: &'static str,
}

/// A setting with a fixed list of choices. `KEY` is the launcher preference
/// it is stored under, `NAME` its label in the menu and `OPTIONS` its
/// choices in menu order, each with the spelling it is stored as.
pub trait Choice: Copy + Eq + Default + Send + Sync + 'static {
    /// The launcher preference's key.
    const KEY: &'static str;
    /// The setting's name in the menu.
    const NAME: Text;
    /// The choices, in menu order.
    const OPTIONS: &'static [Opt<Self>];

    /// The place of `self` in [`Self::OPTIONS`], `None` if it is not one.
    fn index(self) -> Option<usize> {
        Self::OPTIONS.iter().position(|option| option.value == self)
    }

    /// The choice at `index` in [`Self::OPTIONS`], `None` if there is none.
    fn from_index(index: usize) -> Option<Self> {
        Self::OPTIONS.get(index).map(|option| option.value)
    }

    /// The choice stored as `stored`, `None` if none is.
    fn from_stored(stored: &str) -> Option<Self> {
        Self::OPTIONS.iter().find(|option| option.stored == stored).map(|option| option.value)
    }

    /// The spelling `self` is stored as, `None` if it is not a choice.
    fn stored(self) -> Option<&'static str> {
        self.index().map(|index| Self::OPTIONS[index].stored)
    }
}
