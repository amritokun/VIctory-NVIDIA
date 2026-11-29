//! Typed menu choices. NVIDIA stores them as launcher preferences.

use super::Text;

/// A value, its stored spelling, and the label shared by both menus.
#[derive(Clone, Copy)]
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
        Self::OPTIONS.iter().position(|option| option.value == self)
    }

    fn from_index(index: usize) -> Option<Self> {
        Self::OPTIONS.get(index).map(|option| option.value)
    }

    fn from_stored(stored: &str) -> Option<Self> {
        Self::OPTIONS.iter().find(|option| option.stored == stored).map(|option| option.value)
    }

    fn stored(self) -> Option<&'static str> {
        self.index().map(|index| Self::OPTIONS[index].stored)
    }
}
