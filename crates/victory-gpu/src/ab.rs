//! Switches that change while the title runs, so that one run measures both
//! sides in the same scene and one boot serves several measurements.
//! `VICTORY_AB=<seconds>,<switch>[,<switch>..]`: every so many seconds, at a
//! present, the next phase begins; switch number n is on in the phases whose
//! number has bit n, so that all combinations come one after another, again
//! and again. Each phase's frame times are logged at its end (the frames of
//! its first second left out). Release and diagnostics builds alike.
//!
//! A switch takes part only where its code asks here (`crate::ab_pick!`,
//! [`pick`], or the `toggled!` / `asked_for!` macros): one decided per call
//! (a plan, a path taken) flips cleanly; one read once into lasting state (a
//! thread started, a shader translated, a pipeline made) does not, and is not
//! asked here.
//!
//! When the phases begin: at the first present, or with
//! `VICTORY_AB_GO=<file>` once that file exists (looked for four times a
//! second at presents), and `VICTORY_AB_GO_DELAY=<seconds>` after that (the
//! test queue's `measuring.flag` is made when its settle begins, 10 s before it
//! measures). Before the phases a switch is what its own variable says.
//! `VICTORY_AB_PHASES=<n>`: after n phases, the last one is logged and the
//! switches go back to their variables (a run killed at a fixed time then
//! still logs its last phase).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

struct Asked {
    seconds: f64,
    switches: Vec<String>,
    go: Option<std::path::PathBuf>,
    delay: f64,
    phases: u64,
}

fn parse(text: &str) -> Option<Asked> {
    let mut parts = text.split(',').map(str::trim);
    let seconds = parts.next()?.parse::<f64>().ok().filter(|s| *s > 1.0)?;
    let switches: Vec<String> = parts.filter(|s| !s.is_empty()).map(str::to_string).collect();
    (!switches.is_empty() && switches.len() <= 8).then_some(Asked { seconds, switches, go: None, delay: 0.0, phases: u64::MAX })
}

fn asked() -> Option<&'static Asked> {
    static ASKED: OnceLock<Option<Asked>> = OnceLock::new();
    ASKED
        .get_or_init(|| {
            let mut asked = parse(&std::env::var("VICTORY_AB").ok()?)?;
            asked.go = std::env::var_os("VICTORY_AB_GO").filter(|v| !v.is_empty()).map(Into::into);
            let number = |name: &str| std::env::var(name).ok().and_then(|v| v.trim().parse::<f64>().ok());
            asked.delay = number("VICTORY_AB_GO_DELAY").unwrap_or(0.0).clamp(0.0, 600.0);
            asked.phases = number("VICTORY_AB_PHASES").filter(|n| *n >= 1.0).map_or(u64::MAX, |n| n as u64);
            tracing::info!(
                seconds = asked.seconds,
                switches = %asked.switches.join(" "),
                go = %asked.go.as_deref().map_or("the first present".into(), |p| p.display().to_string()),
                delay = asked.delay,
                phases = asked.phases,
                "A/B: switches turned on and off while the title runs (VICTORY_AB)"
            );
            Some(asked)
        })
        .as_ref()
}

/// The switches that are on now, a bit each.
static BITS: AtomicU32 = AtomicU32::new(0);
/// Whether the phases are under way (before: each switch by its variable).
static UNDER_WAY: AtomicBool = AtomicBool::new(false);

/// Whether `switch` is on now, if it is one of those that change and the
/// phases are under way. (Looks the name up each call; sites called often use
/// `crate::ab_pick!`, which looks it up once.)
pub(crate) fn pick(switch: &str) -> Option<bool> {
    bit(switch).and_then(on)
}

/// The number of `switch` among those that change.
pub(crate) fn bit(switch: &str) -> Option<u32> {
    Some(asked()?.switches.iter().position(|s| s == switch)? as u32)
}

/// Whether the switch of that number is on now; `None` before the phases.
pub(crate) fn on(bit: u32) -> Option<bool> {
    UNDER_WAY.load(Relaxed).then(|| BITS.load(Relaxed) >> bit & 1 != 0)
}

/// `Some(on)` while `VICTORY_AB` names the switch and its phases are under
/// way, else `None` (the caller goes by the switch's variable). The name is
/// looked up once per call site.
#[macro_export]
#[doc(hidden)]
macro_rules! ab_pick {
    ($name:literal) => {{
        static BIT: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
        BIT.get_or_init(|| $crate::ab::bit($name)).and_then($crate::ab::on)
    }};
}

/// What the run has seen of the phase under way.
struct Phase {
    started: std::time::Instant,
    number: u64,
    began: std::time::Instant,
    last: std::time::Instant,
    drawn: u64,
    frames: Vec<f32>,
    draws: u64,
}

/// Before the phases: when `VICTORY_AB_GO`'s file was last looked for, and
/// when the phases begin once it was seen.
struct Waiting {
    looked: Option<std::time::Instant>,
    begin: Option<std::time::Instant>,
}

/// The frames' mean, median and nine tenths.
fn summary(frames: &mut [f32]) -> (f32, f32, f32) {
    if frames.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mean = frames.iter().sum::<f32>() / frames.len() as f32;
    frames.sort_by(f32::total_cmp);
    (mean, frames[frames.len() / 2], frames[frames.len() * 9 / 10])
}

/// Whether the phases may begin now (`VICTORY_AB_GO`, `VICTORY_AB_GO_DELAY`).
fn may_begin(asked: &Asked, now: std::time::Instant) -> bool {
    static WAITING: Mutex<Waiting> = Mutex::new(Waiting { looked: None, begin: None });
    let mut w = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    if w.begin.is_none() {
        match &asked.go {
            None => w.begin = Some(now + std::time::Duration::from_secs_f64(asked.delay)),
            Some(path) => {
                if w.looked.is_some_and(|t| now - t < std::time::Duration::from_millis(250)) {
                    return false;
                }
                w.looked = Some(now);
                if !path.exists() {
                    return false;
                }
                tracing::info!(file = %path.display(), delay = asked.delay, "A/B: the file to begin by is there (VICTORY_AB_GO)");
                w.begin = Some(now + std::time::Duration::from_secs_f64(asked.delay));
            }
        }
    }
    w.begin.is_some_and(|b| now >= b)
}

/// The title's present ends on this thread. `change`: called when another
/// phase begins, before any switch changes, with what `switch` is and what it
/// will be (at the first phase, "is" is taken as on: whatever its variable said).
pub(crate) fn presented(change: impl Fn(&str, bool, bool)) {
    let Some(asked) = asked() else {
        return;
    };
    static PHASE: Mutex<Option<Phase>> = Mutex::new(None);
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Relaxed) {
        return;
    }
    let now = std::time::Instant::now();
    let bits = |number: u64| (number % (1 << asked.switches.len())) as u32;
    let mut phase = PHASE.lock().unwrap_or_else(|e| e.into_inner());
    if phase.is_none() {
        if !may_begin(asked, now) {
            return;
        }
        for switch in &asked.switches {
            change(switch, true, false);
        }
        BITS.store(bits(0), Relaxed);
        UNDER_WAY.store(true, Relaxed);
        tracing::info!("A/B phase 0 begins: bits 0, {} s a phase", asked.seconds);
    }
    let drawn = crate::draw::drawn();
    let p = phase.get_or_insert_with(|| Phase {
        started: now,
        number: 0,
        began: now,
        last: now,
        drawn,
        frames: Vec::new(),
        draws: 0,
    });
    if (now - p.began).as_secs_f64() > 1.0 {
        p.frames.push((now - p.last).as_secs_f32() * 1000.0);
        p.draws += drawn.saturating_sub(p.drawn);
    }
    (p.last, p.drawn) = (now, drawn);
    let number = ((now - p.started).as_secs_f64() / asked.seconds) as u64;
    if number == p.number {
        return;
    }
    let (was, will) = (bits(p.number), bits(number));
    let (mean, median, most) = summary(&mut p.frames);
    let on: Vec<&str> = asked.switches.iter().enumerate().filter(|(n, _)| was >> n & 1 != 0).map(|(_, s)| s.as_str()).collect();
    let fps = if mean > 0.0 { 1000.0 / mean } else { 0.0 };
    tracing::info!(
        "A/B phase {} bits {was} on [{}]: {} frames, mean {mean:.1} ms, median {median:.1}, p90 {most:.1}, {:.0} draws a frame ({fps:.1} fps)",
        p.number,
        on.join(" "),
        p.frames.len(),
        p.draws as f64 / p.frames.len().max(1) as f64
    );
    if number >= asked.phases {
        // The phases asked for are over: each switch by its variable again.
        UNDER_WAY.store(false, Relaxed);
        DONE.store(true, Relaxed);
        tracing::info!("A/B: {} phases done; the switches go by their variables again", asked.phases);
        return;
    }
    for (n, switch) in asked.switches.iter().enumerate() {
        change(switch, was >> n & 1 != 0, will >> n & 1 != 0);
    }
    BITS.store(will, Relaxed);
    (p.number, p.began, p.draws) = (number, now, 0);
    p.frames.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_and_seconds_are_read_and_frames_summed_up() {
        let a = parse("10, VICTORY_A,VICTORY_B").unwrap();
        assert_eq!((a.seconds, a.switches), (10.0, vec!["VICTORY_A".to_string(), "VICTORY_B".to_string()]));
        assert!(parse("10").is_none());
        assert!(parse("x,VICTORY_A").is_none());
        assert!(parse("0,VICTORY_A").is_none());
        assert_eq!(summary(&mut [30.0, 10.0, 20.0]), (20.0, 20.0, 30.0));
        assert_eq!(summary(&mut []), (0.0, 0.0, 0.0));
        assert_eq!(pick("VICTORY_NONE_SUCH"), None);
    }

    #[test]
    fn nothing_is_picked_before_the_phases() {
        assert_eq!(on(0), None);
    }
}
