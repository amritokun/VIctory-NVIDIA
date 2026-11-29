//! Old crash files, removed before the title runs when asked
//! (`VICTORY_KEEP_CRASHES=<n>`; unset, everything is kept as before). At
//! every crash the title writes a minidump (`<guid>.dmp`, about 34 MB) and a
//! `victory-<date>-<time>-<pid>.crash.log` into its `T:` drive
//! (`data\<title id>\temp`), and our crash reporter appends a record to
//! `crashes.log` beside that folder (`victory_loader::crash`). Nothing
//! removed any of them: one player had 26 dumps, 879 MB, after one morning.
//! With the switch the n newest minidumps and the n newest crash logs stay,
//! by modified time, and a `crashes.log` past 1 MiB keeps its last 256 KiB
//! from the start of a record. Nothing else in the folder is touched: the
//! title keeps its `telemetrycache.dat` (2 MB) there.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A `crashes.log` bigger than this is cut down to its last records within
/// [`LOG_KEPT`] bytes.
const LOG_LIMIT: u64 = 1 << 20;
const LOG_KEPT: usize = 256 << 10;

/// `VICTORY_KEEP_CRASHES=<n>`: how many of the newest crashes' files are
/// kept, one at least: the newest crash log is what a report of a problem
/// is asked to attach (README).
pub(super) fn keep_asked() -> Option<usize> {
    std::env::var("VICTORY_KEEP_CRASHES").ok()?.trim().parse::<usize>().ok().map(|n| n.max(1))
}

/// The title's minidumps.
fn is_dump(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".dmp")
}

/// The title's crash logs (ours, `crashes.log`, is a folder up).
fn is_crash_log(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("victory-") && name.ends_with(".crash.log")
}

/// The files of `files` (path, modified time) that `is` takes, past the
/// `keep` newest of them.
fn past_newest(files: &[(PathBuf, SystemTime)], keep: usize, is: fn(&str) -> bool) -> Vec<PathBuf> {
    let mut taken: Vec<&(PathBuf, SystemTime)> =
        files.iter().filter(|(p, _)| p.file_name().is_some_and(|n| is(&n.to_string_lossy()))).collect();
    // Newest first, and by name at the same time, so the listing's order does not decide.
    taken.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    taken.into_iter().skip(keep).map(|(p, _)| p.clone()).collect()
}

/// The end of a crash log, `text`, of no more than `keep` bytes: from the
/// start of a record (each begins with a line `unix time <t>, process <pid>`,
/// `victory_loader::crash`), or of a line if no record starts in it; all of
/// `text` if it is no longer.
fn newest_part(text: &[u8], keep: usize) -> &[u8] {
    let Some(from) = text.len().checked_sub(keep).filter(|&from| from > 0) else { return text };
    // From the byte before, so that a record starting right at `from` is kept.
    let seen = &text[from - 1..];
    let start = memchr::memmem::find(seen, b"\nunix time ").or_else(|| memchr::memchr(b'\n', seen)).map_or(seen.len(), |at| at + 1);
    &seen[start..]
}

/// Cuts `log` down to its [`newest_part`] if it is bigger than [`LOG_LIMIT`],
/// by writing that to a copy renamed over it; returns the bytes it lost.
fn cut_log(log: &Path) -> std::io::Result<usize> {
    if std::fs::metadata(log).map_or(0, |m| m.len()) <= LOG_LIMIT {
        return Ok(0);
    }
    let text = std::fs::read(log)?;
    let kept = newest_part(&text, LOG_KEPT);
    let mut copy = log.as_os_str().to_owned();
    copy.push(".new");
    std::fs::write(&copy, kept)?;
    std::fs::rename(&copy, log).inspect_err(|_| {
        let _ = std::fs::remove_file(&copy);
    })?;
    Ok(text.len() - kept.len())
}

/// Removes the minidumps and crash logs in `temp` past the `keep` newest of
/// each, and cuts `log` (`crashes.log`) down; says what went, in a line.
pub(super) fn prune(temp: &Path, log: &Path, keep: usize) -> String {
    let files: Vec<(PathBuf, SystemTime)> = std::fs::read_dir(temp)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.path(), e.metadata().ok().filter(|m| m.is_file())?.modified().ok()?)))
        .collect();
    let (mut gone, mut freed) = ([0; 2], 0);
    for (count, is) in gone.iter_mut().zip([is_dump as fn(&str) -> bool, is_crash_log]) {
        for old in past_newest(&files, keep, is) {
            let size = std::fs::metadata(&old).map_or(0, |m| m.len());
            if std::fs::remove_file(&old).is_ok() {
                *count += 1;
                freed += size;
            }
        }
    }
    let cut = match cut_log(log) {
        Ok(0) => String::new(),
        Ok(lost) => {
            freed += lost as u64;
            ", crashes.log cut to its last 256 KiB".to_owned()
        }
        Err(e) => format!(", crashes.log not cut ({e})"),
    };
    let [dumps, logs] = gone;
    format!("minidumps removed: {dumps}, crash logs: {logs}{cut}; {:.0} MB freed (the {keep} newest of each kept, VICTORY_KEEP_CRASHES)", freed as f64 / 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    /// A long crash log keeps its end from a record's first line, or from a
    /// line's when no record starts there; a short one is kept whole.
    #[test]
    fn a_crash_log_keeps_its_newest_records() {
        let log = b"unix time 1, process 7\nfirst\nunix time 2, process 8\nsecond\n";
        assert_eq!(newest_part(log, 59), log);
        assert_eq!(newest_part(log, 100), log);
        assert_eq!(newest_part(log, 40), b"unix time 2, process 8\nsecond\n");
        assert_eq!(newest_part(log, 30), b"unix time 2, process 8\nsecond\n");
        assert_eq!(newest_part(log, 20), b"second\n");
        assert_eq!(newest_part(b"no line break", 5), b"");
    }

    /// In a folder: the title's older minidumps and crash logs go, each kind
    /// apart, by modified time; nothing else is touched (the title's
    /// `telemetrycache.dat`, a play log, a folder by a dump's name); and a
    /// crashes.log past the limit is cut to its last records.
    #[test]
    fn pruning_removes_only_old_crash_files() {
        let dir = std::env::temp_dir().join(format!("victory-keep-crashes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let temp = dir.join("temp");
        std::fs::create_dir_all(temp.join("folder.dmp")).unwrap();
        let others = ["telemetrycache.dat", "other.crash.log", "victory-nvidia-play-1.log", "folder.dmp"];
        let files = [("old.dmp", 1_000_000, 1), ("NEW.DMP", 9, 3), ("victory-1.crash.log", 9, 3), ("victory-2.crash.log", 9, 2)];
        for (name, len, secs) in files.into_iter().chain(others[..3].iter().map(|&n| (n, 9, 0))) {
            std::fs::write(temp.join(name), vec![0u8; len]).unwrap();
            let file = std::fs::File::options().write(true).open(temp.join(name)).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
        }
        let (log, record) = (dir.join("crashes.log"), "unix time 1, process 2\nVIctory: unhandled exception\n");
        std::fs::write(&log, record.repeat(LOG_LIMIT as usize / record.len() + 1)).unwrap();
        let said = prune(&temp, &log, 1);
        assert!(said.starts_with("minidumps removed: 1, crash logs: 1, crashes.log cut") && said.contains("; 2 MB freed"), "{said}");
        let there = |names: &[&str]| names.iter().all(|n| temp.join(n).exists());
        assert!(there(&["NEW.DMP", "victory-1.crash.log"]) && there(&others) && !temp.join("old.dmp").exists() && !temp.join("victory-2.crash.log").exists());
        let cut = std::fs::read_to_string(&log).unwrap();
        assert!(cut.len() <= LOG_KEPT && cut.starts_with("unix time ") && cut.ends_with("exception\n") && !dir.join("crashes.log.new").exists());
        // Again, keeping none: the newest go too, and the log is short enough now.
        assert!(prune(&temp, &log, 0).starts_with("minidumps removed: 1, crash logs: 1; 0 MB freed"));
        assert!(there(&others) && !temp.join("NEW.DMP").exists() && !temp.join("victory-1.crash.log").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
