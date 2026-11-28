//! Experiments on a list's commands: the same list with something left out
//! or put otherwise.

use std::collections::{HashMap, HashSet};

use super::wire::{ALL, Barrier, Cmd, NONE, Va, slot};

/// The buffer the clamped arguments of all clamp passes lie in, in lists
/// edited by [`clamps`].
pub const RESULTS: u32 = u32::MAX - 1;
/// The buffer texels are read back through (`play::pixel`).
pub const PROBE: u32 = u32::MAX - 2;
/// A buffer of the card's that depth goes through on the way there.
pub const SCRATCH: u32 = u32::MAX - 3;

const INDIRECT_ARGUMENT: i32 = 0x200;
const UNORDERED_ACCESS: i32 = 0x8;
const COPY_SOURCE: i32 = 0x800;

/// Drops what runs a pipeline of `psos`; how many commands that were.
pub fn skip_pipelines(cmds: Vec<Cmd>, psos: &HashSet<u32>) -> (Vec<Cmd>, u32) {
    let mut bound = NONE;
    let mut dropped = 0;
    let out = cmds
        .into_iter()
        .filter(|c| {
            if let Cmd::Pipeline { pso } = c {
                bound = *pso;
            }
            let drop = c.runs_shaders() && psos.contains(&bound);
            dropped += u32::from(drop);
            !drop
        })
        .collect();
    (out, dropped)
}

/// Drops unordered-access barriers; how many.
pub fn no_uav_barriers(cmds: Vec<Cmd>) -> (Vec<Cmd>, u32) {
    let mut dropped = 0;
    let out = cmds
        .into_iter()
        .filter_map(|c| match c {
            Cmd::Barriers { mut all } => {
                let n = all.len();
                all.retain(|b| !matches!(b, Barrier::Uav { .. }));
                dropped += (n - all.len()) as u32;
                (!all.is_empty()).then_some(Cmd::Barriers { all })
            }
            c => Some(c),
        })
        .collect();
    (out, dropped)
}

/// Barriers only: what a list left out still does to the states of
/// resources.
pub fn barriers_only(cmds: Vec<Cmd>) -> Vec<Cmd> {
    cmds.into_iter()
        .filter(Cmd::is_barrier)
        .collect()
}

/// Joins the barrier calls with no work between them into one; how many
/// calls that saved.
pub fn merge_barriers(cmds: Vec<Cmd>) -> (Vec<Cmd>, u32) {
    let mut out: Vec<Cmd> = Vec::with_capacity(cmds.len());
    let mut open: Option<usize> = None;
    let mut saved = 0;
    for c in cmds {
        match c {
            Cmd::Barriers { all } => {
                if let Some(i) = open
                    && let Cmd::Barriers { all: have } = &mut out[i]
                {
                    for b in all {
                        join(have, b);
                    }
                    saved += 1;
                } else {
                    open = Some(out.len());
                    let mut have = Vec::new();
                    for b in all {
                        join(&mut have, b);
                    }
                    out.push(Cmd::Barriers { all: have });
                }
            }
            c => {
                if c.works()
                    || c.is_barrier()
                    || matches!(c, Cmd::BeginQuery { .. } | Cmd::EndQuery { .. })
                {
                    open = None;
                }
                out.push(c);
            }
        }
    }
    out.retain(|c| !matches!(c, Cmd::Barriers { all } if all.is_empty()));
    (out, saved)
}

/// Adds a barrier to a call's.
fn join(have: &mut Vec<Barrier>, b: Barrier) {
    match b {
        Barrier::Uav { res, .. } => {
            let covered = have
                .iter()
                .any(|h| matches!(h, Barrier::Uav { res: r, .. } if *r == res || *r == NONE));
            if covered {
                return;
            }
            if res == NONE {
                have.retain(|h| !matches!(h, Barrier::Uav { .. }));
            }
            have.push(b);
        }
        Barrier::Transition {
            flags: 0,
            res,
            sub,
            before,
            after,
        } => {
            // The last one of this resource, if it is of the same part of it.
            let last = have
                .iter()
                .rposition(|h| matches!(h, Barrier::Transition { res: r, .. } if *r == res));
            if let Some(i) = last
                && let Barrier::Transition {
                    flags: 0,
                    sub: s,
                    before: first,
                    after: until,
                    ..
                } = have[i]
                && s == sub
                && until == before
            {
                if first != after {
                    have[i] = Barrier::Transition {
                        flags: 0,
                        res,
                        sub,
                        before: first,
                        after,
                    };
                } else {
                    have.remove(i);
                    if after == UNORDERED_ACCESS {
                        // Still a wait for the writes before.
                        join(have, Barrier::Uav { flags: 0, res });
                    }
                }
                return;
            }
            have.push(b);
        }
        b => have.push(b),
    }
}

/// A clamp pass of ours found in a list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clamp {
    /// The command that dispatches it.
    pub at: usize,
    /// The scratch buffer it writes the arguments to, from its start.
    pub scratch: u32,
    pub bytes: u64,
    /// Where its arguments are in [`RESULTS`].
    pub result: u64,
}

/// The clamp passes of a list (`psos`: the clamp's pipelines), given places
/// in the results from `next` on.
pub fn find_clamps(cmds: &[Cmd], psos: &HashSet<u32>, next: &mut u64) -> Vec<Clamp> {
    let (mut bound, mut constants, mut to) = (NONE, [0u32; 6], None);
    let mut found = Vec::new();
    for (at, c) in cmds.iter().enumerate() {
        match c {
            Cmd::Pipeline { pso } => bound = *pso,
            Cmd::Constants {
                graphics: false,
                param: 0,
                offset,
                values,
            } => {
                for (i, v) in values.iter().enumerate() {
                    if let Some(c) = constants.get_mut(*offset as usize + i) {
                        *c = *v;
                    }
                }
            }
            // The clamp's parameters: constants (kind, stride, records,
            // ...), arguments, count, then where it writes.
            Cmd::RootView {
                graphics: false,
                param: 3,
                va: Va::At { res, offset: 0 },
                ..
            } => to = Some(*res),
            Cmd::Dispatch { .. } if psos.contains(&bound) => {
                if let Some(scratch) = to {
                    let bytes = u64::from(constants[1]) * u64::from(constants[2]);
                    found.push(Clamp {
                        at,
                        scratch,
                        bytes,
                        result: *next,
                    });
                    *next += bytes.next_multiple_of(256);
                }
            }
            _ => {}
        }
    }
    found
}

/// The list with a copy of what each clamp wrote into the results.
pub fn keep_clamped(cmds: Vec<Cmd>, clamps: &[Clamp]) -> Vec<Cmd> {
    let mut out = Vec::with_capacity(cmds.len() + 3 * clamps.len());
    let mut open: Option<Clamp> = None;
    for (at, c) in cmds.into_iter().enumerate() {
        if let Some(clamp) = clamps.iter().find(|c| c.at == at) {
            open = Some(*clamp);
        }
        let readable = |b: &Barrier, scratch: u32| matches!(b, Barrier::Transition { res, after: INDIRECT_ARGUMENT, .. } if *res == scratch);
        let done = match (&c, open) {
            (Cmd::Barriers { all }, Some(clamp)) => all.iter().any(|b| readable(b, clamp.scratch)),
            _ => false,
        };
        out.push(c);
        if done && let Some(clamp) = open.take() {
            let moved = |before, after| Cmd::Barriers {
                all: vec![Barrier::Transition {
                    flags: 0,
                    res: clamp.scratch,
                    sub: ALL,
                    before,
                    after,
                }],
            };
            out.push(moved(INDIRECT_ARGUMENT, COPY_SOURCE));
            out.push(Cmd::CopyBuffer {
                dst: RESULTS,
                dst_at: clamp.result,
                src: clamp.scratch,
                src_at: 0,
                len: clamp.bytes,
            });
            out.push(moved(COPY_SOURCE, INDIRECT_ARGUMENT));
        }
    }
    out
}

/// The list without its clamp passes and the barriers of their scratch
/// buffers; what they bounded is read from the results instead.
pub fn skip_clamps(cmds: Vec<Cmd>, clamps: &[Clamp]) -> Vec<Cmd> {
    let scratches: HashSet<u32> = clamps.iter().map(|c| c.scratch).collect();
    let by_at: HashMap<usize, &Clamp> = clamps.iter().map(|c| (c.at, c)).collect();
    let mut last: HashMap<u32, u64> = HashMap::new();
    let mut out = Vec::with_capacity(cmds.len());
    for (at, c) in cmds.into_iter().enumerate() {
        if let Some(clamp) = by_at.get(&at) {
            last.insert(clamp.scratch, clamp.result);
            continue;
        }
        match c {
            Cmd::Barriers { mut all } => {
                let of_scratch = |b: &Barrier| matches!(b, Barrier::Transition { res, .. } if scratches.contains(res));
                if all.iter().any(of_scratch) {
                    // The waits made with the scratch buffer's moves are the
                    // clamp's too.
                    all.retain(|b| !of_scratch(b) && !matches!(b, Barrier::Uav { res: NONE, .. }));
                }
                if !all.is_empty() {
                    out.push(Cmd::Barriers { all });
                }
            }
            Cmd::Indirect {
                signature,
                most,
                args,
                at,
                count,
                count_at,
            } if last.contains_key(&args) => {
                let result = last.get(&args).copied().unwrap_or(0);
                out.push(Cmd::Indirect {
                    signature,
                    most,
                    args: RESULTS,
                    at: result + at,
                    count,
                    count_at,
                });
            }
            c => out.push(c),
        }
    }
    out
}

/// The root signature, pipeline, run list and descriptor heap of the
/// batched compare passes (`crate::host::card_compare_table_pipeline`,
/// `crate::host::card_table_list`), in lists edited by
/// [`batch_card_passes`].
pub const CARD_ROOT: u32 = u32::MAX - 9;
pub const CARD_PSO: u32 = u32::MAX - 10;
pub const CARD_RUNS: u32 = u32::MAX - 11;
pub const CARD_HEAP: u32 = u32::MAX - 12;

/// What [`batch_card_passes`] did to a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardBatched {
    /// Passes before; after; of them runs.
    pub before: u32,
    pub after: u32,
    pub runs: u32,
    /// Of the passes: those that hash (`compare == 0`) and those that
    /// compare, before and after.
    pub hash_before: u32,
    pub hash_after: u32,
    pub compare_before: u32,
    pub compare_after: u32,
}

/// The runs of one copy in a list being batched.
struct CardGroup {
    /// The view its `now` bytes are bound as: kind, buffer, offset.
    now: (u8, u32, u64),
    /// As `now`, the hashes of its pieces from before.
    hashes: (u8, u32, u64),
    /// Where the copy starts in its piece 0, and its buffer's size.
    skew: u32,
    size: u32,
    /// By run: its first piece, its pieces, its first dword of `differs`,
    /// and its mode (`crate::host::CARD_COMPARE`'s `compare`).
    runs: Vec<(u32, u32, u32, u32)>,
}

/// The list with its hash and compare passes batched, as `crate::host` does
/// with `VICTORY_CARD_PASS_BATCH`: one dispatch for the whole list, each copy
/// an entry of the `now` and `hashes` tables and each run's record naming
/// its copy's. `descs` (kind, buffer) gets the descriptors the tables need,
/// which the lists name as [`CARD_HEAP`].
///
/// A pass takes the time of one piece however few its pieces are: replayed,
/// the capture's frame has 549 of them, 397 compares and 152 hash passes
/// after sends. The pieces hashed, the dwords of `differs` written and the
/// order of the compares of a copy are what they were (no piece is compared
/// both with and without storing its hash, so the order does not change a
/// flag).
///
/// Replayed, 549 passes become 56 and the picture is byte-identical, but the
/// frame does not change: the cost is the pieces' bytes, not the dispatches
/// (`crate::host::card_pass_batch`).
pub fn batch_card_passes(
    cmds: Vec<Cmd>,
    psos: &HashSet<u32>,
    jobs: &mut Vec<u8>,
    descs: &mut Vec<(u8, u32)>,
) -> (Vec<Cmd>, CardBatched) {
    let mut done = CardBatched::default();
    if psos.is_empty() {
        return (cmds, done);
    }
    let mut out: Vec<Cmd> = Vec::with_capacity(cmds.len());
    let mut cmds = cmds.into_iter().peekable();
    let (mut bound, mut constants) = (NONE, [0u32; 6]);
    // A stretch of the old passes: what they were, where they were, what
    // they bound, and the runs in them. A second stretch in one list
    // (which the host does not make) begins a new one.
    let mut in_segment = false;
    let mut segment_at = 0usize;
    let mut original: Vec<Cmd> = Vec::new();
    let mut groups: Vec<CardGroup> = Vec::new();
    let mut differs: Option<(u8, u32, u64)> = None;
    let (mut now, mut hashes) = (None, None);
    let mut bail = false;
    while let Some(c) = cmds.next() {
        match &c {
            // The old root signature and pipeline of the passes: replaced
            // by ours at the first of their commands.
            Cmd::RootSignature { graphics: false, .. }
                if matches!(cmds.peek(), Some(Cmd::Pipeline { pso }) if psos.contains(pso)) =>
            {
                if in_segment {
                    flush(&mut out, segment_at, std::mem::take(&mut original), &groups, differs, bail, jobs, descs, &mut done);
                }
                in_segment = true;
                segment_at = out.len();
                original.push(c);
                groups.clear();
                differs = None;
                now = None;
                hashes = None;
                bail = false;
                bound = NONE;
            }
            Cmd::Pipeline { pso } if in_segment && psos.contains(pso) => {
                bound = *pso;
                original.push(c);
            }
            // What it bound: `now` (t0), the hashes from before (u0),
            // `differs` (u1).
            Cmd::RootView {
                graphics: false,
                kind,
                param,
                va,
            } if in_segment => {
                match (param, va) {
                    (1, Va::At { res, offset }) => now = Some((*kind, *res, *offset)),
                    (2, Va::At { res, offset }) => hashes = Some((*kind, *res, *offset)),
                    (3, Va::At { res, offset }) => differs = Some((*kind, *res, *offset)),
                    _ => bail = true,
                }
                original.push(c);
            }
            Cmd::Constants {
                graphics: false,
                param: 0,
                offset,
                values,
            } if in_segment && psos.contains(&bound) => {
                for (i, v) in values.iter().enumerate() {
                    if let Some(c) = constants.get_mut(*offset as usize + i) {
                        *c = *v;
                    }
                }
                original.push(c);
            }
            Cmd::Dispatch { groups: [n, 1, 1] } if in_segment && psos.contains(&bound) => {
                let (Some(now), Some(hashes)) = (now, hashes) else {
                    bail = true;
                    original.push(c);
                    continue;
                };
                let key = (now, hashes, constants[1], constants[2]);
                let at = groups
                    .iter()
                    .position(|g| (g.now, g.hashes, g.skew, g.size) == key);
                let i = at.unwrap_or_else(|| {
                    groups.push(CardGroup {
                        now,
                        hashes,
                        skew: constants[1],
                        size: constants[2],
                        runs: Vec::new(),
                    });
                    groups.len() - 1
                });
                // (A pass of more than one dispatch's pieces was recorded
                // as several passes; each is a run here, as it was.)
                groups[i].runs.push((constants[0], *n, constants[4] / 4, constants[5]));
                done.before += 1;
                if constants[5] == 0 {
                    done.hash_before += 1;
                } else {
                    done.compare_before += 1;
                }
                original.push(c);
            }
            _ => {
                if in_segment {
                    flush(&mut out, segment_at, std::mem::take(&mut original), &groups, differs, bail, jobs, descs, &mut done);
                    in_segment = false;
                    groups.clear();
                }
                bound = match &c {
                    Cmd::Pipeline { pso } => *pso,
                    _ => bound,
                };
                out.push(c);
            }
        }
    }
    if in_segment {
        flush(&mut out, segment_at, original, &groups, differs, bail, jobs, descs, &mut done);
    }
    (out, done)
}

/// Puts the batch of a stretch of old passes where they were: ours where
/// all of them could be batched, theirs where not.
#[allow(clippy::too_many_arguments)]
fn flush(
    out: &mut Vec<Cmd>,
    at: usize,
    original: Vec<Cmd>,
    groups: &[CardGroup],
    differs: Option<(u8, u32, u64)>,
    bail: bool,
    jobs: &mut Vec<u8>,
    descs: &mut Vec<(u8, u32)>,
    done: &mut CardBatched,
) {
    if bail || groups.is_empty() {
        out.splice(at..at, original);
        return;
    }
    // The list's copies: an entry of each table a copy, and the spare
    // entries the root signature declares (a copy of the last, the replay
    // fills them in).
    let views = crate::host::CARD_TABLE_VIEWS as usize;
    let srv = descs.len() as u32;
    for g in groups {
        descs.push((g.now.0, g.now.1));
    }
    for _ in groups.len()..views {
        descs.push((slot::EMPTY, 0));
    }
    let uav = descs.len() as u32;
    for g in groups {
        descs.push((g.hashes.0, g.hashes.1));
    }
    for _ in groups.len()..views {
        descs.push((slot::EMPTY, 0));
    }
    let rows: Vec<crate::host::CardTableRun> = groups
        .iter()
        .enumerate()
        .flat_map(|(k, g)| {
            g.runs.iter().map(move |&(first, pieces, at, mode)| {
                (
                    crate::shadow::CardSpan {
                        from: 0,
                        to: 0,
                        first,
                        pieces,
                        skew: g.skew,
                    },
                    at,
                    mode,
                    k as u32,
                    k as u32,
                    g.size,
                )
            })
        })
        .collect();
    let (records, dispatches) = crate::host::card_table_list(&rows);
    let table = jobs.len() as u64;
    jobs.extend(records.iter().flat_map(|w| w.to_le_bytes()));
    let mut emitted: Vec<Cmd> = Vec::with_capacity(7 + dispatches.len() * 2);
    // (The heap first: tables are of it, and setting one forgets root
    // arguments.)
    emitted.push(Cmd::Heaps {
        heaps: vec![CARD_HEAP],
    });
    emitted.push(Cmd::RootSignature {
        graphics: false,
        root: CARD_ROOT,
    });
    emitted.push(Cmd::Pipeline { pso: CARD_PSO });
    emitted.push(Cmd::Table {
        graphics: false,
        param: 1,
        heap: CARD_HEAP,
        slot: srv,
    });
    emitted.push(Cmd::Table {
        graphics: false,
        param: 2,
        heap: CARD_HEAP,
        slot: uav,
    });
    if let Some((kind, res, offset)) = differs {
        emitted.push(Cmd::RootView {
            graphics: false,
            kind,
            param: 3,
            va: Va::At { res, offset },
        });
    }
    emitted.push(Cmd::RootView {
        graphics: false,
        kind: slot::SRV,
        param: 4,
        va: Va::At {
            res: CARD_RUNS,
            offset: table,
        },
    });
    for (first, n, pieces, before) in dispatches {
        emitted.push(Cmd::Constants {
            graphics: false,
            param: 0,
            offset: 0,
            values: vec![first, 0, 0, n, before, 3],
        });
        emitted.push(Cmd::Dispatch {
            groups: [pieces, 1, 1],
        });
        done.after += 1;
        // (A list's passes are all hash ones or all compare ones; a
        // dispatch that begins in a run says which.)
        if rows[first as usize].2 == 0 {
            done.hash_after += 1;
        } else {
            done.compare_after += 1;
        }
    }
    done.runs += rows.len() as u32;
    out.splice(at..at, emitted);
}

/// The root signature, pipeline and table of the batched clamp
/// (`crate::indirect::batch`), and the scratch buffer it writes in the
/// first list of the frame (the next lists' are the ids before it), in lists
/// edited by [`batch_clamps`].
pub const BATCH_ROOT: u32 = u32::MAX - 2;
pub const BATCH: u32 = u32::MAX - 3;
pub const BATCH_JOBS: u32 = u32::MAX - 4;
pub const BATCH_SCRATCH: u32 = u32::MAX - 16;

/// What [`batch_clamps`] did to a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Batched {
    /// Clamp passes before; after; the records the latter clamp.
    pub clamps: u32,
    pub batches: u32,
    pub jobs: u32,
    /// The bytes of the scratch buffer.
    pub scratch: u64,
}

/// A clamp batch being filled by [`batch_clamps`].
struct Batch {
    /// Where its table is in the jobs, and its root views in the list.
    table: usize,
    at: usize,
    sources: Vec<u32>,
    /// By source, offset and kind: the job, and how often it is read.
    known: HashMap<(u32, u64, u32), (u32, u32)>,
    n: u32,
    base: u64,
}

/// The list with its clamps done in batches, as `crate::draw` does with
/// `VICTORY_INDIRECT_BATCH`: one pass at the first execution after a
/// point where arguments may have changed (a wait for shader writes, with
/// dispatches since the batch before it; or a draw, with dispatches since
/// the last wait). `careful`: before indirect dispatches too, with
/// dispatches since the last wait. `compute`: the pipelines that are compute
/// ones. The tables go to `jobs` (the contents of [`BATCH_JOBS`]).
pub fn batch_clamps(
    cmds: Vec<Cmd>,
    psos: &HashSet<u32>,
    compute: &HashSet<u32>,
    scratch: u32,
    careful: bool,
    jobs: &mut Vec<u8>,
) -> (Vec<Cmd>, Batched) {
    use crate::indirect::batch::{JOBS, SLOT, SOURCES, TIMES, job};
    const DISPATCH: u32 = 2;
    let mut done = Batched::default();
    let scratches: HashSet<u32> = {
        let mut next = 0;
        let found = find_clamps(&cmds, psos, &mut next);
        found.iter().map(|c| c.scratch).collect()
    };
    if scratches.is_empty() {
        return (cmds, done);
    }
    let of_clamp =
        |b: &Barrier| matches!(b, Barrier::Transition { res, .. } if scratches.contains(res));
    let moved = |before, after| Barrier::Transition {
        flags: 0,
        res: scratch,
        sub: ALL,
        before,
        after,
    };
    // What the last clamp into a scratch buffer clamped: source, offset,
    // kind.
    let mut clamps: HashMap<u32, (u32, u64, u32)> = HashMap::new();
    let (mut bound, mut constants, mut views) = (NONE, [0u32; 6], [(NONE, 0u64); 5]);
    let mut out: Vec<Cmd> = Vec::with_capacity(cmds.len());
    let mut open: Option<Batch> = None;
    let (mut written, mut dirty, mut readable) = (true, true, false);
    let mut cmds = cmds.into_iter().peekable();
    while let Some(c) = cmds.next() {
        match &c {
            // A clamp's own commands: its root signature and all it sets.
            Cmd::RootSignature {
                graphics: false, ..
            } if matches!(cmds.peek(), Some(Cmd::Pipeline { pso }) if psos.contains(pso)) => {}
            Cmd::Pipeline { pso } => {
                bound = *pso;
                if !psos.contains(pso) {
                    out.push(c);
                }
            }
            Cmd::Constants {
                graphics: false,
                values,
                offset,
                ..
            } if psos.contains(&bound) => {
                for (i, v) in values.iter().enumerate() {
                    if let Some(c) = constants.get_mut(*offset as usize + i) {
                        *c = *v;
                    }
                }
            }
            Cmd::RootView {
                graphics: false,
                param,
                va: Va::At { res, offset },
                ..
            } if psos.contains(&bound) => {
                if let Some(v) = views.get_mut(*param as usize) {
                    *v = (*res, *offset);
                }
            }
            Cmd::Dispatch { .. } if psos.contains(&bound) => {
                done.clamps += 1;
                let (source, offset) = views[1];
                clamps.insert(
                    views[3].0,
                    (source, offset + u64::from(constants[3]), constants[0]),
                );
                // What it was clamped for follows: a batch is open by then.
                let full =
                    |o: &Batch| !o.sources.contains(&source) && o.sources.len() == SOURCES;
                if dirty && (constants[0] != DISPATCH || careful) || open.as_ref().is_some_and(full)
                {
                    open = None;
                }
                if open.is_some() {
                    continue;
                }
                done.batches += 1;
                let table = jobs.len();
                jobs.resize(table + 16 + 16 * 2048, 0);
                out.push(Cmd::Barriers {
                    all: vec![
                        Barrier::Uav {
                            flags: 0,
                            res: NONE,
                        },
                        moved(if readable { INDIRECT_ARGUMENT } else { 0 }, UNORDERED_ACCESS),
                    ],
                });
                readable = true;
                out.push(Cmd::RootSignature {
                    graphics: false,
                    root: BATCH_ROOT,
                });
                out.push(Cmd::Pipeline { pso: BATCH });
                let at = out.len();
                let mut view = |kind, param: usize, res, offset| {
                    out.push(Cmd::RootView {
                        graphics: false,
                        kind,
                        param: param as u32,
                        va: Va::At { res, offset },
                    });
                };
                for i in 0..SOURCES {
                    view(slot::SRV, i, source, 0);
                }
                view(slot::SRV, SOURCES, BATCH_JOBS, table as u64);
                view(slot::UAV, SOURCES + 1, scratch, 0);
                view(slot::UAV, SOURCES + 2, views[4].0, views[4].1);
                out.push(Cmd::Dispatch {
                    groups: [JOBS.div_ceil(64), 1, 1],
                });
                out.push(Cmd::Barriers {
                    all: vec![moved(UNORDERED_ACCESS, INDIRECT_ARGUMENT)],
                });
                open = Some(Batch {
                    table,
                    at,
                    sources: Vec::new(),
                    known: HashMap::new(),
                    n: 0,
                    base: done.scratch,
                });
                (written, dirty) = (false, false);
            }
            Cmd::Barriers { all } => {
                if all.iter().any(of_clamp) {
                    continue;
                }
                let waits = |b: &Barrier| matches!(b, Barrier::Uav { res: NONE, .. });
                if all.iter().any(waits) {
                    if written {
                        open = None;
                    }
                    dirty = false;
                }
                out.push(c);
            }
            Cmd::Indirect {
                signature,
                most,
                args,
                at,
                count,
                count_at,
            } if clamps.contains_key(args) => {
                let (source, offset, kind) = clamps.get(args).copied().unwrap_or_default();
                let Some(o) = &mut open else {
                    // Not clamped by any batch: left out, which shows.
                    continue;
                };
                let slot = match o.sources.iter().position(|&s| s == source) {
                    Some(i) => i,
                    None => {
                        o.sources.push(source);
                        let i = o.sources.len() - 1;
                        if let Some(Cmd::RootView {
                            va: Va::At { res, .. },
                            ..
                        }) = out.get_mut(o.at + i)
                        {
                            *res = source;
                        }
                        i
                    }
                };
                let offset = offset + at;
                let entry = o.known.entry((source, offset, kind)).or_insert((o.n, 0));
                entry.1 += 1;
                let (i, times) = *entry;
                if i == o.n {
                    o.n += 1;
                    done.jobs += 1;
                    done.scratch = o.base + u64::from(o.n * SLOT);
                    // Wider than the live pass where its table is longer.
                    if let Some(Cmd::Dispatch { groups }) = out.get_mut(o.at + SOURCES + 3) {
                        groups[0] = groups[0].max(o.n.div_ceil(64));
                    }
                }
                let place = o.base + u64::from(i * SLOT);
                let words = [
                    job(slot as u32, kind, times.min(TIMES)),
                    offset as u32,
                    place as u32,
                    0,
                ];
                let mut put = |at: usize, w: u32| {
                    jobs[o.table + at..o.table + at + 4].copy_from_slice(&w.to_le_bytes());
                };
                for (k, w) in words.into_iter().enumerate() {
                    put(16 + 16 * i as usize + 4 * k, w);
                }
                put(0, o.n);
                out.push(Cmd::Indirect {
                    signature: *signature,
                    most: *most,
                    args: scratch,
                    at: place,
                    count: *count,
                    count_at: *count_at,
                });
                if compute.contains(&bound) {
                    (written, dirty) = (true, true);
                }
            }
            Cmd::Dispatch { .. } => {
                (written, dirty) = (true, true);
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    if readable {
        out.push(Cmd::Barriers {
            all: vec![moved(INDIRECT_ARGUMENT, 0)],
        });
    }
    (out, done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pso(pso: u32) -> Cmd {
        Cmd::Pipeline { pso }
    }
    fn go() -> Cmd {
        Cmd::Dispatch { groups: [1, 1, 1] }
    }
    fn uav(res: u32) -> Barrier {
        Barrier::Uav { flags: 0, res }
    }
    fn moved(res: u32, before: i32, after: i32) -> Barrier {
        Barrier::Transition {
            flags: 0,
            res,
            sub: ALL,
            before,
            after,
        }
    }
    fn barriers(all: &[Barrier]) -> Cmd {
        Cmd::Barriers { all: all.to_vec() }
    }

    #[test]
    fn pipelines_are_skipped() {
        let list = vec![
            pso(1),
            go(),
            pso(2),
            go(),
            go(),
            Cmd::CopyResource { dst: 1, src: 2 },
            pso(1),
            go(),
        ];
        let (out, n) = skip_pipelines(list.clone(), &HashSet::from([2]));
        assert_eq!(n, 2);
        assert_eq!(
            out,
            vec![
                pso(1),
                go(),
                pso(2),
                Cmd::CopyResource { dst: 1, src: 2 },
                pso(1),
                go()
            ]
        );
        assert_eq!(skip_pipelines(list.clone(), &HashSet::new()), (list, 0));
    }

    #[test]
    fn uav_barriers_are_dropped() {
        let list = vec![
            barriers(&[uav(0)]),
            go(),
            barriers(&[uav(1), moved(1, 8, 4)]),
        ];
        assert_eq!(
            no_uav_barriers(list.clone()),
            (vec![go(), barriers(&[moved(1, 8, 4)])], 2)
        );
        assert_eq!(
            barriers_only(list.clone()),
            vec![list[0].clone(), list[2].clone()]
        );
    }

    #[test]
    fn barriers_are_merged() {
        let list = vec![
            barriers(&[moved(1, 0, 8)]),
            pso(1),
            barriers(&[uav(2), moved(1, 8, 64)]),
            barriers(&[uav(0), uav(3)]),
            go(),
            // There and back again: nothing is left but the wait.
            barriers(&[moved(1, 8, 64)]),
            barriers(&[moved(1, 64, 8)]),
            go(),
            barriers(&[moved(4, 4, 128)]),
            barriers(&[moved(4, 128, 4)]),
        ];
        let (out, saved) = merge_barriers(list);
        assert_eq!(saved, 4);
        assert_eq!(
            out,
            vec![
                barriers(&[moved(1, 0, 64), uav(0)]),
                pso(1),
                go(),
                barriers(&[uav(1)]),
                go()
            ]
        );
        let with_global_sync = vec![
            barriers(&[moved(1, 0, 8)]),
            Cmd::GlobalSync {},
            barriers(&[moved(1, 8, 64)]),
        ];
        assert_eq!(merge_barriers(with_global_sync.clone()), (with_global_sync.clone(), 0));
        assert_eq!(barriers_only(with_global_sync.clone()), with_global_sync);
        // Parts of a resource are not mixed up.
        let part = |sub, before, after| Barrier::Transition {
            flags: 0,
            res: 1,
            sub,
            before,
            after,
        };
        let list = vec![
            barriers(&[part(0, 4, 8)]),
            barriers(&[part(1, 4, 8)]),
            barriers(&[part(ALL, 8, 64)]),
        ];
        assert_eq!(
            merge_barriers(list).0,
            vec![barriers(&[part(0, 4, 8), part(1, 4, 8), part(ALL, 8, 64)])]
        );
    }

    #[test]
    fn clamps_are_found_kept_and_skipped() {
        let clamp = |scratch, stride, records| {
            vec![
                barriers(&[uav(0), moved(scratch, 0, 8)]),
                pso(9),
                Cmd::Constants {
                    graphics: false,
                    param: 0,
                    offset: 0,
                    values: vec![10, stride, records, 0, 0, 0],
                },
                Cmd::RootView {
                    graphics: false,
                    kind: 3,
                    param: 3,
                    va: Va::At {
                        res: scratch,
                        offset: 0,
                    },
                },
                go(),
                barriers(&[uav(0), moved(scratch, 8, 0x200)]),
            ]
        };
        let run = |args, at| Cmd::Indirect {
            signature: 1,
            most: 1,
            args,
            at,
            count: 0,
            count_at: 0,
        };
        let mut list = clamp(5, 12, 2);
        list.extend([pso(1), run(5, 12), run(5, 0), run(6, 0)]);
        list.extend(clamp(5, 12, 100));
        list.extend([pso(1), run(5, 24), barriers(&[moved(5, 0x200, 0)])]);
        let mut next = 0;
        let found = find_clamps(&list, &HashSet::from([9]), &mut next);
        assert_eq!(
            found
                .iter()
                .map(|c| (c.scratch, c.bytes, c.result))
                .collect::<Vec<_>>(),
            [(5, 24, 0), (5, 1200, 256)]
        );
        assert_eq!(next, 256 + 1280);
        let kept = keep_clamped(list.clone(), &found);
        assert_eq!(kept.len(), list.len() + 6);
        assert_eq!(
            kept[7],
            Cmd::CopyBuffer {
                dst: RESULTS,
                dst_at: 0,
                src: 5,
                src_at: 0,
                len: 24
            }
        );
        assert_eq!(
            kept.iter()
                .filter(|c| matches!(c, Cmd::CopyBuffer { .. }))
                .count(),
            2
        );
        let skipped = skip_clamps(list, &found);
        assert!(
            !skipped
                .iter()
                .any(|c| matches!(c, Cmd::Dispatch { .. } | Cmd::Barriers { .. }))
        );
        let runs: Vec<(u32, u64)> = skipped
            .iter()
            .filter_map(|c| {
                if let Cmd::Indirect { args, at, .. } = c {
                    Some((*args, *at))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            runs,
            [(RESULTS, 12), (RESULTS, 0), (6, 0), (RESULTS, 256 + 24)]
        );
    }

    #[test]
    fn card_passes_are_batched_a_list_at_a_time() {
        let view = |kind, param, res, offset| Cmd::RootView {
            graphics: false,
            kind,
            param,
            va: Va::At { res, offset },
        };
        let constants = |values: [u32; 6]| Cmd::Constants {
            graphics: false,
            param: 0,
            offset: 0,
            values: values.to_vec(),
        };
        // The same shape the host records: a signature, the pass, the
        // results and the view, then a copy's passes interleaved with
        // another copy's (the host's ranges are per copy, not in address
        // order).
        let list = vec![
            Cmd::RootSignature {
                graphics: false,
                root: 8,
            },
            pso(9),
            view(slot::UAV, 3, 90, 0),
            view(slot::SRV, 1, 70, 0),
            view(slot::UAV, 2, 80, 0),
            constants([10, 0, 1 << 20, 2, 0, 0]),
            Cmd::Dispatch { groups: [2, 1, 1] },
            view(slot::SRV, 1, 71, 0),
            view(slot::UAV, 2, 81, 0),
            constants([20, 0, 1 << 20, 1, 5 * 4, 1]),
            Cmd::Dispatch { groups: [1, 1, 1] },
            view(slot::SRV, 1, 70, 0),
            view(slot::UAV, 2, 80, 0),
            constants([12, 0, 1 << 20, 1, 0, 0]),
            Cmd::Dispatch { groups: [1, 1, 1] },
        ];
        let (mut jobs, mut descs) = (Vec::new(), Vec::new());
        let (out, done) = batch_card_passes(list, &HashSet::from([9]), &mut jobs, &mut descs);
        assert_eq!(
            done,
            CardBatched {
                before: 3,
                after: 1,
                runs: 3,
                hash_before: 2,
                hash_after: 1,
                compare_before: 1,
                compare_after: 0,
            }
        );
        // Ours; the heap; a table each for the two copies' views; the
        // results; the run list; and one dispatch for the list's pieces.
        assert_eq!(
            out[0],
            Cmd::Heaps {
                heaps: vec![CARD_HEAP]
            }
        );
        assert_eq!(
            out[1],
            Cmd::RootSignature {
                graphics: false,
                root: CARD_ROOT
            }
        );
        assert_eq!(out[2], pso(CARD_PSO));
        assert_eq!(
            out[3],
            Cmd::Table {
                graphics: false,
                param: 1,
                heap: CARD_HEAP,
                slot: 0
            }
        );
        assert_eq!(
            out[4],
            Cmd::Table {
                graphics: false,
                param: 2,
                heap: CARD_HEAP,
                slot: crate::host::CARD_TABLE_VIEWS
            }
        );
        assert_eq!(out[5], view(slot::UAV, 3, 90, 0));
        assert_eq!(out[6], view(slot::SRV, 4, CARD_RUNS, 0));
        assert_eq!(out[7], constants([0, 0, 0, 3, 0, 3]));
        assert_eq!(out[8], Cmd::Dispatch { groups: [4, 1, 1] });
        assert_eq!(out.len(), 9);
        // The copies' descriptors, and the spare entries of each table.
        let views = crate::host::CARD_TABLE_VIEWS as usize;
        assert_eq!(descs.len(), 2 * views);
        assert_eq!(&descs[..2], &[(slot::SRV, 70), (slot::SRV, 71)]);
        assert!(descs[2..views].iter().all(|d| *d == (slot::EMPTY, 0)));
        assert_eq!(&descs[views..views + 2], &[(slot::UAV, 80), (slot::UAV, 81)]);
        assert!(descs[views + 2..].iter().all(|d| *d == (slot::EMPTY, 0)));
        // The records: ordinals, pieces, result dwords, modes, the copies'
        // entries and skews, and the copies' sizes.
        let word = |i: usize| u32::from_le_bytes(jobs[4 * i..4 * i + 4].try_into().unwrap());
        assert_eq!(
            (0..48).map(word).collect::<Vec<_>>(),
            [
                [0, 10, 2, 0, 0, 0, 0, 0, 1 << 20, 0, 0, 0, 0, 0, 0, 0],
                [2, 12, 1, 0, 0, 0, 0, 0, 1 << 20, 0, 0, 0, 0, 0, 0, 0],
                [3, 20, 1, 5 * 4, 1, 1, 1, 0, 1 << 20, 0, 0, 0, 0, 0, 0, 0]
            ]
            .concat()
        );
        // A list without passes is left as it is.
        let plain = vec![pso(1), go(), barriers(&[uav(0)])];
        let got = batch_card_passes(plain.clone(), &HashSet::from([9]), &mut Vec::new(), &mut Vec::new()).0;
        assert_eq!(got, plain);
    }

    #[test]
    fn clamps_are_batched() {
        use crate::indirect::batch::job;
        let clamp = |kind, offset, records, source| {
            let view = |param, res| Cmd::RootView {
                graphics: false,
                kind: 2,
                param,
                va: Va::At { res, offset: 0 },
            };
            vec![
                barriers(&[uav(0), moved(5, 0x200, 8)]),
                Cmd::RootSignature {
                    graphics: false,
                    root: 8,
                },
                pso(9),
                Cmd::Constants {
                    graphics: false,
                    param: 0,
                    offset: 0,
                    values: vec![kind, 32, records, offset, 0, 0],
                },
                view(1, source),
                view(2, source),
                view(3, 5),
                view(4, 6),
                go(),
                barriers(&[uav(0), moved(5, 8, 0x200)]),
            ]
        };
        let run = |at| Cmd::Indirect {
            signature: 1,
            most: 1,
            args: 5,
            at,
            count: 0,
            count_at: 0,
        };
        // A dispatch, two indirect ones with a wait of the title's between
        // them, then draws: a window of two and another buffer's.
        let mut list = vec![pso(1), go()];
        list.extend(clamp(2, 0, 1, 70));
        list.extend([pso(1), run(0)]);
        list.extend(clamp(2, 64, 1, 70));
        list.extend([pso(1), run(0), barriers(&[uav(0)])]);
        list.extend(clamp(2, 64, 1, 70));
        list.extend([pso(1), run(0)]);
        list.extend(clamp(10, 128, 2, 70));
        list.extend([pso(2), run(0), run(32), run(32)]);
        list.extend(clamp(10, 256, 1, 71));
        list.extend([pso(2), run(0)]);
        let (clamps, compute) = (HashSet::from([9]), HashSet::from([1]));
        let table = 16 + 16 * 2048;
        for (careful, batches) in [(false, 3), (true, 4)] {
            let mut jobs = Vec::new();
            let (out, done) = batch_clamps(list.clone(), &clamps, &compute, 99, careful, &mut jobs);
            assert_eq!((done.clamps, done.batches, done.jobs), (5, batches, 6), "careful {careful}");
            assert_eq!(jobs.len(), table * batches as usize);
            let passes = out.iter().filter(|c| matches!(c, Cmd::Pipeline { pso: BATCH })).count();
            assert_eq!(passes, batches as usize);
            // Nothing of the clamps is left; the title's wait is.
            assert!(!out.contains(&pso(9)) && out.contains(&barriers(&[uav(0)])));
            let names_5 = |c: &Cmd| matches!(c, Cmd::Barriers { all } if all.iter().any(|b| matches!(b, Barrier::Transition { res: 5, .. })));
            assert!(!out.iter().any(names_5));
            let places: Vec<u64> = out
                .iter()
                .filter_map(|c| match c {
                    Cmd::Indirect { args: 99, at, .. } => Some(*at),
                    _ => None,
                })
                .collect();
            assert_eq!(places, [0, 32, 64, 96, 128, 128, 160]);
            // The last table: two records, one read twice, then one of the
            // other buffer.
            let word = |i: usize| {
                let at = jobs.len() - table + 4 * i;
                u32::from_le_bytes(jobs[at..at + 4].try_into().unwrap())
            };
            assert_eq!(word(0), 3);
            let all: Vec<u32> = (4..16).map(word).collect();
            assert_eq!(
                all,
                [
                    [job(0, 10, 1), 128, 96, 0],
                    [job(0, 10, 2), 160, 128, 0],
                    [job(1, 10, 1), 256, 160, 0]
                ]
                .concat()
            );
            let sources: Vec<u32> = out
                .iter()
                .filter_map(|c| match c {
                    Cmd::RootView { param: 1, va: Va::At { res, .. }, .. } => Some(*res),
                    _ => None,
                })
                .collect();
            assert_eq!(sources.last(), Some(&71));
            // It ends common, as it began.
            assert_eq!(out.last(), Some(&barriers(&[moved(99, 0x200, 0)])));
        }
        // A list without clamps is left as it is.
        let plain = vec![pso(1), go(), barriers(&[uav(0)])];
        let (out, done) = batch_clamps(plain.clone(), &clamps, &compute, 99, false, &mut Vec::new());
        assert_eq!((out, done), (plain, Batched::default()));
    }
}
