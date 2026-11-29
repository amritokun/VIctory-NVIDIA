//! The F1 sensitivity setting for mouse motion mapped to the right stick.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub(crate) const SETTING: &str = "VICTORY_MOUSE_STICK_SENS";
const DEFAULT: f32 = 0.06;
const MIN: f32 = 0.010;
const MAX: f32 = 0.200;
#[cfg(any(windows, test))]
const STEP: f32 = 0.005;

fn number(value: &str) -> Option<f32> {
    value.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

fn selected(value: &str) -> Option<f32> {
    number(value).map(|v| v.clamp(MIN, MAX))
}

// The old setting also feeds native aiming. F1's stick setting has its own
// key and only uses the value from launch when the stick override is reset.
static LAUNCH: LazyLock<f32> = LazyLock::new(|| {
    std::env::var("VICTORY_MOUSE_SENS").ok().and_then(|v| number(&v)).unwrap_or(DEFAULT).max(0.0)
});

static SENSITIVITY: LazyLock<AtomicU32> = LazyLock::new(|| {
    let value = std::env::var(SETTING).ok().and_then(|v| selected(&v)).unwrap_or(*LAUNCH);
    AtomicU32::new(value.to_bits())
});

/// The sensitivity used by the next GameInput poll that maps mouse motion to a stick.
pub fn sensitivity() -> f32 {
    f32::from_bits(SENSITIVITY.load(Relaxed))
}

#[cfg(windows)]
pub(crate) fn set(value: &str) {
    SENSITIVITY.store(selected(value).unwrap_or(*LAUNCH).to_bits(), Relaxed);
}

#[cfg(any(windows, test))]
pub(crate) fn step(value: f32, direction: isize) -> String {
    let stepped = value + direction as f32 * STEP;
    format!("{:.3}", stepped.clamp(MIN, MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_steps_are_bounded_without_wrapping() {
        assert_eq!(step(0.06, 1), "0.065");
        assert_eq!(step(0.075, -1), "0.070");
        assert_eq!(step(0.062, 1), "0.067");
        assert_eq!(step(0.062, -1), "0.057");
        assert_eq!(step(MIN, -1), "0.010");
        assert_eq!(step(MAX, 1), "0.200");
        assert_eq!(selected(""), None);
        assert_eq!(selected("NaN"), None);
    }
}
