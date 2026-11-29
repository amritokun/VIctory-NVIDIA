//! On Wine the native play launcher waits for the game. These exit codes tell
//! it which F1 action to carry out after the game process has fully exited.

use std::sync::OnceLock;

/// A first supervised run can request a warm-up restart. Its successors have
/// already restarted, even if the original command line set the warm-up timer.
static RESTARTED: OnceLock<bool> = OnceLock::new();

pub fn attach_to_launcher(restarted: bool) {
    let _ = RESTARTED.set(restarted);
}

pub(crate) fn has_launcher() -> bool {
    RESTARTED.get().is_some()
}

pub(crate) fn already_restarted() -> bool {
    RESTARTED.get() == Some(&true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum NextStart {
    Play = 0x5649_0001,
    Preload = 0x5649_0002,
    ClearShaders = 0x5649_0003,
}

impl NextStart {
    pub fn from_exit_code(code: i32) -> Option<Self> {
        [Self::Play, Self::Preload, Self::ClearShaders].into_iter().find(|action| *action as i32 == code)
    }
}
