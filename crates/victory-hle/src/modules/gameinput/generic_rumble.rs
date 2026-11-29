//! Rumble for the generic HID pads that Linux runs with force-feedback
//! drivers of their own. They list no force-feedback actuators, so a
//! remapper that shows one as an XInput pad (x360ce, over DirectInput) gets
//! the title's vibration and drops it, and [`super::generic`], which reads
//! them without one, has no common way to run their motors. Each takes HID
//! output reports in its maker's protocol, the one the Linux driver named in
//! [`DEVICES`] sends (`hid-pl`, `hid-gaff`, `hid-dr`, `hid-zpff`,
//! `hid-axff`, `hid-emsff`, `hid-sjoy`, `hid-holtekff`); a pad's vendor and
//! product pick it, and a device not listed there is never written to. Only
//! the GreenAsia 0E8F:0003 (`hid-pl`) was tried on a pad: the other
//! protocols follow Linux's drivers. A pad whose maker's own force-feedback
//! driver is installed can get vibration from a remapper too;
//! `VICTORY_GENERIC_RUMBLE=0` turns ours off.
//!
//! These protocols write 8-bit values into one output report, so a pad is
//! driven only when its report is just that ([`layout`]): no buttons, one
//! report id, then 8-bit values that fill it, in the order its descriptor
//! gives them. A worker writes the reports as Linux does, over the pad's
//! interrupt OUT endpoint when it has one and the control pipe otherwise,
//! each with a time limit, so the title's threads never wait on a pad; a
//! pad's reports go out only when they change.
//!
//! Each pad gets one vibration, never two: a pad one of the title's slots
//! reads through [`super::generic`] gets that slot's; any other gets the
//! strongest of the XInput slots', motor by motor, since a remapper hides
//! which pad sits behind which slot. A report a pad did not take goes out
//! again every [`RESCAN`], after a new look for the pad. The pads are looked
//! for when the title first asks for a vibration, then after one of its
//! slots changed hands (a pad came or went: a second one, say), every
//! [`RESCAN`] at most, so a player without such a pad gets one look per
//! such change and none while the motors merely run. When the game ends the
//! motors stop for good: a pad keeps its last report after the process is
//! gone, and title threads still running could start them again.

use std::time::Duration;

use super::PADS;

/// How often, at most, the pads are looked for again: after one stopped
/// taking reports, or after a slot changed hands.
const RESCAN: Duration = Duration::from_secs(5);

/// How a pad's motors are run: the Linux driver whose output reports it
/// takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Protocol {
    /// `hid-pl`: two zeros, the strong motor, the weak one.
    Pl,
    /// `hid-gaff`: the speeds, then a frame that applies them.
    Gaff,
    /// `hid-dr`: as `hid-gaff`, with a stop of its own.
    Dr,
    /// `hid-zpff`: 0, 2, the strong motor, the weak one.
    Zp,
    /// `hid-axff`: the strong and the weak motor by turns, over every value.
    Ax,
    /// `hid-emsff`: 1, the weak motor, the strong one.
    Ems,
    /// `hid-sjoy`: 1, the weak motor on or off, the strong one.
    Sjoy,
    /// `hid-holtekff`: an effect with one magnitude, then its start.
    Holtek,
}

impl Protocol {
    /// The maker of its pads and the Linux driver it follows.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Protocol::Pl => ("PantherLord/GreenAsia", "hid-pl"),
            Protocol::Gaff => ("GreenAsia", "hid-gaff"),
            Protocol::Dr => ("DragonRise", "hid-dr"),
            Protocol::Zp => ("Zeroplus", "hid-zpff"),
            Protocol::Ax => ("ACRUX", "hid-axff"),
            Protocol::Ems => ("EMS", "hid-emsff"),
            Protocol::Sjoy => ("SmartJoy", "hid-sjoy"),
            Protocol::Holtek => ("Holtek", "hid-holtekff"),
        }
    }
}

/// The pads whose rumble is known, by vendor and product, as Linux's drivers
/// list them. Not here: the SmartJoy adapters Linux sends no output report
/// (6666:8802, 6666:8804, 0925:8866, 0B43:0003: `HID_QUIRK_SKIP_OUTPUT_REPORTS`)
/// and DragonRise's 0079:0011, which `hid-dr` gives no rumble.
const DEVICES: [(u16, u16, Protocol); 15] = [
    (0x0810, 0x0001, Protocol::Pl),
    (0x0810, 0x0002, Protocol::Pl),
    (0x0E8F, 0x0003, Protocol::Pl),
    (0x0F30, 0x0111, Protocol::Pl),
    (0x0E8F, 0x0012, Protocol::Gaff),
    (0x0079, 0x0006, Protocol::Dr),
    (0x0C12, 0x0005, Protocol::Zp),
    (0x0C12, 0x0030, Protocol::Zp),
    (0x1A34, 0x0802, Protocol::Ax),
    (0x1A34, 0xF705, Protocol::Ax),
    (0x2006, 0x0118, Protocol::Ems),
    (0x6666, 0x8801, Protocol::Sjoy),
    (0x0925, 0x0005, Protocol::Sjoy),
    (0x0925, 0x8888, Protocol::Sjoy),
    (0x1241, 0x5015, Protocol::Holtek),
];

/// The protocol of a pad of this vendor and product, `None` for one with no
/// known rumble.
fn protocol(vendor: u16, product: u16) -> Option<Protocol> {
    DEVICES
        .iter()
        .find(|&&(v, p, _)| (v, p) == (vendor, product))
        .map(|&(_, _, protocol)| protocol)
}

/// A pad's output report, flat: the report id `id`, then `values` 8-bit
/// values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Layout {
    id: u8,
    values: usize,
    /// Whether it is `hid-pl`'s four-field layout: four value caps or more,
    /// the first a single value of the LED page's usage 0x43.
    four_field: bool,
}

/// The output report's layout from its caps: `buttons` button caps, and
/// each value cap's report id, bit size, report count, usage page and usage
/// (0 for a range of usages), in descriptor order; `length` the report's,
/// report id included. Flat or nothing: the protocols here write 8-bit
/// values one after another.
fn layout(
    buttons: usize,
    values: &[(u8, u16, u16, u16, u16)],
    length: usize,
) -> Result<Layout, String> {
    if buttons != 0 {
        return Err(format!("{buttons} output buttons"));
    }
    let Some(&(id, ..)) = values.first() else {
        return Err("no output values".into());
    };
    if let Some(&(_, bits, ..)) = values.iter().find(|&&(_, bits, ..)| bits != 8) {
        return Err(format!("a {bits}-bit output value"));
    }
    if values.iter().any(|&(other, ..)| other != id) {
        return Err("output values in several reports".into());
    }
    let count: usize = values
        .iter()
        .map(|&(_, _, count, ..)| usize::from(count))
        .sum();
    if count + 1 != length {
        return Err(format!(
            "{count} output values in a report of {length} bytes"
        ));
    }
    Ok(Layout {
        id,
        values: count,
        four_field: values.len() >= 4 && matches!(values[0], (_, _, 1, 0x08, 0x43)),
    })
}

/// A speed, 0 to `u16::MAX`, as 0 to `max`, rounded down as Linux does.
fn scale(speed: u16, max: u8) -> u8 {
    (u32::from(speed) * u32::from(max) / u32::from(u16::MAX)) as u8
}

/// How one pad's motors are run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Driver {
    protocol: Protocol,
    /// How many values its output report has.
    values: usize,
    /// The most a motor takes.
    max: u8,
}

impl Driver {
    /// The driver for a pad of this vendor and product whose output report
    /// is `layout`, else why it gets none.
    fn new(vendor: u16, product: u16, layout: &Layout) -> Result<Driver, String> {
        let Some(protocol) = protocol(vendor, product) else {
            return Err(format!("{vendor:04X}:{product:04X}, no rumble known"));
        };
        // The fewest values the protocol writes, and the most a motor takes.
        let (fewest, max) = match protocol {
            // Jess's pads in `hid-pl`'s four-field layout take a whole byte.
            Protocol::Pl if vendor == 0x0F30 && layout.four_field => (4, 0xFF),
            Protocol::Pl | Protocol::Zp => (4, 0x7F),
            Protocol::Gaff => (6, 0xFE),
            Protocol::Dr | Protocol::Ems | Protocol::Holtek => (7, 0xFF),
            Protocol::Ax if product == 0xF705 => (2, 0xFF),
            Protocol::Ax => (4, 0xFF),
            Protocol::Sjoy => (3, 0xFF),
        };
        let values = layout.values;
        let fits = match protocol {
            // `hid-holtekff` wants its seven exactly.
            Protocol::Holtek => values == fewest,
            _ => values >= fewest,
        };
        if !fits {
            let (_, linux) = protocol.names();
            return Err(format!("{values} output values, {linux} writes {fewest}"));
        }
        Ok(Driver {
            protocol,
            values,
            max,
        })
    }

    /// The frames, the report's values each (its id left out), that run the
    /// motors at `s` (the strong one: XInput's low frequency, left) and `w`
    /// (the weak one: high frequency, right); sent in order.
    fn frames(&self, s: u16, w: u16) -> Vec<Vec<u8>> {
        let (strong, weak) = (scale(s, self.max), scale(w, self.max));
        let frames = match self.protocol {
            Protocol::Pl => vec![vec![0, 0, strong, weak]],
            Protocol::Gaff => vec![
                vec![0x51, 0, weak, 0, strong, 0],
                vec![0xFA, 0xFE, 0, 0, 0, 0],
            ],
            // `hid-dr` stops with a frame of its own, when the speeds are
            // both zero before scaling.
            Protocol::Dr if s == 0 && w == 0 => vec![vec![0xF3, 0, 0, 0, 0, 0, 0]],
            Protocol::Dr => {
                // `hid-dr`: this value runs the strong motor near full.
                let weak = if weak == 0x0A { 0x0B } else { weak };
                vec![
                    vec![0x51, 0, weak, 0, strong, 0, 0],
                    vec![0xFA, 0xFE, 0, 0, 0, 0, 0],
                ]
            }
            Protocol::Zp => vec![vec![0, 0x02, strong, weak]],
            Protocol::Ax => vec![
                [strong, weak]
                    .into_iter()
                    .cycle()
                    .take(self.values)
                    .collect(),
            ],
            Protocol::Ems => vec![vec![0x01, weak, strong, 0, 0, 0, 0]],
            // The weak motor only runs or not.
            Protocol::Sjoy => vec![vec![0x01, u8::from(w != 0), strong]],
            Protocol::Holtek if s == 0 && w == 0 => vec![vec![0x06, 0, 0, 0, 0, 0, 0]],
            Protocol::Holtek => {
                let motors = 0x01 | (u8::from(s != 0) << 7) | (u8::from(w != 0) << 6);
                // One magnitude for both motors: their sum, 15 at most.
                let magnitude = ((s >> 12) + (w >> 12)).min(0x0F) as u8;
                vec![
                    vec![0x01, motors, 0xFF, 0xFF, 0x10, 0xE0, magnitude],
                    vec![0x02, 0x01, 0, 0, 0, 0, 0],
                ]
            }
        };
        frames.into_iter().map(|frame| self.fill(frame)).collect()
    }

    /// The frames that start a pad just opened, its motors stopped.
    fn start(&self) -> Vec<Vec<u8>> {
        match self.protocol {
            Protocol::Holtek => vec![self.fill(vec![0x04]), self.fill(vec![0x06])],
            _ => self.frames(0, 0),
        }
    }

    /// `frame` with zeros up to the report's values.
    fn fill(&self, mut frame: Vec<u8>) -> Vec<u8> {
        frame.resize(self.values, 0);
        frame
    }
}

/// Who has one of the title's slots.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Empty,
    /// A pad XInput lists: maybe a remapper's, which hides the pad behind it.
    XInput,
    /// The pad a HID reader of ours has, by connection id.
    Read(u64),
}

/// Who had each of the title's slots when it last asked, and the speeds it
/// gave that slot: the strong motor's (XInput's low frequency, left), then
/// the weak one's (high frequency, right).
#[derive(Clone, Copy, PartialEq, Eq)]
struct Speeds([(Slot, (u16, u16)); PADS]);

impl Speeds {
    /// Before the title asks: no slot taken, motors stopped.
    const IDLE: Self = Self([(Slot::Empty, (0, 0)); PADS]);

    /// The speeds for a pad, `id` being its connection as a generic pad
    /// (`None` while [`super::generic`] does not read it): those of the slot
    /// that reads it, else the strongest of the XInput slots', motor by
    /// motor.
    fn of(&self, id: Option<u64>) -> (u16, u16) {
        if let Some(id) = id
            && let Some(&(_, speeds)) = self.0.iter().find(|(slot, _)| *slot == Slot::Read(id))
        {
            return speeds;
        }
        self.0
            .iter()
            .filter(|(slot, _)| *slot == Slot::XInput)
            .fold((0, 0), |(s, w), &(_, (strong, weak))| {
                (s.max(strong), w.max(weak))
            })
    }
}

/// The title's latest speeds, for the worker to send.
struct Wanted {
    speeds: Speeds,
    /// Whether the worker has yet to send `speeds`.
    fresh: bool,
    /// Whether the worker is writing the speeds it took.
    sending: bool,
    /// Whether a slot changed hands since the worker last looked for pads.
    moved: bool,
    /// The game is ending: the motors stay stopped whatever is asked.
    ending: bool,
}

impl Wanted {
    /// Before the title asks: nothing to send.
    const IDLE: Self = Self {
        speeds: Speeds::IDLE,
        fresh: false,
        sending: false,
        moved: false,
        ending: false,
    };

    /// Whether speeds are still to reach the pads: not taken by the worker
    /// yet, or being written.
    fn pending(&self) -> bool {
        self.fresh || self.sending
    }

    /// Takes the speeds the title gave slot `slot`, `slots` saying who has
    /// each slot now; `true` when something changed and the worker has to
    /// wake. The title asks every frame, mostly for the same speeds.
    fn ask(&mut self, slots: &[Slot; PADS], slot: usize, speeds: (u16, u16)) -> bool {
        if self.ending {
            return false;
        }
        let mut asked = self.speeds;
        for ((had, old), &has) in asked.0.iter_mut().zip(slots) {
            // A slot that another pad has now, or none, starts stopped.
            if *had != has {
                *had = has;
                *old = (0, 0);
                self.moved = true;
            }
        }
        asked.0[slot].1 = speeds;
        self.take(asked)
    }

    /// Stops every motor, for good (the game is ending); `true` when that is
    /// new.
    fn stop(&mut self) -> bool {
        let mut asked = self.speeds;
        for (_, speeds) in &mut asked.0 {
            *speeds = (0, 0);
        }
        let new = self.take(asked);
        self.ending = true;
        new
    }

    /// Keeps `speeds` for the worker; `true` when they are new.
    fn take(&mut self, speeds: Speeds) -> bool {
        if speeds == self.speeds {
            return false;
        }
        self.speeds = speeds;
        self.fresh = true;
        true
    }
}

/// Whether the worker looks for pads again: one stopped taking reports
/// since the last look (`dropped`), or a slot changed hands since then
/// (`moved`: a pad came, beside those open, or went); and that look was
/// [`RESCAN`] ago or more.
fn rescan_due(dropped: bool, moved: bool, since: Duration) -> bool {
    (dropped || moved) && since >= RESCAN
}

/// The pad paths the worker spoke of, so that it speaks of each once while
/// it is present: a pad that opens but refuses every report is tried again
/// every [`RESCAN`] in silence.
#[derive(Default)]
struct Said {
    found: Vec<Vec<u16>>,
    troubles: Vec<Vec<u16>>,
}

impl Said {
    /// Forgets the paths that are gone, `present` being those there are.
    fn keep(&mut self, present: &[Vec<u16>]) {
        self.found.retain(|path| present.contains(path));
        self.troubles.retain(|path| present.contains(path));
    }

    /// Whether the pad at `path` is yet to be said found.
    fn first_found(&mut self, path: &[u16]) -> bool {
        first(&mut self.found, path)
    }

    /// Whether `path` is yet to be said in trouble (left alone, or no longer
    /// taking reports).
    fn first_trouble(&mut self, path: &[u16]) -> bool {
        first(&mut self.troubles, path)
    }
}

/// Whether `path` is new to `paths`, which hold it from then on.
fn first(paths: &mut Vec<Vec<u16>>, path: &[u16]) -> bool {
    if paths.iter().any(|known| known == path) {
        return false;
    }
    paths.push(path.to_vec());
    true
}

#[cfg(windows)]
pub(super) use host::{rumble, stop_rumble};

#[cfg(windows)]
mod host {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
    use std::time::Instant;

    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS, HidD_GetAttributes,
        HidP_GetCaps, HidP_GetValueCaps, HidP_Output,
    };
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, GetLastError, HANDLE};
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OVERLAPPED;
    use windows_sys::Win32::System::Threading::CreateEventW;

    use super::super::PadState;
    use super::super::generic::{Handle, Parser, connection};
    use super::super::playstation::{hid_paths, write};
    use super::{
        DEVICES, Driver, Layout, PADS, RESCAN, Said, Slot, Speeds, Wanted, layout, rescan_due,
    };

    static WANTED: Mutex<Wanted> = Mutex::new(Wanted::IDLE);
    /// Wakes the worker for new speeds.
    static ASKED: Condvar = Condvar::new();
    /// Whether the worker has a pad open.
    static OPEN: AtomicBool = AtomicBool::new(false);

    fn lock() -> MutexGuard<'static, Wanted> {
        WANTED.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `VICTORY_GENERIC_RUMBLE`: on by default; `0` leaves the pads alone.
    fn enabled() -> bool {
        static ENABLED: LazyLock<bool> =
            LazyLock::new(|| std::env::var_os("VICTORY_GENERIC_RUMBLE").is_none_or(|v| v != "0"));
        *ENABLED
    }

    /// Asks the pads to run their motors at these speeds (low frequency or
    /// left, high frequency or right), which the title gave slot `slot`;
    /// `hid` holds the pad a HID reader of ours has in each slot, by
    /// connection id, and `held` the title's pads. Returns at once, whatever
    /// thread calls it: the worker, started by the first call, sends what
    /// changes.
    pub(in super::super) fn rumble(
        hid: &[Option<u64>; PADS],
        held: &[Option<PadState>; PADS],
        slot: usize,
        low: u16,
        high: u16,
    ) {
        if !enabled() {
            return;
        }
        static STARTED: LazyLock<()> = LazyLock::new(|| {
            let started = std::thread::Builder::new()
                .name("generic rumble".into())
                .spawn(work);
            if let Err(error) = started {
                tracing::warn!(%error, "pad rumble: the worker could not start");
            }
        });
        LazyLock::force(&STARTED);
        let slots = std::array::from_fn(|i| match hid[i] {
            Some(id) => Slot::Read(id),
            None if held[i].is_some() => Slot::XInput,
            None => Slot::Empty,
        });
        if lock().ask(&slots, slot, (low, high)) {
            ASKED.notify_one();
        }
    }

    /// Stops the pads' motors for good: the game is ending, a pad keeps its
    /// last report after the process is gone, and title threads still
    /// running could start them again. `true` while that, or a write before
    /// it, is still to reach an open pad; the worker sends it within a few
    /// milliseconds.
    pub(in super::super) fn stop_rumble() -> bool {
        let mut wanted = lock();
        if wanted.stop() {
            ASKED.notify_one();
        }
        wanted.pending() && OPEN.load(Ordering::Relaxed)
    }

    struct Pad {
        path: Vec<u16>,
        /// Its vendor, product and protocol, for the log.
        name: String,
        /// Open for overlapped writes.
        handle: Handle,
        /// The writes' manual-reset event, closed with the pad.
        event: HANDLE,
        /// The report id its output report starts with.
        id: u8,
        driver: Driver,
        /// The frames it took last; `None` until it is started.
        sent: Option<Vec<Vec<u8>>>,
    }

    impl Pad {
        /// Whether the device still answers through this handle: it does not
        /// once it went away, even when it is back under the same path.
        fn answers(&self) -> bool {
            let mut attributes = HIDD_ATTRIBUTES {
                Size: size_of::<HIDD_ATTRIBUTES>() as u32,
                ..Default::default()
            };
            // SAFETY: an open device and room for its attributes.
            unsafe { HidD_GetAttributes(self.handle.0, &mut attributes) }
        }

        /// Sends the frames for these speeds (strong, weak) unless the pad has
        /// them already, after the ones that start it when it is new; `false`
        /// when the pad does not take one (unplugged, say).
        fn run(&mut self, (s, w): (u16, u16)) -> bool {
            if self.sent.is_none() {
                let start = self.driver.start();
                if !self.send(&start) {
                    return false;
                }
                self.sent = Some(start);
            }
            let frames = self.driver.frames(s, w);
            if self.sent.as_ref() != Some(&frames) {
                if !self.send(&frames) {
                    return false;
                }
                self.sent = Some(frames);
            }
            true
        }

        /// Writes `frames` in order, each after the report id, as Linux
        /// does: over the interrupt OUT endpoint when the pad has one, else
        /// the control pipe, each with a time limit; `false` when one did
        /// not go out.
        fn send(&self, frames: &[Vec<u8>]) -> bool {
            frames.iter().all(|frame| {
                let report: Vec<u8> = std::iter::once(self.id)
                    .chain(frame.iter().copied())
                    .collect();
                write(self.handle.0, self.event, &report)
            })
        }
    }

    impl Drop for Pad {
        fn drop(&mut self) {
            // SAFETY: ours, and no write uses it any more.
            unsafe { CloseHandle(self.event) };
        }
    }

    /// The worker: owns the pads, sends each the frames it is to have, and
    /// looks for them again while one may be missing.
    fn work() {
        let mut pads = Vec::new();
        let mut said = Said::default();
        scan(&mut pads, &mut said);
        if pads.is_empty() {
            tracing::debug!("pad rumble: no pad with a known rumble");
        }
        let mut scanned = Instant::now();
        OPEN.store(!pads.is_empty(), Ordering::Relaxed);
        // The new pads' start, as Linux's drivers send it.
        lock().sending = true;
        let mut dropped = !deliver(&mut pads, &Speeds::IDLE, &mut said);
        lock().sending = false;
        loop {
            OPEN.store(!pads.is_empty(), Ordering::Relaxed);
            let (speeds, moved) = {
                let asked = lock();
                // After a pad stopped taking reports, a wait of [`RESCAN`] at
                // most: the look for it below then sends it what it lacks, a
                // stop too.
                let mut wanted = if dropped {
                    ASKED
                        .wait_timeout_while(asked, RESCAN, |wanted| !wanted.fresh)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                } else {
                    ASKED
                        .wait_while(asked, |wanted| !wanted.fresh)
                        .unwrap_or_else(PoisonError::into_inner)
                };
                wanted.fresh = false;
                wanted.sending = true;
                (wanted.speeds, wanted.moved)
            };
            dropped |= !deliver(&mut pads, &speeds, &mut said);
            lock().sending = false;
            if rescan_due(dropped, moved, scanned.elapsed()) {
                scan(&mut pads, &mut said);
                scanned = Instant::now();
                OPEN.store(!pads.is_empty(), Ordering::Relaxed);
                // The speeds asked during the look: a pad found after the
                // game's end starts stopped.
                let speeds = {
                    let mut wanted = lock();
                    wanted.sending = true;
                    wanted.speeds
                };
                dropped = !deliver(&mut pads, &speeds, &mut said);
                lock().sending = false;
            }
        }
    }

    /// Sends each pad its frames and closes the ones that do not take them;
    /// `false` when there were any.
    fn deliver(pads: &mut Vec<Pad>, speeds: &Speeds, said: &mut Said) -> bool {
        let before = pads.len();
        pads.retain_mut(|pad| {
            if pad.run(speeds.of(connection(&pad.path))) {
                return true;
            }
            if said.first_trouble(&pad.path) {
                tracing::info!("pad rumble: {} stopped taking reports", pad.name);
            }
            false
        });
        pads.len() == before
    }

    /// Closes the pads that went away and opens the ones with a known rumble
    /// present that are not open yet.
    fn scan(pads: &mut Vec<Pad>, said: &mut Said) {
        // The slots' changes so far are looked at now.
        lock().moved = false;
        let paths = hid_paths();
        // An empty list is a failed look, not every device gone.
        if paths.is_empty() {
            return;
        }
        said.keep(&paths);
        // A pad that went away, even one back under the same path, has a
        // handle that answers no more: closed, to be opened again below.
        pads.retain(|pad| paths.contains(&pad.path) && pad.answers());
        // Cheap filter before opening anything: a USB device's path names
        // its vendor and product.
        let known: Vec<String> = DEVICES
            .iter()
            .map(|(vendor, product, _)| format!("vid_{vendor:04x}&pid_{product:04x}"))
            .collect();
        for path in paths {
            let lower = String::from_utf16_lossy(&path).to_ascii_lowercase();
            if !known.iter().any(|ids| lower.contains(ids.as_str()))
                || pads.iter().any(|pad| pad.path == path)
            {
                continue;
            }
            match open(&path) {
                Ok(pad) => {
                    if said.first_found(&path) {
                        tracing::info!(path = %lower, "pad rumble: {} found", pad.name);
                    }
                    pads.push(pad);
                }
                Err(Refused::Open(error)) => {
                    if said.first_trouble(&path) {
                        tracing::warn!(
                            path = %lower,
                            error,
                            "pad rumble: a listed pad does not open for writing"
                        );
                    }
                }
                Err(Refused::Report(why)) => {
                    if said.first_trouble(&path) {
                        tracing::info!(path = %lower, %why, "pad rumble: a listed pad left alone");
                    }
                }
            }
        }
    }

    /// Why a listed pad is left alone.
    enum Refused {
        /// It cannot be opened for writing: the error.
        Open(u32),
        /// Its output report is not the one its protocol writes, or it does
        /// not say: why.
        Report(String),
    }

    /// The pad at `path`, open for writing with its driver, else why not.
    fn open(path: &[u16]) -> Result<Pad, Refused> {
        let Some(handle) = Handle::open(path, GENERIC_WRITE, FILE_FLAG_OVERLAPPED) else {
            // SAFETY: plain query.
            return Err(Refused::Open(unsafe { GetLastError() }));
        };
        let mut attributes = HIDD_ATTRIBUTES {
            Size: size_of::<HIDD_ATTRIBUTES>() as u32,
            ..Default::default()
        };
        // SAFETY: an open device and room for its attributes.
        if !unsafe { HidD_GetAttributes(handle.0, &mut attributes) } {
            return Err(Refused::Report("no attributes".into()));
        }
        let (vendor, product) = (attributes.VendorID, attributes.ProductID);
        let parser =
            Parser::of(&handle).ok_or_else(|| Refused::Report("no report descriptor".into()))?;
        let layout = output(&parser).map_err(Refused::Report)?;
        let driver = Driver::new(vendor, product, &layout).map_err(Refused::Report)?;
        // SAFETY: an unnamed manual-reset event; no security attributes.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            // SAFETY: plain query.
            return Err(Refused::Open(unsafe { GetLastError() }));
        }
        let (maker, linux) = driver.protocol.names();
        Ok(Pad {
            path: path.to_vec(),
            name: format!("{vendor:04X}:{product:04X} ({maker}, after {linux})"),
            handle,
            event,
            id: layout.id,
            driver,
            sent: None,
        })
    }

    /// The layout of the output report the parser data describe.
    fn output(parser: &Parser) -> Result<Layout, String> {
        let mut caps = HIDP_CAPS::default();
        // SAFETY: this device's parser data.
        if unsafe { HidP_GetCaps(parser.0, &mut caps) } != HIDP_STATUS_SUCCESS {
            return Err("no caps".into());
        }
        let mut count = caps.NumberOutputValueCaps;
        let mut values = vec![HIDP_VALUE_CAPS::default(); usize::from(count)];
        if count > 0 {
            // SAFETY: room for `count` caps; this device's parser data.
            let status = unsafe {
                HidP_GetValueCaps(HidP_Output, values.as_mut_ptr(), &mut count, parser.0)
            };
            if status != HIDP_STATUS_SUCCESS {
                return Err("no output value caps".into());
            }
        }
        values.truncate(usize::from(count));
        let values: Vec<(u8, u16, u16, u16, u16)> = values
            .iter()
            .map(|cap| {
                let usage = if cap.IsRange {
                    0
                } else {
                    // SAFETY: `IsRange` says the union holds a single usage.
                    unsafe { cap.Anonymous.NotRange.Usage }
                };
                (
                    cap.ReportID,
                    cap.BitSize,
                    cap.ReportCount,
                    cap.UsagePage,
                    usage,
                )
            })
            .collect();
        layout(
            usize::from(caps.NumberOutputButtonCaps),
            &values,
            usize::from(caps.OutputReportByteLength),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::generic::ID;
    use super::*;

    const FULL: u16 = u16::MAX;
    const HALF: u16 = 0x8000;
    const QUARTER: u16 = 0x4000;

    /// The driver for `vendor`:`product` with a flat report of `values`.
    fn driver(vendor: u16, product: u16, values: usize) -> Driver {
        let layout = Layout {
            id: 0,
            values,
            four_field: false,
        };
        Driver::new(vendor, product, &layout).unwrap()
    }

    #[test]
    fn pl_puts_the_strong_then_the_weak_motor_after_two_zeros() {
        let pad = driver(0x0E8F, 0x0003, 4);
        assert_eq!(pad.start(), [[0, 0, 0, 0]]);
        assert_eq!(pad.frames(0, 0), [[0, 0, 0, 0]]);
        assert_eq!(pad.frames(FULL, 0), [[0, 0, 0x7F, 0]]);
        assert_eq!(pad.frames(0, FULL), [[0, 0, 0, 0x7F]]);
        assert_eq!(pad.frames(HALF, QUARTER), [[0, 0, 63, 31]]);
        // A longer report: zeros after.
        let pad = driver(0x0E8F, 0x0003, 6);
        assert_eq!(pad.frames(FULL, FULL), [[0, 0, 0x7F, 0x7F, 0, 0]]);
    }

    #[test]
    fn gaff_sends_the_speeds_then_a_frame_that_applies_them() {
        let pad = driver(0x0E8F, 0x0012, 6);
        let apply = [0xFA, 0xFE, 0, 0, 0, 0];
        assert_eq!(pad.start(), [[0x51, 0, 0, 0, 0, 0], apply]);
        assert_eq!(pad.frames(0, 0), [[0x51, 0, 0, 0, 0, 0], apply]);
        assert_eq!(pad.frames(FULL, 0), [[0x51, 0, 0, 0, 0xFE, 0], apply]);
        assert_eq!(pad.frames(0, FULL), [[0x51, 0, 0xFE, 0, 0, 0], apply]);
        assert_eq!(pad.frames(HALF, QUARTER), [[0x51, 0, 63, 0, 127, 0], apply]);
    }

    #[test]
    fn dr_stops_with_a_frame_of_its_own_and_steps_over_0x0a() {
        let pad = driver(0x0079, 0x0006, 7);
        let stop = [0xF3, 0, 0, 0, 0, 0, 0];
        let apply = [0xFA, 0xFE, 0, 0, 0, 0, 0];
        assert_eq!(pad.start(), [stop]);
        assert_eq!(pad.frames(0, 0), [stop]);
        assert_eq!(pad.frames(FULL, 0), [[0x51, 0, 0, 0, 0xFF, 0, 0], apply]);
        assert_eq!(pad.frames(0, FULL), [[0x51, 0, 0xFF, 0, 0, 0, 0], apply]);
        assert_eq!(
            pad.frames(HALF, QUARTER),
            [[0x51, 0, 63, 0, 127, 0, 0], apply]
        );
        // 2570 scales to 0x0A, which runs the strong motor near full.
        assert_eq!(pad.frames(0, 2570), [[0x51, 0, 0x0B, 0, 0, 0, 0], apply]);
        // Not a stop: the speeds are not both zero before scaling.
        assert_eq!(pad.frames(1, 0), [[0x51, 0, 0, 0, 0, 0, 0], apply]);
    }

    #[test]
    fn zp_puts_a_two_before_the_motors() {
        let pad = driver(0x0C12, 0x0005, 4);
        assert_eq!(pad.start(), [[0, 0x02, 0, 0]]);
        assert_eq!(pad.frames(0, 0), [[0, 0x02, 0, 0]]);
        assert_eq!(pad.frames(FULL, 0), [[0, 0x02, 0x7F, 0]]);
        assert_eq!(pad.frames(0, FULL), [[0, 0x02, 0, 0x7F]]);
        assert_eq!(pad.frames(HALF, QUARTER), [[0, 0x02, 63, 31]]);
    }

    #[test]
    fn ax_fills_every_value_with_the_motors_by_turns() {
        let pad = driver(0x1A34, 0x0802, 4);
        assert_eq!(pad.start(), [[0, 0, 0, 0]]);
        assert_eq!(pad.frames(0, 0), [[0, 0, 0, 0]]);
        assert_eq!(pad.frames(FULL, 0), [[0xFF, 0, 0xFF, 0]]);
        assert_eq!(pad.frames(0, FULL), [[0, 0xFF, 0, 0xFF]]);
        assert_eq!(pad.frames(HALF, QUARTER), [[127, 63, 127, 63]]);
        let pad = driver(0x1A34, 0x0802, 5);
        assert_eq!(pad.frames(FULL, QUARTER), [[0xFF, 63, 0xFF, 63, 0xFF]]);
        let pad = driver(0x1A34, 0xF705, 2);
        assert_eq!(pad.frames(FULL, QUARTER), [[0xFF, 63]]);
    }

    #[test]
    fn ems_puts_the_weak_motor_before_the_strong_one() {
        let pad = driver(0x2006, 0x0118, 7);
        assert_eq!(pad.start(), [[0x01, 0, 0, 0, 0, 0, 0]]);
        assert_eq!(pad.frames(0, 0), [[0x01, 0, 0, 0, 0, 0, 0]]);
        assert_eq!(pad.frames(FULL, 0), [[0x01, 0, 0xFF, 0, 0, 0, 0]]);
        assert_eq!(pad.frames(0, FULL), [[0x01, 0xFF, 0, 0, 0, 0, 0]]);
        assert_eq!(pad.frames(HALF, QUARTER), [[0x01, 63, 127, 0, 0, 0, 0]]);
    }

    #[test]
    fn sjoy_runs_the_weak_motor_on_or_off() {
        let pad = driver(0x6666, 0x8801, 3);
        assert_eq!(pad.start(), [[0x01, 0, 0]]);
        assert_eq!(pad.frames(0, 0), [[0x01, 0, 0]]);
        assert_eq!(pad.frames(FULL, 0), [[0x01, 0, 0xFF]]);
        assert_eq!(pad.frames(0, FULL), [[0x01, 1, 0]]);
        assert_eq!(pad.frames(0, 1), [[0x01, 1, 0]]);
        assert_eq!(pad.frames(HALF, QUARTER), [[0x01, 1, 127]]);
    }

    #[test]
    fn holtek_sums_the_motors_into_one_magnitude_of_15_at_most() {
        let pad = driver(0x1241, 0x5015, 7);
        let start = [0x02, 0x01, 0, 0, 0, 0, 0];
        let effect = |motors, magnitude| [0x01, motors, 0xFF, 0xFF, 0x10, 0xE0, magnitude];
        assert_eq!(
            pad.start(),
            [[0x04, 0, 0, 0, 0, 0, 0], [0x06, 0, 0, 0, 0, 0, 0]]
        );
        assert_eq!(pad.frames(0, 0), [[0x06, 0, 0, 0, 0, 0, 0]]);
        assert_eq!(pad.frames(FULL, 0), [effect(0x81, 15), start]);
        assert_eq!(pad.frames(0, FULL), [effect(0x41, 15), start]);
        assert_eq!(pad.frames(HALF, QUARTER), [effect(0xC1, 8 + 4), start]);
        assert_eq!(pad.frames(FULL, FULL), [effect(0xC1, 15), start]);
        // Running, below the first step of the magnitude.
        assert_eq!(pad.frames(0x0FFF, 0), [effect(0x81, 0), start]);
    }

    #[test]
    fn a_pad_needs_the_values_its_protocol_writes() {
        let flat = |values: usize, four_field: bool| Layout {
            id: 0,
            values,
            four_field,
        };
        assert!(Driver::new(0x0079, 0x0006, &flat(6, false)).is_err());
        assert!(Driver::new(0x1241, 0x5015, &flat(8, false)).is_err());
        assert!(Driver::new(0x1A34, 0x0802, &flat(3, false)).is_err());
        assert!(Driver::new(0x1A34, 0xF705, &flat(1, false)).is_err());
        assert!(Driver::new(0x0079, 0x0011, &flat(7, false)).is_err());
        // Jess's pads in the four-field layout take a whole byte; the other
        // `hid-pl` pads 0x7F.
        let max = |vendor, product, four_field| {
            Driver::new(vendor, product, &flat(4, four_field))
                .unwrap()
                .max
        };
        assert_eq!(max(0x0F30, 0x0111, true), 0xFF);
        assert_eq!(max(0x0F30, 0x0111, false), 0x7F);
        assert_eq!(max(0x0E8F, 0x0003, true), 0x7F);
    }

    #[test]
    fn the_output_report_must_be_flat_8_bit_values() {
        // GreenAsia 0E8F:0003: one cap of four values, vendor page usage 2.
        assert_eq!(
            layout(0, &[(0, 8, 4, 0xFF00, 2)], 5),
            Ok(Layout {
                id: 0,
                values: 4,
                four_field: false
            })
        );
        // `hid-pl`'s four-field layout: LED usage 0x43 first, one value each.
        let led = [
            (2, 8, 1, 0x08, 0x43),
            (2, 8, 1, 0x08, 0x44),
            (2, 8, 1, 0xFF00, 1),
            (2, 8, 1, 0xFF00, 2),
        ];
        assert_eq!(
            layout(0, &led, 5),
            Ok(Layout {
                id: 2,
                values: 4,
                four_field: true
            })
        );
        // Not it: three caps, or two values in the first.
        assert!(!layout(0, &led[1..], 4).unwrap().four_field);
        let two = [
            (0, 8, 2, 0x08, 0x43),
            (0, 8, 1, 0, 0),
            (0, 8, 1, 0, 0),
            (0, 8, 1, 0, 0),
        ];
        assert!(!layout(0, &two, 6).unwrap().four_field);
        // Buttons, values of other sizes, several reports, values that do
        // not fill the report.
        assert!(layout(1, &[(0, 8, 4, 0xFF00, 2)], 5).is_err());
        assert!(layout(0, &[(0, 8, 3, 0xFF00, 2), (0, 16, 1, 0xFF00, 3)], 5).is_err());
        assert!(layout(0, &[(1, 8, 2, 0xFF00, 2), (2, 8, 2, 0xFF00, 2)], 5).is_err());
        assert!(layout(0, &[(0, 8, 4, 0xFF00, 2)], 9).is_err());
        assert!(layout(0, &[], 1).is_err());
    }

    #[test]
    fn pads_linux_writes_no_rumble_to_are_not_listed() {
        for (vendor, product) in [
            (0x6666, 0x8802),
            (0x6666, 0x8804),
            (0x0925, 0x8866),
            (0x0B43, 0x0003),
            (0x0079, 0x0011),
        ] {
            assert_eq!(protocol(vendor, product), None);
        }
        assert_eq!(protocol(0x0E8F, 0x0003), Some(Protocol::Pl));
        assert_eq!(protocol(0x0E8F, 0x0012), Some(Protocol::Gaff));
        assert_eq!(protocol(0x0079, 0x0006), Some(Protocol::Dr));
        for (i, &(vendor, product, _)) in DEVICES.iter().enumerate() {
            assert!(
                DEVICES[i + 1..]
                    .iter()
                    .all(|&(v, p, _)| (v, p) != (vendor, product))
            );
        }
    }

    #[test]
    fn only_new_speeds_wake_the_worker() {
        let slots = [Slot::XInput, Slot::Empty, Slot::Empty, Slot::Empty];
        let mut wanted = Wanted::IDLE;
        // A pad in slot 0 now.
        assert!(wanted.ask(&slots, 0, (0, 0)));
        wanted.fresh = false;
        // Stopped already: nothing to send.
        assert!(!wanted.ask(&slots, 0, (0, 0)));
        assert!(!wanted.fresh);
        assert!(wanted.ask(&slots, 0, (FULL, 0)));
        assert!(wanted.fresh);
        // The same speeds the next frame.
        wanted.fresh = false;
        assert!(!wanted.ask(&slots, 0, (FULL, 0)));
        assert!(!wanted.fresh);
        assert!(wanted.ask(&slots, 0, (0, 0)));
        assert!(wanted.fresh);
    }

    #[test]
    fn a_pad_gets_the_slot_that_reads_it_else_the_strongest_xinput_slot() {
        let (pad, other) = (ID | 7, ID | 8);
        let mut wanted = Wanted::IDLE;
        // Two XInput slots (a remapper's pads, say): one slot's speeds do not
        // undo the other's.
        let xinput = [Slot::XInput, Slot::XInput, Slot::Empty, Slot::Empty];
        wanted.ask(&xinput, 0, (FULL, 0));
        wanted.ask(&xinput, 1, (HALF, QUARTER));
        assert_eq!(wanted.speeds.of(None), (FULL, QUARTER));
        // Read by `generic`, but in none of the title's slots: the same.
        assert_eq!(wanted.speeds.of(Some(pad)), (FULL, QUARTER));
        // Once a slot reads it, that slot's alone, from stopped.
        let read = [
            Slot::XInput,
            Slot::XInput,
            Slot::Read(pad),
            Slot::Read(other),
        ];
        wanted.ask(&read, 0, (FULL, 0));
        assert_eq!(wanted.speeds.of(Some(pad)), (0, 0));
        wanted.ask(&read, 2, (0, FULL));
        wanted.ask(&read, 3, (FULL, FULL));
        assert_eq!(wanted.speeds.of(Some(pad)), (0, FULL));
        assert_eq!(wanted.speeds.of(Some(other)), (FULL, FULL));
        assert_eq!(wanted.speeds.of(None), (FULL, QUARTER));
        // An XInput slot that empties counts no more.
        let gone = [
            Slot::XInput,
            Slot::Empty,
            Slot::Read(pad),
            Slot::Read(other),
        ];
        wanted.ask(&gone, 0, (FULL, 0));
        assert_eq!(wanted.speeds.of(None), (FULL, 0));
        assert_eq!(wanted.speeds.of(Some(pad)), (0, FULL));
    }

    #[test]
    fn once_the_game_ends_the_motors_stay_stopped() {
        let slots = [Slot::XInput, Slot::Read(ID | 1), Slot::Empty, Slot::Empty];
        let mut wanted = Wanted::IDLE;
        wanted.ask(&slots, 0, (FULL, FULL));
        wanted.ask(&slots, 1, (FULL, 0));
        wanted.fresh = false;
        assert!(wanted.stop());
        assert!(wanted.fresh);
        assert_eq!(wanted.speeds.of(None), (0, 0));
        assert_eq!(wanted.speeds.of(Some(ID | 1)), (0, 0));
        // A title thread still running asks again: too late.
        wanted.fresh = false;
        assert!(!wanted.ask(&slots, 0, (FULL, 0)));
        assert!(!wanted.ask(&slots, 1, (FULL, 0)));
        assert!(!wanted.fresh);
        assert_eq!(wanted.speeds.of(None), (0, 0));
        assert_eq!(wanted.speeds.of(Some(ID | 1)), (0, 0));
        // Stopped already.
        assert!(!wanted.stop());
    }

    #[test]
    fn a_stop_is_pending_while_the_worker_still_writes() {
        let mut wanted = Wanted::IDLE;
        assert!(!wanted.pending());
        // The speeds zero already, the worker still writing them.
        wanted.sending = true;
        assert!(!wanted.stop());
        assert!(!wanted.fresh);
        assert!(wanted.pending());
        // Written.
        wanted.sending = false;
        assert!(!wanted.pending());
    }

    #[test]
    fn looks_for_pads_again_after_a_change_and_at_most_every_five_seconds() {
        let soon = RESCAN - Duration::from_millis(1);
        assert!(!rescan_due(false, false, RESCAN * 10));
        // A slot changed hands: a pad may have come, beside those open.
        assert!(rescan_due(false, true, RESCAN * 10));
        assert!(!rescan_due(false, true, soon));
        assert!(rescan_due(false, true, RESCAN));
        // One stopped taking reports: for a stop too.
        assert!(!rescan_due(true, false, soon));
        assert!(rescan_due(true, false, RESCAN));
    }

    #[test]
    fn only_a_slot_changing_hands_calls_for_a_look() {
        let mut wanted = Wanted::IDLE;
        let empty = [Slot::Empty; PADS];
        let xinput = [Slot::XInput, Slot::Empty, Slot::Empty, Slot::Empty];
        // Speeds alone, however strong: no look.
        wanted.ask(&empty, 0, (FULL, FULL));
        assert!(!wanted.moved);
        // A pad came.
        wanted.ask(&xinput, 0, (FULL, 0));
        assert!(wanted.moved);
        // Looked for: the same pads, new speeds.
        wanted.moved = false;
        wanted.ask(&xinput, 0, (0, FULL));
        assert!(!wanted.moved);
        // The pad went.
        wanted.ask(&empty, 0, (0, 0));
        assert!(wanted.moved);
    }

    #[test]
    fn speaks_of_each_path_once_while_it_is_present() {
        let (pad, other) = (vec![1u16, 2], vec![3u16]);
        let mut said = Said::default();
        assert!(said.first_found(&pad));
        assert!(!said.first_found(&pad));
        assert!(said.first_trouble(&pad));
        assert!(!said.first_trouble(&pad));
        assert!(said.first_trouble(&other));
        // Unplugged, then back.
        said.keep(std::slice::from_ref(&other));
        assert!(said.first_found(&pad));
        assert!(said.first_trouble(&pad));
        assert!(!said.first_trouble(&other));
    }
}
