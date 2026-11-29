// SPDX-License-Identifier: GPL-3.0-or-later
//! The group verifier: a proof that every wave of a thread group meets the same group barriers.
//!
//! It is used by the report-only wave64 checker ([`super::w64_check`],
//! `VICTORY_WAVE_VERIFY=check`), which calls it on what a wave64 form lowered. It was written
//! for a lowering in which one host wave runs one console wave64, which is also the folded
//! form's model (`crate::fold`). The proof's two parts are named B1 (barriers in group-uniform
//! control flow) and B7 (progress across waves) below; B8 is the schedule interpreter of
//! [`super::wave_interp`], which runs the same graphs.
//!
//! A group of several console waves meets at group barriers: the title's `s_barrier`, the
//! fences a lowering puts around LDS accesses, a wave counter's syncs, and the group votes of
//! group-uniform loops. A barrier that one wave reaches and another does not, or reaches a
//! different number of times, hangs the group on the card. This pass proves, over the program
//! a lowering emits, that every block holding a group barrier or a vote lies in control flow
//! that is uniform for the whole group, and it refuses the program otherwise.
//!
//! The proof works on a [`Graph`], the program at the group level. Each node is an IR block
//! with the number of group barriers the lowering emits in it, and each branch has one of
//! four kinds ([`Cond`]):
//! - group-uniform, by the value analysis below;
//! - a group vote;
//! - wave-predicated: every wave walks both sides, its side effects off where its
//!   predicate is;
//! - per wave.
//!
//! The steps:
//! 1. **Walk.** Wave-predicated regions are linearised into the order a wave walks them
//!    ([`walk`]). A region must be single-entry, its two sides disjoint, and its edges must
//!    stay inside it, at its post-dominator join, or at an end. So no loop latch or loop
//!    exit is predicated.
//! 2. **Barriers.** In the walked graph, every barrier node's iterated control dependence
//!    (Ferrante, Ottenstein and Warren; post-dominators with one virtual exit, so an early
//!    `s_endpgm` counts) must hold only group-uniform branches and votes. Then every wave
//!    takes the same decisions on the way to each barrier, and so it meets the same barriers
//!    in the same order, the same number of times. This is the formal form of the SPIR-V
//!    and HLSL rule "a barrier only in uniform control flow".
//! 3. **Counts.** For each path, the group barriers per wave ([`GroupProof`]): the set over
//!    the loop-free paths, each loop counted once, plus each loop's count per further
//!    iteration.
//!
//! Group-uniform values ([`taint`]; after #1140's `is_group_uniform_val`, Vladimir-Human):
//! - **Uniform:** constants, the user SGPRs, the thread-group id SGPRs, EXEC on entry (full
//!   console waves), and scalar loads at uniform addresses. Scalar loads go through the
//!   constant cache: [hyp] no wave of the group writes those words during the dispatch.
//! - **Not uniform:**
//!   - the thread ids and every other VGPR on entry;
//!   - the thread-group info and scratch SGPRs;
//!   - LDS and memory results, `v_mbcnt`, DPP, permlanes, `v_readlane`, timers;
//!   - a `v_readfirstlane` whose EXEC is not the one its source was written under;
//!   - a phi at a join of a branch that is not group-uniform;
//!   - every value defined in a loop that has an exit that is not group-uniform.
//!
//! B7 ([`progress`]): a loop run per wave (one of its exits or its latch is decided per wave)
//! must not wait on a word that another wave writes only later. A wave cannot pass that
//! write while the first spins: the write lies past a barrier the spinning wave has not
//! reached, or past the loop itself in walk order. The words its exit condition loads in the
//! loop are compared with every store and atomic outside the loop. A word reachable in the
//! walked graph only through the loop or through a barrier after it is a refusal. Under the
//! ToExit stop (`LimitStop::ToExit`) the loop itself does not block (r5), and only the barriers
//! the host adds do (r6): a title `s_barrier` holds a writer on the console as well. For each
//! `ds_cmpst_rtn_b32` retry loop it also reports whether the loop has the shape that
//! guarantees some lane wins each lockstep iteration ([`CasLoop`]).
//!
//! The pass never changes the shader: it refuses or lets the shader through unchanged.
//!
//! The barrier counts must come from what the lowering emitted (`Lowered::barriers`, a
//! per-block counter), not from a plan of it. A later pass that merges or drops group barriers
//! (the DXIL optimiser's barrier dedup, #42, `VICTORY_SHADER_OPT` bit 256) can change them:
//! a dedup inside one DXIL block drops the same barrier for every wave that runs the block, so
//! the proof of liveness holds; anything else must be proved on the optimised form.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::ShaderError;
use crate::gfx10::{Fields, Operand};
use crate::ir::{EXEC, Exit, Inst, Program, Reg, Value};
use crate::native::ComputeIo;

/// An LDS access (not a lane swizzle or permute, which no memory carries).
fn accesses_lds(inst: &Inst) -> bool {
    let name = inst.name();
    matches!(inst.fields, Fields::Ds { .. }) && !name.starts_with("ds_swizzle") && !name.contains("permute")
}

/// How the lowering decides a branch, at the group level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Cond {
    /// The same in every wave of the group (constants, group-uniform values).
    Uniform,
    /// A group vote: every wave contributes and every wave gets the group's answer.
    Vote,
    /// A wave-predicated region: every wave walks both sides.
    Predicated,
    /// Each wave by its own value.
    Wave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Succ {
    Jump(usize),
    Branch {
        cond: Cond,
        taken: usize,
        not_taken: usize,
    },
    End,
}

impl Succ {
    pub(crate) fn targets(&self) -> Vec<usize> {
        match *self {
            Succ::Jump(t) => vec![t],
            Succ::Branch {
                taken, not_taken, ..
            } => vec![taken, not_taken],
            Succ::End => vec![],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Node {
    /// Group barriers the lowering emits in this node, a vote's included.
    pub barriers: u32,
    pub succ: Succ,
}

/// The program at the group level; node 0 is the entry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Graph {
    pub nodes: Vec<Node>,
}

/// How the lowering stops a wave at `LOOP_LIMIT` in a loop decided per wave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LimitStop {
    /// Out of the program at once (a lane at the limit leaves
    /// as killed).
    OutOfProgram,
    /// Frozen at an exit (ToExit-frozen): the stopped wave leaves by
    /// one of the loop's exits with its predicate off and walks on through the original
    /// blocks. It meets the same barrier instructions as the other waves; it keeps computing,
    /// with side effects off and loads guarded or clamped, so its group-uniform values come
    /// out the same. The proof does not depend on which exit the lowering takes. A loop with
    /// no exit is refused. (A stop into a separate "drain" of barriers is not used: its
    /// barriers would be other instructions in per-wave control flow, formally UB in HLSL and
    /// DXIL.)
    ToExit,
}

/// Why a program is refused, at which node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The barrier node depends on a branch that is decided per wave.
    Divergent { node: usize, branch: usize },
    /// A predicated region (by its branch) with another way out than its join or an end, or
    /// another way in than its branch.
    Leaves { branch: usize, at: usize },
    /// A predicated region whose two sides share a node.
    Shared { branch: usize, at: usize },
    /// A cycle with more than one entry at the group level.
    Irreducible { at: usize },
    /// A node from which no end can be reached.
    NoExit { at: usize },
    /// A loop decided per wave that waits on a word another wave writes only later: the
    /// load in the loop, the store.
    WaitsOnLater { load: usize, store: usize },
    /// A voted loop whose vote reads a word that some store or atomic outside the loop writes
    /// only after it (condition 3b(i)): the load in the loop, the store.
    VoteWaitsOnLater { load: usize, store: usize },
    /// An indirect jump (`s_setpc_b64`), which may lead anywhere.
    Indirect { at: usize },
    /// A block in which the lowering emitted fewer group barriers than the title has
    /// `s_barrier`s (B7 r6 needs one host barrier per title barrier, in its block).
    FewerThanTitle { at: usize },
}

impl Refusal {
    pub(crate) fn what(&self) -> &'static str {
        match self {
            Refusal::Divergent { .. } => {
                "wave64 groups: a group barrier under a branch that is not group-uniform"
            }
            Refusal::Leaves { .. } => {
                "wave64 groups: a wave-predicated region with another way out"
            }
            Refusal::Shared { .. } => {
                "wave64 groups: a wave-predicated region whose sides share code"
            }
            Refusal::Irreducible { .. } => {
                "wave64 groups: irreducible control flow at the group level"
            }
            Refusal::NoExit { .. } => "wave64 groups: a cycle no wave leaves",
            Refusal::WaitsOnLater { .. } => {
                "wave64 groups: a per-wave loop waits on a word another wave writes only later"
            }
            Refusal::VoteWaitsOnLater { .. } => {
                "wave64 groups: a group loop's vote waits on a word written only after the loop"
            }
            Refusal::Indirect { .. } => "wave64 groups: an indirect jump at the group level",
            Refusal::FewerThanTitle { .. } => {
                "wave64 groups: fewer group barriers emitted than the title has in a block"
            }
        }
    }

    /// The same refusal with the virtual nodes of [`with_limit_stops`] named by the IR block
    /// they stand for.
    fn at_origin(self, origin: &[usize]) -> Refusal {
        let o = |b: usize| origin.get(b).copied().unwrap_or(b);
        match self {
            Refusal::Divergent { node, branch } => Refusal::Divergent {
                node: o(node),
                branch: o(branch),
            },
            Refusal::Leaves { branch, at } => Refusal::Leaves {
                branch: o(branch),
                at: o(at),
            },
            Refusal::Shared { branch, at } => Refusal::Shared {
                branch: o(branch),
                at: o(at),
            },
            Refusal::Irreducible { at } => Refusal::Irreducible { at: o(at) },
            Refusal::NoExit { at } => Refusal::NoExit { at: o(at) },
            Refusal::Indirect { at } => Refusal::Indirect { at: o(at) },
            r @ (Refusal::WaitsOnLater { .. }
            | Refusal::VoteWaitsOnLater { .. }
            | Refusal::FewerThanTitle { .. }) => r,
        }
    }

    /// The node to name in the refusal.
    pub(crate) fn node(&self) -> usize {
        match *self {
            Refusal::Divergent { node, .. } => node,
            Refusal::Leaves { at, .. } | Refusal::Shared { at, .. } => at,
            Refusal::Irreducible { at } | Refusal::NoExit { at } => at,
            Refusal::Indirect { at } | Refusal::FewerThanTitle { at } => at,
            Refusal::WaitsOnLater { load, .. } | Refusal::VoteWaitsOnLater { load, .. } => load,
        }
    }
}

/// What a wave does on an edge of the walked graph, for a predicated region (by its branch):
/// `Push` takes the branch's condition into the predicate for the taken side, `Flip` turns
/// to the not-taken side, `Pop` restores the predicate from before the branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Push(usize),
    Flip(usize),
    Pop(usize),
}

/// The end of the program, as an edge target in [`Walk::actions`].
pub(crate) const END: usize = usize::MAX;

/// A predicated region: its branch, its join (`None`: the program's end), and its sides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Region {
    pub branch: usize,
    pub join: Option<usize>,
    pub taken: Vec<usize>,
    pub not_taken: Vec<usize>,
}

/// The graph a wave walks: predicated regions in their walk order.
#[derive(Debug, Clone)]
pub(crate) struct Walk {
    pub graph: Graph,
    /// Per edge (from, to, or [`END`]): what the wave does on it, in order.
    // (read by the schedule interpreter and the tests only)
    #[cfg_attr(not(test), allow(dead_code))]
    pub actions: HashMap<(usize, usize), Vec<Action>>,
    pub regions: Vec<Region>,
}

/// A barrier site and the branches it is control dependent on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Site {
    pub node: usize,
    pub barriers: u32,
    pub controls: Vec<(usize, Cond)>,
}

/// The barriers per wave of one loop: its header, and the counts for one more iteration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoopCount {
    pub header: usize,
    pub per_iteration: BTreeSet<u32>,
}

/// A `ds_cmpst_rtn_b32` in a loop: its block and instruction, and whether the loop has the
/// shape in which some lane wins in every lockstep iteration ([`cas_loops`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CasLoop {
    pub block: usize,
    pub inst: usize,
    pub wins: bool,
}

/// What the verifier proved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GroupProof {
    pub sites: Vec<Site>,
    /// Group barriers per wave on each loop-free path of the walked graph, from the entry to
    /// an end, with every loop's body counted once. Each wave meets this count, plus
    /// `per_iteration` for each further iteration of each loop it passes. All waves take the
    /// same group-uniform decisions, so all waves meet the same count.
    pub per_path: BTreeSet<u32>,
    pub loops: Vec<LoopCount>,
    /// Some count set held more than [`MAX_COUNTS`] values; the smallest and largest kept.
    pub truncated: bool,
    pub regions: usize,
    pub cas: Vec<CasLoop>,
}

/// The most values kept per count set.
pub(crate) const MAX_COUNTS: usize = 64;

/// What the lowering emits at the group level, per IR block.
pub(crate) struct Lowered<'a> {
    /// The group barriers the lowering emitted in block `b`, votes excluded: the title's
    /// `s_barrier`, the LDS fences, and the wave counter's syncs in block 0.
    pub barriers: &'a dyn Fn(usize) -> u32,
    /// The branch closing `b` is lowered as a wave-predicated region.
    pub predicated: &'a dyn Fn(usize) -> bool,
    /// The branch closing `b` is decided by a group vote, at this many barriers.
    pub vote: &'a dyn Fn(usize) -> Option<u32>,
    /// Where a wave stopped by `LOOP_LIMIT` in a loop decided per wave goes ([`LimitStop`]).
    pub limit: LimitStop,
}

// What the lowering must do for the proof to hold (B5):
// - A wave whose predicate is off walks the region and meets every barrier in it. An end
//   inside a predicated side is not an end for the wave: [`walk`] turns it into a way on,
//   to the other side or the join. The lowering must let such a wave walk on with its
//   predicate off, and end it only where the walk does.
// - With the predicate off there are no LDS, atomic, UAV or export side effects, and loads
//   are guarded or clamped. At the join every scalar the region wrote is selected (VCC, SCC,
//   M0) and EXEC is restored.
// - A loop decided per wave inside a predicated region must leave when the predicate is
//   off: its scalars are frozen there, so its own exit test would not change.

/// The title's own `s_barrier`s in block `b` (one group barrier each when lowered).
pub(crate) fn title_barriers(p: &Program, b: usize) -> u32 {
    p.blocks[b]
        .insts
        .iter()
        .filter(|i| i.name() == "s_barrier")
        .count() as u32
}

/// Proves `p`, as `low` says the lowering lowered it, for a group of `cs`. Refuses with
/// [`ShaderError::Unsupported`] at the block it names.
pub(crate) fn check(
    p: &Program,
    cs: &ComputeIo,
    lowered: &Lowered,
) -> Result<GroupProof, ShaderError> {
    let refuse = |r: Refusal| ShaderError::Unsupported {
        offset: p.blocks.get(r.node()).map_or(0, |b| b.offset),
        what: r.what(),
    };
    // An indirect jump may lead anywhere, cycles included.
    let reached = rpo(p.blocks.len(), 0, &|b| p.blocks[b].exit.successors());
    if let Some(&at) = reached
        .iter()
        .find(|&&b| p.blocks[b].exit == Exit::Indirect)
    {
        return Err(refuse(Refusal::Indirect { at }));
    }
    let (g, _) = graph_of(p, cs, lowered);
    let (limited, origin) = with_limit_stops(&g, lowered.limit).map_err(refuse)?;
    let refuse = |r: Refusal| refuse(r.at_origin(&origin));
    let mut proof = verify(&limited).map_err(refuse)?;
    let w = walk(&g).map_err(refuse)?;
    // B7 r6 counts the host's own barriers as emitted minus the title's (ToExit only): a
    // title barrier the lowering left out or moved must not go uncounted .
    if lowered.limit == LimitStop::ToExit
        && let Some(at) =
            (0..p.blocks.len()).find(|&b| (lowered.barriers)(b) < title_barriers(p, b))
    {
        return Err(refuse(Refusal::FewerThanTitle { at }));
    }
    progress(p, &w, lowered).map_err(refuse)?;
    proof.cas = cas_loops(p, &w.graph);
    Ok(proof)
}

/// `g` with `LOOP_LIMIT`'s stop made visible. A loop that a branch
/// decided per wave leaves or goes round may hit the limit in one wave and not in another.
/// So each of its back edges goes through a virtual node, a branch decided per wave between
/// the header and the stop that `mode` gives ([`LimitStop`]). A loop whose every exit and
/// latch is group-uniform or voted counts its iterations the same in every wave, so all waves
/// stop together, and it gets no stop. Returns the graph and, per node, the IR block it
/// stands for.
pub(crate) fn with_limit_stops(
    g: &Graph,
    limit_mode: LimitStop,
) -> Result<(Graph, Vec<usize>), Refusal> {
    let n = g.nodes.len();
    let mut out = Graph {
        nodes: g.nodes.clone(),
    };
    let mut origin: Vec<usize> = (0..n).collect();
    let mut end = None;
    for (h, body) in loops_of(g) {
        let apart = body.iter().any(|&b| match g.nodes[b].succ {
            Succ::Branch {
                cond,
                taken,
                not_taken,
            } => {
                cond != Cond::Uniform
                    && cond != Cond::Vote
                    && (!body.contains(&taken)
                        || !body.contains(&not_taken)
                        || taken == h
                        || not_taken == h)
            }
            _ => false,
        });
        if !apart {
            continue;
        }
        let mut exits: Vec<usize> = body
            .iter()
            .flat_map(|&b| g.nodes[b].succ.targets())
            .filter(|t| !body.contains(t))
            .collect();
        exits.sort_unstable();
        exits.dedup();
        let stop = match limit_mode {
            LimitStop::OutOfProgram => *end.get_or_insert_with(|| {
                out.nodes.push(Node {
                    barriers: 0,
                    succ: Succ::End,
                });
                origin.push(h);
                out.nodes.len() - 1
            }),
            LimitStop::ToExit => {
                let Some((&last, rest)) = exits.split_last() else {
                    return Err(Refusal::NoExit { at: h });
                };
                // To every exit, decided per wave: the proof holds whichever exit the
                // lowering takes.
                let mut to = last;
                for &e in rest.iter().rev() {
                    let succ = Succ::Branch {
                        cond: Cond::Wave,
                        taken: e,
                        not_taken: to,
                    };
                    out.nodes.push(Node { barriers: 0, succ });
                    origin.push(h);
                    to = out.nodes.len() - 1;
                }
                to
            }
        };
        let mut latches: Vec<usize> = body
            .iter()
            .copied()
            .filter(|&b| g.nodes[b].succ.targets().contains(&h))
            .collect();
        latches.sort_unstable();
        for u in latches {
            let v = out.nodes.len();
            let succ = Succ::Branch {
                cond: Cond::Wave,
                taken: stop,
                not_taken: h,
            };
            out.nodes.push(Node { barriers: 0, succ });
            origin.push(h);
            let redirect = |t: usize| if t == h { v } else { t };
            out.nodes[u].succ = match out.nodes[u].succ {
                Succ::Jump(t) => Succ::Jump(redirect(t)),
                Succ::Branch {
                    cond,
                    taken,
                    not_taken,
                } => Succ::Branch {
                    cond,
                    taken: redirect(taken),
                    not_taken: redirect(not_taken),
                },
                Succ::End => Succ::End,
            };
        }
    }
    Ok((out, origin))
}

/// The group graph [`check`] proves for `p`: [`graph_of`] with [`with_limit_stops`]. It is
/// the input of the B8 interpreter's bridge (`wave_interp::run_graph`), which runs a real
/// program's barrier structure under every schedule (condition before 02384a60 or
/// 6b82bc7d is switched on).
#[cfg(test)] // (used by the tests and the schedule interpreter only)
pub(crate) fn group_graph(
    p: &Program,
    cs: &ComputeIo,
    lowered: &Lowered,
) -> Result<Graph, Refusal> {
    let (g, _) = graph_of(p, cs, lowered);
    Ok(with_limit_stops(&g, lowered.limit)?.0)
}

/// Verifies `g`: walk, barriers, counts.
pub(crate) fn verify(g: &Graph) -> Result<GroupProof, Refusal> {
    let w = walk(g)?;
    let wg = &w.graph;
    let n = wg.nodes.len();
    let succ = |b: usize| wg.nodes[b].succ.targets();
    let order = rpo(n, 0, &succ);
    let mut reached = vec![false; n];
    for &b in &order {
        reached[b] = true;
    }
    let seen = |b: usize| reached[b];
    let dom = dominators(n, 0, &succ);
    let back = |u: usize, t: usize| dominates(&dom, t, u);
    // Reducible: without the back edges, no cycle is left.
    if let Some(at) = forward_cycle(wg, &order, &back) {
        return Err(Refusal::Irreducible { at });
    }
    let pdom = post_dominators(wg, &order);
    if let Some(&at) = order.iter().find(|&&b| pdom[b].is_none()) {
        return Err(Refusal::NoExit { at });
    }
    let cd = control_dependence(wg, &order, &pdom);
    let mut sites = Vec::new();
    for &b in &order {
        if wg.nodes[b].barriers == 0 {
            continue;
        }
        let mut controls: Vec<usize> = Vec::new();
        let mut todo = cd[b].clone();
        while let Some(c) = todo.pop() {
            if controls.contains(&c) {
                continue;
            }
            controls.push(c);
            todo.extend(cd[c].iter().copied());
        }
        controls.sort_unstable();
        let mut kinds = Vec::new();
        for c in controls {
            let Succ::Branch { cond, .. } = wg.nodes[c].succ else {
                continue;
            };
            if cond == Cond::Wave {
                return Err(Refusal::Divergent { node: b, branch: c });
            }
            kinds.push((c, cond));
        }
        sites.push(Site {
            node: b,
            barriers: wg.nodes[b].barriers,
            controls: kinds,
        });
    }
    let (per_path, loops, truncated) = counts(wg, &order, &back, &seen);
    Ok(GroupProof {
        sites,
        per_path,
        loops,
        truncated,
        regions: w.regions.len(),
        cas: Vec::new(),
    })
}

/// Reverse postorder of the nodes reachable from `entry`.
fn rpo(n: usize, entry: usize, succ: &dyn Fn(usize) -> Vec<usize>) -> Vec<usize> {
    let mut seen = vec![false; n];
    let mut post = Vec::with_capacity(n);
    let mut stack = vec![(entry, 0usize)];
    seen[entry] = true;
    while let Some(&mut (b, ref mut k)) = stack.last_mut() {
        let s = succ(b);
        if *k < s.len() {
            let t = s[*k];
            *k += 1;
            if t < n && !seen[t] {
                seen[t] = true;
                stack.push((t, 0));
            }
        } else {
            post.push(b);
            stack.pop();
        }
    }
    post.reverse();
    post
}

/// Immediate dominators (Cooper, Harvey and Kennedy) of the nodes reachable from `entry`;
/// the entry's is itself, an unreached node's `None`.
fn dominators(n: usize, entry: usize, succ: &dyn Fn(usize) -> Vec<usize>) -> Vec<Option<usize>> {
    let order = rpo(n, entry, succ);
    let mut index = vec![usize::MAX; n];
    for (i, &b) in order.iter().enumerate() {
        index[b] = i;
    }
    let mut preds = vec![Vec::new(); n];
    for &b in &order {
        for s in succ(b) {
            if s < n && index[s] != usize::MAX {
                preds[s].push(b);
            }
        }
    }
    let mut idom: Vec<Option<usize>> = vec![None; n];
    idom[entry] = Some(entry);
    let intersect = |idom: &[Option<usize>], mut a: usize, mut b: usize| {
        while a != b {
            while index[a] > index[b] {
                a = idom[a].expect("processed");
            }
            while index[b] > index[a] {
                b = idom[b].expect("processed");
            }
        }
        a
    };
    loop {
        let mut changed = false;
        for &b in order.iter().skip(1) {
            let mut new = None;
            for &p in &preds[b] {
                if idom[p].is_some() {
                    new = Some(match new {
                        None => p,
                        Some(x) => intersect(&idom, x, p),
                    });
                }
            }
            if new != idom[b] {
                idom[b] = new;
                changed = true;
            }
        }
        if !changed {
            return idom;
        }
    }
}

/// Whether `a` dominates `b` under `idom`.
fn dominates(idom: &[Option<usize>], a: usize, mut b: usize) -> bool {
    loop {
        if a == b {
            return true;
        }
        match idom[b] {
            Some(up) if up != b => b = up,
            _ => return false,
        }
    }
}

/// Immediate post-dominators over the reached nodes, with the virtual exit as index `n`
/// (`Some(n)`: only the exit post-dominates); `None` for a node that reaches no end.
fn post_dominators(g: &Graph, order: &[usize]) -> Vec<Option<usize>> {
    let n = g.nodes.len();
    let mut preds = vec![Vec::new(); n + 1];
    for &b in order {
        for t in g.nodes[b].succ.targets() {
            preds[t].push(b);
        }
        if g.nodes[b].succ == Succ::End {
            preds[n].push(b);
        }
    }
    let reverse = |b: usize| preds[b].clone();
    let mut idom = dominators(n + 1, n, &reverse);
    idom.truncate(n);
    idom
}

/// Per node, the branches it is control dependent on.
fn control_dependence(g: &Graph, order: &[usize], pdom: &[Option<usize>]) -> Vec<Vec<usize>> {
    let n = g.nodes.len();
    let mut cd = vec![Vec::new(); n];
    for &a in order {
        let Succ::Branch {
            taken, not_taken, ..
        } = g.nodes[a].succ
        else {
            continue;
        };
        let stop = pdom[a].unwrap_or(n);
        for s in [taken, not_taken] {
            let mut y = s;
            while y != stop && y < n {
                if !cd[y].contains(&a) {
                    cd[y].push(a);
                }
                match pdom[y] {
                    Some(up) => y = up,
                    None => break,
                }
            }
        }
    }
    cd
}

/// A node on a cycle of forward (not back) edges, if any.
fn forward_cycle(
    g: &Graph,
    order: &[usize],
    is_back: &dyn Fn(usize, usize) -> bool,
) -> Option<usize> {
    let n = g.nodes.len();
    let mut ins = vec![0usize; n];
    let mut reached = vec![false; n];
    for &b in order {
        reached[b] = true;
    }
    for &b in order {
        for t in g.nodes[b].succ.targets() {
            if !is_back(b, t) {
                ins[t] += 1;
            }
        }
    }
    let mut ready: Vec<usize> = order.iter().copied().filter(|&b| ins[b] == 0).collect();
    let mut done = 0;
    while let Some(b) = ready.pop() {
        done += 1;
        for t in g.nodes[b].succ.targets() {
            if !is_back(b, t) {
                ins[t] -= 1;
                if ins[t] == 0 {
                    ready.push(t);
                }
            }
        }
    }
    (done < order.len()).then(|| *order.iter().find(|&&b| ins[b] > 0).expect("a node left"))
}

/// A count set, capped at [`MAX_COUNTS`] values.
fn cap(set: &mut BTreeSet<u32>, truncated: &mut bool) {
    if set.len() > MAX_COUNTS {
        *truncated = true;
        let keep: BTreeSet<u32> = set
            .iter()
            .take(MAX_COUNTS / 2)
            .chain(set.iter().rev().take(MAX_COUNTS / 2))
            .copied()
            .collect();
        *set = keep;
    }
}

/// The barriers per wave per loop-free path, and per loop iteration.
fn counts(
    g: &Graph,
    order: &[usize],
    back: &dyn Fn(usize, usize) -> bool,
    seen: &dyn Fn(usize) -> bool,
) -> (BTreeSet<u32>, Vec<LoopCount>, bool) {
    let n = g.nodes.len();
    let mut truncated = false;
    let shift = |set: &BTreeSet<u32>, by: u32| -> BTreeSet<u32> {
        set.iter().map(|c| c.saturating_add(by)).collect()
    };
    // From each node to an end.
    let mut to_end: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); n];
    for &b in order.iter().rev() {
        let own = g.nodes[b].barriers;
        let mut out = BTreeSet::new();
        if g.nodes[b].succ == Succ::End {
            out.insert(own);
        }
        for t in g.nodes[b].succ.targets() {
            if !back(b, t) {
                out.extend(shift(&to_end[t], own));
            }
        }
        cap(&mut out, &mut truncated);
        to_end[b] = out;
    }
    // Each loop: its body (natural loop of its back edges), then once round it.
    let mut headers: Vec<usize> = Vec::new();
    let mut latches: HashMap<usize, Vec<usize>> = HashMap::new();
    for &b in order {
        for t in g.nodes[b].succ.targets() {
            if back(b, t) {
                if !headers.contains(&t) {
                    headers.push(t);
                }
                latches.entry(t).or_default().push(b);
            }
        }
    }
    let mut preds = vec![Vec::new(); n];
    for &b in order {
        for t in g.nodes[b].succ.targets() {
            preds[t].push(b);
        }
    }
    let mut loops = Vec::new();
    for &h in &headers {
        let body = natural_loop(h, &latches[&h], &preds, seen);
        let mut round: HashMap<usize, BTreeSet<u32>> = HashMap::new();
        for &b in order.iter().rev().filter(|b| body.contains(b)) {
            let own = g.nodes[b].barriers;
            let mut out = BTreeSet::new();
            for t in g.nodes[b].succ.targets() {
                if t == h && back(b, t) {
                    out.insert(own);
                } else if !back(b, t) && body.contains(&t) {
                    out.extend(shift(&round[&t], own));
                }
            }
            cap(&mut out, &mut truncated);
            round.insert(b, out);
        }
        loops.push(LoopCount {
            header: h,
            per_iteration: round.remove(&h).unwrap_or_default(),
        });
    }
    (to_end[0].clone(), loops, truncated)
}

/// The natural loop of header `h` with back edges from `latches`.
fn natural_loop(
    h: usize,
    latches: &[usize],
    preds: &[Vec<usize>],
    seen: &dyn Fn(usize) -> bool,
) -> HashSet<usize> {
    let mut body = HashSet::from([h]);
    let mut todo: Vec<usize> = latches.to_vec();
    while let Some(b) = todo.pop() {
        if seen(b) && body.insert(b) {
            todo.extend(preds[b].iter().copied());
        }
    }
    body
}

/// The nodes reachable from `from` without passing `avoid` (`from` itself counts unless it
/// is `avoid`).
fn reach(g: &Graph, from: usize, avoid: Option<usize>) -> Vec<bool> {
    let n = g.nodes.len();
    let mut seen = vec![false; n];
    let mut todo = vec![from];
    while let Some(b) = todo.pop() {
        if b >= n || seen[b] || Some(b) == avoid {
            continue;
        }
        seen[b] = true;
        todo.extend(g.nodes[b].succ.targets());
    }
    seen
}

/// Linearises every predicated region into the order a wave walks it: the taken side, then
/// the not-taken side, then the join. An end inside a region leads on to the next side or the
/// join: a wave that ends there walks the rest with its predicate off.
pub(crate) fn walk(g: &Graph) -> Result<Walk, Refusal> {
    let n = g.nodes.len();
    let succ = |b: usize| g.nodes[b].succ.targets();
    let order = rpo(n, 0, &succ);
    let dom = dominators(n, 0, &succ);
    let pdom = post_dominators(g, &order);
    let mut regions = Vec::new();
    for &a in &order {
        let Succ::Branch {
            cond: Cond::Predicated,
            taken,
            not_taken,
        } = g.nodes[a].succ
        else {
            continue;
        };
        let join = match pdom[a] {
            Some(j) if j < n => Some(j),
            Some(_) => None,
            None => return Err(Refusal::NoExit { at: a }),
        };
        let side = |s: usize| -> Vec<usize> {
            if Some(s) == join {
                return Vec::new();
            }
            let r = reach(g, s, join);
            (0..n).filter(|&b| r[b]).collect()
        };
        let (t, f) = (side(taken), side(not_taken));
        if let Some(&at) = t.iter().find(|b| f.contains(b)) {
            return Err(Refusal::Shared { branch: a, at });
        }
        for &b in t.iter().chain(&f) {
            // Entered only through the branch, and left only to the join or an end.
            if b == a || !dominates(&dom, a, b) {
                return Err(Refusal::Leaves { branch: a, at: b });
            }
            for x in succ(b) {
                if Some(x) != join && !t.contains(&x) && !f.contains(&x) {
                    return Err(Refusal::Leaves { branch: a, at: b });
                }
            }
        }
        regions.push(Region {
            branch: a,
            join,
            taken: t,
            not_taken: f,
        });
    }
    // Inner regions first: an outer one then sees the inner ones' redirected edges.
    regions.sort_by_key(|r| r.taken.len() + r.not_taken.len());
    let mut nodes = g.nodes.clone();
    let mut actions: HashMap<(usize, usize), Vec<Action>> = HashMap::new();
    for r in &regions {
        let a = r.branch;
        let Succ::Branch {
            taken, not_taken, ..
        } = nodes[a].succ
        else {
            unreachable!()
        };
        let join_or_end = r.join.unwrap_or(END);
        // Where a side's way out leads, and what the wave does on it.
        let (first, after_first): (usize, (usize, Action)) = if r.taken.is_empty() {
            (not_taken, (join_or_end, Action::Pop(a)))
        } else if r.not_taken.is_empty() {
            (taken, (join_or_end, Action::Pop(a)))
        } else {
            (taken, (not_taken, Action::Flip(a)))
        };
        let mut entry = vec![Action::Push(a)];
        if r.taken.is_empty() {
            entry.push(Action::Flip(a));
        }
        nodes[a].succ = Succ::Jump(first);
        actions.insert((a, first), entry);
        let redirect = |nodes: &mut Vec<Node>,
                        actions: &mut HashMap<(usize, usize), Vec<Action>>,
                        side: &[usize],
                        to: usize,
                        act: Action| {
            for &b in side {
                let outs: Vec<usize> = match nodes[b].succ {
                    Succ::End => vec![END],
                    s => s
                        .targets()
                        .into_iter()
                        .filter(|&x| Some(x) == r.join)
                        .collect(),
                };
                for x in outs {
                    let mut acts = actions.remove(&(b, x)).unwrap_or_default();
                    acts.push(act);
                    if to != END {
                        nodes[b].succ = match nodes[b].succ {
                            Succ::End => Succ::Jump(to),
                            Succ::Jump(_) => Succ::Jump(to),
                            Succ::Branch {
                                cond,
                                taken,
                                not_taken,
                            } => Succ::Branch {
                                cond,
                                taken: if Some(taken) == r.join { to } else { taken },
                                not_taken: if Some(not_taken) == r.join {
                                    to
                                } else {
                                    not_taken
                                },
                            },
                        };
                    }
                    actions.insert((b, to), acts);
                }
            }
        };
        let (side1, side2) = if r.taken.is_empty() {
            (&r.not_taken, None)
        } else {
            (&r.taken, Some(&r.not_taken))
        };
        match side2 {
            Some(s2) if !s2.is_empty() => {
                redirect(
                    &mut nodes,
                    &mut actions,
                    side1,
                    after_first.0,
                    after_first.1,
                );
                redirect(&mut nodes, &mut actions, s2, join_or_end, Action::Pop(a));
            }
            _ => redirect(
                &mut nodes,
                &mut actions,
                side1,
                after_first.0,
                after_first.1,
            ),
        }
    }
    Ok(Walk {
        graph: Graph { nodes },
        actions,
        regions,
    })
}

// ---- the IR at the group level ----

/// The values of `p` that are not group-uniform, as the lowering lowers it by `low`: the
/// second result of [`graph_of`]. One definition of group-uniform for the lowering (m3r's
/// choice of which wave branches need predication) and for the verifier.
#[cfg(test)] // (used by the tests and the schedule interpreter only)
pub(crate) fn not_group_uniform(p: &Program, cs: &ComputeIo, low: &Lowered) -> HashSet<Value> {
    graph_of(p, cs, low).1
}

/// Whether block `b` of `p` closes with a branch whose condition (every value its branch
/// instruction reads: SCC, VCC or EXEC) is group-uniform under `tainted`
/// ([`not_group_uniform`]). `false` for a block that does not close with a branch.
#[cfg(test)] // (used by the tests and the schedule interpreter only)
pub(crate) fn uniform_branch(p: &Program, tainted: &HashSet<Value>, b: usize) -> bool {
    matches!(p.blocks[b].exit, Exit::Branch { .. })
        && p.blocks[b]
            .insts
            .last()
            .is_some_and(|i| i.reads.iter().all(|r| !tainted.contains(&r.1)))
}

/// The group graph of `p` as `low` lowers it, and the values that are not group-uniform.
pub(crate) fn graph_of(p: &Program, cs: &ComputeIo, low: &Lowered) -> (Graph, HashSet<Value>) {
    let mut tainted = HashSet::new();
    loop {
        let g = graph_with(p, low, &tainted);
        let more = taint(p, cs, &g);
        if more == tainted {
            // (the value analysis ran on the exits as the IR has them, per wave: more is
            // tainted so, never less)
            return (hold_voted_exits(p, g, low), tainted);
        }
        tainted = more;
    }
}

/// the group loops (r7): a voted latch L (`Lowered::vote`, a branch or a jump) closes
/// the natural loop of its back edge L -> h. The loop's exits are held until the vote: a
/// running wave that takes an exit (x, t) records it and goes on in the iteration by x's
/// in-loop way; after the vote the group leaves together (again and the LOOP_LIMIT stop are
/// group decisions) and each wave goes on to the target of the exit it recorded (a frozen
/// wave to the first). So in the graph every exit edge of the loop goes to x's in-loop way
/// instead, and L becomes a vote between h and, on leaving, a per-wave choice among the exit
/// targets. The group's LOOP_LIMIT stop (an end for every wave at once) is left out: it ends
/// every wave at the same point, so it changes no wave's count against another's. An exit
/// with no in-loop way stays as it is, and the proof refuses it. Innermost loops first: an
/// inner loop's per-wave choice that leaves an outer loop is that loop's exit in turn.
pub(crate) fn hold_voted_exits(p: &Program, g: Graph, low: &Lowered) -> Graph {
    hold_exits(p.blocks.len(), g, low.vote)
}

/// [`hold_voted_exits`] on a graph whose first `n` nodes are IR blocks, `vote` per node.
pub(crate) fn hold_exits(n: usize, mut g: Graph, vote: &dyn Fn(usize) -> Option<u32>) -> Graph {
    let mut latches: Vec<(usize, usize, usize)> = Vec::new();
    {
        let size = g.nodes.len();
        let dom = dominators(size, 0, &|b| g.nodes[b].succ.targets());
        for l in 0..n.min(size) {
            if vote(l).is_none() {
                continue;
            }
            let Some(h) = g.nodes[l]
                .succ
                .targets()
                .into_iter()
                .find(|&h| dominates(&dom, h, l))
            else {
                continue;
            };
            latches.push((body_of(&g, h, l).len(), l, h));
        }
    }
    latches.sort_unstable();
    for (_, l, h) in latches {
        let body = body_of(&g, h, l);
        let mut targets: Vec<usize> = Vec::new();
        for &x in &body {
            if x == l {
                continue;
            }
            if let Succ::Branch {
                taken, not_taken, ..
            } = g.nodes[x].succ
            {
                let inside = (body.contains(&taken), body.contains(&not_taken));
                let (stay, out) = match inside {
                    (true, false) => (taken, not_taken),
                    (false, true) => (not_taken, taken),
                    _ => continue,
                };
                g.nodes[x].succ = Succ::Jump(stay);
                targets.push(out);
            }
        }
        targets.extend(
            g.nodes[l]
                .succ
                .targets()
                .into_iter()
                .filter(|t| !body.contains(t)),
        );
        targets.sort_unstable();
        targets.dedup();
        let Some((&last, rest)) = targets.split_last() else {
            g.nodes[l].succ = Succ::Jump(h);
            continue;
        };
        let mut to = last;
        for &t in rest.iter().rev() {
            g.nodes.push(Node {
                barriers: 0,
                succ: Succ::Branch {
                    cond: Cond::Wave,
                    taken: t,
                    not_taken: to,
                },
            });
            to = g.nodes.len() - 1;
        }
        g.nodes[l].succ = Succ::Branch {
            cond: Cond::Vote,
            taken: h,
            not_taken: to,
        };
    }
    g
}

/// The natural loop of the back edge `l -> h` in `g`: `h` and every node that reaches `l`
/// without passing `h`.
fn body_of(g: &Graph, h: usize, l: usize) -> Vec<usize> {
    let mut preds = vec![Vec::new(); g.nodes.len()];
    for (b, node) in g.nodes.iter().enumerate() {
        for t in node.succ.targets() {
            if t < preds.len() {
                preds[t].push(b);
            }
        }
    }
    let mut body = vec![h];
    let mut todo = vec![l];
    while let Some(b) = todo.pop() {
        if body.contains(&b) {
            continue;
        }
        body.push(b);
        todo.extend(preds[b].iter().copied());
    }
    body.sort_unstable();
    body
}

fn graph_with(p: &Program, low: &Lowered, tainted: &HashSet<Value>) -> Graph {
    let nodes = p
        .blocks
        .iter()
        .enumerate()
        .map(|(b, block)| {
            // (a vote at a latch that is a jump counts its barriers too, r7)
            let vote = (low.vote)(b);
            let succ = match block.exit {
                Exit::Jump(t) => Succ::Jump(t),
                Exit::End | Exit::Indirect => Succ::End,
                Exit::Branch { taken, not_taken } => {
                    let cond = if vote.is_some() {
                        Cond::Vote
                    } else if (low.predicated)(b) {
                        Cond::Predicated
                    } else if block
                        .insts
                        .last()
                        .is_some_and(|i| i.reads.iter().all(|r| !tainted.contains(&r.1)))
                    {
                        Cond::Uniform
                    } else {
                        Cond::Wave
                    };
                    Succ::Branch {
                        cond,
                        taken,
                        not_taken,
                    }
                }
            };
            Node {
                barriers: (low.barriers)(b) + vote.unwrap_or(0),
                succ,
            }
        })
        .collect();
    Graph { nodes }
}

/// Whether an instruction's results vary across the waves or lanes of a group whatever its
/// operands: memory and LDS results, lane indices, cross-lane moves, timers.
fn varies(inst: &Inst) -> bool {
    let name = inst.name();
    match &inst.fields {
        Fields::Ds { .. }
        | Fields::Buffer { .. }
        | Fields::Image { .. }
        | Fields::Flat { .. }
        | Fields::Vintrp { .. } => true,
        Fields::Valu(v) => {
            v.dpp.is_some()
                || name.starts_with("v_mbcnt")
                || name.starts_with("v_permlane")
                || name.starts_with("v_movrel")
                || name == "v_writelane_b32"
                || name == "v_readlane_b32"
        }
        Fields::Smem { .. } => name.starts_with("s_memtime") || name.starts_with("s_memrealtime"),
        Fields::Sop { .. } => {
            name.starts_with("s_getreg") || name.starts_with("s_movrel") || name == "s_getpc_b64"
        }
        _ => false,
    }
}

/// The values of `p` that are not group-uniform, given the branch kinds of `g`.
fn taint(p: &Program, cs: &ComputeIo, g: &Graph) -> HashSet<Value> {
    let n = p.blocks.len();
    let user = cs.user_sgprs();
    let (ids, _info) = cs.system_sgprs();
    let full = cs.threads.iter().product::<u32>() % 64 == 0;
    let uniform_input = |r: Reg| match r {
        Reg::S(c) if c < user => true,
        Reg::S(c) if ids.contains(&Some(c)) => true,
        Reg::S(c) if full && (c == EXEC || c == EXEC + 1) => true,
        _ => false,
    };
    let mut t: HashSet<Value> = p
        .inputs
        .iter()
        .filter(|(r, _)| !uniform_input(*r))
        .map(|&(_, v)| v)
        .collect();
    let full = full_execs(p, cs);
    // A scalar load reads memory that some wave of the group may write during the dispatch
    // when the program stores or does atomics to memory at all. Then
    // its result is not group-uniform. [hyp: with the resource kinds, CBV, SRV and root
    // constants are read-only and could stay uniform.]
    let global_writes = p
        .blocks
        .iter()
        .flat_map(|b| &b.insts)
        .any(|i| space_of(i) == Some(Space::Memory) && writes_memory(i));
    // Defining instruction of each value, for `v_readfirstlane`'s EXEC.
    let mut defs: HashMap<Value, (usize, usize)> = HashMap::new();
    for (b, block) in p.blocks.iter().enumerate() {
        for (i, inst) in block.insts.iter().enumerate() {
            for w in &inst.writes {
                defs.insert(w.1, (b, i));
            }
        }
    }
    // Phis at joins of branches that are not group-uniform; values of loops with such exits.
    let succ = |b: usize| g.nodes[b].succ.targets();
    let order = rpo(n, 0, &succ);
    let pdom = post_dominators(g, &order);
    let dom = dominators(n, 0, &succ);
    let mut joins = vec![false; n];
    let apart = |c: Cond| matches!(c, Cond::Wave | Cond::Predicated);
    for &a in &order {
        let Succ::Branch {
            cond,
            taken,
            not_taken,
        } = g.nodes[a].succ
        else {
            continue;
        };
        if !apart(cond) {
            continue;
        }
        let stop = pdom[a].filter(|&j| j < n);
        let (r1, r2) = (reach(g, taken, stop), reach(g, not_taken, stop));
        for b in 0..n {
            if r1[b] && r2[b] {
                joins[b] = true;
            }
        }
        if let Some(j) = stop {
            joins[j] = true;
        }
    }
    let mut preds = vec![Vec::new(); n];
    for &b in &order {
        for s in succ(b) {
            preds[s].push(b);
        }
    }
    let mut in_apart_loop = vec![false; n];
    let reached = |b: usize| order.contains(&b);
    for &u in &order {
        for h in succ(u) {
            if !dominates(&dom, h, u) {
                continue;
            }
            let body = natural_loop(h, &[u], &preds, &reached);
            let leaves_apart = body.iter().any(|&b| match g.nodes[b].succ {
                Succ::Branch {
                    cond,
                    taken,
                    not_taken,
                } => {
                    apart(cond)
                        && (!body.contains(&taken)
                            || !body.contains(&not_taken)
                            || taken == h
                            || not_taken == h)
                }
                _ => false,
            });
            if leaves_apart {
                for b in body {
                    in_apart_loop[b] = true;
                }
            }
        }
    }
    loop {
        let before = t.len();
        for (b, block) in p.blocks.iter().enumerate() {
            for phi in &block.phis {
                if joins[b] || in_apart_loop[b] || phi.args.iter().any(|a| t.contains(a)) {
                    t.insert(phi.value);
                }
            }
            for inst in &block.insts {
                if inst.writes.iter().all(|w| t.contains(&w.1)) {
                    continue;
                }
                let name = inst.name();
                let scalar_load = matches!(inst.fields, Fields::Smem { .. })
                    && (name.starts_with("s_load") || name.starts_with("s_buffer_load"));
                if name.contains("saveexec") && !in_apart_loop[b] {
                    // The saved mask is the EXEC from before, dword by dword, whatever the
                    // new EXEC is; the new EXEC and SCC go by every read.
                    let is_exec = |r: Reg| matches!(r, Reg::S(c) if c == EXEC || c == EXEC + 1);
                    let old: Vec<Value> = inst
                        .reads
                        .iter()
                        .filter(|r| is_exec(r.0))
                        .map(|r| r.1)
                        .collect();
                    let any = inst.reads.iter().any(|r| t.contains(&r.1));
                    let saved: Vec<Value> = inst
                        .writes
                        .iter()
                        .filter(|w| !is_exec(w.0) && w.0 != Reg::Scc)
                        .map(|w| w.1)
                        .collect();
                    for (w, o) in saved.iter().zip(&old) {
                        if t.contains(o) {
                            t.insert(*w);
                        }
                    }
                    if any {
                        let rest: Vec<Value> = inst
                            .writes
                            .iter()
                            .filter(|w| is_exec(w.0) || w.0 == Reg::Scc)
                            .map(|w| w.1)
                            .collect();
                        t.extend(rest);
                    }
                    continue;
                }
                let bad = in_apart_loop[b]
                    || varies(inst)
                    || scalar_load && global_writes
                    || reads_tainted(p, inst, &t, &defs, &full);
                if bad {
                    t.extend(inst.writes.iter().map(|w| w.1));
                }
            }
        }
        if t.len() == before {
            return t;
        }
    }
}

/// The EXEC dword values that hold every lane: EXEC on entry when the group fills its
/// console waves, and its copies (moves, a `saveexec`'s saved mask, phis of such values).
fn full_execs(p: &Program, cs: &ComputeIo) -> HashSet<Value> {
    let is_exec = |r: Reg| matches!(r, Reg::S(c) if c == EXEC || c == EXEC + 1);
    let mut full: HashSet<Value> = HashSet::new();
    if cs.threads.iter().product::<u32>() % 64 == 0 {
        full.extend(
            p.inputs
                .iter()
                .filter(|(r, _)| is_exec(*r))
                .map(|&(_, v)| v),
        );
    }
    loop {
        let before = full.len();
        for block in &p.blocks {
            for phi in &block.phis {
                if !phi.args.is_empty() && phi.args.iter().all(|a| full.contains(a)) {
                    full.insert(phi.value);
                }
            }
            for inst in &block.insts {
                let name = inst.name();
                if matches!(name, "s_mov_b32" | "s_mov_b64") {
                    for (r, w) in inst.reads.iter().zip(&inst.writes) {
                        if full.contains(&r.1) {
                            full.insert(w.1);
                        }
                    }
                } else if name.contains("saveexec") {
                    // The saved mask is the EXEC from before, dword by dword.
                    let old: Vec<Value> = inst
                        .reads
                        .iter()
                        .filter(|r| is_exec(r.0))
                        .map(|r| r.1)
                        .collect();
                    let saved = inst
                        .writes
                        .iter()
                        .filter(|w| !is_exec(w.0) && w.0 != Reg::Scc);
                    for (w, o) in saved.zip(&old) {
                        if full.contains(o) {
                            full.insert(w.1);
                        }
                    }
                }
            }
        }
        if full.len() == before {
            return full;
        }
    }
}

/// Whether `inst` reads a value that is not group-uniform, as far as its results go.
fn reads_tainted(
    p: &Program,
    inst: &Inst,
    t: &HashSet<Value>,
    defs: &HashMap<Value, (usize, usize)>,
    full: &HashSet<Value>,
) -> bool {
    let is_exec = |r: Reg| matches!(r, Reg::S(c) if c == EXEC || c == EXEC + 1);
    let operands = crate::ir::operand_reads(p, inst);
    let name = inst.name();
    let vector_only = matches!(inst.fields, Fields::Valu(_))
        && inst.writes.iter().all(|w| matches!(w.0, Reg::V(_)));
    // Under an EXEC that may leave lanes out, every lane outside keeps the register's old
    // value, so the result is only as uniform as its sources, that EXEC and the old value
    // together (Case: a `v_mov` of a constant under a per-wave EXEC makes a mask
    // that differs per wave).
    let exec_full = inst
        .reads
        .iter()
        .filter(|r| is_exec(r.0))
        .all(|r| full.contains(&r.1));
    for &(r, v) in &inst.reads {
        if !t.contains(&v) {
            continue;
        }
        // The old value of a VGPR it only writes (lanes outside EXEC keep it), and EXEC, do
        // not change what the active lanes get from a vector result.
        if vector_only && exec_full && (!operands.contains(&r) || is_exec(r)) {
            continue;
        }
        if name == "v_readfirstlane_b32" && is_exec(r) {
            // The first active lane wrote the source when EXEC is the one it was written
            // under: checked below.
            continue;
        }
        return true;
    }
    if name == "v_readfirstlane_b32" {
        let source = inst.reads.iter().find(|r| matches!(r.0, Reg::V(_)));
        let exec = |i: &Inst| i.read(Reg::S(EXEC));
        let same_exec = source
            .and_then(|s| defs.get(&s.1))
            .map(|&(b, i)| &p.blocks[b].insts[i])
            .is_some_and(|d| {
                let execs: Vec<Value> = d
                    .reads
                    .iter()
                    .filter(|r| is_exec(r.0))
                    .map(|r| r.1)
                    .collect();
                !execs.is_empty()
                    && (exec(d) == exec(inst) || execs.iter().all(|e| full.contains(e)))
            });
        return !same_exec;
    }
    false
}

// ---- B7: progress across waves ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Space {
    Lds,
    Memory,
}

/// A memory access: its block, instruction, space and byte range (`None`: anywhere).
#[derive(Debug, Clone, Copy)]
struct Access {
    block: usize,
    inst: usize,
    space: Space,
    range: Option<(u64, u64)>,
}

fn space_of(inst: &Inst) -> Option<Space> {
    match inst.fields {
        Fields::Ds { gds: false, .. } if accesses_lds(inst) => Some(Space::Lds),
        Fields::Buffer { .. } | Fields::Image { .. } | Fields::Flat { .. } => Some(Space::Memory),
        _ => None,
    }
}

/// Whether `inst` writes memory (stores and atomics).
fn writes_memory(inst: &Inst) -> bool {
    let name = inst.name();
    match inst.fields {
        Fields::Ds { .. } => space_of(inst).is_some() && !name.starts_with("ds_read"),
        Fields::Buffer { .. } | Fields::Image { .. } | Fields::Flat { .. } => {
            name.contains("store") || name.contains("atomic")
        }
        _ => false,
    }
}

/// Whether `inst` returns memory contents (loads and returning atomics).
fn loads_memory(inst: &Inst) -> bool {
    space_of(inst).is_some() && inst.writes.iter().any(|w| matches!(w.0, Reg::V(_)))
}

/// The constant a VGPR value holds, when a plain `v_mov_b32` of a constant wrote it.
fn constant_value(p: &Program, defs: &HashMap<Value, (usize, usize)>, v: Value) -> Option<u32> {
    let &(b, i) = defs.get(&v)?;
    let d = &p.blocks[b].insts[i];
    let Fields::Valu(valu) = &d.fields else {
        return None;
    };
    if d.name() != "v_mov_b32" || valu.dpp.is_some() || valu.sdwa.is_some() {
        return None;
    }
    match valu.src.first()? {
        Operand::Literal(c) => Some(*c),
        Operand::Const(c @ 128..=192) => Some(u32::from(*c) - 128),
        _ => None,
    }
}

/// The bytes one element of a DS access moves, from its type token (`b32`, `u8`, `b128`, ...):
/// the first `_`-separated token that is a `b`, `u`, `i` or `f` and a width in bits. `None`
/// when there is none.
fn ds_element_bytes(name: &str) -> Option<u64> {
    name.split('_').find_map(|t| {
        let (kind, bits) = t.split_at_checked(1)?;
        if !matches!(kind, "b" | "u" | "i" | "f") {
            return None;
        }
        let bits: u64 = bits.parse().ok()?;
        (bits.is_multiple_of(8) && bits > 0).then_some(bits / 8)
    })
}

/// The LDS byte range of a DS access, when its address is a constant (exact; the form
/// before took every name with a `2` in it, `_b32` and `_u32` included, as a two-address
/// access, which put `ds_read_b32` at offset 256 at bytes 0..12).
/// - Two addresses (`ds_read2*`, `ds_write2*`, `ds_wrxchg2*`): `base + offsetN * unit`, the unit
///   the element size, times 64 for `st64`; each address moves one element.
/// - Otherwise one address `base + (offset1 << 8 | offset0)`, moving one element (16 bytes,
///   the most a DS access moves, when the name gives no type).
fn lds_range(
    p: &Program,
    defs: &HashMap<Value, (usize, usize)>,
    inst: &Inst,
) -> Option<(u64, u64)> {
    let Fields::Ds {
        addr: Some(Operand::Vector { reg, .. }),
        offset0,
        offset1,
        ..
    } = inst.fields
    else {
        return None;
    };
    let base = u64::from(constant_value(p, defs, inst.read(Reg::V(reg))?)?);
    let name = inst.name();
    let (o0, o1) = (u64::from(offset0), u64::from(offset1));
    let two = ["ds_read2", "ds_write2", "ds_wrxchg2"]
        .iter()
        .any(|f| name.starts_with(f));
    let size = ds_element_bytes(name);
    if two {
        let size = size?;
        let unit = if name.contains("st64") { 64 * size } else { size };
        Some((base + unit * o0.min(o1), base + unit * o0.max(o1) + size))
    } else {
        let at = base + (o1 << 8 | o0);
        Some((at, at + size.unwrap_or(16)))
    }
}

fn accesses(p: &Program) -> (Vec<Access>, Vec<Access>, HashMap<Value, (usize, usize)>) {
    let mut defs = HashMap::new();
    for (b, block) in p.blocks.iter().enumerate() {
        for (i, inst) in block.insts.iter().enumerate() {
            for w in &inst.writes {
                defs.insert(w.1, (b, i));
            }
        }
    }
    let (mut loads, mut stores) = (Vec::new(), Vec::new());
    for (b, block) in p.blocks.iter().enumerate() {
        for (i, inst) in block.insts.iter().enumerate() {
            let Some(space) = space_of(inst) else {
                continue;
            };
            let range = if space == Space::Lds {
                lds_range(p, &defs, inst)
            } else {
                None
            };
            let a = Access {
                block: b,
                inst: i,
                space,
                range,
            };
            if loads_memory(inst) {
                loads.push(a);
            }
            if writes_memory(inst) {
                stores.push(a);
            }
        }
    }
    (loads, stores, defs)
}

fn alias(x: &Access, y: &Access) -> bool {
    x.space == y.space
        && match (x.range, y.range) {
            (Some(a), Some(b)) => a.0 < b.1 && b.0 < a.1,
            _ => true,
        }
}

/// The natural loops of `g` (header, body), outermost first.
fn loops_of(g: &Graph) -> Vec<(usize, HashSet<usize>)> {
    let n = g.nodes.len();
    let succ = |b: usize| g.nodes[b].succ.targets();
    let order = rpo(n, 0, &succ);
    let dom = dominators(n, 0, &succ);
    let mut preds = vec![Vec::new(); n];
    for &b in &order {
        for s in succ(b) {
            preds[s].push(b);
        }
    }
    let reached = |b: usize| order.contains(&b);
    let mut latches: Vec<(usize, Vec<usize>)> = Vec::new();
    for &u in &order {
        for h in succ(u) {
            if dominates(&dom, h, u) {
                match latches.iter_mut().find(|l| l.0 == h) {
                    Some(l) => l.1.push(u),
                    None => latches.push((h, vec![u])),
                }
            }
        }
    }
    let mut out: Vec<(usize, HashSet<usize>)> = latches
        .into_iter()
        .map(|(h, ls)| (h, natural_loop(h, &ls, &preds, &reached)))
        .collect();
    out.sort_by_key(|l| std::cmp::Reverse(l.1.len()));
    out
}

/// The group barriers of node `b` of the walked graph that the console does not execute
/// there (B7 r6): every barrier the lowering emitted in IR block `b` beyond the title's
/// own `s_barrier`s in it, its vote's, and all of them inside a walked region (a wave with
/// its predicate off meets them on the host only). A title barrier the lowering moved to
/// another block is counted there, as host-added.
pub(crate) fn host_added_barriers(p: &Program, w: &Walk, low: &Lowered, b: usize) -> u32 {
    if b >= p.blocks.len() {
        return w.graph.nodes.get(b).map_or(0, |n| n.barriers);
    }
    let emitted = (low.barriers)(b);
    let walked = w
        .regions
        .iter()
        .any(|r| r.taken.contains(&b) || r.not_taken.contains(&b));
    let vote = (low.vote)(b).unwrap_or(0);
    // (`check` refuses a block with fewer emitted than the title has before B7 runs)
    let own = if walked {
        emitted
    } else {
        emitted - title_barriers(p, b).min(emitted)
    };
    own + vote
}

/// B7 over the walked graph `walked` of `p`: no loop decided per wave waits on a word another
/// wave writes only later.
fn progress(p: &Program, walked: &Walk, low: &Lowered) -> Result<(), Refusal> {
    let w = &walked.graph;
    let limit = low.limit;
    let (loads, stores, defs) = accesses(p);
    let n = w.nodes.len();
    for (h, body) in loops_of(w) {
        // 3b(i): a voted loop, whatever its per-wave branches.
        if let Some(latch) = voted_latch(w, &body, h) {
            voted_progress(p, walked, low, &body, h, latch, &loads, &stores, &defs)?;
        }
        // Its branches that leave or go round, decided per wave.
        let deciders: Vec<usize> = body
            .iter()
            .copied()
            .filter(|&b| match w.nodes[b].succ {
                Succ::Branch {
                    cond: Cond::Wave,
                    taken,
                    not_taken,
                } => {
                    !body.contains(&taken)
                        || !body.contains(&not_taken)
                        || taken == h
                        || not_taken == h
                }
                _ => false,
            })
            .collect();
        if deciders.is_empty() {
            continue;
        }
        // r8 (B7 r7b with condition 4b, under ToExit only): a loop that leaves by a
        // counted exit ends after a bounded number of iterations whatever memory holds, so it
        // waits for no other wave ([`counted_exit`]).
        if limit == LimitStop::ToExit && counted_exit(p, w, &body, h).is_ok() {
            continue;
        }
        // The values the deciding branches read, back through the loop's own definitions.
        let mut slice: HashSet<Value> = HashSet::new();
        let mut todo: Vec<Value> = deciders
            .iter()
            .filter_map(|&b| p.blocks[b].insts.last())
            .flat_map(|i| i.reads.iter().map(|r| r.1))
            .collect();
        let phis: HashMap<Value, (usize, &crate::ir::Phi)> = p
            .blocks
            .iter()
            .enumerate()
            .flat_map(|(b, bl)| bl.phis.iter().map(move |ph| (ph.value, (b, ph))))
            .collect();
        while let Some(v) = todo.pop() {
            if !slice.insert(v) {
                continue;
            }
            if let Some(&(b, i)) = defs.get(&v)
                && body.contains(&b)
            {
                todo.extend(p.blocks[b].insts[i].reads.iter().map(|r| r.1));
            } else if let Some(&(b, ph)) = phis.get(&v)
                && body.contains(&b)
            {
                todo.extend(ph.args.iter().copied());
            }
        }
        let fed: Vec<&Access> = loads
            .iter()
            .filter(|a| body.contains(&a.block))
            .filter(|a| {
                p.blocks[a.block].insts[a.inst]
                    .writes
                    .iter()
                    .any(|w| slice.contains(&w.1))
            })
            .collect();
        if fed.is_empty() {
            continue;
        }
        // What a wave can reach without passing a barrier the loop leads to.
        let after = {
            let mut r = vec![false; n];
            for &b in &body {
                for t in w.nodes[b].succ.targets() {
                    if !body.contains(&t) {
                        for (x, &y) in reach(w, t, None).iter().enumerate() {
                            r[x] |= y;
                        }
                    }
                }
            }
            r
        };
        // r5 (B7, under ToExit only): another wave passes its own copy of the loop on its
        // own, as on the console (the loop holds no barrier, B1), and a mutual spin is bounded
        // and flagged by the frozen walk-on. What holds a writer is a barrier after the loop
        // that the spinning wave never reaches. Under OutOfProgram, the loop itself blocks too.
        // r6 (under ToExit only): a title `s_barrier` the host executes where the console
        // does holds a writer on both alike (B1: every wave meets it, on the console too), so
        // a wait across it deadlocks the console as well and the title cannot depend on it.
        // Only the host's own barriers ([`host_added_barriers`]) hold a writer the console
        // would not. Under OutOfProgram every barrier still blocks.
        let through_loop_ok = limit == LimitStop::ToExit;
        let holds = |b: usize| {
            if through_loop_ok {
                host_added_barriers(p, walked, low, b) > 0
            } else {
                w.nodes[b].barriers > 0
            }
        };
        let blocked = |b: usize| {
            body.contains(&b) && !through_loop_ok || !body.contains(&b) && after[b] && holds(b)
        };
        let mut free = vec![false; n];
        let mut todo = vec![0usize];
        while let Some(b) = todo.pop() {
            if b >= n || free[b] || blocked(b) {
                continue;
            }
            free[b] = true;
            todo.extend(w.nodes[b].succ.targets());
        }
        for l in &fed {
            for s in stores.iter().filter(|s| alias(l, s)) {
                if !body.contains(&s.block) && !free[s.block] {
                    return Err(Refusal::WaitsOnLater {
                        load: l.block,
                        store: s.block,
                    });
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// The negative control of 3b(i): [`voted_progress`] accepts every voted loop (the verifier
    /// of before).
    pub(crate) static NO_VOTE_B7: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The voted latch of the loop `body` with header `h` in the walked graph: a body node whose
/// branch is a group vote with `h` as a way ([`hold_voted_exits`] makes it `taken`).
fn voted_latch(w: &Graph, body: &HashSet<usize>, h: usize) -> Option<usize> {
    let mut l: Vec<usize> = body
        .iter()
        .copied()
        .filter(|&b| {
            matches!(w.nodes[b].succ, Succ::Branch { cond: Cond::Vote, taken, not_taken }
                if taken == h || not_taken == h)
        })
        .collect();
    l.sort_unstable();
    l.first().copied()
}

/// 3b(i) (ruling on 02384a60's compare-store in the voted loops 44/46/49, condition
/// 3b): B7's aliasing over a voted loop's vote. A wave that has left a group loop is held, frozen
/// and without effects, until the whole group leaves; the console's wave goes on. If a running
/// wave's vote waits for a word that another wave writes only after the loop (a lock released
/// after it, a flag set after it), the console ends and the host goes round to `LIMIT_GROUP`,
/// dropping the group's later work. So no load or returning atomic (`ds_cmpst_rtn_b32`
/// included) whose result feeds the vote may alias a store or atomic outside the loop that is
/// reachable only after the loop.
///
/// - What feeds the vote: the branch condition of the voted latch and of every exit held until
///   the vote (each IR block of the body whose branch leaves the loop), back through the loop's
///   own definitions and phis. At a phi of the body other than the header's, the conditions of
///   every branch of the body that reaches its block in the iteration (not round the header)
///   feed it too: they choose which value arrives. That is a superset of the control the phi
///   depends on, so it can only refuse more.
/// - Reachable only after the loop: not reachable from the entry in the walked graph without
///   taking an edge out of the loop. A store reachable before the loop as well is B7's
///   `free` case and is not refused.
/// - A store inside the loop is run by every running wave in the iteration, as on the console.
#[allow(clippy::too_many_arguments)]
fn voted_progress(
    p: &Program,
    walked: &Walk,
    low: &Lowered,
    body: &HashSet<usize>,
    h: usize,
    latch: usize,
    loads: &[Access],
    stores: &[Access],
    defs: &HashMap<Value, (usize, usize)>,
) -> Result<(), Refusal> {
    #[cfg(test)]
    if NO_VOTE_B7.get() {
        return Ok(());
    }
    let w = &walked.graph;
    let ir = p.blocks.len();
    let in_body = |b: usize| b < ir && body.contains(&b);
    let branch_reads = |b: usize| -> Vec<Value> {
        match p.blocks[b].exit {
            Exit::Branch { .. } => p.blocks[b]
                .insts
                .last()
                .map(|i| i.reads.iter().map(|r| r.1).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    };
    let mut todo: Vec<Value> = Vec::new();
    if latch < ir {
        todo.extend(branch_reads(latch));
    }
    for &x in body.iter().filter(|&&x| x < ir && x != latch) {
        if let Exit::Branch { taken, not_taken } = p.blocks[x].exit
            && (!body.contains(&taken) || !body.contains(&not_taken))
        {
            todo.extend(branch_reads(x));
        }
    }
    let mut preds = vec![Vec::new(); ir];
    for (b, block) in p.blocks.iter().enumerate() {
        for s in block.exit.successors() {
            if s < ir {
                preds[s].push(b);
            }
        }
    }
    let phis: HashMap<Value, (usize, &crate::ir::Phi)> = p
        .blocks
        .iter()
        .enumerate()
        .flat_map(|(b, bl)| bl.phis.iter().map(move |ph| (ph.value, (b, ph))))
        .collect();
    let mut slice: HashSet<Value> = HashSet::new();
    let mut chose: HashSet<usize> = HashSet::new();
    while let Some(v) = todo.pop() {
        if !slice.insert(v) {
            continue;
        }
        if let Some(&(b, i)) = defs.get(&v)
            && in_body(b)
        {
            todo.extend(p.blocks[b].insts[i].reads.iter().map(|r| r.1));
        } else if let Some(&(j, ph)) = phis.get(&v)
            && in_body(j)
        {
            todo.extend(ph.args.iter().copied());
            if j != h && chose.insert(j) {
                // the branches of the iteration that reach j (not past the header)
                let mut seen: HashSet<usize> = HashSet::new();
                let mut back: Vec<usize> = preds[j].clone();
                while let Some(x) = back.pop() {
                    if !in_body(x) || !seen.insert(x) {
                        continue;
                    }
                    todo.extend(branch_reads(x));
                    if x != h {
                        back.extend(preds[x].iter().copied());
                    }
                }
            }
        }
    }
    let fed: Vec<&Access> = loads
        .iter()
        .filter(|a| in_body(a.block))
        .filter(|a| {
            p.blocks[a.block].insts[a.inst]
                .writes
                .iter()
                .any(|w| slice.contains(&w.1))
        })
        .collect();
    if fed.is_empty() {
        return Ok(());
    }
    // From the entry, never by an edge out of the loop.
    let n = w.nodes.len();
    let mut free = vec![false; n];
    let mut todo = vec![0usize];
    while let Some(b) = todo.pop() {
        if b >= n || free[b] {
            continue;
        }
        free[b] = true;
        let inside = body.contains(&b);
        todo.extend(
            w.nodes[b]
                .succ
                .targets()
                .into_iter()
                .filter(|t| !inside || body.contains(t)),
        );
    }
    // B7 r6 on the console's side (under ToExit only): from the loop's exits, not past a
    // title `s_barrier` that every wave meets where the console does: an IR block outside the
    // walked regions whose emitted barriers are the title's alone (`host_added_barriers` 0, so
    // no host fence or vote barrier in it). A writer stopped at such a barrier waits for the
    // spinning wave on the console too, so the title's loop cannot end on what it writes after
    // the barrier; host and console agree. Under OutOfProgram every store after the loop counts.
    let cut = low.limit == LimitStop::ToExit;
    let walked_block =
        |b: usize| walked.regions.iter().any(|r| r.taken.contains(&b) || r.not_taken.contains(&b));
    let console_barrier = |b: usize| {
        cut && b < ir
            && !walked_block(b)
            && title_barriers(p, b) > 0
            && host_added_barriers(p, walked, low, b) == 0
    };
    let mut later = vec![false; n];
    let mut todo: Vec<usize> = body
        .iter()
        .flat_map(|&b| w.nodes[b].succ.targets())
        .filter(|t| !body.contains(t))
        .collect();
    while let Some(b) = todo.pop() {
        if b >= n || later[b] {
            continue;
        }
        later[b] = true;
        if !console_barrier(b) {
            todo.extend(w.nodes[b].succ.targets());
        }
    }
    let before_a_barrier = |s: &Access| {
        later[s.block]
            && (!console_barrier(s.block)
                || p.blocks[s.block].insts[..s.inst]
                    .iter()
                    .all(|i| i.name() != "s_barrier"))
    };
    for l in &fed {
        for s in stores.iter().filter(|s| alias(l, s)) {
            if !body.contains(&s.block)
                && !free.get(s.block).copied().unwrap_or(false)
                && before_a_barrier(s)
            {
                return Err(Refusal::VoteWaitsOnLater {
                    load: l.block,
                    store: s.block,
                });
            }
        }
    }
    Ok(())
}

// ---- B7 r8: counted exits (r7b, conditions 1-7, and 4b) ----

/// [`counted_exit`] for every loop of the walked graph of `p` that is decided per wave: its
/// header and the verdict (for the fixtures and the probe).
#[cfg(test)] // (used by the tests and the schedule interpreter only)
pub(crate) fn counted_exits(
    p: &Program,
    cs: &ComputeIo,
    lowered: &Lowered,
) -> Vec<(usize, Result<Counted, &'static str>)> {
    let (g, _) = graph_of(p, cs, lowered);
    let Ok(walked) = walk(&g) else {
        return Vec::new();
    };
    let w = &walked.graph;
    loops_of(w)
        .into_iter()
        .filter(|(h, body)| {
            body.iter().any(|&b| match w.nodes[b].succ {
                Succ::Branch {
                    cond: Cond::Wave,
                    taken,
                    not_taken,
                } => {
                    !body.contains(&taken)
                        || !body.contains(&not_taken)
                        || taken == *h
                        || not_taken == *h
                }
                _ => false,
            })
        })
        .map(|(h, body)| (h, counted_exit(p, w, &body, h)))
        .collect()
}

/// Why a loop has no counted exit ([`counted_exit`]), from the first check to the last.
pub(crate) mod not_counted {
    pub(crate) const ADDED: &str = "a node the walk added";
    pub(crate) const LOOP: &str = "not the program's natural loop";
    pub(crate) const BARRIER: &str = "a group barrier or vote in the loop";
    pub(crate) const COUNTER: &str = "no counter: a header SGPR stepped by 1 on every way round";
    pub(crate) const COMPARE: &str = "no compare of the counter";
    pub(crate) const KIND: &str = "the compare is not eq, ne, ge or le of 32 bits";
    pub(crate) const BOUND: &str = "the bound is defined in the loop";
    pub(crate) const EXEC: &str = "the compare does not run under the header's EXEC";
    pub(crate) const EXIT: &str = "the compare's result does not leave the loop in every round";
    pub(crate) const STICKY: &str = "the mask is not narrowed by the compare alone every round";
    pub(crate) const BACK_EXEC: &str = "the EXEC going round is not the saved EXEC and the mask";
    pub(crate) const FIRST: &str = "the mask on entry is not EXEC or narrower";
    /// Later is further: the verdict of a loop is the furthest any compare got.
    pub(crate) const ORDER: [&str; 8] =
        [COMPARE, KIND, BOUND, EXEC, EXIT, STICKY, BACK_EXEC, FIRST];
}

/// Keeps in `v` the refusal that got further ([`not_counted::ORDER`]).
fn keep_furthest(v: &mut Result<(), &'static str>, e: &'static str) {
    let rank = |s: &str| not_counted::ORDER.iter().position(|o| *o == s).unwrap_or(0);
    if let Err(old) = *v
        && rank(e) >= rank(old)
    {
        *v = Err(e);
    }
}

/// A lane mask: the values of its two dwords.
type Mask = (Value, Value);

/// A counted exit ([`counted_exit`]): its form, the compare, and the counter's step (±1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Counted {
    pub form: Form,
    pub compare: &'static str,
    pub step: i8,
}

/// The forms of condition 4 (and 4b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// A scalar `s_cmp` branching straight out.
    Scalar,
    /// A sticky EXEC: `exec &= ~cmp`, out on EXEC = 0.
    StickyExec,
    /// 4b, a sticky scalar mask M: `M &= ~cmp`, out on M = 0.
    StickyMask,
}

/// The values of the 64-bit scalar operand `op` of `inst`, read or (`written`) written.
fn mask_of(inst: &Inst, op: Option<&Operand>, written: bool) -> Option<Mask> {
    let Some(&Operand::Scalar { code, dwords: 2 }) = op else {
        return None;
    };
    let at = |c: u8| {
        if written {
            inst.write(Reg::S(c))
        } else {
            inst.read(Reg::S(c))
        }
    };
    Some((at(code)?, at(code.checked_add(1)?)?))
}

/// The scalar operands of an SOP instruction: destination and sources.
fn sop(inst: &Inst) -> Option<(Option<&Operand>, &[Operand])> {
    match &inst.fields {
        Fields::Sop { dst, src, .. } => Some((dst.as_ref(), src.as_slice())),
        _ => None,
    }
}

/// `s_add`/`s_sub` of `i` and inline 1 (r7b condition 1): the sign and the value of `i`.
fn step_of(inst: &Inst) -> Option<(i8, Value)> {
    let (Some(&Operand::Scalar { dwords: 1, .. }), src) = sop(inst)? else {
        return None;
    };
    let one = Operand::Const(129);
    let reg = |o: &Operand| match *o {
        Operand::Scalar { code, dwords: 1 } => inst.read(Reg::S(code)),
        _ => None,
    };
    match (inst.name(), src) {
        ("s_add_u32" | "s_add_i32", [a, b]) if *b == one => Some((1, reg(a)?)),
        ("s_add_u32" | "s_add_i32", [a, b]) if *a == one => Some((1, reg(b)?)),
        ("s_sub_u32" | "s_sub_i32", [a, b]) if *b == one => Some((-1, reg(a)?)),
        _ => None,
    }
}

/// Whether a compare's kind is accepted (r7b condition 3): eq, ne (`lg` for scalars), ge or
/// le, signed or unsigned, 32 bits. A counter stepped by ±1 takes every 32-bit value in turn,
/// so each of them holds within 2^32 iterations whatever the bound; gt and lt never hold
/// against an extreme bound.
fn counted_kind(name: &str) -> bool {
    let rest = ["v_cmpx_", "v_cmp_", "s_cmp_"]
        .iter()
        .find_map(|pre| name.strip_prefix(pre));
    matches!(
        rest,
        Some(
            "eq_i32"
                | "eq_u32"
                | "ne_i32"
                | "ne_u32"
                | "lg_i32"
                | "lg_u32"
                | "ge_i32"
                | "ge_u32"
                | "le_i32"
                | "le_u32"
        )
    )
}

/// An operand's value: `Some(v)` for a register dword, `None` for a constant (the same in every
/// iteration); `None` overall for an operand of another size or kind.
fn operand_value(inst: &Inst, o: &Operand) -> Option<Option<Value>> {
    match *o {
        Operand::Scalar { code, dwords: 1 } => Some(Some(inst.read(Reg::S(code))?)),
        Operand::Vector { reg, dwords: 1 } => Some(Some(inst.read(Reg::V(reg))?)),
        Operand::Const(128..=208) | Operand::Literal(_) => Some(None),
        _ => None,
    }
}

/// The loop [`counted_exit`] looks at, in the IR.
struct CountedLoop<'a> {
    p: &'a Program,
    h: usize,
    /// Its blocks, in order.
    blocks: Vec<usize>,
    /// Indices into the header's predecessors: the back edges and the entries.
    back: Vec<usize>,
    entry: Vec<usize>,
    latches: Vec<usize>,
    dom: Vec<Option<usize>>,
    defs: HashMap<Value, (usize, usize)>,
}

impl CountedLoop<'_> {
    fn inside(&self, b: usize) -> bool {
        self.blocks.contains(&b)
    }

    fn def(&self, v: Value) -> Option<(usize, &Inst)> {
        self.defs
            .get(&v)
            .map(|&(b, i)| (b, &self.p.blocks[b].insts[i]))
    }

    fn phi(&self, r: Reg) -> Option<&crate::ir::Phi> {
        self.p.blocks[self.h].phis.iter().find(|ph| ph.reg == r)
    }

    /// The header's phis of the mask in `s[m:m+1]`.
    fn mask_phi(&self, m: u8) -> Option<(&crate::ir::Phi, &crate::ir::Phi)> {
        self.phi(Reg::S(m)).zip(self.phi(Reg::S(m.checked_add(1)?)))
    }

    /// Defined in the loop: by an instruction of it or a phi of it.
    fn in_loop(&self, v: Value) -> bool {
        self.defs.get(&v).is_some_and(|d| self.inside(d.0))
            || self
                .blocks
                .iter()
                .any(|&b| self.p.blocks[b].phis.iter().any(|ph| ph.value == v))
    }

    /// Runs in every iteration: dominates every latch.
    fn every_round(&self, b: usize) -> bool {
        self.latches.iter().all(|&l| dominates(&self.dom, b, l))
    }

    /// A mask through `s_mov_b64` copies back to where it was made.
    fn origin(&self, mut m: Mask) -> Mask {
        for _ in 0..16 {
            let (Some(a), Some(b)) = (self.defs.get(&m.0), self.defs.get(&m.1)) else {
                break;
            };
            let d = &self.p.blocks[a.0].insts[a.1];
            if a != b || d.name() != "s_mov_b64" {
                break;
            }
            match sop(d).and_then(|(_, src)| mask_of(d, src.first(), false)) {
                Some(s) => m = s,
                None => break,
            }
        }
        m
    }

    /// Whether block `b` closes with `on` (or its opposite) on a value `last_ok` accepts, and
    /// leaves the loop when `on` holds; and runs in every iteration.
    fn leaves(&self, b: usize, on: &str, last_ok: &dyn Fn(&Inst) -> bool) -> bool {
        let block = &self.p.blocks[b];
        let (Some(last), Exit::Branch { taken, not_taken }) = (block.insts.last(), block.exit)
        else {
            return false;
        };
        let opposite = match on {
            "s_cbranch_scc1" => "s_cbranch_scc0",
            "s_cbranch_scc0" => "s_cbranch_scc1",
            "s_cbranch_execz" => "s_cbranch_execnz",
            _ => "",
        };
        let out = if last.name() == on {
            !self.inside(taken)
        } else if last.name() == opposite {
            !self.inside(not_taken)
        } else {
            false
        };
        out && last_ok(last) && self.every_round(b)
    }

    /// Condition 4 for the counted compare `c` in block `x`: the form, with the mask's
    /// `s[m:m+1]` for a sticky scalar mask (4b (a)-(c); the caller checks (d)).
    fn exit_form(&self, x: usize, c: &Inst) -> Result<(Form, Option<u8>), &'static str> {
        use not_counted as why;
        if c.name().starts_with("s_cmp_") {
            let Some(scc) = c.write(Reg::Scc) else {
                return Err(why::EXIT);
            };
            let holds = |l: &Inst| l.read(Reg::Scc) == Some(scc);
            return if self.leaves(x, "s_cbranch_scc1", &holds) {
                Ok((Form::Scalar, None))
            } else {
                Err(why::EXIT)
            };
        }
        let (elo, ehi) = self.mask_phi(EXEC).ok_or(why::EXEC)?;
        let exec = (elo.value, ehi.value);
        if c.read(Reg::S(EXEC)).zip(c.read(Reg::S(EXEC + 1))) != Some(exec) {
            return Err(why::EXEC);
        }
        let cmpx = c.name().starts_with("v_cmpx_");
        let result = if cmpx {
            c.write(Reg::S(EXEC)).zip(c.write(Reg::S(EXEC + 1)))
        } else {
            match &c.fields {
                Fields::Valu(v) => mask_of(c, v.dst.as_ref(), true),
                _ => None,
            }
        }
        .ok_or(why::EXIT)?;
        let exec_back = |i: usize| (elo.args[i], ehi.args[i]);
        let mut verdict = Err(why::EXIT);
        for &y in &self.blocks {
            for a in &self.p.blocks[y].insts {
                let Some((dst, [s0, s1])) = sop(a) else {
                    continue;
                };
                if a.name() != "s_andn2_b64" || mask_of(a, Some(s1), false) != Some(result) {
                    continue;
                }
                let (Some(from), Some(to), Some(&Operand::Scalar { code: m, .. })) =
                    (mask_of(a, Some(s0), false), mask_of(a, dst, true), dst)
                else {
                    continue;
                };
                if m == EXEC {
                    // A sticky EXEC: exec &= ~cmp from the header's EXEC, on every way round.
                    if cmpx || from != exec || self.back.iter().any(|&i| exec_back(i) != to) {
                        keep_furthest(&mut verdict, why::BACK_EXEC);
                        continue;
                    }
                    let zero =
                        |l: &Inst| l.read(Reg::S(EXEC)).zip(l.read(Reg::S(EXEC + 1))) == Some(to);
                    if self.leaves(y, "s_cbranch_execz", &zero) {
                        return Ok((Form::StickyExec, None));
                    }
                    continue;
                }
                // 4b (a): M a header phi narrowed by this andn2 alone on every way round.
                let Some((mlo, mhi)) = self.mask_phi(m) else {
                    keep_furthest(&mut verdict, why::STICKY);
                    continue;
                };
                if from != (mlo.value, mhi.value)
                    || self.back.iter().any(|&i| (mlo.args[i], mhi.args[i]) != to)
                {
                    keep_furthest(&mut verdict, why::STICKY);
                    continue;
                }
                // 4b (b): its SCC (M' != 0) leaves the loop on 0, in every iteration, with no
                // SCC write in between (the branch reads the andn2's SCC).
                let Some(scc) = a.write(Reg::Scc) else {
                    continue;
                };
                let empty = |l: &Inst| l.read(Reg::Scc) == Some(scc);
                if !self.leaves(y, "s_cbranch_scc0", &empty) {
                    continue;
                }
                // 4b (c): the EXEC going round is exactly M', or the header's EXEC (or its
                // copy) and M'. Narrower strands lanes of M and is refused.
                let exact = self.back.iter().all(|&i| {
                    let e = exec_back(i);
                    if self.origin(e) == to {
                        return true;
                    }
                    let Some((_, d)) = self.def(e.0) else {
                        return false;
                    };
                    let Some((dst, [s, t])) = sop(d) else {
                        return false;
                    };
                    let (Some(s), Some(t)) =
                        (mask_of(d, Some(s), false), mask_of(d, Some(t), false))
                    else {
                        return false;
                    };
                    let (s, t) = (self.origin(s), self.origin(t));
                    d.name() == "s_and_b64"
                        && mask_of(d, dst, true) == Some(e)
                        && (s == exec && t == to || s == to && t == exec)
                });
                if !exact {
                    keep_furthest(&mut verdict, why::BACK_EXEC);
                    continue;
                }
                return Ok((Form::StickyMask, Some(m)));
            }
        }
        verdict.and(Err(why::EXIT))
    }

    /// 4b (d): M on entry is `s_mov_b64 M, exec` or `s_and_b64 M, exec, x` of the EXEC the
    /// header gets from that entry, in a block dominating the header. With no EXEC write in
    /// between (the same value), M_0 ⊆ EXEC_0.
    fn first_within_exec(&self, m: u8) -> bool {
        let (Some((lo, hi)), Some((elo, ehi))) = (self.mask_phi(m), self.mask_phi(EXEC)) else {
            return false;
        };
        self.entry.iter().all(|&i| {
            let exec0 = (elo.args[i], ehi.args[i]);
            let Some((db, d)) = self.def(lo.args[i]) else {
                return false;
            };
            let Some((dst, src)) = sop(d) else {
                return false;
            };
            let reads_exec = |o: &Operand| {
                matches!(
                    o,
                    Operand::Scalar {
                        code: EXEC,
                        dwords: 2
                    }
                ) && mask_of(d, Some(o), false) == Some(exec0)
            };
            let made = match (d.name(), src) {
                ("s_mov_b64", [s]) => reads_exec(s),
                ("s_and_b64", [s, t]) => reads_exec(s) || reads_exec(t),
                _ => false,
            };
            made && mask_of(d, dst, true) == Some((lo.args[i], hi.args[i]))
                && dominates(&self.dom, db, self.h)
        })
    }
}

/// B7 r8 (r7b, conditions 1-5, and 4b): whether the per-wave loop of header `h` and
/// body `body` in the walked graph `w` of `p` leaves by a counted exit. Then the loop ends after
/// a bounded number of iterations whatever memory holds, so it waits for no other wave. A
/// data-fed early exit beside it reads another wave's word without any ordering: on the
/// console that is a race, and "not yet written" is a legal outcome there, the host's. ToExit
/// and the LOOP_LIMIT flag still bound the loop.
///
/// In the IR (SSA: two equal values are the same register contents, so "no write in between"
/// is value equality):
/// 1. a counter: a header phi of an SGPR whose every back-edge argument is `s_add`/`s_sub` of
///    the phi and inline 1, one sign on all latches, and nothing else in the loop writes it;
/// 2. a compare of the counter (the phi or a step's result) with a bound defined outside the
///    loop, or a constant;
/// 3. of kind eq/ne/ge/le, 32 bits ([`counted_kind`]);
/// 4. leaving the loop once the compare holds in every lane still going round, from a block
///    that runs in every iteration (it dominates every latch), in one of three forms:
///    - a scalar `s_cmp` whose SCC the block's `s_cbranch_scc*` leaves on when it holds;
///    - a sticky EXEC: a `v_cmp` under the header's EXEC phi, `s_andn2_b64 exec, exec, cmp`
///      whose result is the EXEC phi's argument on every back edge, and the block's
///      `s_cbranch_execz` leaving on that EXEC;
///    - (4b) a sticky scalar mask M: (a) M a header phi whose every back-edge argument is
///      `s_andn2_b64 M, M, cmp`; (b) that block's `s_cbranch_scc0` on the andn2's SCC leaves
///      the loop; (c) the compare (`v_cmp` or `v_cmpx`) under the header's EXEC phi, and the
///      EXEC on every back edge exactly M', or the header's EXEC (or a copy) and M'; (d) M on
///      entry `s_mov_b64 M, exec` or `s_and_b64 M, exec, x` of the EXEC the header gets, in a
///      block dominating the header. Then M ⊆ EXEC in every iteration (induction),
///      each lane of M is removed once the counter reaches its bound, and the wave leaves on
///      M' = 0;
/// 5. no group barrier or vote in the loop (the caller: ToExit only).
pub(crate) fn counted_exit(
    p: &Program,
    w: &Graph,
    body: &HashSet<usize>,
    h: usize,
) -> Result<Counted, &'static str> {
    use not_counted as why;
    let n = p.blocks.len();
    if h >= n || body.iter().any(|&b| b >= n) {
        return Err(why::ADDED);
    }
    if body.iter().any(|&b| w.nodes[b].barriers > 0) {
        return Err(why::BARRIER);
    }
    let succ = |b: usize| p.blocks[b].exit.successors();
    let order = rpo(n, 0, &succ);
    let mut preds = vec![Vec::new(); n];
    for &b in &order {
        for s in succ(b) {
            preds[s].push(b);
        }
    }
    let header = &p.blocks[h];
    let back: Vec<usize> = (0..header.preds.len())
        .filter(|&i| body.contains(&header.preds[i]))
        .collect();
    let entry: Vec<usize> = (0..header.preds.len())
        .filter(|i| !back.contains(i))
        .collect();
    let mut blocks: Vec<usize> = body.iter().copied().collect();
    blocks.sort_unstable();
    let mut defs = HashMap::new();
    for (b, block) in p.blocks.iter().enumerate() {
        for (i, inst) in block.insts.iter().enumerate() {
            for wr in &inst.writes {
                defs.insert(wr.1, (b, i));
            }
        }
    }
    let l = CountedLoop {
        p,
        h,
        blocks,
        latches: back.iter().map(|&i| header.preds[i]).collect(),
        back,
        entry,
        dom: dominators(n, 0, &succ),
        defs,
    };
    let reached = |b: usize| order.contains(&b);
    if l.back.is_empty()
        || l.entry.is_empty()
        || l.latches.iter().any(|&x| !dominates(&l.dom, h, x))
        || natural_loop(h, &l.latches, &preds, &reached) != *body
    {
        return Err(why::LOOP);
    }
    // 1. The counters: each phi's value with its steps' results, and the step.
    let mut counters: Vec<(Vec<Value>, i8)> = Vec::new();
    'phis: for phi in &header.phis {
        let Reg::S(c) = phi.reg else { continue };
        if c >= crate::ir::VCC {
            continue;
        }
        let (mut sign, mut values, mut at) = (0i8, vec![phi.value], Vec::new());
        for &i in &l.back {
            let arg = phi.args[i];
            let Some(&(b, j)) = l.defs.get(&arg) else {
                continue 'phis;
            };
            let inst = &p.blocks[b].insts[j];
            let Some((s, from)) = step_of(inst) else {
                continue 'phis;
            };
            if !l.inside(b) || from != phi.value || inst.write(phi.reg) != Some(arg) {
                continue 'phis;
            }
            if sign != 0 && s != sign {
                continue 'phis;
            }
            sign = s;
            values.push(arg);
            at.push((b, j));
        }
        let other = l.blocks.iter().any(|&b| {
            p.blocks[b].insts.iter().enumerate().any(|(j, inst)| {
                inst.writes.iter().any(|wr| wr.0 == phi.reg) && !at.contains(&(b, j))
            })
        });
        if !other {
            counters.push((values, sign));
        }
    }
    if counters.is_empty() {
        return Err(why::COUNTER);
    }
    let counted = |o: Option<Option<Value>>| {
        let v = o.flatten()?;
        counters.iter().find(|s| s.0.contains(&v)).map(|s| s.1)
    };
    let mut verdict = Err(why::COMPARE);
    for &x in &l.blocks {
        for c in &p.blocks[x].insts {
            let name = c.name();
            if !name.starts_with("s_cmp_") && !name.starts_with("v_cmp") {
                continue;
            }
            // 2. The counter on one side, the bound on the other.
            let operands: Vec<Option<Option<Value>>> = match &c.fields {
                Fields::Sop { src, .. } => src.iter().map(|o| operand_value(c, o)).collect(),
                Fields::Valu(v)
                    if v.sdwa.is_none() && v.dpp.is_none() && v.neg == 0 && v.abs == 0 =>
                {
                    v.src.iter().map(|o| operand_value(c, o)).collect()
                }
                _ => continue,
            };
            let [a, b] = operands[..] else { continue };
            let (bound, step) = match (counted(a), counted(b)) {
                (Some(step), _) => (b, step),
                (_, Some(step)) => (a, step),
                _ => continue,
            };
            // 3. The kind.
            if !counted_kind(name) {
                keep_furthest(&mut verdict, why::KIND);
                continue;
            }
            if bound.is_none() || bound.flatten().is_some_and(|v| l.in_loop(v)) {
                keep_furthest(&mut verdict, why::BOUND);
                continue;
            }
            // 4.
            let counted = |form| Counted {
                form,
                compare: name,
                step,
            };
            match l.exit_form(x, c) {
                Ok((form, None)) => return Ok(counted(form)),
                Ok((form, Some(m))) if l.first_within_exec(m) => return Ok(counted(form)),
                Ok(_) => keep_furthest(&mut verdict, why::FIRST),
                Err(e) => keep_furthest(&mut verdict, e),
            }
        }
    }
    verdict.and(Err(why::COMPARE))
}

/// The `ds_cmpst_rtn_b32` instructions in loops of `w`, and whether each loop has the retry
/// shape in which some lane wins each lockstep iteration:
/// - the compare operand is a loop-header phi whose back-edge value is the instruction's own
///   result (copies through `v_mov_b32` included);
/// - the loop's continuation compares the result with that operand (some `v_cmp_*` in the
///   loop reads both).
///
/// Then in each iteration the lanes still going round compare against what their last
/// attempt returned. The last failing lane of the previous iteration returned the word as it
/// left it. If no lane ahead of it wins now, the word is unchanged and that lane wins. So
/// each iteration has a winner: a lane of this wave, or a lane of another wave that changed
/// the word in between (lock-free, not wait-free) [code + synth: `wave_interp` checks it
/// under every schedule].
pub(crate) fn cas_loops(p: &Program, w: &Graph) -> Vec<CasLoop> {
    let (_, _, defs) = accesses(p);
    let copy_of = |mut v: Value| {
        for _ in 0..16 {
            let Some(&(b, i)) = defs.get(&v) else { break };
            let d = &p.blocks[b].insts[i];
            match &d.fields {
                Fields::Valu(x)
                    if d.name() == "v_mov_b32"
                        && x.dpp.is_none()
                        && x.sdwa.is_none()
                        && matches!(x.src.first(), Some(Operand::Vector { .. })) =>
                {
                    let Some(Operand::Vector { reg, .. }) = x.src.first() else {
                        break;
                    };
                    match d.read(Reg::V(*reg)) {
                        Some(next) => v = next,
                        None => break,
                    }
                }
                _ => break,
            }
        }
        v
    };
    let mut out = Vec::new();
    let loops = loops_of(w);
    for (b, block) in p.blocks.iter().enumerate() {
        for (i, inst) in block.insts.iter().enumerate() {
            if inst.name() != "ds_cmpst_rtn_b32" {
                continue;
            }
            // The innermost loop holding it.
            let Some((h, body)) = loops.iter().rev().find(|l| l.1.contains(&b)) else {
                continue;
            };
            let Fields::Ds {
                dst: Some(Operand::Vector { reg: rd, .. }),
                ref data,
                ..
            } = inst.fields
            else {
                continue;
            };
            let Some(Operand::Vector { reg: rc, .. }) = data.first() else {
                continue;
            };
            let (Some(ret), Some(cmp)) = (inst.write(Reg::V(rd)), inst.read(Reg::V(*rc))) else {
                continue;
            };
            let cmp = copy_of(cmp);
            let header = &p.blocks[*h];
            // Every way round the loop (a predecessor of the header inside it) brings the
            // result back as the compare value.
            let fed_back = header.phis.iter().any(|ph| {
                ph.value == cmp
                    && header
                        .preds
                        .iter()
                        .zip(&ph.args)
                        .filter(|(pr, _)| body.contains(pr))
                        .all(|(_, &arg)| copy_of(arg) == ret)
                    && header.preds.iter().any(|pr| body.contains(pr))
            });
            let compared = body.iter().any(|&x| {
                p.blocks[x].insts.iter().any(|c| {
                    c.name().starts_with("v_cmp")
                        && c.reads.iter().any(|r| copy_of(r.1) == ret)
                        && c.reads.iter().any(|r| copy_of(r.1) == cmp)
                })
            });
            out.push(CasLoop {
                block: b,
                inst: i,
                wins: fed_back && compared,
            });
        }
    }
    out
}

#[cfg(test)]
#[path = "verify_groups_tests.rs"]
mod tests;
