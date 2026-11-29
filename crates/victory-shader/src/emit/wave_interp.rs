// SPDX-License-Identifier: GPL-3.0-or-later
//! The CPU wave-schedule interpreter (test only): B8, the schedule check of the group verifier
//! ([`super::verify_groups`]), and a reference for its B7 progress rule: group-uniform loops,
//! wave-predicated regions and LDS synchronisation.
//!
//! A program ([`Prog`]) is written by hand in a small language at the level a lowering of one
//! host wave per console wave lowers to:
//! - per-wave scalars, and 64 console lanes per wave with an EXEC stack;
//! - the group's LDS and an output buffer;
//! - group barriers;
//! - branches of the four kinds of [`Cond`].
//!
//! It runs for a group of N console waves under a [`Schedule`]: wave 0 first, wave 1 first,
//! round robin, the last wave first, or seeded random picks. The schedule also orders the
//! lanes inside a wave's LDS instruction. Each step runs one instruction of one wave.
//!
//! The semantics are those such a lowering (one host wave per console wave) must give:
//! - **Predicated regions** run as [`verify_groups::walk`] linearises them. A wave whose
//!   predicate is off walks the region and meets its barriers, but it writes nothing: no
//!   scalar, vector, LDS or output write. Its loads are guarded and leave their destination
//!   as it was. Its scalars stay frozen, which is the rule that the join selects every
//!   scalar the region wrote.
//! - **Votes** are group rendezvous of `vote_barriers` barriers. The group goes to `taken`
//!   while some wave asks to that is neither frozen nor predicated off. A wave that asks to
//!   leave while the group goes round is frozen until the group leaves the loop (`loop_id`)
//!   at any of its votes. While frozen it walks with its predicate off (the frozen state).
//! - **Barriers** wait for every wave of the group. A wave that has ended never arrives
//!   (D3D12: every thread of the group must reach the barrier), so the others then wait
//!   forever.
//!
//! What it checks, failing by result and never by hanging ([`Failure`]):
//! - deadlocks;
//! - waves waiting at different barrier sites;
//! - unequal barrier counts per wave;
//! - a group-uniform or voted branch the waves decided differently;
//! - spins and endless loops, through a step limit;
//! - LDS accesses out of bounds (UB in DXIL);
//! - a failed compare-store whose word did not change since that lane last saw it (B7: a
//!   retry loop is lock-free only if every failure is someone else's success).
//!
//! A `LOOP_LIMIT` on votes can be forced low. When it is hit, the group leaves together and
//! [`Outcome::limit_hit`] is set, so a cut result is visible (B4).
//!
//! Limit of the model [hyp]: one LDS instruction of one wave runs as one step, so accesses
//! of two waves inside one instruction are not interleaved. Barriers order those accesses,
//! and B1 proves the barriers.

use std::collections::HashMap;

use super::verify_groups::{self, Action, Cond, END, Graph, LimitStop, Node, Succ};

pub(crate) const LANES: usize = 64;
const SREGS: usize = 16;
const VREGS: usize = 16;

/// One instruction. Scalar and vector registers by index; LDS addresses in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    SConst(usize, u32),
    /// The wave's index in the group (not group-uniform).
    SWave(usize),
    SAdd(usize, usize, usize),
    SAddK(usize, usize, u32),
    SMul(usize, usize, usize),
    SAndK(usize, usize, u32),
    SLt(usize, usize, usize),
    SLtK(usize, usize, u32),
    SEqK(usize, usize, u32),
    SNot(usize, usize),
    /// The first active lane's value (lane 0's when none is active).
    SReadFirst(usize, usize),
    /// 1 when some active lane's value is not 0.
    SAny(usize, usize),
    VConst(usize, u32),
    /// The thread's index in the group.
    VThread(usize),
    VLane(usize),
    VFromS(usize, usize),
    VMov(usize, usize),
    VAddK(usize, usize, u32),
    VMulK(usize, usize, u32),
    VAndK(usize, usize, u32),
    VEq(usize, usize, usize),
    VEqK(usize, usize, u32),
    VNe(usize, usize, usize),
    VLtK(usize, usize, u32),
    /// EXEC &= v != 0, the old EXEC saved.
    ExecPush(usize),
    ExecPop,
    /// EXEC &= v != 0 (lanes leave a lane loop).
    ExecKeep(usize),
    LdsRead {
        dst: usize,
        addr: usize,
    },
    LdsWrite {
        addr: usize,
        data: usize,
    },
    LdsAdd {
        addr: usize,
        data: usize,
        dst: Option<usize>,
    },
    /// `ds_cmpst_rtn_b32`: the word becomes `new` where it is `cmp`; `dst` gets the old word.
    LdsCmpst {
        dst: usize,
        addr: usize,
        cmp: usize,
        new: usize,
    },
    /// out[v[index]] = v[data].
    Store {
        index: usize,
        data: usize,
    },
    Barrier,
    /// A branch decision for [`prog_of_graph`]: 0 or 1 from `seed`, the block and the wave's
    /// visit to it, and, unless `group`, the wave. From the seventh visit on it alternates,
    /// so every loop is left. It is the lowering's decision, so it is taken with the
    /// predicate off too: the B5 duty that a loop decided per wave leaves where the
    /// predicate is off.
    SOracle {
        dst: usize,
        group: bool,
        seed: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Test {
    /// The scalar is not 0.
    S(usize),
    /// Some lane is active.
    ExecAny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Term {
    Jump(usize),
    /// For a vote, `taken` is the way round the loop `loop_id`.
    Branch {
        kind: Cond,
        test: Test,
        taken: usize,
        not_taken: usize,
        loop_id: usize,
    },
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Block {
    pub ops: Vec<Op>,
    pub term: Term,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Prog {
    pub blocks: Vec<Block>,
    pub lds_words: usize,
    pub out_words: usize,
    /// Group barriers per vote (B2: two, or one with alternating slots).
    pub vote_barriers: u32,
    /// Where a wave goes that `LOOP_LIMIT` stops in a loop decided per wave: a per-wave
    /// branch with a `loop_id` above 0, whose `taken` is the way round, counts the wave's
    /// rounds. `ToExit`: it leaves by `not_taken` and is frozen for the rest of the program
    /// (ToExit-frozen). `OutOfProgram`: it ends.
    pub wave_stop: LimitStop,
    /// Whether every group-uniform branch must go the same way in every wave, visit by visit.
    /// Off for [`prog_of_graph`], whose group-uniform oracles inside a per-wave loop are
    /// visited a different number of times by different waves.
    pub check_decisions: bool,
}

impl Prog {
    /// The program at the group level, for [`verify_groups::verify`]. A branch declared
    /// group-uniform keeps that kind; the interpreter checks it while it runs.
    pub(crate) fn graph(&self) -> Graph {
        let nodes = self
            .blocks
            .iter()
            .map(|b| {
                let mut barriers = b.ops.iter().filter(|o| **o == Op::Barrier).count() as u32;
                let succ = match b.term {
                    Term::Jump(t) => Succ::Jump(t),
                    Term::End => Succ::End,
                    Term::Branch {
                        kind,
                        test,
                        taken,
                        not_taken,
                        ..
                    } => {
                        if kind == Cond::Vote {
                            barriers += self.vote_barriers;
                        }
                        // A test of EXEC differs between waves whatever the author says.
                        let cond = if kind == Cond::Uniform && test == Test::ExecAny {
                            Cond::Wave
                        } else {
                            kind
                        };
                        Succ::Branch {
                            cond,
                            taken,
                            not_taken,
                        }
                    }
                };
                Node { barriers, succ }
            })
            .collect();
        Graph { nodes }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Schedule {
    RoundRobin,
    /// This wave whenever it can run; the lowest other one otherwise.
    First(usize),
    /// The highest wave that can run; lanes in descending order.
    LastFirst,
    /// Seeded picks of wave and lane order.
    Random(u64),
}

/// The schedules every test runs: wave 0 first, wave 1 first, interleaved, the last wave
/// first, and four seeds.
pub(crate) fn schedules() -> Vec<Schedule> {
    let mut s = vec![
        Schedule::First(0),
        Schedule::First(1),
        Schedule::RoundRobin,
        Schedule::LastFirst,
    ];
    s.extend([1u64, 7, 0x5eed, 0xdead_beef].map(Schedule::Random));
    s
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The walk refuses the program's predicated regions: it has no walk order to run.
    Unwalkable(verify_groups::Refusal),
    /// Every live wave waits, and the wait cannot end: (wave, block) waiting, waves ended.
    Deadlock {
        waiting: Vec<(usize, usize)>,
        ended: Vec<usize>,
    },
    /// Waves wait at different sites: (wave, (block, instruction; a vote: `usize::MAX`)).
    DifferentBarriers {
        sites: Vec<(usize, (usize, usize))>,
    },
    /// The waves ended having met different numbers of barriers.
    UnequalBarriers {
        per_wave: Vec<u32>,
    },
    /// A group-uniform or voted branch (block) that the waves decided differently.
    NotUniform {
        block: usize,
    },
    StepLimit {
        steps: u64,
    },
    OutOfBounds {
        wave: usize,
        block: usize,
        addr: u32,
    },
    /// A compare-store failed although its word did not change since the lane last saw it.
    CasNoProgress {
        wave: usize,
        lane: usize,
        word: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub lds: Vec<u32>,
    pub out: Vec<u32>,
    pub barriers: Vec<u32>,
    pub limit_hit: bool,
    pub steps: u64,
    /// Compare-store instructions of one wave in which some lane tried and none won.
    pub cas_rounds_without_win: u64,
    pub cas_rounds: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Run,
    Barrier(usize, usize),
    Vote(usize),
    Ended,
}

#[derive(Debug, Clone)]
struct Wave {
    s: [u32; SREGS],
    v: Vec<[u32; LANES]>,
    exec: u64,
    execs: Vec<u64>,
    block: usize,
    at: usize,
    /// Predicated regions entered: (predicate before, the branch's condition).
    preds: Vec<(bool, bool)>,
    pred: bool,
    /// Loops the wave is frozen in.
    frozen: Vec<usize>,
    wait: Wait,
    barriers: u32,
    /// Per group-uniform or voted branch: its decisions in order.
    decisions: HashMap<usize, Vec<bool>>,
    /// Per block: the wave's visits to its oracle.
    visits: HashMap<usize, u32>,
    /// Per per-wave latch: the rounds the wave has gone in a row.
    rounds: HashMap<usize, u32>,
}

impl Wave {
    fn new() -> Self {
        Wave {
            s: [0; SREGS],
            v: vec![[0; LANES]; VREGS],
            exec: u64::MAX,
            execs: Vec::new(),
            block: 0,
            at: 0,
            preds: Vec::new(),
            pred: true,
            frozen: Vec::new(),
            wait: Wait::Run,
            barriers: 0,
            decisions: HashMap::new(),
            visits: HashMap::new(),
            rounds: HashMap::new(),
        }
    }

    /// Whether the wave's writes take effect.
    fn on(&self) -> bool {
        self.pred && self.frozen.is_empty()
    }
}

/// xorshift64*.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

/// The interpreter's memory and its B7 bookkeeping.
struct Memory {
    lds: Vec<u32>,
    out: Vec<u32>,
    event: u64,
    /// Per LDS word: the event of its last change.
    changed: Vec<u64>,
    /// Per (wave, lane, word): the event at which the lane last saw the word.
    seen: HashMap<(usize, usize, usize), u64>,
    cas_rounds: u64,
    cas_rounds_without_win: u64,
    /// A per-wave loop hit `LOOP_LIMIT`.
    limit_hit: bool,
}

/// Runs `prog` for a group of `waves` console waves under `schedule`, for at most
/// `max_steps` steps, with each vote going round at most `loop_limit` times in a row.
pub(crate) fn run(
    prog: &Prog,
    waves: usize,
    schedule: Schedule,
    max_steps: u64,
    loop_limit: Option<u32>,
) -> Result<Outcome, Failure> {
    let walk = verify_groups::walk(&prog.graph()).map_err(Failure::Unwalkable)?;
    let mut rng = Rng(match schedule {
        Schedule::Random(seed) => seed | 1,
        _ => 0x9e37_79b9_7f4a_7c15,
    });
    let mut w: Vec<Wave> = (0..waves).map(|_| Wave::new()).collect();
    let mut m = Memory {
        lds: vec![0; prog.lds_words],
        out: vec![0; prog.out_words],
        event: 0,
        changed: vec![0; prog.lds_words],
        seen: HashMap::new(),
        cas_rounds: 0,
        cas_rounds_without_win: 0,
        limit_hit: false,
    };
    let mut rounds: HashMap<usize, u32> = HashMap::new();
    let mut limit_hit = false;
    let mut rr = 0usize;
    let mut steps = 0u64;
    while !w.iter().all(|x| x.wait == Wait::Ended) {
        steps += 1;
        if steps > max_steps {
            return Err(Failure::StepLimit { steps });
        }
        let runnable: Vec<usize> = (0..waves).filter(|&i| w[i].wait == Wait::Run).collect();
        if runnable.is_empty() {
            meet(prog, &walk, &mut w, &mut rounds, loop_limit, &mut limit_hit)?;
            continue;
        }
        let i = match schedule {
            Schedule::RoundRobin => {
                rr = (rr + 1) % waves;
                *runnable.iter().find(|&&i| i >= rr).unwrap_or(&runnable[0])
            }
            Schedule::First(k) if runnable.contains(&k) => k,
            Schedule::First(_) => runnable[0],
            Schedule::LastFirst => *runnable.last().expect("one runs"),
            Schedule::Random(_) => runnable[(rng.next() % runnable.len() as u64) as usize],
        };
        let lanes: Vec<usize> = match schedule {
            Schedule::LastFirst => (0..LANES).rev().collect(),
            Schedule::Random(_) => {
                let mut l: Vec<usize> = (0..LANES).collect();
                for j in (1..LANES).rev() {
                    l.swap(j, (rng.next() % (j as u64 + 1)) as usize);
                }
                l
            }
            _ => (0..LANES).collect(),
        };
        step(prog, &walk, &mut w[i], i, &lanes, &mut m, loop_limit)?;
    }
    // Every wave met the same barriers, and every uniform branch went one way for all.
    let per_wave: Vec<u32> = w.iter().map(|x| x.barriers).collect();
    if per_wave.iter().any(|&c| c != per_wave[0]) {
        return Err(Failure::UnequalBarriers { per_wave });
    }
    for x in w.iter().filter(|_| prog.check_decisions) {
        for (b, d) in &x.decisions {
            if w.iter().any(|y| y.decisions.get(b) != Some(d)) {
                return Err(Failure::NotUniform { block: *b });
            }
        }
    }
    Ok(Outcome {
        lds: m.lds,
        out: m.out,
        barriers: per_wave,
        limit_hit: limit_hit || m.limit_hit,
        steps,
        cas_rounds_without_win: m.cas_rounds_without_win,
        cas_rounds: m.cas_rounds,
    })
}

/// Every live wave waits: the barrier or vote they all wait at ends, or the group is stuck.
fn meet(
    prog: &Prog,
    walk: &verify_groups::Walk,
    w: &mut [Wave],
    rounds: &mut HashMap<usize, u32>,
    loop_limit: Option<u32>,
    limit_hit: &mut bool,
) -> Result<(), Failure> {
    let waiting: Vec<(usize, (usize, usize))> = (0..w.len())
        .filter_map(|i| match w[i].wait {
            Wait::Barrier(b, k) => Some((i, (b, k))),
            Wait::Vote(b) => Some((i, (b, usize::MAX))),
            _ => None,
        })
        .collect();
    let ended: Vec<usize> = (0..w.len()).filter(|&i| w[i].wait == Wait::Ended).collect();
    if !ended.is_empty() {
        let waiting = waiting.iter().map(|&(i, (b, _))| (i, b)).collect();
        return Err(Failure::Deadlock { waiting, ended });
    }
    let site = waiting[0].1;
    if waiting.iter().any(|x| x.1 != site) {
        return Err(Failure::DifferentBarriers { sites: waiting });
    }
    if site.1 != usize::MAX {
        for x in w.iter_mut() {
            x.barriers += 1;
            x.at += 1;
            x.wait = Wait::Run;
        }
        return Ok(());
    }
    // The vote: the group goes round while some wave that is on asks to.
    let b = site.0;
    let Term::Branch { test, loop_id, .. } = prog.blocks[b].term else {
        unreachable!()
    };
    let Succ::Branch {
        taken, not_taken, ..
    } = walk.graph.nodes[b].succ
    else {
        unreachable!()
    };
    let wants: Vec<bool> = w.iter().map(|x| test_of(x, test)).collect();
    let mut round = (0..w.len()).any(|i| w[i].on() && wants[i]);
    if round && let Some(limit) = loop_limit {
        let r = rounds.entry(b).or_insert(0);
        *r += 1;
        if *r > limit {
            round = false;
            *limit_hit = true;
        }
    }
    if !round {
        rounds.remove(&b);
    }
    for (i, x) in w.iter_mut().enumerate() {
        x.barriers += prog.vote_barriers;
        x.decisions.entry(b).or_default().push(round);
        if round {
            if !wants[i] && !x.frozen.contains(&loop_id) {
                x.frozen.push(loop_id);
            }
        } else {
            x.frozen.retain(|&l| l != loop_id);
        }
        go(x, b, if round { taken } else { not_taken }, walk, prog);
    }
    Ok(())
}

/// Runs one instruction (or the branch at a block's end) of wave `x` (index `i`).
fn step(
    prog: &Prog,
    walk: &verify_groups::Walk,
    x: &mut Wave,
    i: usize,
    lanes: &[usize],
    m: &mut Memory,
    loop_limit: Option<u32>,
) -> Result<(), Failure> {
    let (b, k) = (x.block, x.at);
    let block = &prog.blocks[b];
    if k == block.ops.len() {
        match walk.graph.nodes[b].succ {
            Succ::End => go(x, b, END, walk, prog),
            Succ::Jump(t) => go(x, b, t, walk, prog),
            Succ::Branch {
                cond,
                taken,
                not_taken,
            } => {
                let Term::Branch { test, loop_id, .. } = block.term else {
                    unreachable!()
                };
                if cond == Cond::Vote {
                    x.wait = Wait::Vote(b);
                    return Ok(());
                }
                let c = test_of(x, test);
                if cond == Cond::Uniform {
                    x.decisions.entry(b).or_default().push(c);
                }
                if cond == Cond::Wave
                    && loop_id > 0
                    && let Some(limit) = loop_limit
                {
                    let r = x.rounds.entry(b).or_insert(0);
                    *r = if c { *r + 1 } else { 0 };
                    if *r > limit {
                        x.rounds.remove(&b);
                        m.limit_hit = true;
                        match prog.wave_stop {
                            LimitStop::OutOfProgram => x.wait = Wait::Ended,
                            LimitStop::ToExit => {
                                if !x.frozen.contains(&usize::MAX) {
                                    x.frozen.push(usize::MAX);
                                }
                                go(x, b, not_taken, walk, prog);
                            }
                        }
                        return Ok(());
                    }
                }
                go(x, b, if c { taken } else { not_taken }, walk, prog);
            }
        }
        return Ok(());
    }
    let on = x.on();
    let active = if on { x.exec } else { 0 };
    let lane_on = |l: usize| active >> l & 1 != 0;
    let wave = i as u32;
    let word_of = |addr: u32| {
        let word = (addr / 4) as usize;
        if !addr.is_multiple_of(4) || word >= prog.lds_words {
            return Err(Failure::OutOfBounds {
                wave: i,
                block: b,
                addr,
            });
        }
        Ok(word)
    };
    match block.ops[k] {
        Op::Barrier => {
            x.wait = Wait::Barrier(b, k);
            return Ok(());
        }
        Op::ExecPush(c) => {
            x.execs.push(x.exec);
            x.exec &= mask_of(&x.v[c]);
        }
        Op::ExecPop => x.exec = x.execs.pop().expect("a balanced EXEC stack"),
        Op::ExecKeep(c) => x.exec &= mask_of(&x.v[c]),
        Op::LdsRead { dst, addr } => {
            for &l in lanes.iter().filter(|&&l| lane_on(l)) {
                let word = word_of(x.v[addr][l])?;
                m.event += 1;
                m.seen.insert((i, l, word), m.event);
                x.v[dst][l] = m.lds[word];
            }
        }
        Op::LdsWrite { addr, data } => {
            for &l in lanes.iter().filter(|&&l| lane_on(l)) {
                let word = word_of(x.v[addr][l])?;
                m.event += 1;
                if m.lds[word] != x.v[data][l] {
                    m.changed[word] = m.event;
                }
                m.lds[word] = x.v[data][l];
            }
        }
        Op::LdsAdd { addr, data, dst } => {
            for &l in lanes.iter().filter(|&&l| lane_on(l)) {
                let word = word_of(x.v[addr][l])?;
                m.event += 1;
                let old = m.lds[word];
                m.lds[word] = old.wrapping_add(x.v[data][l]);
                if m.lds[word] != old {
                    m.changed[word] = m.event;
                }
                m.seen.insert((i, l, word), m.event);
                if let Some(d) = dst {
                    x.v[d][l] = old;
                }
            }
        }
        Op::LdsCmpst {
            dst,
            addr,
            cmp,
            new,
        } => {
            let (mut tried, mut won) = (false, false);
            for &l in lanes.iter().filter(|&&l| lane_on(l)) {
                tried = true;
                let word = word_of(x.v[addr][l])?;
                m.event += 1;
                let old = m.lds[word];
                if old == x.v[cmp][l] {
                    won = true;
                    if x.v[new][l] != old {
                        m.changed[word] = m.event;
                    }
                    m.lds[word] = x.v[new][l];
                } else if let Some(&last) = m.seen.get(&(i, l, word))
                    && m.changed[word] < last
                {
                    return Err(Failure::CasNoProgress {
                        wave: i,
                        lane: l,
                        word,
                    });
                }
                m.seen.insert((i, l, word), m.event);
                x.v[dst][l] = old;
            }
            if tried {
                m.cas_rounds += 1;
                m.cas_rounds_without_win += u64::from(!won);
            }
        }
        Op::Store { index, data } => {
            for l in (0..LANES).filter(|&l| lane_on(l)) {
                let at = x.v[index][l] as usize;
                assert!(
                    at < m.out.len(),
                    "output index {at} outside the test's buffer"
                );
                m.out[at] = x.v[data][l];
            }
        }
        Op::SOracle { dst, group, seed } => {
            let visit = x.visits.entry(b).or_insert(0);
            let k = *visit;
            *visit += 1;
            // splitmix64 over (seed, block, visit, wave), one finalising round per part
            let mix = |mut z: u64| {
                z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
                z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
                z ^ z >> 31
            };
            let wave_part = if group { 0 } else { i as u64 + 1 };
            let h = mix(mix(mix(seed ^ mix(b as u64)) ^ u64::from(k)) ^ wave_part);
            x.s[dst] = if k < 6 { (h >> 32 & 1) as u32 } else { k & 1 };
        }
        _ if !on => {}
        Op::SConst(d, c) => x.s[d] = c,
        Op::SWave(d) => x.s[d] = wave,
        Op::SAdd(d, a, c) => x.s[d] = x.s[a].wrapping_add(x.s[c]),
        Op::SAddK(d, a, c) => x.s[d] = x.s[a].wrapping_add(c),
        Op::SMul(d, a, c) => x.s[d] = x.s[a].wrapping_mul(x.s[c]),
        Op::SAndK(d, a, c) => x.s[d] = x.s[a] & c,
        Op::SLt(d, a, c) => x.s[d] = u32::from(x.s[a] < x.s[c]),
        Op::SLtK(d, a, c) => x.s[d] = u32::from(x.s[a] < c),
        Op::SEqK(d, a, c) => x.s[d] = u32::from(x.s[a] == c),
        Op::SNot(d, a) => x.s[d] = u32::from(x.s[a] == 0),
        Op::SReadFirst(d, a) => {
            let l = if x.exec == 0 {
                0
            } else {
                x.exec.trailing_zeros() as usize
            };
            x.s[d] = x.v[a][l];
        }
        Op::SAny(d, a) => x.s[d] = u32::from(x.exec & mask_of(&x.v[a]) != 0),
        vector => {
            let base = wave * LANES as u32;
            for l in (0..LANES).filter(|&l| x.exec >> l & 1 != 0) {
                let (v, s) = (&mut x.v, &x.s);
                v[dst_of(vector)][l] = match vector {
                    Op::VConst(_, c) => c,
                    Op::VThread(_) => base + l as u32,
                    Op::VLane(_) => l as u32,
                    Op::VFromS(_, a) => s[a],
                    Op::VMov(_, a) => v[a][l],
                    Op::VAddK(_, a, c) => v[a][l].wrapping_add(c),
                    Op::VMulK(_, a, c) => v[a][l].wrapping_mul(c),
                    Op::VAndK(_, a, c) => v[a][l] & c,
                    Op::VEq(_, a, c) => u32::from(v[a][l] == v[c][l]),
                    Op::VEqK(_, a, c) => u32::from(v[a][l] == c),
                    Op::VNe(_, a, c) => u32::from(v[a][l] != v[c][l]),
                    Op::VLtK(_, a, c) => u32::from(v[a][l] < c),
                    other => unreachable!("{other:?}"),
                };
            }
        }
    }
    x.at += 1;
    Ok(())
}

fn dst_of(op: Op) -> usize {
    match op {
        Op::VConst(d, _)
        | Op::VThread(d)
        | Op::VLane(d)
        | Op::VFromS(d, _)
        | Op::VMov(d, _)
        | Op::VAddK(d, _, _)
        | Op::VMulK(d, _, _)
        | Op::VAndK(d, _, _)
        | Op::VEq(d, _, _)
        | Op::VEqK(d, _, _)
        | Op::VNe(d, _, _)
        | Op::VLtK(d, _, _) => d,
        other => unreachable!("{other:?} writes no vector"),
    }
}

fn mask_of(v: &[u32; LANES]) -> u64 {
    (0..LANES).filter(|&l| v[l] != 0).fold(0, |m, l| m | 1 << l)
}

fn test_of(x: &Wave, t: Test) -> bool {
    match t {
        Test::S(s) => x.s[s] != 0,
        Test::ExecAny => x.exec != 0,
    }
}

/// Moves `x` from `from` to `to` (or [`END`]), doing the walk's actions on the edge.
fn go(x: &mut Wave, from: usize, to: usize, walk: &verify_groups::Walk, prog: &Prog) {
    for act in walk
        .actions
        .get(&(from, to))
        .map(Vec::as_slice)
        .unwrap_or(&[])
    {
        match *act {
            Action::Push(a) => {
                let Term::Branch { test, .. } = prog.blocks[a].term else {
                    unreachable!()
                };
                let c = test_of(x, test);
                x.preds.push((x.pred, c));
                x.pred = x.pred && c;
            }
            Action::Flip(_) => {
                let &(before, c) = x.preds.last().expect("pushed");
                x.pred = before && !c;
            }
            Action::Pop(_) => {
                let (before, _) = x.preds.pop().expect("pushed");
                x.pred = before;
            }
        }
    }
    x.at = 0;
    if to == END {
        x.wait = Wait::Ended;
    } else {
        x.block = to;
        x.wait = Wait::Run;
    }
}

/// Runs `prog` under every schedule of [`schedules`]: the outcomes, or the first failure
/// with its schedule.
pub(crate) fn run_all(
    prog: &Prog,
    waves: usize,
    max_steps: u64,
    loop_limit: Option<u32>,
) -> Result<Vec<Outcome>, (Schedule, Failure)> {
    schedules()
        .into_iter()
        .map(|s| run(prog, waves, s, max_steps, loop_limit).map_err(|f| (s, f)))
        .collect()
}

/// Runs `prog` under every schedule, asserts that every outcome gives the same LDS, output
/// and barrier counts, and returns the first.
pub(crate) fn same_under_every_schedule(
    prog: &Prog,
    waves: usize,
    loop_limit: Option<u32>,
) -> Outcome {
    let all = run_all(prog, waves, 1 << 20, loop_limit).unwrap_or_else(|e| panic!("{e:?}"));
    for o in &all[1..] {
        assert_eq!(
            (&o.lds, &o.out, &o.barriers),
            (&all[0].lds, &all[0].out, &all[0].barriers)
        );
    }
    all[0].clone()
}

/// The interpreter program of a group graph: each node's barriers, and its branch decided
/// by an [`Op::SOracle`] of `seed`, the same for the group where the branch is
/// group-uniform, per wave otherwise (votes: each wave's ask). This is the bridge from a
/// real program's group graph ([`verify_groups::group_graph`]) to the schedules: it runs
/// the barrier structure, not the program's data.
pub(crate) fn prog_of_graph(g: &Graph, seed: u64) -> Prog {
    let blocks = g
        .nodes
        .iter()
        .map(|n| {
            let mut ops = vec![Op::Barrier; n.barriers as usize];
            let term = match n.succ {
                Succ::Jump(t) => Term::Jump(t),
                Succ::End => Term::End,
                Succ::Branch {
                    cond,
                    taken,
                    not_taken,
                } => {
                    ops.push(Op::SOracle {
                        dst: 0,
                        group: cond == Cond::Uniform,
                        seed,
                    });
                    // A vote's loop: its way round (a latch's header).
                    Term::Branch {
                        kind: cond,
                        test: Test::S(0),
                        taken,
                        not_taken,
                        loop_id: taken,
                    }
                }
            };
            Block { ops, term }
        })
        .collect();
    Prog {
        blocks,
        lds_words: 1,
        out_words: 1,
        vote_barriers: 0,
        wave_stop: LimitStop::ToExit,
        check_decisions: false,
    }
}

/// What [`run_graph`] saw: the runs, and the barrier counts per wave they ended with (equal
/// in every wave of each run).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GraphRuns {
    pub runs: usize,
    pub counts: std::collections::BTreeSet<u32>,
}

/// Runs the group graph `g` for `waves` waves under every schedule and every seed.
pub(crate) fn run_graph(
    g: &Graph,
    waves: usize,
    seeds: &[u64],
    max_steps: u64,
) -> Result<GraphRuns, (Schedule, u64, Failure)> {
    let mut out = GraphRuns {
        runs: 0,
        counts: Default::default(),
    };
    for &seed in seeds {
        let prog = prog_of_graph(g, seed);
        for s in schedules() {
            let o = run(&prog, waves, s, max_steps, None).map_err(|f| (s, seed, f))?;
            out.runs += 1;
            out.counts.insert(o.barriers[0]);
        }
    }
    Ok(out)
}

#[path = "wave_interp_tests.rs"]
mod tests;
