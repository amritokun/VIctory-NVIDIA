//! Text identifiers used by the native Settings menu.

mod text;
mod choice;
mod setting;
pub use choice::{Choice, Opt};
pub use setting::{
    ActionSetting, ChoiceSetting, DynamicChoice, DynamicOption, InfoSetting, RangeError,
    RangeSetting, SettingGroup, SettingRef, ToggleSetting,
};
pub use text::{Text, joaat};
pub mod stock_labels;
