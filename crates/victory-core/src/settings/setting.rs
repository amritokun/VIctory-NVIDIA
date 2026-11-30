//! Reusable, platform-independent setting descriptors and validation.
//!
//! These types describe settings and their safe value rules. They do not know
//! how a menu stores a value, invokes a setter, or draws a native widget.

use std::marker::PhantomData;

use super::{Choice, Opt, Text};

/// A typed choice setting backed by an existing Choice implementation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ChoiceSetting<C: Choice>(PhantomData<C>);

impl<C: Choice> ChoiceSetting<C> {
    pub const fn new() -> Self {
        Self(PhantomData)
    }

    pub const fn name(self) -> Text {
        C::NAME
    }

    pub fn options(self) -> &'static [Opt<C>] {
        C::OPTIONS
    }

    pub fn option_count(self) -> usize {
        C::OPTIONS.len()
    }

    pub fn value_at(self, index: usize) -> Option<C> {
        C::from_index(index)
    }
}

/// A boolean setting with explicit on and off labels.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ToggleSetting {
    key: &'static str,
    name: Text,
    on: Text,
    off: Text,
}

impl ToggleSetting {
    pub const fn new(key: &'static str, name: Text, on: Text, off: Text) -> Self {
        Self { key, name, on, off }
    }

    pub const fn key(self) -> &'static str { self.key }
    pub const fn name(self) -> Text { self.name }
    pub const fn label(self, value: bool) -> Text { if value { self.on } else { self.off } }

    pub fn parse(self, stored: &str) -> Option<bool> {
        if stored == "1" {
            Some(true)
        } else if stored == "0" || stored.is_empty() {
            Some(false)
        } else {
            None
        }
    }

    pub const fn stored(self, value: bool) -> &'static str { if value { "1" } else { "0" } }
}

/// A validated integer range suitable for a slider or numeric input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RangeSetting {
    key: &'static str,
    name: Text,
    min: i64,
    max: i64,
    step: i64,
    default: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RangeError {
    InvalidBounds,
    InvalidStep,
    BelowMinimum,
    AboveMaximum,
    OffStep,
}

impl RangeSetting {
    pub fn new(
        key: &'static str,
        name: Text,
        min: i64,
        max: i64,
        step: i64,
        default: i64,
    ) -> Result<Self, RangeError> {
        let setting = Self { key, name, min, max, step, default };
        setting.validate_definition()?;
        setting.validate(default)?;
        Ok(setting)
    }

    pub const fn key(self) -> &'static str { self.key }
    pub const fn name(self) -> Text { self.name }
    pub const fn min(self) -> i64 { self.min }
    pub const fn max(self) -> i64 { self.max }
    pub const fn step(self) -> i64 { self.step }
    pub const fn default(self) -> i64 { self.default }

    pub const fn validate_definition(self) -> Result<(), RangeError> {
        if self.min > self.max {
            Err(RangeError::InvalidBounds)
        } else if self.step <= 0 {
            Err(RangeError::InvalidStep)
        } else {
            Ok(())
        }
    }

    pub fn validate(self, value: i64) -> Result<(), RangeError> {
        match self.validate_definition() {
            Err(error) => Err(error),
            Ok(()) if value < self.min => Err(RangeError::BelowMinimum),
            Ok(()) if value > self.max => Err(RangeError::AboveMaximum),
            Ok(()) if (value - self.min) % self.step != 0 => Err(RangeError::OffStep),
            Ok(()) => Ok(()),
        }
    }

    pub const fn clamp(self, value: i64) -> i64 {
        if value < self.min {
            self.min
        } else if value > self.max {
            self.max
        } else {
            value - (value - self.min).rem_euclid(self.step)
        }
    }

    pub const fn option_count(self) -> usize {
        match self.validate_definition() {
            Ok(()) => ((self.max - self.min) / self.step + 1) as usize,
            Err(_) => 0,
        }
    }

    pub const fn value_at(self, index: usize) -> Option<i64> {
        if index >= self.option_count() {
            None
        } else {
            Some(self.min + self.step * index as i64)
        }
    }
}

/// A declarative action. The action token is interpreted by the owning UI.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActionSetting {
    action: &'static str,
    name: Text,
    help: Text,
}

impl ActionSetting {
    pub const fn new(action: &'static str, name: Text, help: Text) -> Self {
        Self { action, name, help }
    }
    pub const fn action(self) -> &'static str { self.action }
    pub const fn name(self) -> Text { self.name }
    pub const fn help(self) -> Text { self.help }
}

/// A read-only row. Its value is supplied by the owning UI at render time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InfoSetting {
    name: Text,
    description: Option<Text>,
}

impl InfoSetting {
    pub const fn new(name: Text, description: Option<Text>) -> Self { Self { name, description } }
    pub const fn name(self) -> Text { self.name }
    pub const fn description(self) -> Option<Text> { self.description }
}

/// A runtime-generated choice. It is separate from Choice, whose options are
/// compile-time and can be shared by both menus.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DynamicOption<V> {
    pub value: V,
    pub label: String,
}

pub trait DynamicChoice {
    type Value: Clone + Eq;
    fn choices(&self) -> Vec<DynamicOption<Self::Value>>;

    fn fallback(&self, selected: &Self::Value) -> Option<Self::Value> {
        let choices = self.choices();
        choices
            .iter()
            .find(|choice| &choice.value == selected)
            .map(|choice| choice.value.clone())
            .or_else(|| choices.first().map(|choice| choice.value.clone()))
    }
}

/// A heterogeneous registration entry used to declare ordered groups without
/// requiring trait objects or platform-specific callbacks in the core crate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SettingRef {
    Choice(Text),
    Toggle(Text),
    Range(Text),
    Action(Text),
    Info(Text),
}

/// An ordered subsection of settings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SettingGroup {
    name: Text,
    settings: &'static [SettingRef],
}

impl SettingGroup {
    pub const fn new(name: Text, settings: &'static [SettingRef]) -> Self { Self { name, settings } }
    pub const fn name(self) -> Text { self.name }
    pub const fn settings(self) -> &'static [SettingRef] { self.settings }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Text = Text::own("victory_test_on", "On");
    const OFF: Text = Text::own("victory_test_off", "Off");

    #[test]
    fn toggles_round_trip_and_reject_unknown_values() {
        let toggle = ToggleSetting::new("TEST", Text::own("victory_test_toggle", "Test"), ON, OFF);
        assert_eq!(toggle.parse(toggle.stored(true)), Some(true));
        assert_eq!(toggle.parse(toggle.stored(false)), Some(false));
        assert_eq!(toggle.parse("maybe"), None);
        assert_eq!(toggle.label(true), ON);
        assert_eq!(toggle.label(false), OFF);
    }

    #[test]
    fn ranges_validate_bounds_steps_and_values() {
        let range = RangeSetting::new("TEST", Text::own("victory_test_range", "Test"), 10, 20, 2, 14).unwrap();
        assert_eq!(range.option_count(), 6);
        assert_eq!(range.value_at(3), Some(16));
        assert_eq!(range.value_at(6), None);
        assert_eq!(range.validate(15), Err(RangeError::OffStep));
        assert_eq!(range.clamp(19), 18);
        assert_eq!(
            RangeSetting::new("TEST", Text::own("victory_test_bad", "Bad"), 2, 1, 1, 2),
            Err(RangeError::InvalidBounds)
        );
    }

    #[test]
    fn dynamic_choices_fall_back_when_a_value_disappears() {
        struct Choices(Vec<DynamicOption<u32>>);
        impl DynamicChoice for Choices {
            type Value = u32;
            fn choices(&self) -> Vec<DynamicOption<Self::Value>> { self.0.clone() }
        }
        let choices = Choices(vec![DynamicOption { value: 2, label: "Display 2".into() }]);
        assert_eq!(choices.fallback(&2), Some(2));
        assert_eq!(choices.fallback(&7), Some(2));
    }

    #[test]
    fn groups_preserve_registration_order() {
        const SETTINGS: &[SettingRef] = &[
            SettingRef::Toggle(ON),
            SettingRef::Range(OFF),
            SettingRef::Info(ON),
        ];
        let group = SettingGroup::new(Text::own("victory_test_group", "Group"), SETTINGS);
        assert_eq!(group.settings(), SETTINGS);
    }
}
