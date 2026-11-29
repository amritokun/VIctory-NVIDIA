//! Hide the first busy scene while its texture queue is making progress.
//! Real presents continue so the title and sampled-slot readbacks can advance.

use std::time::{Duration, Instant};

const SCENE_DRAWS: u64 = 128;
const READY_DUE: u64 = 128;
const NO_PROGRESS: Duration = Duration::from_secs(3);
const LIMIT: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Loading {
    previous_draws: u64,
    phase: Phase,
}

#[derive(Default)]
enum Phase {
    #[default]
    Waiting,
    Holding {
        began: Instant,
        progressed: Instant,
        best_due: u64,
        uploads: u64,
    },
    Finished,
}

impl Loading {
    pub(super) fn hold(&mut self, video: bool) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        if !crate::asked_for!("VICTORY_STARTUP_TEXTURE_WAIT")
            || matches!(self.phase, Phase::Finished)
            || crate::streamline::framegen_live()
        {
            return false;
        }
        self.step(
            Instant::now(),
            crate::draw::drawn(),
            crate::draw::HEAP_TEXTURES_QUEUE[1].load(Relaxed),
            crate::draw::HEAP_TEXTURES.load(Relaxed),
            video,
        )
    }

    fn step(&mut self, now: Instant, drawn: u64, due: u64, uploaded: u64, video: bool) -> bool {
        let draws = drawn.saturating_sub(std::mem::replace(&mut self.previous_draws, drawn));
        if video {
            return false;
        }
        match &mut self.phase {
            Phase::Waiting if draws >= SCENE_DRAWS => {
                if due <= READY_DUE {
                    self.phase = Phase::Finished;
                    tracing::info!(due, draws, "startup textures: first scene shown immediately");
                    return false;
                }
                self.phase = Phase::Holding { began: now, progressed: now, best_due: due, uploads: uploaded };
                tracing::info!(due, draws, "startup textures: showing loading screen");
                true
            }
            Phase::Holding { began, progressed, best_due, uploads } => {
                if due < *best_due || uploaded > *uploads {
                    *progressed = now;
                    *best_due = (*best_due).min(due);
                    *uploads = uploaded;
                }
                let elapsed = now.saturating_duration_since(*began);
                let reason = if due <= READY_DUE {
                    "queue below the startup threshold"
                } else if elapsed >= LIMIT {
                    "maximum wait reached"
                } else if now.saturating_duration_since(*progressed) >= NO_PROGRESS {
                    "texture uploads stopped progressing"
                } else {
                    return true;
                };
                tracing::info!(due, waited_ms = elapsed.as_millis() as u64, reason, "startup textures: showing scene");
                self.phase = Phase::Finished;
                false
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_scene_textures_then_releases_once() {
        let start = Instant::now();
        let mut loading = Loading::default();
        assert!(!loading.step(start, 10, 8_000, 0, false));
        assert!(!loading.step(start, 400, 8_000, 0, true));
        assert!(loading.step(start, 600, 8_000, 0, false));
        assert!(loading.step(start + Duration::from_secs(2), 800, 5_000, 1, false));
        assert!(!loading.step(start + Duration::from_secs(2), 1_000, 100, 2, false));
        assert!(!loading.step(start + Duration::from_secs(2), 1_200, 8_000, 2, false));
    }

    #[test]
    fn releases_a_stalled_or_continuously_refilled_queue() {
        let start = Instant::now();
        let mut stalled = Loading::default();
        assert!(stalled.step(start, 200, 8_000, 0, false));
        assert!(!stalled.step(start + NO_PROGRESS, 400, 8_000, 0, false));

        let mut refilled = Loading::default();
        assert!(refilled.step(start, 200, 8_000, 0, false));
        for seconds in 1..10 {
            assert!(refilled.step(start + Duration::from_secs(seconds), 200, 8_000, seconds, false));
        }
        assert!(!refilled.step(start + LIMIT, 200, 8_000, 10, false));
    }
}
