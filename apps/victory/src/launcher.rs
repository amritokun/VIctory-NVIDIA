//! `victory launcher`: a window that makes the title's pipelines before a run, then starts it.
//!
//! Why: the first run of a build on a 32 GB PC (2026-11-29, i5-14600KF, RTX 4070 Ti SUPER 16 GB)
//! compiled pipelines while the world loaded: 0.3 frames a second, ten compiles at once, two of
//! them 3.3 GB each, 96 refused for want of memory (0x8007000E), and the run ended. The title
//! creates some 84,000 pipelines while it loads and every run writes them down
//! (`victory_gpu::pipeline::known`, 83,549 after that one run), so they can all be made ahead,
//! in processes of their own, with nothing else on the PC's memory: `victory play
//! --preload-only --preload-all`, with the same options the game is then started with (the
//! translations depend on them, and the driver keeps what is made by program path and card,
//! `warm.rs`: this same victory.exe makes them and plays).
//!
//! Plain Win32 through `windows-sys`, already a dependency (features only). A GUI crate would
//! change `Cargo.lock`, which `victory-gpu`'s build.rs hashes into `VICTORY_TRANSLATOR`:
//! every user's shader cache and every pipeline made ahead would be thrown away.
//!
//! The preload runs in a job object that ends with the window (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`):
//! Stop, or closing the window, ends it and the `warm` processes it started. What was made is
//! kept (`warm-done.txt`) and the next preload goes on from there. The game is started in a
//! console window of its own, outside the job: closing the launcher leaves it running.

use std::cell::RefCell;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use anyhow::{Context, Result};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_BTNFACE, COLOR_BTNSHADOW, COLOR_HIGHLIGHT, CLEARTYPE_QUALITY, CreateFontIndirectW, EndPaint, FillRect,
    FrameRect, GetSysColorBrush, HFONT, InvalidateRect, LOGFONTW, PAINTSTRUCT,
};
use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    CREATE_NEW_CONSOLE, CREATE_NO_WINDOW, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OPENFILENAMEW};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
    DestroyWindow, DispatchMessageW, GetMessageW, GetWindowTextLengthW,
    GetWindowTextW, IDC_ARROW, IDCANCEL, IDYES, LoadCursorW, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_YESNO, MB_YESNOCANCEL, MSG,
    MessageBoxW, PostQuitMessage, RegisterClassW, SendMessageW, SetTimer, SetWindowTextW, TranslateMessage, WM_CLOSE,
    WM_COMMAND, WM_DESTROY, WM_GETTEXTLENGTH, WM_PAINT, WM_SETFONT, WM_TIMER, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_SYSMENU,
    WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

// Control styles, as the Win32 headers give them (the bindings type these
// families differently from one another; the window styles take `u32`).
const BS_PUSHBUTTON: u32 = 0x0;
const BS_AUTOCHECKBOX: u32 = 0x3;
const BS_GROUPBOX: u32 = 0x7;
const CBS_DROPDOWNLIST: u32 = 0x3;
const ES_MULTILINE: u32 = 0x4;
const ES_AUTOVSCROLL: u32 = 0x40;
const ES_AUTOHSCROLL: u32 = 0x80;
const ES_READONLY: u32 = 0x800;
const WS_EX_CLIENTEDGE: u32 = 0x200;
// The edit control's messages (in the bindings' `Controls` module, a feature of its own).
const EM_SETSEL: u32 = 0x00B1;
const EM_REPLACESEL: u32 = 0x00C2;
const EM_SETLIMITTEXT: u32 = 0x00C5;
/// `BST_CHECKED`.
const CHECKED: usize = 1;

const GAME: &str = "game_scarlett_master.exe";
const RES: [&str; 3] = ["1080to1440", "1440", "4k"];
const DLSS: [&str; 5] = ["quality", "balanced", "performance", "dlaa", "off"];
const FRAMEGEN: [&str; 2] = ["2", "off"];
/// RAM a `warm` process may take while it compiles: most take little, a few
/// took 3.3 GB on 2026-11-29; this is what the memory check counts per process.
const GB_PER_JOB: f64 = 2.5;
/// The log box is cut back to half once it holds this many characters.
const LOG_MOST: LRESULT = 400_000;

// Control ids.
const ID_BROWSE: u16 = 10;
const ID_WARM: u16 = 11;
const ID_PLAY: u16 = 12;
const ID_BOTH: u16 = 13;
const ID_STOP: u16 = 14;
const ID_LOGS: u16 = 15;
const TIMER: usize = 1;

/// What the window was left set to, kept in `launcher.txt` beside the F1 menu's settings.
#[derive(Clone, Debug, PartialEq)]
struct Choices {
    exe: String,
    res: usize,
    dlss: usize,
    framegen: usize,
    series_s: bool,
    jobs: usize,
    all: bool,
}

impl Choices {
    fn defaults(exe: String, cores: usize) -> Self {
        // Six compiling processes: about 15 GB at the worst on the 2026-11-29 numbers.
        Choices { exe, res: 0, dlss: 0, framegen: 0, series_s: false, jobs: 6.min(cores).max(1), all: true }
    }

    fn read(text: &str, mut c: Choices, cores: usize) -> Choices {
        let pick = |list: &[&str], v: &str, was: usize| list.iter().position(|x| *x == v).unwrap_or(was);
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let v = v.trim();
            match k.trim() {
                "exe" if !v.is_empty() => c.exe = v.to_owned(),
                "res" => c.res = pick(&RES, v, c.res),
                "dlss" => c.dlss = pick(&DLSS, v, c.dlss),
                "framegen" => c.framegen = pick(&FRAMEGEN, v, c.framegen),
                "series_s" => c.series_s = v == "1",
                "jobs" => c.jobs = v.parse::<usize>().ok().filter(|n| (1..=cores).contains(n)).unwrap_or(c.jobs),
                "all" => c.all = v == "1",
                _ => {}
            }
        }
        c
    }

    fn write(&self) -> String {
        format!(
            "exe={}\r\nres={}\r\ndlss={}\r\nframegen={}\r\nseries_s={}\r\njobs={}\r\nall={}\r\n",
            self.exe,
            RES[self.res],
            DLSS[self.dlss],
            FRAMEGEN[self.framegen],
            u8::from(self.series_s),
            self.jobs,
            u8::from(self.all)
        )
    }

    /// `victory play` with these options: the game, and the preload's settings.
    fn play_args(&self) -> Vec<String> {
        let mut a: Vec<String> = ["play", &self.exe, "--res", RES[self.res], "--dlss", DLSS[self.dlss], "--fg-type", "auto", "--fps", "1000"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        if FRAMEGEN[self.framegen] != "off" {
            a.extend(["--framegen".to_owned(), FRAMEGEN[self.framegen].to_owned()]);
        }
        if self.series_s {
            a.push("--series-s".to_owned());
        }
        a
    }

    fn preload_args(&self) -> Vec<String> {
        let mut a = self.play_args();
        a.extend(["--preload-only".to_owned(), "--set".to_owned(), format!("VICTORY_PRELOAD_JOBS={}", self.jobs)]);
        if self.all {
            a.push("--preload-all".to_owned());
        }
        a
    }
}

/// What a line of the preload says, for the progress shown.
#[derive(Debug, PartialEq)]
enum Said {
    /// `1000 shaders in the cache, file 27 of 34 (...)`.
    Shaders(usize, usize),
    /// `83549 pipelines known, 0 made before (...); 83549 to make, 6 processes`.
    Plan { known: usize, to_make: usize },
    /// `2000 of 2400 in the library, 12 s`.
    Library(usize, usize),
    Other,
}

fn said(line: &str) -> Said {
    let num = |s: &str| s.trim().parse::<usize>().ok();
    let pair = |s: &str| {
        let (a, b) = s.split_once(" of ")?;
        Some((num(a)?, num(b.split([' ', ',', '(']).next()?)?))
    };
    if let Some((_, rest)) = line.split_once("shaders in the cache, file ")
        && let Some((n, of)) = pair(rest)
    {
        return Said::Shaders(n, of);
    }
    if let Some((known, rest)) = line.split_once(" pipelines known, ")
        && let Some(known) = num(known)
        && let Some((_, plan)) = rest.rsplit_once("; ")
        && let Some((to_make, _)) = plan.split_once(" to make")
        && let Some(to_make) = num(to_make)
    {
        return Said::Plan { known, to_make };
    }
    if let Some((counts, _)) = line.split_once(" in the library")
        && let Some((n, of)) = pair(counts)
    {
        return Said::Library(n, of);
    }
    Said::Other
}

/// `hh:mm:ss` left at the rate so far, once there is a rate to go by.
fn time_left(seconds: f64, made: usize, of: usize) -> Option<String> {
    (made >= 50 && made <= of).then(|| {
        let left = (seconds / made as f64 * (of - made) as f64).round() as u64;
        format!("{:02}:{:02}:{:02}", left / 3600, left / 60 % 60, left % 60)
    })
}

/// Entries in `known-pipelines.bin`: each is a little-endian `u32` length and that many bytes
/// (`known.rs`); a torn end is not counted.
fn count_entries(bytes: &[u8]) -> usize {
    let (mut at, mut n) = (0usize, 0usize);
    while let Some(len) = bytes.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes) {
        at += 4 + len as usize;
        if at > bytes.len() {
            break;
        }
        n += 1;
    }
    n
}

/// Lines of `warm-done.txt` (`<fingerprint> <key>`) with the fingerprint of its last line: the
/// pipelines made for the newest victory.exe, translator, driver and card.
fn done_for_newest(text: &str) -> usize {
    let Some(newest) = text.lines().rev().find_map(|l| l.split_once(' ').map(|(fp, _)| fp)) else { return 0 };
    text.lines().filter(|l| l.split_once(' ').is_some_and(|(fp, _)| fp == newest)).count()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// One argument as the C runtime's command-line parser reads it back: as it is when it holds no
/// blank or quote, else quoted, with the backslashes before a quote or the closing quote doubled.
fn quoted(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_owned();
    }
    let mut out = String::from('"');
    let mut slashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                slashes = 0;
            }
        }
        if c != '\\' {
            out.push(c);
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// Starts `program` with `args` in a console window of its own, handing it none of this
/// process's handles. `std::process::Command` gives the child this process's standard handles,
/// and a launcher started by a double click has let its console go (`run`): those handles were
/// the console's, and Windows refused to copy them (`os error 50`, 2026-11-29). Without
/// STARTF_USESTDHANDLES the new console's own are the child's.
fn start_in_new_console(program: &Path, args: &[String]) -> std::io::Result<()> {
    let line: Vec<String> = std::iter::once(program.to_string_lossy().into_owned()).chain(args.iter().cloned()).collect();
    let mut line = wide(&line.iter().map(|a| quoted(a)).collect::<Vec<_>>().join(" "));
    let program = wide(&program.to_string_lossy());
    // SAFETY: plain data; `cb` is set below and no other field is asked for.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = size_of::<STARTUPINFOW>() as u32;
    // SAFETY: plain data, filled by CreateProcessW.
    let mut info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: NUL-terminated strings, the command line writable as the call may write it, and
    // both structures live across the call; no handles are inherited.
    let made = unsafe {
        CreateProcessW(
            program.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NEW_CONSOLE,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut info,
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the two handles CreateProcessW gave, closed once; the process runs on without them.
    unsafe {
        CloseHandle(info.hThread);
        CloseHandle(info.hProcess);
    }
    Ok(())
}

/// A job object whose processes end with it: the preload and the `warm` processes it starts.
struct Job(HANDLE);

impl Job {
    fn new() -> Option<Job> {
        // SAFETY: no security attributes and no name; the handle is checked and owned by `Job`.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return None;
        }
        // SAFETY: a plain-data struct, all zero is its "no limits" state.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` lives across the call and the size given is its own.
        let set = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        let job = Job(job);
        (set != 0).then_some(job)
    }

    /// shortcut: the process is added once it runs, not started suspended; the
    /// preload starts its first `warm` process seconds later, after the shaders.
    fn add(&self, child: &Child) -> bool {
        // SAFETY: both handles are open: the job's own, and the child's for as long as `child` is.
        unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle()) != 0 }
    }

    fn stop(&self) {
        // SAFETY: the job's handle is open until `drop`.
        unsafe { TerminateJobObject(self.0, 1) };
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: owned and closed once; with KILL_ON_JOB_CLOSE this ends what is still in it.
        unsafe { CloseHandle(self.0) };
    }
}

/// A preload being run: its process, its output and how far it is.
struct Running {
    child: Child,
    job: Option<Job>,
    lines: Receiver<String>,
    done_file: PathBuf,
    done_at: u64,
    made: usize,
    to_make: usize,
    began: Instant,
    then_play: bool,
}

/// Reads one of the child's streams into `out`, a line at a time; the shader step rewrites
/// its line with `\r`, so both ends count.
fn pump(stream: impl Read + Send + 'static, out: Sender<String>, name: &str) {
    let _ = std::thread::Builder::new().name(name.to_owned()).spawn(move || {
        let mut stream = stream;
        let (mut buf, mut line) = ([0u8; 4096], Vec::new());
        while let Ok(n) = stream.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                if b == b'\n' || b == b'\r' {
                    if !line.is_empty() && out.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                        return;
                    }
                    line.clear();
                } else {
                    line.push(b);
                }
            }
        }
        if !line.is_empty() {
            let _ = out.send(String::from_utf8_lossy(&line).into_owned());
        }
    });
}

struct Controls {
    exe: HWND,
    res: HWND,
    dlss: HWND,
    framegen: HWND,
    series_s: HWND,
    jobs: HWND,
    all: HWND,
    memory: HWND,
    pipes: HWND,
    progress_text: HWND,
    log: HWND,
    warm: HWND,
    play: HWND,
    both: HWND,
    stop: HWND,
    browse: HWND,
}

struct App {
    window: HWND,
    c: Controls,
    program: PathBuf,
    home: PathBuf,
    pipelines: PathBuf,
    known: usize,
    done: usize,
    /// The progress bar's share, `None` while it has nothing to count.
    share: Option<f64>,
    bar: RECT,
    running: Option<Running>,
    ticks: u64,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn set_text(w: HWND, s: &str) {
    let s = wide(s);
    // SAFETY: a window of ours and a NUL-terminated string that lives across the call.
    unsafe { SetWindowTextW(w, s.as_ptr()) };
}

fn text(w: HWND) -> String {
    // SAFETY: a window of ours.
    let len = unsafe { GetWindowTextLengthW(w) }.max(0);
    let mut buf = vec![0u16; len as usize + 1];
    // SAFETY: the buffer holds `len` characters and the NUL.
    let got = unsafe { GetWindowTextW(w, buf.as_mut_ptr(), buf.len() as i32) }.max(0);
    String::from_utf16_lossy(&buf[..got as usize])
}

fn send(w: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: messages of the standard controls, with what they take (pointers given live across the call).
    unsafe { SendMessageW(w, msg, wparam, lparam) }
}

fn enable(w: HWND, on: bool) {
    // SAFETY: a window of ours.
    unsafe { EnableWindow(w, i32::from(on)) };
}

fn ask(owner: HWND, text: &str, style: u32) -> i32 {
    let (text, title) = (wide(text), wide("VIctory"));
    // SAFETY: NUL-terminated strings that live across the (modal) call.
    unsafe { MessageBoxW(owner, text.as_ptr(), title.as_ptr(), style) }
}

fn free_ram_gb() -> (f64, f64, f64) {
    // SAFETY: plain data; `dwLength` is set as the call requires.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: `m` is a live MEMORYSTATUSEX with its length set.
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return (0.0, 0.0, 0.0);
    }
    let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
    (gb(m.ullAvailPhys), gb(m.ullTotalPhys), gb(m.ullAvailPageFile))
}

impl App {
    fn choices(&self) -> Choices {
        let sel = |w: HWND| usize::try_from(send(w, CB_GETCURSEL, 0, 0)).unwrap_or(0);
        Choices {
            exe: text(self.c.exe).trim().trim_matches('"').to_owned(),
            res: sel(self.c.res).min(RES.len() - 1),
            dlss: sel(self.c.dlss).min(DLSS.len() - 1),
            framegen: sel(self.c.framegen).min(FRAMEGEN.len() - 1),
            series_s: send(self.c.series_s, BM_GETCHECK, 0, 0) as usize == CHECKED,
            jobs: sel(self.c.jobs) + 1,
            all: send(self.c.all, BM_GETCHECK, 0, 0) as usize == CHECKED,
        }
    }

    fn save(&self) {
        let _ = std::fs::write(self.home.join("launcher.txt"), self.choices().write());
    }

    fn log(&self, line: &str) {
        if send(self.c.log, WM_GETTEXTLENGTH, 0, 0) > LOG_MOST {
            send(self.c.log, EM_SETSEL, 0, LOG_MOST / 2);
            let empty = wide("");
            send(self.c.log, EM_REPLACESEL, 0, empty.as_ptr() as LPARAM);
        }
        let end = send(self.c.log, WM_GETTEXTLENGTH, 0, 0);
        send(self.c.log, EM_SETSEL, end as WPARAM, end);
        let line = wide(&format!("{line}\r\n"));
        send(self.c.log, EM_REPLACESEL, 0, line.as_ptr() as LPARAM);
    }

    fn set_share(&mut self, share: Option<f64>) {
        if self.share != share {
            self.share = share;
            // SAFETY: our window and a rectangle in it.
            unsafe { InvalidateRect(self.window, &self.bar, 1) };
        }
    }

    fn busy(&self, busy: bool) {
        for w in [self.c.warm, self.c.play, self.c.both, self.c.browse, self.c.exe, self.c.res, self.c.dlss, self.c.framegen, self.c.series_s, self.c.jobs, self.c.all] {
            enable(w, !busy);
        }
        enable(self.c.stop, busy);
    }

    fn count(&mut self) {
        self.known = std::fs::read(self.pipelines.join("known-pipelines.bin")).map_or(0, |b| count_entries(&b));
        self.done = std::fs::read_to_string(self.pipelines.join("warm-done.txt")).map_or(0, |t| done_for_newest(&t));
    }

    /// The title and this program are there; says what is missing otherwise.
    fn ready(&self, c: &Choices) -> bool {
        if !Path::new(&c.exe).is_file() {
            ask(self.window, &format!("{GAME} not found:\n{}", c.exe), MB_OK | MB_ICONERROR);
            return false;
        }
        true
    }

    fn start_warm(&mut self, then_play: bool) {
        let mut c = self.choices();
        if !self.ready(&c) {
            return;
        }
        let (free, _, _) = free_ram_gb();
        let fits = ((free / GB_PER_JOB) as usize).max(1);
        if c.jobs > fits {
            let q = format!(
                "{free:.1} GB of RAM free for {} compile processes: memory may run out.\n\nSwitch to {fits} processes?",
                c.jobs
            );
            match ask(self.window, &q, MB_YESNOCANCEL | MB_ICONWARNING) {
                IDYES => {
                    send(self.c.jobs, CB_SETCURSEL, fits - 1, 0);
                    c.jobs = fits;
                }
                IDCANCEL => return,
                _ => {}
            }
        }
        self.save();
        let args = c.preload_args();
        set_text(self.c.log, "");
        self.log(&format!("> victory.exe {}", args.join(" ")));
        let done_file = self.pipelines.join("warm-done.txt");
        let done_at = std::fs::metadata(&done_file).map_or(0, |m| m.len());
        let spawned = Command::new(&self.program)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // A console of its own without a window, which the `warm` processes it starts share.
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(e) => {
                ask(self.window, &format!("The compilation did not start: {e}"), MB_OK | MB_ICONERROR);
                return;
            }
        };
        let job = Job::new().filter(|j| j.add(&child));
        if job.is_none() {
            self.log("(No job object: Stop only ends the main process.)");
        }
        let (tx, rx) = channel();
        if let Some(out) = child.stdout.take() {
            pump(out, tx.clone(), "victory-launcher-out");
        }
        if let Some(err) = child.stderr.take() {
            pump(err, tx, "victory-launcher-err");
        }
        self.running = Some(Running { child, job, lines: rx, done_file, done_at, made: 0, to_make: 0, began: Instant::now(), then_play });
        set_text(self.c.progress_text, "Translating shaders...");
        self.set_share(None);
        self.busy(true);
    }

    fn stop_warm(&mut self) {
        if let Some(r) = &mut self.running {
            r.then_play = false;
            match &r.job {
                Some(job) => job.stop(),
                None => drop(r.child.kill()),
            }
            self.log("Stopped. What is compiled is kept; the next compilation goes on from there.");
        }
    }

    fn start_game(&mut self) {
        let c = self.choices();
        if !self.ready(&c) {
            return;
        }
        self.save();
        let args = c.play_args();
        self.log(&format!("> Lancement du jeu : victory.exe {}", args.join(" ")));
        // Its own console window (the log as it plays), outside the job: it outlives this window.
        match start_in_new_console(&self.program, &args) {
            Ok(()) => set_text(self.c.progress_text, "Game started in its own window. Alt+Enter: borderless full screen."),
            Err(e) => drop(ask(self.window, &format!("The game did not start: {e}"), MB_OK | MB_ICONERROR)),
        }
    }

    fn tick(&mut self) {
        self.ticks += 1;
        let mut ended = None;
        let mut lines = Vec::new();
        if let Some(r) = &mut self.running {
            lines.extend(r.lines.try_iter());
            // Made so far: what was added to `warm-done.txt` since the start, a line each.
            if let Ok(mut f) = std::fs::File::open(&r.done_file)
                && f.seek(SeekFrom::Start(r.done_at)).is_ok()
            {
                let mut new = Vec::new();
                if f.read_to_end(&mut new).is_ok() {
                    r.done_at += new.len() as u64;
                    r.made += new.iter().filter(|&&b| b == b'\n').count();
                }
            }
            if let Ok(Some(status)) = r.child.try_wait() {
                lines.extend(r.lines.try_iter());
                ended = Some((status.success(), r.then_play));
            }
        }
        for line in lines {
            match said(&line) {
                Said::Shaders(n, of) => {
                    set_text(self.c.progress_text, &format!("Translating shaders: file {n} / {of}"));
                    continue; // repeated many times a second: the status line only
                }
                Said::Plan { known, to_make } => {
                    self.known = known;
                    if let Some(r) = &mut self.running {
                        r.to_make = to_make;
                    }
                }
                Said::Library(n, of) => set_text(self.c.progress_text, &format!("Pipeline library: {n} / {of}")),
                Said::Other => {}
            }
            self.log(&line);
        }
        if let Some(r) = &self.running
            && r.to_make > 0
        {
            let made = r.made.min(r.to_make);
            let share = made as f64 / r.to_make as f64;
            let left = time_left(r.began.elapsed().as_secs_f64(), made, r.to_make).unwrap_or_else(|| "...".to_owned());
            set_text(self.c.progress_text, &format!("Pipelines: {made} / {} ({:.0} %) - about {left} left", r.to_make, share * 100.0));
            self.set_share(Some(share));
        }
        if let Some((ok, then_play)) = ended {
            self.running = None;
            self.busy(false);
            self.count();
            if ok {
                self.set_share(Some(1.0));
                set_text(self.c.progress_text, "Compilation finished.");
                if then_play {
                    self.start_game();
                }
            } else {
                set_text(self.c.progress_text, "The compilation stopped. What is done is kept.");
            }
        }
        if self.ticks % 6 == 1 {
            let (free, total, commit) = free_ram_gb();
            set_text(self.c.memory, &format!("Free RAM: {free:.1} / {total:.1} GB      Free commit: {commit:.1} GB"));
            let pipes = if self.known == 0 {
                "No known pipelines: play once until the world loads, so the game records them.".to_owned()
            } else {
                let done = self.done + self.running.as_ref().map_or(0, |r| r.made);
                format!(
                    "Known pipelines: {}      already compiled for this victory.exe and driver: {} ({:.0} %)",
                    self.known,
                    done.min(self.known),
                    done.min(self.known) as f64 * 100.0 / self.known as f64
                )
            };
            set_text(self.c.pipes, &pipes);
        }
    }

    fn browse(&mut self) {
        let mut file = [0u16; 1024];
        let start = wide(&self.choices().exe);
        file[..start.len().min(1023)].copy_from_slice(&start[..start.len().min(1023)]);
        let filter: Vec<u16> = format!("{GAME}\0{GAME}\0Programs (*.exe)\0*.exe\0\0").encode_utf16().collect();
        // SAFETY: plain data; the fields the call reads are set below.
        let mut o: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = self.window;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrFile = file.as_mut_ptr();
        o.nMaxFile = file.len() as u32;
        o.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
        // SAFETY: `o` and the buffers it points into live across the (modal) call.
        if unsafe { GetOpenFileNameW(&mut o) } != 0 {
            let end = file.iter().position(|&c| c == 0).unwrap_or(file.len());
            set_text(self.c.exe, &String::from_utf16_lossy(&file[..end]));
            self.save();
        }
    }

    fn command(&mut self, id: u16) {
        match id {
            ID_BROWSE => self.browse(),
            ID_WARM => self.start_warm(false),
            ID_BOTH => self.start_warm(true),
            ID_PLAY => self.start_game(),
            ID_STOP => self.stop_warm(),
            ID_LOGS => drop(Command::new("explorer.exe").arg(self.home.join("logs")).spawn()),
            _ => {}
        }
    }

    fn paint(&self) {
        // SAFETY: plain data, filled by BeginPaint.
        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        // SAFETY: our window, in its WM_PAINT; EndPaint below pairs it.
        let dc = unsafe { BeginPaint(self.window, &mut ps) };
        let b = self.bar;
        // SAFETY: the device context BeginPaint gave, and system brushes (not to be freed).
        unsafe {
            FillRect(dc, &b, GetSysColorBrush(COLOR_BTNFACE));
            if let Some(share) = self.share {
                let fill = RECT { right: b.left + ((b.right - b.left) as f64 * share.clamp(0.0, 1.0)) as i32, ..b };
                FillRect(dc, &fill, GetSysColorBrush(COLOR_HIGHLIGHT));
            }
            FrameRect(dc, &b, GetSysColorBrush(COLOR_BTNSHADOW));
            EndPaint(self.window, &ps);
        }
    }

    /// Asks before ending a preload that runs; whether the window may close.
    fn may_close(&mut self) -> bool {
        if self.running.is_some() {
            if ask(self.window, "A compilation is running. Stop it and close?", MB_YESNO | MB_ICONWARNING) != IDYES {
                return false;
            }
            self.stop_warm();
        }
        self.save();
        true
    }
}

unsafe extern "system" fn window_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // The end of the window does not depend on the app being free to borrow: DestroyWindow
    // sends WM_DESTROY at once, and called while WM_CLOSE held the app, the borrow failed there
    // and the message loop never ended (2026-11-29: a window gone, its process left running).
    if msg == WM_DESTROY {
        // Ends a preload still in the job (KILL_ON_JOB_CLOSE).
        APP.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut()
                && let Some(app) = slot.as_mut()
            {
                app.running = None;
            }
        });
        // SAFETY: plain call; ends the message loop.
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    // A modal box (MessageBoxW, the file dialog) runs its own message loop while the app is
    // borrowed: what arrives then (timer ticks, paints) goes to the default handling.
    let handled = APP.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else { return None };
        let app = slot.as_mut()?;
        match msg {
            WM_TIMER => app.tick(),
            WM_PAINT => app.paint(),
            WM_COMMAND => app.command((wparam & 0xffff) as u16),
            // Destroyed below, once the app is no longer borrowed.
            WM_CLOSE => return Some(if app.may_close() { 1 } else { 0 }),
            _ => return None,
        }
        Some(0)
    });
    if msg == WM_CLOSE {
        // With the app busy elsewhere (a modal box open), the close waits for the next ask.
        if handled == Some(1) {
            // SAFETY: our own top-level window; nothing of ours is borrowed now.
            unsafe { DestroyWindow(window) };
        }
        return 0;
    }
    // SAFETY: the window procedure's own arguments, passed on unchanged.
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(window, msg, wparam, lparam) })
}

/// Builds the window's controls, at `scale` times their size at 96 DPI.
struct Builder {
    parent: HWND,
    scale: f64,
    font: HFONT,
}

impl Builder {
    fn px(&self, v: i32) -> i32 {
        (f64::from(v) * self.scale).round() as i32
    }

    fn make(&self, class: &str, text: &str, style: u32, ex: u32, at: (i32, i32, i32, i32), id: u16) -> HWND {
        let (class, text) = (wide(class), wide(text));
        // SAFETY: a child of our window, with NUL-terminated strings that live across the call;
        // `id` is the control id the child form of the menu argument takes.
        let w = unsafe {
            CreateWindowExW(
                ex,
                class.as_ptr(),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                self.px(at.0),
                self.px(at.1),
                self.px(at.2),
                self.px(at.3),
                self.parent,
                usize::from(id) as _,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        send(w, WM_SETFONT, self.font as WPARAM, 1);
        w
    }

    fn label(&self, text: &str, at: (i32, i32, i32, i32)) -> HWND {
        self.make("STATIC", text, 0, 0, at, 0)
    }

    fn button(&self, text: &str, at: (i32, i32, i32, i32), id: u16) -> HWND {
        self.make("BUTTON", text, WS_TABSTOP | BS_PUSHBUTTON, 0, at, id)
    }

    fn check(&self, text: &str, at: (i32, i32, i32, i32), on: bool) -> HWND {
        let w = self.make("BUTTON", text, WS_TABSTOP | BS_AUTOCHECKBOX, 0, at, 0);
        send(w, BM_SETCHECK, usize::from(on), 0);
        w
    }

    fn combo(&self, items: &[String], selected: usize, at: (i32, i32, i32)) -> HWND {
        let w = self.make("COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, 0, (at.0, at.1, at.2, 300), 0);
        for item in items {
            let s = wide(item);
            send(w, CB_ADDSTRING, 0, s.as_ptr() as LPARAM);
        }
        send(w, CB_SETCURSEL, selected.min(items.len().saturating_sub(1)), 0);
        w
    }
}

fn font(face: &str, points: i32, dpi: u32) -> HFONT {
    // SAFETY: plain data; height, quality and face are set below.
    let mut f: LOGFONTW = unsafe { std::mem::zeroed() };
    f.lfHeight = -(points * dpi as i32 / 72);
    f.lfWeight = 400;
    f.lfQuality = CLEARTYPE_QUALITY;
    for (to, from) in f.lfFaceName.iter_mut().zip(face.encode_utf16().take(31)) {
        *to = from;
    }
    // SAFETY: `f` is a filled LOGFONTW; the font lives as long as the process.
    unsafe { CreateFontIndirectW(&f) }
}

/// The folder with `victory.toml` above this program (a build in `target\release`), else its own.
fn root_of(program: &Path) -> Option<PathBuf> {
    program.ancestors().skip(1).find(|d| d.join("victory.toml").is_file()).map(Path::to_path_buf)
}

/// Whether the console this process has was made for it alone (a double click): then it is let go.
fn console_is_ours() -> bool {
    let mut ids = [0u32; 2];
    // SAFETY: the buffer holds two ids, as said.
    unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 2) == 1 }
}

pub fn run() -> Result<()> {
    if console_is_ours() {
        // SAFETY: plain call; this process prints nothing from here on.
        unsafe { FreeConsole() };
    }
    let program = std::env::current_exe().context("this program's own path")?;
    // `victory.toml` (the game folder, the cache) is read from the current folder.
    if let Some(root) = root_of(&program) {
        let _ = std::env::set_current_dir(root);
    }
    let cfg = victory_core::Config::load()?;
    let pipelines = cfg.cache_subdir("shaders")?.with_file_name("pipelines");
    let home = match victory_core::config::home_override() {
        Some(home) => home,
        None => PathBuf::from(std::env::var_os("LOCALAPPDATA").context("no %LOCALAPPDATA%")?).join("victory"),
    };
    let _ = std::fs::create_dir_all(&home);
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let exe = cfg.game_dir.as_ref().map(|d| d.join(GAME).to_string_lossy().into_owned()).unwrap_or_default();
    let saved = std::fs::read_to_string(home.join("launcher.txt")).unwrap_or_default();
    let choices = Choices::read(&saved, Choices::defaults(exe, cores), cores);

    // SAFETY: plain calls, before any window: crisp text at the system's scale.
    let dpi = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        GetDpiForSystem().max(96)
    };
    let scale = f64::from(dpi) / 96.0;
    let class = wide("VictoryLauncher");
    // SAFETY: plain data, the fields read are set; the class name lives for the process.
    let registered = unsafe {
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(window_proc);
        wc.hInstance = GetModuleHandleW(std::ptr::null());
        wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        wc.hbrBackground = GetSysColorBrush(COLOR_BTNFACE);
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc)
    };
    anyhow::ensure!(registered != 0, "registering the launcher's window class");
    let title = wide("VIctory - Launcher");
    let px = |v: i32| (f64::from(v) * scale).round() as i32;
    // SAFETY: our class, NUL-terminated strings that live across the call.
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            px(840),
            px(760),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        )
    };
    anyhow::ensure!(!window.is_null(), "making the launcher's window");

    let b = Builder { parent: window, scale, font: font("Segoe UI", 9, dpi) };
    let list = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    b.make("BUTTON", "Game", BS_GROUPBOX, 0, (12, 8, 800, 84), 0);
    let exe_box = b.make("EDIT", &choices.exe, WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, (24, 30, 660, 24), 0);
    let browse = b.button("Browse...", (692, 29, 108, 26), ID_BROWSE);
    b.label(&format!("victory.exe: {}", program.display()), (24, 62, 776, 20));

    b.make("BUTTON", "Settings (the same for compiling and for playing)", BS_GROUPBOX, 0, (12, 98, 800, 150), 0);
    b.label("Resolution", (24, 124, 130, 20));
    let res = b.combo(&list(&RES), choices.res, (160, 120, 170));
    b.label("DLSS", (24, 156, 130, 20));
    let dlss = b.combo(&list(&DLSS), choices.dlss, (160, 152, 170));
    b.label("Frame generation", (24, 188, 130, 20));
    let framegen = b.combo(&list(&FRAMEGEN), choices.framegen, (160, 184, 170));
    let series_s = b.check("Series S profile (lighter)", (160, 216, 260, 22), choices.series_s);
    b.label("Compile processes", (440, 124, 170, 20));
    let counts: Vec<String> = (1..=cores).map(|n| n.to_string()).collect();
    let jobs = b.combo(&counts, choices.jobs - 1, (620, 120, 80));
    let all = b.check("All known pipelines (--preload-all)", (440, 154, 360, 22), choices.all);
    b.label("Each process can take 1 to 3 GB of RAM.", (440, 186, 360, 20));

    b.make("BUTTON", "Status", BS_GROUPBOX, 0, (12, 254, 800, 80), 0);
    let memory = b.label("", (24, 276, 776, 20));
    let pipes = b.label("", (24, 302, 776, 20));

    let warm = b.button("1. Compile pipelines", (12, 344, 200, 36), ID_WARM);
    let play = b.button("2. Play", (220, 344, 170, 36), ID_PLAY);
    let both = b.button("Compile, then play", (398, 344, 180, 36), ID_BOTH);
    let stop = b.button("Stop", (586, 344, 110, 36), ID_STOP);
    b.button("Logs", (704, 344, 108, 36), ID_LOGS);
    let bar = RECT { left: px(12), top: px(390), right: px(812), bottom: px(410) };
    let progress_text = b.label("Ready.", (12, 416, 800, 20));
    let log = Builder { font: font("Consolas", 8, dpi), ..b }.make(
        "EDIT",
        "",
        WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY,
        WS_EX_CLIENTEDGE,
        (12, 442, 800, 270),
        0,
    );
    send(log, EM_SETLIMITTEXT, 0, 0);

    let mut app = App {
        window,
        c: Controls { exe: exe_box, res, dlss, framegen, series_s, jobs, all, memory, pipes, progress_text, log, warm, play, both, stop, browse },
        program,
        home,
        pipelines,
        known: 0,
        done: 0,
        share: None,
        bar,
        running: None,
        ticks: 0,
    };
    app.count();
    app.busy(false);
    app.tick();
    APP.with(|cell| *cell.borrow_mut() = Some(app));
    // SAFETY: our window; the timer is ours and ends with it.
    unsafe { SetTimer(window, TIMER, 500, None) };

    // SAFETY: plain data, filled by GetMessageW.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: the thread's message loop; `msg` lives across each call.
    while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        // SAFETY: a message GetMessageW gave.
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    APP.with(|cell| drop(cell.borrow_mut().take()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_go_back_and_forth_through_their_file() {
        let c = Choices { exe: r"D:\Mon dump\game_scarlett_master.exe".to_owned(), res: 2, dlss: 1, framegen: 1, series_s: true, jobs: 4, all: false };
        let again = Choices::read(&c.write(), Choices::defaults(String::new(), 20), 20);
        assert_eq!(again, c);
    }

    #[test]
    fn choices_keep_their_defaults_for_what_they_cannot_read() {
        let d = Choices::defaults("x.exe".to_owned(), 4);
        assert_eq!(d.jobs, 4);
        let c = Choices::read("res=8k\njobs=99\ndlss=balanced\nnoise", d.clone(), 4);
        assert_eq!(c, Choices { dlss: 1, ..d });
    }

    #[test]
    fn the_preload_gets_the_games_own_options() {
        let c = Choices { exe: "t.exe".to_owned(), res: 0, dlss: 0, framegen: 0, series_s: false, jobs: 6, all: true };
        assert_eq!(c.play_args().join(" "), "play t.exe --res 1080to1440 --dlss quality --fg-type auto --fps 1000 --framegen 2");
        let p = c.preload_args();
        assert!(p.starts_with(&c.play_args()));
        assert!(p.ends_with(&["--preload-only".to_owned(), "--set".to_owned(), "VICTORY_PRELOAD_JOBS=6".to_owned(), "--preload-all".to_owned()]));
        let off = Choices { framegen: 1, series_s: true, all: false, ..c };
        assert_eq!(off.play_args().last().map(String::as_str), Some("--series-s"));
        assert!(!off.preload_args().contains(&"--preload-all".to_owned()));
    }

    #[test]
    fn reads_what_the_preload_says() {
        assert_eq!(said("1000 shaders in the cache, file 27 of 34 (79 %, 84 % of bytes), 10 s"), Said::Shaders(27, 34));
        assert_eq!(
            said("83549 pipelines known, 12 made before (0123456789abcdef, on NVIDIA GeForce RTX 4070 Ti SUPER), 0 bad; 83537 to make, 6 processes"),
            Said::Plan { known: 83549, to_make: 83537 }
        );
        assert_eq!(said("2000 of 2400 in the library, 12 s"), Said::Library(2000, 2400));
        assert_eq!(said("3000 of 83537, 95 s"), Said::Other);
        assert_eq!(said(""), Said::Other);
    }

    #[test]
    fn counts_book_entries_and_leaves_a_torn_end_out() {
        let mut b = Vec::new();
        for len in [3u32, 0, 5] {
            b.extend(len.to_le_bytes());
            b.extend(std::iter::repeat_n(7u8, len as usize));
        }
        assert_eq!(count_entries(&b), 3);
        b.extend(9u32.to_le_bytes());
        b.extend([1, 2]);
        assert_eq!(count_entries(&b), 3);
        assert_eq!(count_entries(&[]), 0);
    }

    #[test]
    fn counts_what_was_made_for_the_newest_fingerprint() {
        assert_eq!(done_for_newest("aaa k1\naaa k2\nbbb k3\nbbb k4\nbbb k5\n"), 3);
        assert_eq!(done_for_newest(""), 0);
    }

    #[test]
    fn quotes_arguments_as_the_c_runtime_reads_them() {
        assert_eq!(quoted("play"), "play");
        assert_eq!(quoted(""), "\"\"");
        assert_eq!(quoted(r"C:\Recomp GTA 6\My GTA 6 dump\game.exe"), r#""C:\Recomp GTA 6\My GTA 6 dump\game.exe""#);
        assert_eq!(quoted(r#"a "b""#), r#""a \"b\"""#);
        assert_eq!(quoted(r"C:\a b\"), r#""C:\a b\\""#);
        assert_eq!(quoted(r"x\\"), r"x\\");
    }

    #[test]
    fn says_the_time_left_once_there_is_a_rate() {
        assert_eq!(time_left(100.0, 10, 1000), None);
        assert_eq!(time_left(100.0, 100, 1000).as_deref(), Some("00:15:00"));
        assert_eq!(time_left(10.0, 100, 100).as_deref(), Some("00:00:00"));
    }
}
