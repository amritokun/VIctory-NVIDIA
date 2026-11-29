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
//! The console and log file each have a writing thread and a bounded queue.
//! A blocked console cannot hold up the file, and the thread that logs only
//! hands its formatted line over. Written where they were logged, every line
//! was a write to the console's pipe on that thread, which a launcher that
//! reads the pipe line by line (`play-foxhound.ps1`) held up when it fell
//! behind: the submitting thread and the title's threads stood in a log
//! call, and the frames' statistics, some eighty lines every five seconds,
//! were a hitch of 30-40 ms in every five-second window (RTX 5060 Laptop,
//! Ryzen 7 H 260). A line that finds the queue full is dropped and counted,
//! never waited for. `VICTORY_LOG_SYNC=1`: written where they are logged,
//! as before.

use std::io::Write;
use std::sync::Arc;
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

/// Lines waiting for each writing thread at most.
const QUEUE: usize = 16_384;

/// A formatted line on its way to the writing thread: sent when the layer is
/// done writing it (dropped).
struct Line<'a> {
    bytes: Vec<u8>,
    output: &'a Queued,
}

impl Write for Line<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for Line<'_> {
    fn drop(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.bytes);
        if let Err(TrySendError::Full(_)) = self.output.queue.try_send(bytes) {
            self.output.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Makes a [`Line`] for each event, for one destination.
struct Queued {
    queue: SyncSender<Vec<u8>>,
    dropped: Arc<AtomicU64>,
}

impl Queued {
    fn spawn(name: &str, writer: impl Write + Send + 'static) -> std::io::Result<Self> {
        let (queue, lines) = std::sync::mpsc::sync_channel(QUEUE);
        let dropped = Arc::new(AtomicU64::new(0));
        let worker_dropped = Arc::clone(&dropped);
        std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || write_lines(lines, writer, &worker_dropped))?;
        Ok(Self { queue, dropped })
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Queued {
    type Writer = Line<'a>;
    fn make_writer(&'a self) -> Line<'a> {
        Line {
            bytes: Vec::with_capacity(256),
            output: self,
        }
    }
}

/// Write the queued lines and report drops on this destination only.
fn write_lines(lines: Receiver<Vec<u8>>, mut writer: impl Write, dropped: &AtomicU64) {
    while let Ok(bytes) = lines.recv() {
        let _ = writer.write_all(&bytes);
        let dropped = dropped.swap(0, Ordering::Relaxed);
        if dropped > 0 {
            let _ = writeln!(writer, "[log] {dropped} lines dropped: the writing thread fell behind");
        }
    }
}

fn queued_outputs(
    console: impl Write + Send + 'static,
    file: Option<impl Write + Send + 'static>,
) -> std::io::Result<(Queued, Option<Queued>)> {
    let console = Queued::spawn("victory-log-console", console)?;
    let file = file.map(|file| Queued::spawn("victory-log-file", file)).transpose()?;
    Ok((console, file))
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
    let file = std::env::var_os("VICTORY_LOG_FILE").filter(|path| !path.is_empty()).and_then(|path| open(&path));
    let sync = std::env::var_os("VICTORY_LOG_SYNC").is_some_and(|v| v == "1");
    if !sync {
        if let Ok((console_writer, file_writer)) = queued_outputs(std::io::stderr(), file) {
            let file_layer = file_writer.map(|writer| {
                tracing_subscriber::fmt::layer()
                    .with_target(true)
                    .with_ansi(false)
                    .with_writer(writer)
            });
            let _ = tracing_subscriber::registry()
                .with(CAP)
                .with(filter)
                .with(tracing_subscriber::fmt::layer().with_target(true).with_writer(console_writer))
                .with(file_layer)
                .try_init();
            return;
        }
        // If either writing thread could not start, use synchronous logging.
        // Reopen the file because starting its thread consumes the handle.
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
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::Duration;
    use tracing_subscriber::fmt::MakeWriter;

    struct BlockedConsole {
        entered: Sender<()>,
        release: Receiver<()>,
    }

    impl Write for BlockedConsole {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let _ = self.entered.send(());
            let _ = self.release.recv();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct RecordedFile(Sender<Vec<u8>>);

    impl Write for RecordedFile {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let _ = self.0.send(bytes.to_vec());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn file_logging_continues_while_console_write_is_blocked() {
        let (entered, console_entered) = channel();
        let (release, console_release) = channel();
        let (record, recorded) = channel();
        let (console, file) = queued_outputs(
            BlockedConsole {
                entered,
                release: console_release,
            },
            Some(RecordedFile(record)),
        )
        .unwrap();

        console.make_writer().write_all(b"console line\n").unwrap();
        console_entered.recv_timeout(Duration::from_secs(3)).unwrap();
        let line = b"file line\n";
        file.unwrap().make_writer().write_all(line).unwrap();
        let written = recorded.recv_timeout(Duration::from_secs(3));
        release.send(()).unwrap();

        assert_eq!(written.unwrap(), line);
    }
}
