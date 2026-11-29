//! Victory Diagnostics, BASIC level (see `DIAGNOSTICS_DESIGN_V2.md`).
//!
//! On the draw path only atomics are touched (`Relaxed`): a drop bumps one
//! counter of its [`Drop`] code. No lock, allocation, formatting, hashing or
//! I/O happens there. Once per presented frame, the counters are taken with
//! `swap` and handed to a writer thread, which builds the JSON lines, rotates
//! `telemetry.jsonl` and writes `session_summary.json`.
//!
//! Telemetry observes; it never decides. Nothing here is read by the renderer.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::Instant;

/// Schema of `telemetry.jsonl` and `session_summary.json`.
pub const SCHEMA: &str = "victory.diag.v2";

/// Why a draw or dispatch did not run. Stable codes, see [`DROP_CODES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Drop {
    ShaderTranslationFailed = 0,
    Wave64NoLowering = 1,
    UnsupportedOpcode = 2,
    PipelineRefused = 3,
    PipelinePending = 4,
    PipelineMissing = 5,
    BindFailed = 6,
    DescriptorFailed = 7,
    IntentionalLeaveOut = 8,
    RtUnavailable = 9,
    Unknown = 10,
}

/// Stable codes, indexed by `Drop as usize`.
pub const DROP_CODES: [&str; 11] = [
    "SHADER_TRANSLATION_FAILED",
    "WAVE64_NO_LOWERING",
    "UNSUPPORTED_OPCODE",
    "PIPELINE_REFUSED",
    "PIPELINE_PENDING",
    "PIPELINE_MISSING",
    "BIND_FAILED",
    "DESCRIPTOR_FAILED",
    "INTENTIONAL_LEAVE_OUT",
    "RT_UNAVAILABLE",
    "UNKNOWN",
];

const CODES: usize = DROP_CODES.len();

impl Drop {
    /// Omitted on purpose (not a failure): kept apart from unintentional drops.
    pub fn intentional(self) -> bool {
        matches!(self, Drop::IntentionalLeaveOut | Drop::RtUnavailable)
    }
}

static DROPS: [AtomicU64; CODES] = [const { AtomicU64::new(0) }; CODES];
static REQUESTED: AtomicU64 = AtomicU64::new(0);
static EXECUTED: AtomicU64 = AtomicU64::new(0);
/// Dispatches (compute), counted apart from draws; the total is derived.
static DISPATCHES_REQUESTED: AtomicU64 = AtomicU64::new(0);
static DISPATCHES_EXECUTED: AtomicU64 = AtomicU64::new(0);

// ---- indirect (ExecuteIndirect): its own accounting, never mixed into draws/dispatches ----

const KINDS: usize = 5; // draw, indexed, dispatch, mesh, other

static IND_CALLS: AtomicU64 = AtomicU64::new(0);
static IND_MAX: AtomicU64 = AtomicU64::new(0);
static IND_REQUESTED: AtomicU64 = AtomicU64::new(0);
static IND_EXECUTED: AtomicU64 = AtomicU64::new(0);
static IND_COUNT_UNKNOWN: AtomicU64 = AtomicU64::new(0);
static IND_DROPS: [AtomicU64; CODES] = [const { AtomicU64::new(0) }; CODES];
static IND_BY_KIND: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];

/// The signature class of an ExecuteIndirect call, from its kind argument.
fn kind_index(kind: u32) -> usize {
    match kind {
        0 => 0,
        1 => 1,
        2 => 2,
        10 => 3,
        _ => 4,
    }
}

/// One ExecuteIndirect call. `max` is its MaxCommandCount (kept as the maximum, never as
/// the executed number). With a count buffer, the executed number is not known to the CPU
/// and the call is counted as `count_unknown`, with no request added (no readback).
#[inline]
pub fn indirect_call(kind: u32, max: u64, has_count_buffer: bool) {
    IND_CALLS.fetch_add(1, Relaxed);
    IND_MAX.fetch_add(max, Relaxed);
    IND_BY_KIND[kind_index(kind)].fetch_add(1, Relaxed);
    if has_count_buffer {
        IND_COUNT_UNKNOWN.fetch_add(1, Relaxed);
    } else {
        IND_REQUESTED.fetch_add(max, Relaxed);
    }
}

/// The call ran: its `max` commands were executed (no count buffer, so `max` is exact).
#[inline]
pub fn indirect_executed(max: u64) {
    IND_EXECUTED.fetch_add(max, Relaxed);
}

/// The call did not run: all its `max` commands are dropped, for `code`.
#[inline]
pub fn indirect_dropped(code: Drop, max: u64) {
    IND_DROPS[code as usize].fetch_add(max, Relaxed);
}

/// Counts one dispatch asked for (once, at the command's entry). Hot path: one atomic add.
#[inline]
pub fn dispatch_requested() {
    DISPATCHES_REQUESTED.fetch_add(1, Relaxed);
}

/// Counts one dispatch that ran on the host. Hot path: one atomic add.
#[inline]
pub fn dispatch_executed() {
    DISPATCHES_EXECUTED.fetch_add(1, Relaxed);
}
/// Draws left out for ray tracing without the structure builder (`indirect`).
static RT_LEFT_OUT: AtomicU64 = AtomicU64::new(0);

/// Counts one draw or dispatch asked for. Hot path: one atomic add.
#[inline]
pub fn draw_requested() {
    REQUESTED.fetch_add(1, Relaxed);
}

/// Counts one draw or dispatch that ran on the host. Hot path: one atomic add.
#[inline]
pub fn draw_executed() {
    EXECUTED.fetch_add(1, Relaxed);
}

/// Counts one draw or dispatch that did not run, for `code`. Hot path: one atomic add.
#[inline]
pub fn drop_code(code: Drop) {
    if code == Drop::RtUnavailable {
        RT_LEFT_OUT.fetch_add(1, Relaxed);
    } else {
        DROPS[code as usize].fetch_add(1, Relaxed);
    }
}

/// One frame's counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub requested: u64,
    pub executed: u64,
    pub dispatches_requested: u64,
    pub dispatches_executed: u64,
    /// Drops per code (the intentional ones included; see [`Frame::unintentional`]).
    pub drops: [u64; CODES],
    pub rt_left_out: u64,
    pub ind_calls: u64,
    pub ind_max: u64,
    pub ind_requested: u64,
    pub ind_executed: u64,
    pub ind_count_unknown: u64,
    pub ind_drops: [u64; CODES],
    pub ind_by_kind: [u64; KINDS],
}

/// Accounting status of a frame. `Mismatch` is a real contradiction in known counts;
/// `Partial` means some indirect counts are unknown (not a corruption).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountingStatus {
    Complete,
    Partial,
    Mismatch,
}

impl Frame {
    /// Drops that are failures (not intentional).
    pub fn unintentional(&self) -> u64 {
        (0..CODES)
            .filter(|&i| !intentional_index(i))
            .map(|i| self.drops[i] + self.ind_drops[i])
            .sum()
    }
    /// Omitted on purpose: the intentional codes (direct and indirect), plus direct RT left out.
    pub fn skips_intentional(&self) -> u64 {
        (0..CODES)
            .filter(|&i| intentional_index(i))
            .map(|i| self.drops[i] + self.ind_drops[i])
            .sum::<u64>()
            + self.rt_left_out
    }
    /// Ray-tracing omissions, direct and indirect (the indirect ones are the RT code).
    pub fn rt_left_out_total(&self) -> u64 {
        self.rt_left_out + self.ind_drops[Drop::RtUnavailable as usize]
    }
    /// Accounting status. Indirect calls with an unknown count make it `Partial`,
    /// never `Mismatch`. A contradiction in the known counts is `Mismatch`.
    pub fn accounting_status(&self) -> AccountingStatus {
        if self.accounting().is_some() {
            AccountingStatus::Mismatch
        } else if self.ind_count_unknown > 0 {
            AccountingStatus::Partial
        } else {
            AccountingStatus::Complete
        }
    }
    /// `requested = executed + drops_unintentional + skips_intentional`. `None` when
    /// it closes; else the difference (the line then carries `DROP_ACCOUNTING_MISMATCH`).
    pub fn accounting(&self) -> Option<i64> {
        let requested = self.total_requested();
        let accounted = self.total_executed() + self.unintentional() + self.skips_intentional();
        if accounted == requested {
            None
        } else {
            Some(requested as i64 - accounted as i64)
        }
    }
    /// Draws, dispatches and known indirect commands asked for (derived). Indirect
    /// calls with an unknown count add nothing here.
    pub fn total_requested(&self) -> u64 {
        self.requested + self.dispatches_requested + self.ind_requested
    }
    /// Draws, dispatches and known indirect commands that ran (derived).
    pub fn total_executed(&self) -> u64 {
        self.executed + self.dispatches_executed + self.ind_executed
    }
}

fn intentional_index(i: usize) -> bool {
    i == Drop::IntentionalLeaveOut as usize || i == Drop::RtUnavailable as usize
}

/// Takes this frame's counters, leaving zero behind (atomic `swap`, no lock).
pub fn take_frame() -> Frame {
    let mut f = Frame {
        requested: REQUESTED.swap(0, Relaxed),
        executed: EXECUTED.swap(0, Relaxed),
        dispatches_requested: DISPATCHES_REQUESTED.swap(0, Relaxed),
        dispatches_executed: DISPATCHES_EXECUTED.swap(0, Relaxed),
        rt_left_out: RT_LEFT_OUT.swap(0, Relaxed),
        ind_calls: IND_CALLS.swap(0, Relaxed),
        ind_max: IND_MAX.swap(0, Relaxed),
        ind_requested: IND_REQUESTED.swap(0, Relaxed),
        ind_executed: IND_EXECUTED.swap(0, Relaxed),
        ind_count_unknown: IND_COUNT_UNKNOWN.swap(0, Relaxed),
        ..Frame::default()
    };
    for (i, c) in DROPS.iter().enumerate() {
        f.drops[i] = c.swap(0, Relaxed);
    }
    for (i, c) in IND_DROPS.iter().enumerate() {
        f.ind_drops[i] = c.swap(0, Relaxed);
    }
    for (i, c) in IND_BY_KIND.iter().enumerate() {
        f.ind_by_kind[i] = c.swap(0, Relaxed);
    }
    f
}

// ---- DETAILED (minimal): drops per pipeline, attributed to its shaders at the summary ----

/// Pipelines the registry can count; past this, drops are still counted by class only.
const MAX_PIPES: usize = 1 << 17;

struct DiagPipe {
    key: String,
    /// (stage, shader hash prefix as logged: 16 hex = first 8 bytes of BLAKE3)
    shaders: Vec<(String, String)>,
}

static PIPE_REG: Mutex<Vec<DiagPipe>> = Mutex::new(Vec::new());
static PIPE_COUNTS: OnceLock<Vec<AtomicU32>> = OnceLock::new();
/// (shader hash prefix, stage, translation error) for each shader that did not translate.
static SHADER_FAILS: Mutex<Vec<(String, String, String)>> = Mutex::new(Vec::new());

fn pipe_counts() -> &'static [AtomicU32] {
    PIPE_COUNTS.get_or_init(|| (0..MAX_PIPES * CODES).map(|_| AtomicU32::new(0)).collect())
}

/// Registers a pipeline once, at creation (not on the draw path). Returns its index.
pub fn register_pipeline(key: String, shaders: Vec<(String, String)>) -> u32 {
    pipe_counts();
    let mut reg = PIPE_REG.lock().unwrap_or_else(|e| e.into_inner());
    if reg.len() >= MAX_PIPES {
        return u32::MAX;
    }
    reg.push(DiagPipe { key, shaders });
    (reg.len() - 1) as u32
}

/// One drop of pipeline `index` for `code`. Hot path: one atomic add, no lock.
#[inline]
pub fn count_pipeline(index: u32, code: Drop) {
    if (index as usize) < MAX_PIPES {
        if let Some(c) = pipe_counts().get(index as usize * CODES + code as usize) {
            c.fetch_add(1, Relaxed);
        }
    }
}

/// A shader that did not translate (cold path: at its translation failure).
pub fn shader_failed(hash: &str, stage: &str, error: &str) {
    let mut f = SHADER_FAILS.lock().unwrap_or_else(|e| e.into_inner());
    if !f.iter().any(|(h, s, _)| h == hash && s == stage) {
        f.push((hash.to_string(), stage.to_string(), error.to_string()));
    }
}

/// Attribution class of a failed shader: the wave64 gate, or any other translation failure.
fn failure_class(error: &str) -> &'static str {
    if error.contains("wave32 lowering") {
        "WAVE64_NO_LOWERING"
    } else {
        "SHADER_TRANSLATION_FAILED"
    }
}

/// The per-pipeline and per-shader part of the summary (top 20 pipelines by drops, and
/// every failed shader with the drops of the pipelines that use it).
fn detailed_json(counts: &[AtomicU32]) -> String {
    let reg = PIPE_REG.lock().unwrap_or_else(|e| e.into_inner());
    let fails = SHADER_FAILS.lock().unwrap_or_else(|e| e.into_inner());
    let mut rows: Vec<(u64, usize)> = Vec::new();
    for idx in 0..reg.len() {
        let total: u64 = (0..CODES)
            .map(|c| u64::from(counts[idx * CODES + c].load(Relaxed)))
            .sum();
        if total > 0 {
            rows.push((total, idx));
        }
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut top = String::from("[");
    for (n, (total, idx)) in rows.iter().take(20).enumerate() {
        if n > 0 {
            top.push(',');
        }
        let p = &reg[*idx];
        let mut reasons = String::new();
        let mut attributed: Vec<String> = Vec::new();
        for c in 0..CODES {
            let k = counts[idx * CODES + c].load(Relaxed);
            if k > 0 {
                if !reasons.is_empty() {
                    reasons.push(',');
                }
                reasons.push_str(&format!("{}:{}", json_str(DROP_CODES[c]), k));
            }
        }
        let mut shader_items = Vec::new();
        for (stage, hash) in &p.shaders {
            let fail = fails.iter().find(|(h, s, _)| h == hash && s == stage);
            let class = fail.map(|(_, _, e)| failure_class(e));
            if let Some(cl) = class {
                attributed.push(cl.to_string());
            }
            shader_items.push(format!(
                "{{\"stage\":{},\"shader_digest\":{},\"translation\":{}}}",
                json_str(stage),
                json_str(hash),
                class.map_or("null".to_string(), json_str)
            ));
        }
        top.push_str(&format!(
            "{{\"pipeline_id\":{},\"drops\":{},\"reasons\":{{{}}},\"shaders\":[{}]}}",
            json_str(&p.key),
            total,
            reasons,
            shader_items.join(",")
        ));
    }
    top.push(']');
    let mut failed = String::from("[");
    for (i, (hash, stage, error)) in fails.iter().enumerate() {
        if i > 0 {
            failed.push(',');
        }
        let mut drops = 0u64;
        for (idx, p) in reg.iter().enumerate() {
            if p.shaders.iter().any(|(s, h)| h == hash && s == stage) {
                for c in [
                    Drop::PipelinePending as usize,
                    Drop::PipelineRefused as usize,
                ] {
                    drops += u64::from(counts[idx * CODES + c].load(Relaxed));
                }
            }
        }
        failed.push_str(&format!(
            "{{\"shader_digest\":{},\"stage\":{},\"class\":{},\"error\":{},\"pending_or_refused_drops\":{}}}",
            json_str(hash),
            json_str(stage),
            json_str(failure_class(error)),
            json_str(error),
            drops
        ));
    }
    failed.push(']');
    format!(",\"top_pipelines\":{top},\"failed_shaders\":{failed}")
}

// ---- frame boundary: atomics only; the writer thread does the rest ----

static START: OnceLock<Instant> = OnceLock::new();
/// Nanoseconds since `START` at the previous frame's end.
static LAST_NS: AtomicU64 = AtomicU64::new(0);

/// Timings the renderer does not measure here are `None` and left out of the line.
#[derive(Default, Clone, Copy)]
pub struct FrameIn {
    pub cpu_prepare_ms: Option<f64>,
    pub copy_ms: Option<f64>,
    pub fence_wait_ms: Option<f64>,
    pub ram_mb: Option<f64>,
    pub vram_mb: Option<f64>,
}

/// What the writer needs about one frame, sent once per present.
#[derive(Clone, Copy)]
struct Sent {
    frame: Frame,
    frame_ms: Option<f64>,
    input: FrameIn,
}

enum Msg {
    Frame(Box<Sent>),
    Finish,
}

static TX: OnceLock<mpsc::Sender<Msg>> = OnceLock::new();

/// The writer's channel; the first call (at a frame boundary) starts the thread.
fn sender() -> &'static mpsc::Sender<Msg> {
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Msg>();
        let session = Session::open();
        std::thread::Builder::new()
            .name("victory-diag".into())
            .spawn(move || session.run(rx))
            .expect("diagnostics thread");
        tx
    })
}

/// Closes a frame at a present: takes its counters and sends them to the writer.
/// Hot path per frame, not per draw: atomics, one channel send (the channel
/// allocates its own node). No formatting, no lock, no I/O.
pub fn end_frame(input: FrameIn) {
    let start = *START.get_or_init(Instant::now);
    let now_ns = start.elapsed().as_nanos() as u64;
    let last = LAST_NS.swap(now_ns, Relaxed);
    let frame_ms = if last == 0 {
        None
    } else {
        Some((now_ns - last) as f64 / 1e6)
    };
    let frame = take_frame();
    let _ = sender().send(Msg::Frame(Box::new(Sent {
        frame,
        frame_ms,
        input,
    })));
}

/// Ends the session: the writer writes the final summary and closes the file.
pub fn finish() {
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg::Finish);
    }
}

fn status_name(s: AccountingStatus) -> &'static str {
    match s {
        AccountingStatus::Complete => "COMPLETE",
        AccountingStatus::Partial => "PARTIAL",
        AccountingStatus::Mismatch => "MISMATCH",
    }
}

fn frame_line(f: &Frame, frame_ms: Option<f64>, i: &FrameIn, mismatch: Option<i64>) -> String {
    let mut s = String::with_capacity(512);
    s.push_str(&format!("{{\"schema\":\"{SCHEMA}\",\"event\":\"FRAME\""));
    if let Some(ms) = frame_ms {
        s.push_str(&format!(
            ",\"frame_ms\":{ms:.2},\"fps\":{:.2}",
            1e3 / ms.max(1e-9)
        ));
    }
    s.push_str(",\"gpu_frame_ms\":\"GPU_TIMING_UNAVAILABLE\"");
    for (name, v) in [
        ("cpu_prepare_ms", i.cpu_prepare_ms),
        ("copy_ms", i.copy_ms),
        ("fence_wait_ms", i.fence_wait_ms),
        ("ram_mb", i.ram_mb),
        ("vram_mb", i.vram_mb),
    ] {
        if let Some(v) = v {
            s.push_str(&format!(",\"{name}\":{v:.2}"));
        }
    }
    // Direct and indirect are separate groups; the totals are derived from them.
    // Indirect `*_requested` is NOT_MEASURED-free only when no call had an unknown count:
    // `indirect_count_unknown` says how many calls were left out of the known counts.
    let skips_nonrt = f.skips_intentional() - f.rt_left_out_total();
    s.push_str(&format!(
        ",\"draws_requested\":{},\"draws_executed\":{},\"dispatches_requested\":{},\"dispatches_executed\":{},\"indirect_calls\":{},\"indirect_commands_max\":{},\"indirect_commands_requested\":{},\"indirect_commands_executed\":{},\"indirect_count_unknown\":{},\"requested_total\":{},\"executed_total\":{},\"drops_unintentional\":{},\"skips_intentional\":{},\"rt_left_out\":{},\"accounting_status\":\"{}\",\"drop_reason_counts\":{{",
        f.requested,
        f.executed,
        f.dispatches_requested,
        f.dispatches_executed,
        f.ind_calls,
        f.ind_max,
        f.ind_requested,
        f.ind_executed,
        f.ind_count_unknown,
        f.total_requested(),
        f.total_executed(),
        f.unintentional(),
        skips_nonrt,
        f.rt_left_out_total(),
        status_name(f.accounting_status()),
    ));
    let mut first = true;
    for c in 0..CODES {
        let n = f.drops[c] + f.ind_drops[c];
        if n > 0 {
            if !first {
                s.push(',');
            }
            first = false;
            s.push_str(&format!("\"{}\":{}", DROP_CODES[c], n));
        }
    }
    s.push('}');
    if let Some(d) = mismatch {
        s.push_str(&format!(
            ",\"error\":\"DROP_ACCOUNTING_MISMATCH\",\"difference\":{d}"
        ));
    }
    s.push('}');
    s
}

/// Session identity and the writer's state. Owned by the writer thread only.
struct Session {
    dir: PathBuf,
    max_bytes: u64,
    file: Option<File>,
    written: u64,
    frames: u64,
    totals: [u64; CODES],
    seen: u32,
    header: String,
}

impl Session {
    fn open() -> Session {
        let base = std::env::var_os("VICTORY_DIAG_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("VICTORY_HOME").map(|h| PathBuf::from(h).join("diag")))
            .unwrap_or_else(|| std::env::temp_dir().join("victory-diag"));
        let max_mb: u64 = std::env::var("VICTORY_DIAG_MAX_MB")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(256);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let session_id = format!("s-{}-{stamp}", std::process::id());
        let dir = base.join(&session_id);
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("session.open"), &session_id);
        // The effective environment the process actually sees (after every default
        // it applies). The workbench reconciles it with the manifest; it is not a copy
        // of any default list.
        let mut env = env_pairs();
        env.sort();
        let mut body = format!(
            "{{\"schema\":\"victory.diag.env.v1\",\"session_id\":{},\"vars\":[",
            json_str(&session_id)
        );
        for (i, (k, v)) in env.iter().enumerate() {
            if i > 0 {
                body.push(',');
            }
            body.push_str(&format!(
                "{{\"name\":{},\"value\":{}}}",
                json_str(k),
                json_str(v)
            ));
        }
        body.push_str("]}");
        let _ = fs::write(dir.join("effective_env.json"), body);
        let header = format!(
            "{{\"schema\":\"{SCHEMA}\",\"event\":\"SESSION_HEADER\",\"session_id\":\"{session_id}\",\"build_hash\":\"{}\",\"config_hash\":\"{}\",\"visual_config_hash\":\"{}\",\"visual_vars_version\":{VISUAL_VARS_VERSION},\"pid\":{},\"started_unix\":{stamp}}}",
            build_hash(),
            config_hash(),
            visual_config_hash(),
            std::process::id()
        );
        Session {
            dir,
            max_bytes: max_mb * 1024 * 1024,
            file: None,
            written: 0,
            frames: 0,
            totals: [0; CODES],
            seen: 0,
            header,
        }
    }

    fn file_path(&self, n: u32) -> PathBuf {
        if n == 0 {
            self.dir.join("telemetry.jsonl")
        } else {
            self.dir.join(format!("telemetry.{n}.jsonl"))
        }
    }

    fn write_line(&mut self, line: &str) {
        if self.file.is_none() || self.written + line.len() as u64 + 1 > self.max_bytes {
            self.rotate();
        }
        if let Some(f) = self.file.as_mut() {
            let _ = f.write_all(line.as_bytes());
            let _ = f.write_all(b"\n");
            self.written += line.len() as u64 + 1;
        }
    }

    /// Opens the next free `telemetry[.N].jsonl`, starting it with the session header.
    fn rotate(&mut self) {
        let n = (0..).find(|k| !self.file_path(*k).exists()).unwrap_or(0);
        let path = self.file_path(n);
        if let Ok(f) = OpenOptions::new().create(true).append(true).open(path) {
            self.file = Some(f);
            self.written = 0;
            let header = self.header.clone();
            self.write_line(&header);
        }
    }

    fn summary(&self, closed: bool) -> String {
        let mut s = format!(
            "{{\"schema\":\"{SCHEMA}\",\"closed\":{closed},\"frames\":{},\"drop_totals\":{{",
            self.frames
        );
        let mut first = true;
        for c in 0..CODES {
            if self.totals[c] > 0 {
                if !first {
                    s.push(',');
                }
                first = false;
                s.push_str(&format!("\"{}\":{}", DROP_CODES[c], self.totals[c]));
            }
        }
        // Closes drop_totals, adds the per-pipeline section, closes the object.
        s.push('}');
        if let Some(counts) = PIPE_COUNTS.get() {
            s.push_str(&detailed_json(counts));
        }
        s.push('}');
        s
    }

    /// Takes one frame: counts totals, writes its line, and returns the alerts it
    /// raises. An alert is raised once per code per session (first occurrence),
    /// and for each frame whose accounting does not close.
    fn accept(&mut self, sent: &Sent) -> Vec<String> {
        self.frames += 1;
        let mismatch = sent.frame.accounting();
        let line = frame_line(&sent.frame, sent.frame_ms, &sent.input, mismatch);
        let mut alerts = Vec::new();
        for c in 0..CODES {
            let n = sent.frame.drops[c] + sent.frame.ind_drops[c];
            self.totals[c] += n;
            let bit = 1u32 << c;
            if n > 0 && self.seen & bit == 0 {
                self.seen |= bit;
                alerts.push(format!("NEW {} in frame {}", DROP_CODES[c], self.frames));
            }
        }
        if let Some(d) = mismatch {
            alerts.push(format!(
                "DROP_ACCOUNTING_MISMATCH difference {d} in frame {}",
                self.frames
            ));
        }
        self.write_line(&line);
        alerts
    }

    /// Writer loop. Ends on `Finish` (closed: true, marker removed) or when every
    /// sender is gone without it (an unexpected end: summary says closed: false and
    /// `session.open` stays behind for the next run to report).
    fn run(mut self, rx: mpsc::Receiver<Msg>) {
        let mut finished = false;
        while let Ok(msg) = rx.recv() {
            match msg {
                Msg::Frame(sent) => {
                    for alert in self.accept(&sent) {
                        tracing::warn!(target: "victory::diag", "{alert}");
                    }
                    if self.frames % 60 == 0 {
                        tracing::info!(target: "victory::diag", "{}", console_line(&sent.frame, sent.frame_ms, self.frames));
                        let _ =
                            fs::write(self.dir.join("session_summary.json"), self.summary(false));
                    }
                }
                Msg::Finish => {
                    finished = true;
                    break;
                }
            }
        }
        let _ = fs::write(
            self.dir.join("session_summary.json"),
            self.summary(finished),
        );
        if finished {
            let _ = fs::remove_file(self.dir.join("session.open"));
        }
    }
}

/// One compact console line, every 60 frames.
fn console_line(f: &Frame, frame_ms: Option<f64>, frame: u64) -> String {
    let fps = frame_ms.map_or(0.0, |ms| 1e3 / ms.max(1e-9));
    format!(
        "FRAME {frame} | FPS {fps:.1} | DRAWS {} | DROPS {} | SKIPS {} | RT {}",
        f.requested,
        f.unintentional(),
        f.skips_intentional() - f.rt_left_out,
        f.rt_left_out
    )
}

/// A JSON string literal (escapes quotes, backslashes and control characters).
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// SHA-256 of the running executable (the same identity the workbench records).
fn build_hash() -> String {
    use sha2::{Digest, Sha256};
    std::env::current_exe()
        .ok()
        .and_then(|p| fs::read(p).ok())
        .map(|b| {
            let mut h = Sha256::new();
            h.update(&b);
            h.finalize()
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect::<String>()
        })
        .unwrap_or_else(|| "unknown".into())
}

/// Version of the visual variable list. Bump it when that list changes, so a
/// hash from an older list cannot pass for a new one.
pub const VISUAL_VARS_VERSION: u32 = 1;

/// Variables that change the picture or its fidelity (exact names).
pub const VISUAL_VARS: &[&str] = &[
    "VICTORY_AMBIENT",
    "VICTORY_AMBIENT_AIR",
    "VICTORY_AMBIENT_SPECULAR",
    "VICTORY_ACTIVATE_RAYS",
    "VICTORY_BVH_BUILDER",
    "VICTORY_DLSS",
    "VICTORY_DLSS_MODE",
    "VICTORY_EARLY_DEPTH",
    "VICTORY_FRAMEGEN",
    "VICTORY_FRAMEGEN_X",
    "VICTORY_FRAME_INTERVAL_MS",
    "VICTORY_HOST_WAVE",
    "VICTORY_LEAVE_OUT",
    "VICTORY_NATIVE_1440P",
    "VICTORY_SKIP_PIPELINES",
    "VICTORY_WATER_LIGHT",
];

/// Families whose every member is visual (prefix match).
pub const VISUAL_PREFIXES: &[&str] = &["VICTORY_WAVE_", "VICTORY_TEXTURE_"];

/// Whether `name` belongs to the visual list.
pub fn is_visual(name: &str) -> bool {
    VISUAL_VARS.contains(&name) || VISUAL_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// BLAKE3 over every `VICTORY_*` pair, sorted: the whole configuration.
pub fn config_hash_of(pairs: &[(String, String)]) -> String {
    hash_pairs(pairs.iter().filter(|(k, _)| k.starts_with("VICTORY_")))
}

/// BLAKE3 over the visual subset only (see [`VISUAL_VARS`]); a variable outside it
/// never changes this hash, whatever its value.
pub fn visual_config_hash_of(pairs: &[(String, String)]) -> String {
    hash_pairs(pairs.iter().filter(|(k, _)| is_visual(k)))
}

fn hash_pairs<'a>(pairs: impl Iterator<Item = &'a (String, String)>) -> String {
    let mut sorted: Vec<&(String, String)> = pairs.collect();
    sorted.sort();
    let mut text = format!("v{VISUAL_VARS_VERSION}\n");
    for (k, v) in sorted {
        text.push_str(&format!("{k}={v}\n"));
    }
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

fn env_pairs() -> Vec<(String, String)> {
    std::env::vars()
        .filter(|(k, _)| k.starts_with("VICTORY_"))
        .collect()
}

fn config_hash() -> String {
    config_hash_of(&env_pairs())
}

fn visual_config_hash() -> String {
    visual_config_hash_of(&env_pairs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounting_closes_when_every_draw_is_counted_once() {
        let mut f = Frame {
            requested: 10,
            executed: 6,
            ..Frame::default()
        };
        f.drops[Drop::PipelinePending as usize] = 2;
        f.drops[Drop::IntentionalLeaveOut as usize] = 1;
        f.rt_left_out = 1;
        assert_eq!(f.accounting(), None);
    }

    #[test]
    fn rt_and_leave_out_are_not_failures() {
        let mut f = Frame {
            requested: 4,
            executed: 1,
            ..Frame::default()
        };
        f.drops[Drop::IntentionalLeaveOut as usize] = 1;
        f.rt_left_out = 2;
        assert_eq!(f.unintentional(), 0);
        assert_eq!(f.skips_intentional(), 3);
        assert_eq!(f.accounting(), None);
    }

    #[test]
    fn mismatch_is_reported_with_its_difference() {
        let f = Frame {
            requested: 5,
            executed: 3,
            ..Frame::default()
        };
        assert_eq!(f.accounting(), Some(2));
    }

    #[test]
    fn counters_are_exact_under_concurrency() {
        let _ = take_frame();
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..10_000 {
                        draw_requested();
                        drop_code(Drop::PipelinePending);
                    }
                });
            }
        });
        let f = take_frame();
        assert_eq!(f.requested, 80_000);
        assert_eq!(f.drops[Drop::PipelinePending as usize], 80_000);
    }

    #[test]
    fn frame_line_carries_codes_and_omits_unmeasured_fields() {
        let mut f = Frame {
            requested: 3,
            executed: 1,
            ..Frame::default()
        };
        f.drops[Drop::PipelineRefused as usize] = 2;
        let input = FrameIn {
            cpu_prepare_ms: Some(1.0),
            ..FrameIn::default()
        };
        let line = frame_line(&f, Some(40.0), &input, f.accounting());
        assert!(line.starts_with('{') && line.ends_with('}'));
        assert!(line.contains("\"PIPELINE_REFUSED\":2"));
        assert!(line.contains("\"draws_requested\":3"));
        assert!(line.contains("\"gpu_frame_ms\":\"GPU_TIMING_UNAVAILABLE\""));
        assert!(
            !line.contains("copy_ms"),
            "unmeasured fields are omitted, not zero"
        );
        assert_eq!(
            line.contains("DROP_ACCOUNTING_MISMATCH"),
            f.accounting().is_some()
        );
    }

    #[test]
    fn summary_sums_totals_from_frames() {
        let mut s = Session {
            dir: std::env::temp_dir().join("victory-diag-test-summary"),
            max_bytes: 1 << 20,
            file: None,
            written: 0,
            frames: 0,
            totals: [0; CODES],
            seen: 0,
            header: String::new(),
        };
        let mut a = Frame::default();
        a.drops[Drop::PipelinePending as usize] = 4;
        a.drops[Drop::BindFailed as usize] = 1;
        let mut b = Frame::default();
        b.drops[Drop::PipelinePending as usize] = 6;
        for f in [a, b] {
            for c in 0..CODES {
                s.totals[c] += f.drops[c];
            }
        }
        assert_eq!(s.totals[Drop::PipelinePending as usize], 10);
        assert!(s.summary(true).contains("\"PIPELINE_PENDING\":10"));
    }

    #[test]
    fn rotation_keeps_each_file_self_describing() {
        let dir = std::env::temp_dir().join(format!("victory-diag-rot-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut s = Session {
            dir: dir.clone(),
            max_bytes: 300,
            file: None,
            written: 0,
            frames: 0,
            totals: [0; CODES],
            seen: 0,
            header: "{\"event\":\"SESSION_HEADER\"}".into(),
        };
        for i in 0..20 {
            s.write_line(&format!(
                "{{\"i\":{i},\"pad\":\"xxxxxxxxxxxxxxxxxxxxxxxx\"}}"
            ));
        }
        let files: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        assert!(files.len() > 1, "expected rotation");
        for p in files
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        {
            let text = fs::read_to_string(p).unwrap();
            assert!(text.lines().next().unwrap().contains("SESSION_HEADER"));
            for line in text.lines() {
                assert!(line.starts_with('{') && line.ends_with('}'));
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }

    fn test_session(dir: PathBuf) -> Session {
        Session {
            dir,
            max_bytes: 1 << 20,
            file: None,
            written: 0,
            frames: 0,
            totals: [0; CODES],
            seen: 0,
            header: "{\"event\":\"SESSION_HEADER\"}".into(),
        }
    }

    fn sent_with(drops: &[(Drop, u64)], requested: u64, executed: u64) -> Sent {
        let mut f = Frame {
            requested,
            executed,
            ..Frame::default()
        };
        for (c, n) in drops {
            f.drops[*c as usize] = *n;
        }
        Sent {
            frame: f,
            frame_ms: Some(16.6),
            input: FrameIn::default(),
        }
    }

    #[test]
    fn first_occurrence_alerts_once_per_code() {
        let mut s = test_session(
            std::env::temp_dir().join(format!("victory-diag-dedup-{}", std::process::id())),
        );
        let a = s.accept(&sent_with(&[(Drop::PipelinePending, 3)], 3, 0));
        let b = s.accept(&sent_with(&[(Drop::PipelinePending, 5)], 5, 0));
        assert_eq!(
            a.iter()
                .filter(|x| x.starts_with("NEW PIPELINE_PENDING"))
                .count(),
            1
        );
        assert_eq!(
            b.iter()
                .filter(|x| x.starts_with("NEW PIPELINE_PENDING"))
                .count(),
            0
        );
        assert_eq!(s.totals[Drop::PipelinePending as usize], 8);
    }

    #[test]
    fn mismatch_alert_is_raised_each_frame_it_happens() {
        let mut s = test_session(
            std::env::temp_dir().join(format!("victory-diag-mis-{}", std::process::id())),
        );
        let a = s.accept(&sent_with(&[], 5, 3));
        assert!(
            a.iter()
                .any(|x| x.starts_with("DROP_ACCOUNTING_MISMATCH difference 2"))
        );
    }

    #[test]
    fn unexpected_end_is_not_reported_as_closed() {
        let dir =
            std::env::temp_dir().join(format!("victory-diag-unexpected-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.open"), "s-test").unwrap();
        let (tx, rx) = mpsc::channel::<Msg>();
        let s = test_session(dir.clone());
        let handle = std::thread::spawn(move || s.run(rx));
        tx.send(Msg::Frame(Box::new(sent_with(&[], 1, 1)))).unwrap();
        drop(tx); // every sender gone, no Finish: the process ended without closing
        handle.join().unwrap();
        let summary = fs::read_to_string(dir.join("session_summary.json")).unwrap();
        assert!(summary.contains("\"closed\":false"));
        assert!(
            dir.join("session.open").exists(),
            "the marker stays for the next run to see"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn finish_marks_the_session_closed_and_removes_the_marker() {
        let dir = std::env::temp_dir().join(format!("victory-diag-finish-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.open"), "s-test").unwrap();
        let (tx, rx) = mpsc::channel::<Msg>();
        let s = test_session(dir.clone());
        let handle = std::thread::spawn(move || s.run(rx));
        tx.send(Msg::Finish).unwrap();
        handle.join().unwrap();
        let summary = fs::read_to_string(dir.join("session_summary.json")).unwrap();
        assert!(summary.contains("\"closed\":true"));
        assert!(!dir.join("session.open").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn hashes_do_not_depend_on_variable_order() {
        let a = pairs(&[("VICTORY_DLSS", "1"), ("VICTORY_WAVE_LOCAL", "0")]);
        let b = pairs(&[("VICTORY_WAVE_LOCAL", "0"), ("VICTORY_DLSS", "1")]);
        assert_eq!(config_hash_of(&a), config_hash_of(&b));
        assert_eq!(visual_config_hash_of(&a), visual_config_hash_of(&b));
    }

    #[test]
    fn visual_change_moves_the_visual_hash_and_the_config_hash() {
        let a = pairs(&[("VICTORY_DLSS", "1")]);
        let b = pairs(&[("VICTORY_DLSS", "0")]);
        assert_ne!(visual_config_hash_of(&a), visual_config_hash_of(&b));
        assert_ne!(config_hash_of(&a), config_hash_of(&b));
    }

    #[test]
    fn non_visual_change_keeps_the_visual_hash_but_moves_the_config_hash() {
        let a = pairs(&[("VICTORY_DLSS", "1"), ("VICTORY_PIPELINE_WORKERS", "8")]);
        let b = pairs(&[("VICTORY_DLSS", "1"), ("VICTORY_PIPELINE_WORKERS", "12")]);
        assert_eq!(visual_config_hash_of(&a), visual_config_hash_of(&b));
        assert_ne!(config_hash_of(&a), config_hash_of(&b));
    }

    #[test]
    fn indirect_known_counts_close_and_stay_complete() {
        let mut f = Frame {
            ind_calls: 2,
            ind_max: 14,
            ind_requested: 14,
            ind_executed: 6,
            ..Frame::default()
        };
        f.ind_drops[Drop::PipelinePending as usize] = 4;
        f.ind_drops[Drop::RtUnavailable as usize] = 4;
        assert_eq!(f.accounting(), None);
        assert_eq!(f.accounting_status(), AccountingStatus::Complete);
        assert_eq!(f.rt_left_out_total(), 4);
    }

    #[test]
    fn unknown_indirect_count_is_partial_never_a_mismatch() {
        let f = Frame {
            ind_calls: 1,
            ind_max: 64,
            ind_count_unknown: 1,
            ..Frame::default()
        };
        assert_eq!(f.accounting(), None, "no requested count was added");
        assert_eq!(f.accounting_status(), AccountingStatus::Partial);
    }

    #[test]
    fn direct_complete_and_indirect_partial_is_partial() {
        let f = Frame {
            requested: 10,
            executed: 10,
            ind_calls: 1,
            ind_count_unknown: 1,
            ..Frame::default()
        };
        assert_eq!(f.accounting_status(), AccountingStatus::Partial);
    }

    #[test]
    fn zero_commands_is_complete() {
        let f = Frame {
            ind_calls: 1,
            ind_max: 0,
            ..Frame::default()
        };
        assert_eq!(f.accounting_status(), AccountingStatus::Complete);
    }

    #[test]
    fn real_indirect_mismatch_is_reported() {
        let f = Frame {
            ind_requested: 5,
            ind_executed: 3,
            ..Frame::default()
        };
        assert_eq!(f.accounting(), Some(2));
        assert_eq!(f.accounting_status(), AccountingStatus::Mismatch);
    }

    #[test]
    fn indirect_unintentional_drop_counts_as_failure_not_skip() {
        let mut f = Frame {
            ind_requested: 4,
            ..Frame::default()
        };
        f.ind_drops[Drop::PipelineRefused as usize] = 4;
        assert_eq!(f.unintentional(), 4);
        assert_eq!(f.skips_intentional(), 0);
        assert_eq!(f.accounting(), None);
    }

    #[test]
    fn kinds_map_to_their_signature_class() {
        assert_eq!(kind_index(0), 0);
        assert_eq!(kind_index(1), 1);
        assert_eq!(kind_index(2), 2);
        assert_eq!(kind_index(10), 3);
        assert_eq!(kind_index(7), 4);
    }

    #[test]
    fn drops_attribute_to_their_pipeline_and_failed_shader() {
        let idx = register_pipeline(
            "aa".repeat(16),
            vec![("compute".into(), "deadbeef00000001".into())],
        );
        count_pipeline(idx, Drop::PipelinePending);
        count_pipeline(idx, Drop::PipelinePending);
        shader_failed(
            "deadbeef00000001",
            "compute",
            "no wave32 lowering for this wave64 program is not supported",
        );
        let json = detailed_json(pipe_counts());
        assert!(
            json.contains("\"WAVE64_NO_LOWERING\""),
            "failed shader classified: {json}"
        );
        assert!(
            json.contains("\"pending_or_refused_drops\":2"),
            "its pipelines' drops: {json}"
        );
        assert!(json.contains(&"aa".repeat(16)), "pipeline id present");
    }

    /// Golden vector shared with `launcher/core` (`manifest::tests::golden_hashes_match_the_diagnostics_crate`).
    #[test]
    fn golden_hashes_match_the_launcher_crate() {
        let p = pairs(&[
            ("VICTORY_DLSS", "1"),
            ("VICTORY_WAVE_LOCAL", "0"),
            ("VICTORY_PIPELINE_WORKERS", "12"),
        ]);
        assert_eq!(
            config_hash_of(&p),
            "59c77d52022a4909dff4bb847013df8941ca6330242ec27bb12631af9126a76c"
        );
        assert_eq!(
            visual_config_hash_of(&p),
            "7e8324185915d9f867e1294f28f59483cb4fedb4f8af6162f1424e3ec3df56c2"
        );
    }

    #[test]
    fn prefix_families_are_visual() {
        assert!(is_visual("VICTORY_TEXTURE_POOL"));
        assert!(is_visual("VICTORY_WAVE_OWN_BITS"));
        assert!(!is_visual("VICTORY_PIPELINE_WORKERS"));
    }

    /// Synthetic overhead at ~5,000 draws per frame, diagnostics counters on the
    /// draw path against the same loop without them. Run it in release:
    /// `cargo test --release --features diagnostics --lib diag::tests::bench_ -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_basic_counters_at_5000_draws_per_frame() {
        const FRAMES: u32 = 2_000;
        const DRAWS: u32 = 5_000;
        let t = std::time::Instant::now();
        for _ in 0..FRAMES {
            for i in 0..DRAWS {
                std::hint::black_box(i);
            }
        }
        let base = t.elapsed();
        let _ = take_frame();
        let t = std::time::Instant::now();
        for _ in 0..FRAMES {
            for i in 0..DRAWS {
                draw_requested();
                if i % 16 == 0 {
                    drop_code(Drop::PipelinePending);
                } else {
                    draw_executed();
                }
                std::hint::black_box(i);
            }
            let _ = take_frame();
        }
        let on = t.elapsed();
        let per_frame_us = (on.as_secs_f64() - base.as_secs_f64()) * 1e6 / f64::from(FRAMES);
        println!(
            "BENCH per-frame overhead: {per_frame_us:.2} us ({DRAWS} draws/frame, {FRAMES} frames)"
        );
        assert!(
            per_frame_us / 1e3 < 0.1,
            "overhead above 0.1 ms per frame: {per_frame_us:.2} us"
        );
    }
}
