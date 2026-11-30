//! The file trace (`VICTORY_FILE_TRACE=1`; off unless exactly `1`): which
//! files the title opens through the functions bound in `files` and through
//! DirectStorage, and which parts of them it reads and writes, as a
//! tab-separated file of its own (`VICTORY_FILE_TRACE_FILE`, else
//! `file-trace.tsv` in `VICTORY_DIAG_SESSION`, else in the current
//! directory), never the log. No file content is recorded: paths, access,
//! sizes, offsets, times and threads only. A file inside the repository is
//! refused ([`destination`]): then nothing is traced, and a warning says so.
//!
//! Lines (`kind ms ms_last tid file api detail offset end count bytes path
//! host`; `ms` counts from the trace's start, whose Unix time the header
//! gives):
//! - `O`: the first open of a path (`file` numbers paths, case folded), with
//!   its access, disposition, result and size; `o`: a later open of it (the
//!   first 100 per path).
//! - `R` / `W`: a run of reads / writes of one file through one function:
//!   requests that each start inside or right at the end of what the run
//!   covers so far, each within [`GAP_MS`] of the last. `offset`..`end` is
//!   what it covers, `count` the requests, `bytes` their sum (re-reads
//!   count again). A run is written when the next request does not continue
//!   it, or once it has been idle for [`GAP_MS`], so lines are in order of
//!   their end, not their start: sort by `ms` to read them in time.
//!
//! DirectStorage requests are counted when the title enqueues them, on its
//! own thread, with their source bytes. Save blobs (`xgamesave`) are lines
//! of their own (`save:<container>/<blob>`, read or write and size).
//!
//! Why: for the hangs of a quarter second at a present (2026-11, RTX 5090),
//! whether they line up with streaming; the log tells which archives are
//! opened but not which parts are read when. A run with it (2026-11-29)
//! showed the title opening its dozen archives through DirectStorage
//! within its first ten milliseconds and reading them in some 20,000 runs,
//! its own small files (telemetry) through `CreateFileW` seconds later.
//!
//! Diagnostics builds only: without the `diagnostics` feature [`on`] is
//! `false` at compile time and every call site's check goes with it, so a
//! release build pays nothing, not even the switch's read.

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

/// A run ends when its file is not read for this long.
pub(crate) const GAP_MS: u64 = 500;
/// Re-opens written per path; later ones are only counted.
const REOPENS: u32 = 100;
/// At most this many run lines; later runs are dropped (a line says so).
const MAX_RUNS: u64 = 2_000_000;

/// Whether the trace is on (`VICTORY_FILE_TRACE=1`, read once).
#[cfg(feature = "diagnostics")]
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_FILE_TRACE").is_some_and(|v| v == "1"))
}

/// Never, without diagnostics.
#[cfg(not(feature = "diagnostics"))]
#[inline(always)]
pub(crate) const fn on() -> bool {
    false
}

/// A run of requests that continue each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    pub file: u32,
    pub api: &'static str,
    pub write: bool,
    pub first_ms: u64,
    pub last_ms: u64,
    pub tid: u32,
    /// Another thread took part too.
    pub threads: bool,
    pub start: u64,
    pub end: u64,
    pub count: u64,
    pub bytes: u64,
}

impl Run {
    fn new(
        file: u32,
        api: &'static str,
        write: bool,
        offset: u64,
        len: u64,
        ms: u64,
        tid: u32,
    ) -> Run {
        Run {
            file,
            api,
            write,
            first_ms: ms,
            last_ms: ms,
            tid,
            threads: false,
            start: offset,
            end: offset.saturating_add(len),
            count: 1,
            bytes: len,
        }
    }

    /// Whether a request of `len` bytes at `offset` at `ms` continues the
    /// run: it starts inside the run or right where it ends, soon enough.
    fn continues(&self, offset: u64, ms: u64) -> bool {
        offset >= self.start && offset <= self.end && ms.saturating_sub(self.last_ms) <= GAP_MS
    }

    fn add(&mut self, offset: u64, len: u64, ms: u64, tid: u32) {
        self.end = self.end.max(offset.saturating_add(len));
        self.count += 1;
        self.bytes += len;
        self.last_ms = self.last_ms.max(ms);
        self.threads |= tid != self.tid;
    }
}

struct Path {
    id: u32,
    opens: u32,
}

/// The trace's state, writing to `W` (a file, or a buffer in tests).
pub(crate) struct Tracer<W: Write> {
    out: W,
    paths: HashMap<String, Path>,
    /// Open handles (and FILE pointers and DirectStorage file objects) by
    /// value, to the path's number.
    handles: HashMap<usize, u32>,
    runs: HashMap<(u32, &'static str, bool), Run>,
    run_lines: u64,
}

pub(crate) const HEADER: &str =
    "kind\tms\tms_last\ttid\tfile\tapi\tdetail\toffset\tend\tcount\tbytes\tpath\thost";

impl<W: Write> Tracer<W> {
    pub(crate) fn new(mut out: W, unix_ms: u64) -> Tracer<W> {
        let _ = writeln!(
            out,
            "# VICTORY_FILE_TRACE 1 start_unix_ms={unix_ms} gap_ms={GAP_MS}"
        );
        let _ = writeln!(out, "{HEADER}");
        Tracer {
            out,
            paths: HashMap::new(),
            handles: HashMap::new(),
            runs: HashMap::new(),
            run_lines: 0,
        }
    }

    /// An open of `path` (shown as `host` on the host); `handle` when it
    /// worked, else the host's `error`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn opened(
        &mut self,
        ms: u64,
        tid: u32,
        api: &str,
        path: &str,
        host: Option<&str>,
        detail: &str,
        handle: Option<usize>,
    ) {
        let key = path.to_lowercase();
        let next = self.paths.len() as u32 + 1;
        let entry = self.paths.entry(key).or_insert(Path { id: next, opens: 0 });
        entry.opens += 1;
        let (id, opens) = (entry.id, entry.opens);
        if let Some(handle) = handle {
            self.handles.insert(handle, id);
        }
        if opens == 1 {
            let host = host.unwrap_or("");
            let _ = writeln!(
                self.out,
                "O\t{ms}\t{ms}\t{tid}\t{id}\t{api}\t{detail}\t\t\t\t\t{path}\t{host}"
            );
        } else if opens <= REOPENS {
            let _ = writeln!(
                self.out,
                "o\t{ms}\t{ms}\t{tid}\t{id}\t{api}\t{detail}\t\t\t{opens}\t\t\t"
            );
        }
    }

    /// Another value standing for the file of `handle` (a DirectStorage
    /// file object over the handle it opened).
    pub(crate) fn alias(&mut self, handle: usize, other: usize) {
        if let Some(&id) = self.handles.get(&handle) {
            self.handles.insert(other, id);
        }
    }

    pub(crate) fn knows(&self, handle: usize) -> bool {
        self.handles.contains_key(&handle)
    }

    /// A request of `len` bytes at `offset` of the file of `handle`;
    /// ignored for handles not opened through us.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn access(
        &mut self,
        ms: u64,
        tid: u32,
        api: &'static str,
        write: bool,
        handle: usize,
        offset: u64,
        len: u64,
    ) {
        let Some(&file) = self.handles.get(&handle) else {
            return;
        };
        let key = (file, api, write);
        match self.runs.get_mut(&key) {
            Some(run) if run.continues(offset, ms) => run.add(offset, len, ms, tid),
            _ => {
                let run = Run::new(file, api, write, offset, len, ms, tid);
                if let Some(old) = self.runs.insert(key, run) {
                    self.write_run(&old);
                }
            }
        }
    }

    /// Writes the runs idle since `ms - GAP_MS` (all with `ms` = u64::MAX).
    pub(crate) fn flush_idle(&mut self, ms: u64) {
        let mut idle: Vec<Run> = Vec::new();
        self.runs.retain(|_, run| {
            let keep = ms.saturating_sub(run.last_ms) <= GAP_MS && ms != u64::MAX;
            if !keep {
                idle.push(run.clone());
            }
            keep
        });
        idle.sort_by_key(|r| (r.first_ms, r.file));
        for run in &idle {
            self.write_run(run);
        }
        let _ = self.out.flush();
    }

    fn write_run(&mut self, run: &Run) {
        self.run_lines += 1;
        if self.run_lines > MAX_RUNS {
            if self.run_lines == MAX_RUNS + 1 {
                let _ = writeln!(
                    self.out,
                    "# more runs than {MAX_RUNS}: the rest are not written"
                );
            }
            return;
        }
        let kind = if run.write { 'W' } else { 'R' };
        let threads = if run.threads { "threads=many" } else { "" };
        let _ = writeln!(
            self.out,
            "{kind}\t{}\t{}\t{}\t{}\t{}\t{threads}\t{:#x}\t{:#x}\t{}\t{}\t\t",
            run.first_ms,
            run.last_ms,
            run.tid,
            run.file,
            run.api,
            run.start,
            run.end,
            run.count,
            run.bytes
        );
    }

    #[cfg(test)]
    pub(crate) fn into_inner(self) -> W {
        self.out
    }
}

struct Global {
    tracer: Option<Tracer<std::io::BufWriter<std::fs::File>>>,
    started: Instant,
}

/// Where the trace goes: `file` (`VICTORY_FILE_TRACE_FILE`), else
/// `file-trace.tsv` in `session` (`VICTORY_DIAG_SESSION`), else in the
/// current directory. Never inside the repository (rule #1,
/// `docs/asset-policy.md`: which files the title has, how big they are and
/// which parts it reads are from the game too), and the current directory is
/// the repository's when `scripts\play-foxhound.ps1` starts the game: the
/// switch alone, given with `-More`, wrote `file-trace.tsv` into the
/// repository's folder.
fn destination(
    file: Option<std::ffi::OsString>,
    session: Option<std::ffi::OsString>,
) -> Result<std::path::PathBuf, victory_core::PolicyError> {
    let path = file
        .map(std::path::PathBuf::from)
        .or_else(|| session.map(|d| std::path::Path::new(&d).join("file-trace.tsv")))
        .unwrap_or_else(|| "file-trace.tsv".into());
    victory_core::ensure_outside_repo(&path)?;
    Ok(path)
}

fn global() -> Option<MutexGuard<'static, Global>> {
    static GLOBAL: OnceLock<Option<Mutex<Global>>> = OnceLock::new();
    if !on() {
        return None;
    }
    GLOBAL
        .get_or_init(|| {
            let asked = destination(
                std::env::var_os("VICTORY_FILE_TRACE_FILE"),
                std::env::var_os("VICTORY_DIAG_SESSION"),
            );
            let path = match asked {
                Ok(path) => path,
                Err(error) => {
                    tracing::warn!(%error, "file trace: nothing is traced (VICTORY_FILE_TRACE_FILE names a file elsewhere)");
                    return None;
                }
            };
            let file = match std::fs::File::create(&path) {
                Ok(f) => f,
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "file trace: cannot create its file");
                    return None;
                }
            };
            tracing::info!(path = %path.display(), "file trace (VICTORY_FILE_TRACE=1)");
            let unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |t| t.as_millis() as u64);
            let tracer = Tracer::new(std::io::BufWriter::with_capacity(1 << 20, file), unix);
            std::thread::Builder::new()
                .name("victory file trace".into())
                .spawn(|| {
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        if let Some(mut g) = global() {
                            let ms = g.started.elapsed().as_millis() as u64;
                            if let Some(t) = g.tracer.as_mut() {
                                t.flush_idle(ms);
                            }
                        }
                    }
                })
                .ok();
            Some(Mutex::new(Global { tracer: Some(tracer), started: Instant::now() }))
        })
        .as_ref()
        .map(|m| m.lock().unwrap_or_else(|e| e.into_inner()))
}

fn tid() -> u32 {
    // SAFETY: no arguments.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

fn with(f: impl FnOnce(&mut Tracer<std::io::BufWriter<std::fs::File>>, u64, u32)) {
    if let Some(mut g) = global() {
        let ms = g.started.elapsed().as_millis() as u64;
        if let Some(t) = g.tracer.as_mut() {
            f(t, ms, tid());
        }
    }
}

/// A title path (wide, no NUL) for the trace.
pub(crate) fn text(path: &[u16]) -> String {
    String::from_utf16_lossy(path.strip_suffix(&[0]).unwrap_or(path))
}

pub(crate) fn opened(
    api: &str,
    path: &str,
    host: Option<&str>,
    detail: &str,
    handle: Option<usize>,
) {
    with(|t, ms, tid| t.opened(ms, tid, api, path, host, detail, handle));
}

pub(crate) fn alias(handle: usize, other: usize) {
    with(|t, _, _| t.alias(handle, other));
}

pub(crate) fn knows(handle: usize) -> bool {
    global()
        .and_then(|g| g.tracer.as_ref().map(|t| t.knows(handle)))
        .unwrap_or(false)
}

pub(crate) fn access(api: &'static str, write: bool, handle: usize, offset: u64, len: u64) {
    with(|t, ms, tid| t.access(ms, tid, api, write, handle, offset, len));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(t: Tracer<Vec<u8>>) -> Vec<String> {
        String::from_utf8(t.into_inner())
            .unwrap()
            .lines()
            .skip(2)
            .map(str::to_owned)
            .collect()
    }

    fn fields(line: &str) -> Vec<&str> {
        line.split('\t').collect()
    }

    #[test]
    fn sequential_reads_make_one_run() {
        let mut t = Tracer::new(Vec::new(), 0);
        t.opened(
            0,
            1,
            "CreateFileW",
            r"G:\archive0.pack",
            Some(r"D:\title\archive0.pack"),
            "ok",
            Some(0x40),
        );
        for i in 0..100u64 {
            t.access(i, 1, "ReadFile", false, 0x40, i * 0x1000, 0x1000);
        }
        // A re-read inside the run, by another thread, continues it.
        t.access(100, 2, "ReadFile", false, 0x40, 0x800, 0x10);
        t.flush_idle(u64::MAX);
        let l = lines(t);
        assert_eq!(l.len(), 2, "{l:?}");
        let o = fields(&l[0]);
        assert_eq!(
            (o[0], o[4], o[11], o[12]),
            ("O", "1", r"G:\archive0.pack", r"D:\title\archive0.pack")
        );
        let r = fields(&l[1]);
        assert_eq!(r[0], "R");
        assert_eq!(
            (r[1], r[2], r[3], r[4], r[5], r[6]),
            ("0", "100", "1", "1", "ReadFile", "threads=many")
        );
        assert_eq!(
            (r[7], r[8], r[9], r[10]),
            ("0x0", "0x64000", "101", &*(100 * 0x1000 + 0x10).to_string())
        );
    }

    #[test]
    fn a_jump_a_pause_or_another_function_starts_a_new_run() {
        let mut t = Tracer::new(Vec::new(), 0);
        t.opened(0, 1, "CreateFileW", "a.bin", None, "ok", Some(7));
        t.access(0, 1, "ReadFile", false, 7, 0, 16);
        t.access(1, 1, "ReadFile", false, 7, 0x640000, 16); // jump forward
        t.access(2, 1, "ReadFile", false, 7, 0x10, 16); // jump back
        t.access(2 + GAP_MS + 1, 1, "ReadFile", false, 7, 0x20, 16); // too late
        t.access(2 + GAP_MS + 2, 1, "WriteFile", true, 7, 0x30, 16); // a write: its own run
        t.access(2 + GAP_MS + 3, 1, "ReadFile", false, 99, 0, 16); // unknown handle: nothing
        t.flush_idle(u64::MAX);
        let runs: Vec<(String, String, String)> = lines(t)
            .iter()
            .skip(1)
            .map(|l| {
                let f = fields(l);
                (f[0].to_owned(), f[7].to_owned(), f[8].to_owned())
            })
            .collect();
        let want = [
            ("R", "0x0", "0x10"),
            ("R", "0x640000", "0x640010"),
            ("R", "0x10", "0x20"),
            ("R", "0x20", "0x30"),
            ("W", "0x30", "0x40"),
        ];
        let mut got = runs.clone();
        got.sort_by(|a, b| a.1.cmp(&b.1));
        let mut want: Vec<_> = want
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        want.sort_by(|a, b| a.1.cmp(&b.1));
        assert_eq!(got, want);
    }

    #[test]
    fn idle_runs_are_written_and_busy_ones_kept() {
        let mut t = Tracer::new(Vec::new(), 0);
        t.opened(0, 1, "CreateFileW", "a", None, "ok", Some(1));
        t.opened(0, 1, "CreateFileW", "b", None, "ok", Some(2));
        t.access(0, 1, "ReadFile", false, 1, 0, 8);
        t.access(400, 1, "ReadFile", false, 2, 0, 8);
        t.flush_idle(GAP_MS + 1);
        let out = String::from_utf8(t.out.clone()).unwrap();
        assert_eq!(
            out.lines().filter(|l| l.starts_with('R')).count(),
            1,
            "only a's run is idle"
        );
        t.access(GAP_MS + 2, 1, "ReadFile", false, 2, 8, 8);
        t.flush_idle(u64::MAX);
        let l = lines(t);
        let b: Vec<_> = l
            .iter()
            .filter(|l| l.starts_with('R') && fields(l)[4] == "2")
            .collect();
        assert_eq!(b.len(), 1, "b's reads stayed one run: {l:?}");
        assert_eq!(fields(b[0])[9], "2");
    }

    #[test]
    fn paths_are_numbered_once_and_reopens_are_short() {
        let mut t = Tracer::new(Vec::new(), 0);
        t.opened(
            0,
            1,
            "CreateFileW",
            r"T:\Settings.xml",
            None,
            "ok size=10",
            Some(1),
        );
        t.opened(1, 1, "fopen", r"t:\settings.xml", None, "ok", Some(2));
        t.opened(2, 1, "CreateFileW", r"G:\missing.dat", None, "err=2", None);
        for i in 0..200 {
            t.opened(
                3 + i,
                1,
                "CreateFileW",
                r"G:\missing.dat",
                None,
                "err=2",
                None,
            );
        }
        t.access(500, 1, "fread", false, 2, 0, 10);
        t.flush_idle(u64::MAX);
        let l = lines(t);
        assert_eq!(fields(&l[0])[0..5], ["O", "0", "0", "1", "1"]);
        assert_eq!(fields(&l[1])[0..5], ["o", "1", "1", "1", "1"]);
        assert_eq!(
            fields(&l[2])[0..7],
            ["O", "2", "2", "1", "2", "CreateFileW", "err=2"]
        );
        assert_eq!(
            l.iter().filter(|l| l.starts_with("o\t")).count(),
            1 + (REOPENS as usize - 1)
        );
        let r = fields(l.last().unwrap());
        assert_eq!((r[0], r[4], r[5]), ("R", "1", "fread"));
    }

    #[test]
    fn aliases_share_the_file() {
        let mut t = Tracer::new(Vec::new(), 0);
        t.opened(0, 1, "dstorage", "c.pack", None, "ok", Some(5));
        t.alias(5, 0xdead0);
        t.alias(6, 0xbeef0); // unknown handle: no alias
        assert!(t.knows(0xdead0) && !t.knows(0xbeef0));
        t.access(0, 1, "dstorage", false, 0xdead0, 0x10000, 0x4000);
        t.flush_idle(u64::MAX);
        assert_eq!(fields(lines(t).last().unwrap())[4], "1");
    }

    #[test]
    fn the_trace_is_never_written_inside_the_repository() {
        let inside = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let asked = |p: std::path::PathBuf| Some(p.into_os_string());
        assert!(destination(asked(inside.join("file-trace.tsv")), None).is_err());
        assert!(destination(None, asked(inside.join("run"))).is_err());
        let outside = tempfile::tempdir().unwrap();
        // The file asked for goes over the session's folder.
        let file = outside.path().join("a.tsv");
        assert_eq!(
            destination(asked(file.clone()), asked(inside.to_path_buf())).unwrap(),
            file
        );
        assert_eq!(
            destination(None, asked(outside.path().to_path_buf())).unwrap(),
            outside.path().join("file-trace.tsv")
        );
    }
}
