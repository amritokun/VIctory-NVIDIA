//! One tracing setup for every binary.
//!
//! Filter with `VICTORY_LOG` (falls back to `RUST_LOG`), e.g.
//! `VICTORY_LOG=victory_loader=trace,info`. Debug and trace output exist
//! only in builds with the `diagnostics` feature; a plain release build
//! logs info and above whatever the filter asks for.
//!
//! `VICTORY_LOG_FILE=<path>`: every line is added to that file too, without
//! colours (`victory play` names one for each start).
//!
//! Lines are written by a thread of their own: the thread that logs only
//! hands its formatted line over. Written where they were logged, every line
//! was a write to the console's pipe on that thread, which a launcher that
//! reads the pipe line by line (`play-foxhound.ps1`) held up when it fell
//! behind: the submitting thread and the title's threads stood in a log
//! call, and the frames' statistics, some eighty lines every five seconds,
//! were a hitch of 30-40 ms in every five-second window (RTX 5060 Laptop,
//! Ryzen 7 H 260). A line that finds the queue full is dropped and counted,
//! never waited for. `VICTORY_LOG_SYNC=1`: written where they are logged,
//! as before.
//!
//! [`flush`] waits for the lines handed over so far. A run that ends on a
//! crash or a host GPU failure (`TerminateProcess`) otherwise loses what was
//! still queued: the log of the crashed run of 2026-11-29 (RTX 5070, pid
//! 6328) stopped at 14:39:42.53Z, while the process lived some three seconds
//! longer, and the lines that led to the failure were the ones missing.

use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// The most verbose level this build can log.
const CAP: LevelFilter = if cfg!(feature = "diagnostics") {
    LevelFilter::TRACE
} else {
    LevelFilter::INFO
};

/// Lines waiting for the writing thread at most.
const QUEUE: usize = 16_384;

/// Lines dropped because the queue was full, since the last time that was said.
static DROPPED: AtomicU64 = AtomicU64::new(0);

/// Lines handed to the writing thread, and lines it has written (or found it
/// had nowhere to write), since the start: [`flush`] waits for the second to
/// reach the first.
static SENT: AtomicU64 = AtomicU64::new(0);
static WRITTEN: AtomicU64 = AtomicU64::new(0);

/// The log file of this run, when there is one (`VICTORY_LOG_FILE`).
static FILE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// The file this run logs to, if any: named in crash records, so a crash can
/// be matched to its log.
pub fn file() -> Option<&'static std::path::Path> {
    FILE.get().map(std::path::PathBuf::as_path)
}

/// Waits until the writing thread has written every line handed to it so
/// far, for `limit` at most; true when it did. Lines written where they are
/// logged (`VICTORY_LOG_SYNC=1`, or no writing thread) are written already.
///
/// For the paths that end the process: they call this before
/// `TerminateProcess` or `abort`, which would leave the queued lines
/// unwritten. Bounded, since the writing thread itself may be what faulted,
/// or be stopped behind a lock a crashed thread held.
pub fn flush(limit: std::time::Duration) -> bool {
    let target = SENT.load(Ordering::Acquire);
    let start = std::time::Instant::now();
    loop {
        if WRITTEN.load(Ordering::Acquire) >= target {
            return true;
        }
        if start.elapsed() >= limit || std::thread::current().name() == Some("victory-log") {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// Where a line goes.
#[derive(Clone, Copy)]
enum To {
    Console,
    File,
}

/// A formatted line on its way to the writing thread: sent when the layer is
/// done writing it (dropped).
struct Line {
    to: To,
    bytes: Vec<u8>,
    queue: SyncSender<(To, Vec<u8>)>,
}

impl Write for Line {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.bytes);
        // Counted before it is sent, so the writing thread never counts a
        // line [`flush`] has not seen handed over.
        SENT.fetch_add(1, Ordering::AcqRel);
        if let Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) = self.queue.try_send((self.to, bytes)) {
            DROPPED.fetch_add(1, Ordering::Relaxed);
            WRITTEN.fetch_add(1, Ordering::AcqRel);
        }
    }
}

/// Makes a [`Line`] for each event, for one destination.
struct Queued {
    to: To,
    queue: SyncSender<(To, Vec<u8>)>,
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Queued {
    type Writer = Line;
    fn make_writer(&'a self) -> Line {
        Line { to: self.to, bytes: Vec::with_capacity(256), queue: self.queue.clone() }
    }
}

/// The writing thread: lines in the order they were handed over, to the
/// console and the file; a note of lines dropped, when there were some.
fn write_lines(lines: Receiver<(To, Vec<u8>)>, mut file: Option<std::fs::File>) {
    let mut console = std::io::stderr();
    while let Ok((to, bytes)) = lines.recv() {
        match to {
            To::Console => {
                let _ = console.write_all(&bytes);
            }
            To::File => {
                if let Some(file) = file.as_mut() {
                    let _ = file.write_all(&bytes);
                }
            }
        }
        let dropped = DROPPED.swap(0, Ordering::Relaxed);
        if dropped > 0 {
            let note = format!("[log] {dropped} lines dropped: the writing thread fell behind\n");
            let _ = console.write_all(note.as_bytes());
            if let Some(file) = file.as_mut() {
                let _ = file.write_all(note.as_bytes());
            }
        }
        // After the write (the file is not buffered: the line is the
        // system's once `write_all` returns).
        WRITTEN.fetch_add(1, Ordering::AcqRel);
    }
}

pub fn init(default_level: &str) {
    let filter = std::env::var("VICTORY_LOG")
        .or_else(|_| std::env::var("RUST_LOG"))
        .ok()
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| EnvFilter::new(default_level));
    // (Opened again right after it was made: a virus scanner may hold a new
    // file for a moment, so a refusal is tried again a few times.)
    let open = |path: &std::ffi::OsString| {
        let mut tries = 0;
        loop {
            match std::fs::OpenOptions::new().create(true).append(true).open(path) {
                Ok(file) => return Some(file),
                Err(_) if tries < 20 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => {
                    eprintln!("VICTORY_LOG_FILE: no log file ({e}); this run logs to this window only");
                    return None;
                }
            }
        }
    };
    let file = std::env::var_os("VICTORY_LOG_FILE").filter(|path| !path.is_empty()).and_then(|path| {
        let file = open(&path);
        if file.is_some() {
            let _ = FILE.set(std::path::PathBuf::from(&path));
        }
        file
    });
    let sync = std::env::var_os("VICTORY_LOG_SYNC").is_some_and(|v| v == "1");
    if !sync {
        let (queue, lines) = std::sync::mpsc::sync_channel::<(To, Vec<u8>)>(QUEUE);
        let has_file = file.is_some();
        let writer_file = file;
        let started = std::thread::Builder::new()
            .name("victory-log".to_owned())
            .spawn(move || write_lines(lines, writer_file))
            .is_ok();
        if started {
            let file_layer = has_file.then(|| {
                tracing_subscriber::fmt::layer()
                    .with_target(true)
                    .with_ansi(false)
                    .with_writer(Queued { to: To::File, queue: queue.clone() })
            });
            let _ = tracing_subscriber::registry()
                .with(CAP)
                .with(filter)
                .with(tracing_subscriber::fmt::layer().with_target(true).with_writer(Queued { to: To::Console, queue }))
                .with(file_layer)
                .try_init();
            return;
        }
        // No thread for the lines: written where they are logged after all
        // (the file was handed to the thread that did not start).
        let file = std::env::var_os("VICTORY_LOG_FILE").filter(|path| !path.is_empty()).and_then(|path| open(&path));
        init_sync(filter, file);
        return;
    }
    init_sync(filter, file);
}

/// Lines written where they are logged (`VICTORY_LOG_SYNC=1`), as before.
fn init_sync(filter: EnvFilter, file: Option<std::fs::File>) {
    let file = file.map(|file| {
        tracing_subscriber::fmt::layer()
            .with_target(true)
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
    });
    let _ = tracing_subscriber::registry()
        .with(CAP)
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_target(true).with_writer(std::io::stderr))
        .with(file)
        .try_init();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn flush_waits_for_the_lines_handed_over() {
        let (queue, lines) = std::sync::mpsc::sync_channel(QUEUE);
        let (go, wait) = std::sync::mpsc::channel::<()>();
        // A writing thread that has not caught up yet.
        let writer = std::thread::spawn(move || {
            let _ = wait.recv();
            write_lines(lines, None);
        });
        drop(Line { to: To::File, bytes: b"a line\n".to_vec(), queue: queue.clone() });
        assert!(!flush(Duration::from_millis(20)), "the line is still queued");
        go.send(()).unwrap();
        assert!(flush(Duration::from_secs(30)), "the line was written");
        drop(queue);
        writer.join().unwrap();
    }
}
