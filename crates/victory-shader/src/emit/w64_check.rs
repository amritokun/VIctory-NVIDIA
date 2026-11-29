// SPDX-License-Identifier: GPL-3.0-or-later
//! The group verifier ([`super::verify_groups`]) as a **report-only checker** of
//! the wave64 forms the translator picks on a host of 32-lane waves.
//!
//! `VICTORY_WAVE_VERIFY=check` (off when unset or any other value): after each translation in
//! a barrier-inserting form the checker proves the program the lowering actually lowered and
//! writes one `W64-VERIFY` line to stderr: `pass`, `fail` (with the refusal and the IR block),
//! or `unmodelled` (with the reason). **It never changes which form runs or what is emitted**:
//! the only state it keeps is thread-local and read by itself; with the switch off the lowering
//! notes nothing and no check runs.
//!
//! Hook points: the success return of `widen` (emit/mod.rs), which is where
//! every wave-wide form is accepted: modes All, SafeSingleWave and DriverLoop, `with_wide_fallback`'s
//! form (the same `widen` with the fallback flag set), `lower::with_half_meets`' defrag form and
//! `lower::pair`'s pair meetings; and `folded` (the fold liveness light check, groups of several
//! console waves only).
//!
//! The model, per form:
//! - **One console wave to a group** (`threads == 64`, two host waves): the waves of the proof
//!   are the two host halves. A branch the structure takes wave-wide (`Structured::wide`, not
//!   `host_wide`) is decided by both halves together (the exchanged mask): a group vote with no
//!   barriers of its own (its exchange barriers are counted in its block). Every other branch is
//!   group-uniform only by the verifier's own value analysis. `LOOP_LIMIT` stops a lane by
//!   leaving the program (`Lower::abort_block`): [`LimitStop::OutOfProgram`].
//! - **Fold** (one host wave is one console wave): the verifier's model as is, wave-wide branches
//!   per wave (no vote), [`LimitStop::OutOfProgram`].
//! - **Spin meetings** (pair meetings, half meets): not modelled yet. Reported `unmodelled`.
//!
//! Barrier counts are the group-waiting barriers the lowering emitted per IR block (mode bit 0),
//! before `bitcode::opt`. #42's dedup (`BARRIERS`, 256) only drops barriers inside one DXIL
//! block; its effect per program is measured by a census (`VICTORY_SHADER_CENSUS`, with and without bit 256), not here.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use super::verify_groups::{self, LimitStop, Lowered};
use crate::ir::Program;
use crate::native::{ComputeIo, NativeProgram, StageIo};

/// `VICTORY_WAVE_VERIFY=check`.
pub(crate) fn on() -> bool {
    #[cfg(test)]
    if let Some(v) = TEST_ON.get() {
        return v;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WAVE_VERIFY").is_some_and(|v| v == "check"))
}

#[cfg(test)]
thread_local! {
    pub(crate) static TEST_ON: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// The mutation probe: a checker that passes everything (the tests must catch it).
    pub(crate) static MUTANT_ALWAYS_PASS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What one lowering run emitted at the group level.
#[derive(Debug, Clone, Default)]
pub(crate) struct Run {
    /// The container (digest) whose program was lowered.
    pub digest: [u8; 16],
    /// The IR program that was lowered.
    pub p: Option<Program>,
    /// Its structure's wave-wide branches, and those of them each host wave decides itself.
    pub wide: HashSet<usize>,
    pub host_wide: HashSet<usize>,
    /// Group-waiting barriers per IR block.
    pub waits: HashMap<usize, u32>,
    /// Spin meetings (pair meetings, half meets) emitted.
    pub spins: u32,
}

thread_local! {
    /// The structure of the program `emit_program_plain` is about to lower.
    static PENDING: RefCell<Option<Run>> = const { RefCell::new(None) };
    /// The lowering in progress.
    static RUN: RefCell<Option<Run>> = const { RefCell::new(None) };
    /// The last lowering that finished.
    static LAST: RefCell<Option<Run>> = const { RefCell::new(None) };
}

/// Clears [`PENDING`] when `emit_program_plain` returns (a lowering
/// that no `pending` names must not be checked against the previous program's IR).
pub(super) struct Pending;

impl Drop for Pending {
    fn drop(&mut self) {
        PENDING.set(None);
    }
}

/// `emit_program_plain` is about to lower `p` (of container `digest`) with `st`; noted until
/// the returned guard drops.
pub(super) fn pending(p: &Program, st: &crate::structure::Structured, digest: &[u8; 16]) -> Option<Pending> {
    if !on() {
        return None;
    }
    PENDING.set(Some(Run {
        digest: *digest,
        p: Some(p.clone()),
        wide: st.wide.clone(),
        host_wide: st.host_wide.clone(),
        ..Run::default()
    }));
    Some(Pending)
}

/// A lowering run starts (`Lower::run`; a retry of the same lowering starts again from the same
/// note). Without a note the run carries no program, and its check is `unmodelled`.
pub(super) fn begin() {
    if !on() {
        return;
    }
    let base = PENDING.with_borrow(|p| p.clone()).unwrap_or_default();
    RUN.set(Some(base));
}

/// A new container is being translated: nothing of the one before is checked for it.
pub(super) fn new_program() {
    if !on() {
        return;
    }
    PENDING.set(None);
    RUN.set(None);
    LAST.set(None);
}

/// A group-waiting barrier in IR block `ir`.
pub(super) fn wait(ir: usize) {
    RUN.with_borrow_mut(|r| {
        if let Some(r) = r {
            *r.waits.entry(ir).or_insert(0) += 1;
        }
    });
}

/// A spin meeting.
pub(super) fn spin() {
    RUN.with_borrow_mut(|r| {
        if let Some(r) = r {
            r.spins += 1;
        }
    });
}

/// The lowering run finished.
pub(super) fn finish() {
    if let Some(r) = RUN.take() {
        LAST.set(Some(r));
    }
}

/// The last finished run (taken).
pub(super) fn take_last() -> Option<Run> {
    LAST.take()
}

/// Puts back a run [`take_last`] took (the one a caller chose of two).
pub(super) fn put_last(r: Option<Run>) {
    LAST.set(r);
}

/// The forms the checker sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    WideAll,
    WideFallback,
    SafeSingleWave,
    DriverLoop,
    HalfMeets,
    PairMeetings,
    Folded,
}

impl Form {
    fn label(self) -> &'static str {
        match self {
            Form::WideAll => "wide-all",
            Form::WideFallback => "wide-fallback",
            Form::SafeSingleWave => "safe-single-wave",
            Form::DriverLoop => "driver-loop",
            Form::HalfMeets => "half-meets",
            Form::PairMeetings => "pair-meetings",
            Form::Folded => "folded",
        }
    }
}

/// The checker's verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Verdict {
    Pass { sites: usize, barriers: u32 },
    Fail { what: &'static str, offset: usize, barriers: u32, detail: String },
    Unmodelled(&'static str),
}

impl Verdict {
    fn text(&self) -> String {
        match self {
            Verdict::Pass { sites, barriers } => format!("pass sites={sites} waits={barriers}"),
            Verdict::Fail { what, offset, barriers, detail } => {
                format!("fail waits={barriers} at={offset:#x} {detail} why={what}")
            }
            Verdict::Unmodelled(why) => format!("unmodelled why={why}"),
        }
    }
}

/// The verdict for `run`, a translation in `form` of a program with groups of `cs`.
pub(crate) fn verdict(form: Form, cs: &ComputeIo, run: &Run) -> Verdict {
    #[cfg(test)]
    if MUTANT_ALWAYS_PASS.get() {
        return Verdict::Pass { sites: 0, barriers: 0 };
    }
    if matches!(form, Form::HalfMeets | Form::PairMeetings) {
        return Verdict::Unmodelled("spin meetings: not modelled");
    }
    if run.spins > 0 {
        return Verdict::Unmodelled("spin meetings emitted: not modelled");
    }
    let Some(p) = &run.p else {
        return Verdict::Unmodelled("no lowered program noted");
    };
    let threads: u32 = cs.threads.iter().product();
    let barriers: u32 = run.waits.values().sum();
    let one_console_wave = form != Form::Folded;
    if one_console_wave && threads != 64 {
        return Verdict::Unmodelled("wave-wide form in a group of several console waves");
    }
    if form == Form::Folded && threads <= 32 {
        // (one host wave is the whole group: no host wave waits for another)
        return Verdict::Pass { sites: 0, barriers };
    }
    let waits = |b: usize| run.waits.get(&b).copied().unwrap_or(0);
    let never = |_: usize| false;
    let together = |b: usize| (run.wide.contains(&b) && !run.host_wide.contains(&b)).then_some(0);
    let alone = |_: usize| None;
    let low = Lowered {
        barriers: &waits,
        predicated: &never,
        vote: if one_console_wave { &together } else { &alone },
        limit: LimitStop::OutOfProgram,
    };
    match verify_groups::check(p, cs, &low) {
        Ok(proof) => Verdict::Pass { sites: proof.sites.len(), barriers },
        Err(crate::ShaderError::Unsupported { offset, what }) => {
            Verdict::Fail { what, offset, barriers, detail: divergence(p, cs, &low) }
        }
        Err(_) => Verdict::Fail { what: "verifier error", offset: 0, barriers, detail: String::new() },
    }
}

/// For a failing check, where it diverges (counts and instruction names only): the barrier
/// block, the branch it depends on (an IR block, a held exit of a wave-wide latch, or the
/// `LOOP_LIMIT` stop of a loop), and what that branch reads (each value's defining instruction,
/// and whether the value analysis calls it not group-uniform).
fn divergence(p: &Program, cs: &ComputeIo, low: &Lowered) -> String {
    use verify_groups::Refusal;
    let (g, tainted) = verify_groups::graph_of(p, cs, low);
    let Ok((limited, origin)) = verify_groups::with_limit_stops(&g, low.limit) else {
        return String::from("detail=limit-stops");
    };
    let o = |b: usize| origin.get(b).copied().unwrap_or(b);
    let Err(Refusal::Divergent { node, branch }) = verify_groups::verify(&limited) else {
        return String::from("detail=not-divergent");
    };
    let n = p.blocks.len();
    let def = |v: crate::ir::Value| -> String {
        for (b, block) in p.blocks.iter().enumerate() {
            if block.phis.iter().any(|ph| ph.value == v) {
                return format!("phi@B{b}");
            }
            for inst in &block.insts {
                if inst.writes.iter().any(|w| w.1 == v) {
                    return format!("{}@B{b}", inst.name());
                }
            }
        }
        String::from("input")
    };
    let what = if branch < n {
        let reads: Vec<String> = p.blocks[branch]
            .insts
            .last()
            .map(|i| {
                i.reads
                    .iter()
                    .map(|r| format!("{}{}", def(r.1), if tainted.contains(&r.1) { "*" } else { "" }))
                    .collect()
            })
            .unwrap_or_default();
        let name = p.blocks[branch].insts.last().map_or("?", |i| i.name());
        format!("branch=B{branch}({name}) reads=[{}] roots=[{}]", reads.join(","), roots(p, &tainted, branch).join(","))
    } else if branch < g.nodes.len() {
        format!("branch=held-exit#{branch}")
    } else {
        format!("branch=limit-stop(loop B{})", o(branch))
    };
    format!("detail=barrier@B{} {what}", o(node))
}

/// Where the value analysis's "not group-uniform" of branch `b`'s condition comes from: back
/// through the tainted values' definitions (and phis) to the instructions or inputs that start
/// it, by kind (instruction names, `input:<reg>`, `join@B<n>` for a phi tainted at a join or in a
/// loop decided per wave). At most 12 kinds.
fn roots(p: &Program, tainted: &HashSet<crate::ir::Value>, b: usize) -> Vec<String> {
    use crate::ir::Value;
    let mut defs: HashMap<Value, (usize, usize)> = HashMap::new();
    let mut phis: HashMap<Value, (usize, usize)> = HashMap::new();
    for (bi, block) in p.blocks.iter().enumerate() {
        for (pi, ph) in block.phis.iter().enumerate() {
            phis.insert(ph.value, (bi, pi));
        }
        for (ii, inst) in block.insts.iter().enumerate() {
            for w in &inst.writes {
                defs.insert(w.1, (bi, ii));
            }
        }
    }
    let inputs: HashMap<Value, crate::ir::Reg> = p.inputs.iter().map(|&(r, v)| (v, r)).collect();
    let mut out: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut seen: HashSet<Value> = HashSet::new();
    let mut todo: Vec<Value> = p.blocks[b].insts.last().map(|i| i.reads.iter().map(|r| r.1).collect()).unwrap_or_default();
    while let Some(v) = todo.pop() {
        if !tainted.contains(&v) || !seen.insert(v) || out.len() >= 12 {
            continue;
        }
        if let Some(r) = inputs.get(&v) {
            out.insert(format!("input:{r:?}"));
        } else if let Some(&(bi, pi)) = phis.get(&v) {
            let args = &p.blocks[bi].phis[pi].args;
            if args.iter().any(|a| tainted.contains(a)) {
                todo.extend(args.iter().copied());
            } else {
                out.insert(format!("join@B{bi}"));
            }
        } else if let Some(&(bi, ii)) = defs.get(&v) {
            let inst = &p.blocks[bi].insts[ii];
            let from: Vec<Value> = inst.reads.iter().map(|r| r.1).filter(|r| tainted.contains(r)).collect();
            if from.is_empty() {
                // (tainted with untainted operands: the instruction itself varies, a scalar load
                // in a program that writes memory, or a value of a loop decided per wave)
                out.insert(format!("{}@B{bi}", inst.name()));
            } else {
                todo.extend(from);
            }
        }
    }
    out.into_iter().collect()
}

/// Checks the last lowering, a translation of `native` (`digest`) in `form`, and reports it.
/// Never changes anything.
pub(super) fn report(digest: &[u8; 16], native: &NativeProgram, form: Form) {
    if !on() {
        return;
    }
    let run = take_last();
    let v = match (&native.io, &run) {
        (_, Some(run)) if run.digest != *digest => Verdict::Unmodelled("the lowering noted is another program's"),
        (StageIo::Cs(cs), Some(run)) => verdict(form, cs, run),
        (_, None) => Verdict::Unmodelled("no lowering noted"),
        _ => Verdict::Unmodelled("not a compute program"),
    };
    let blocks = run.as_ref().and_then(|r| r.p.as_ref()).map_or(0, |p| p.blocks.len());
    let wide = run.as_ref().map_or(0, |r| r.wide.len());
    let digest: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let threads: u32 = match &native.io {
        StageIo::Cs(cs) => cs.threads.iter().product(),
        _ => 0,
    };
    eprintln!(
        "W64-VERIFY digest={digest} form={} threads={threads} blocks={blocks} wide={wide} {}",
        form.label(),
        v.text()
    );
    put_last(run);
}

#[cfg(test)]
#[path = "w64_check_tests.rs"]
mod tests;
