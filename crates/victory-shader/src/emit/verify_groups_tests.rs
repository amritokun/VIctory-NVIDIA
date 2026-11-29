// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of the group verifier: group graphs written by hand, and hand-written
//! machine code (no title shader bytes). Every accepted case has a negative control the
//! verifier must refuse.

use super::*;
use crate::ir;

fn node(barriers: u32, succ: Succ) -> Node {
    Node { barriers, succ }
}

fn br(cond: Cond, taken: usize, not_taken: usize) -> Succ {
    Succ::Branch {
        cond,
        taken,
        not_taken,
    }
}

fn graph(nodes: Vec<Node>) -> Graph {
    Graph { nodes }
}

fn set(values: &[u32]) -> BTreeSet<u32> {
    values.iter().copied().collect()
}

/// A diamond: a barrier in one arm.
fn diamond(cond: Cond) -> Graph {
    use Succ::*;
    graph(vec![
        node(0, br(cond, 1, 2)),
        node(1, Jump(3)),
        node(0, Jump(3)),
        node(0, End),
    ])
}

#[test]
fn a_barrier_under_a_uniform_branch_is_met_by_every_wave_or_none() {
    let proof = verify(&diamond(Cond::Uniform)).expect("uniform");
    assert_eq!(proof.per_path, set(&[0, 1]));
    assert_eq!(proof.sites[0].controls, vec![(0, Cond::Uniform)]);
    // Negative control: the same branch decided per wave.
    assert_eq!(
        verify(&diamond(Cond::Wave)),
        Err(Refusal::Divergent { node: 1, branch: 0 })
    );
}

#[test]
fn a_predicated_diamond_is_walked_on_both_sides() {
    use Succ::*;
    let g = graph(vec![
        node(0, br(Cond::Predicated, 1, 2)),
        node(1, Jump(3)),
        node(2, Jump(3)),
        node(0, End),
    ]);
    let proof = verify(&g).expect("predicated");
    // Every wave walks both arms: 1 + 2 barriers on every path.
    assert_eq!(proof.per_path, set(&[3]));
    assert_eq!(proof.regions, 1);
    let w = walk(&g).expect("walk");
    assert_eq!(w.graph.nodes[0].succ, Jump(1));
    assert_eq!(w.graph.nodes[1].succ, Jump(2));
    assert_eq!(w.actions[&(0, 1)], vec![Action::Push(0)]);
    assert_eq!(w.actions[&(1, 2)], vec![Action::Flip(0)]);
    assert_eq!(w.actions[&(2, 3)], vec![Action::Pop(0)]);
}

#[test]
fn a_barrier_at_the_join_of_a_wave_branch_is_met_once() {
    use Succ::*;
    let g = graph(vec![
        node(0, br(Cond::Wave, 1, 2)),
        node(0, Jump(3)),
        node(0, Jump(3)),
        node(1, End),
    ]);
    assert_eq!(verify(&g).expect("join").per_path, set(&[1]));
}

/// A wave may end before a barrier the others wait at (divergent early end).
fn early_end(cond: Cond) -> Graph {
    use Succ::*;
    graph(vec![node(0, br(cond, 1, 2)), node(0, End), node(1, End)])
}

#[test]
fn a_divergent_early_end_before_a_barrier_is_refused_unless_predicated() {
    assert_eq!(
        verify(&early_end(Cond::Wave)),
        Err(Refusal::Divergent { node: 2, branch: 0 })
    );
    let proof = verify(&early_end(Cond::Predicated)).expect("walked to the end");
    assert_eq!(proof.per_path, set(&[1]));
    // The ended side leads on to the other side, with the predicate turned.
    let w = walk(&early_end(Cond::Predicated)).expect("walk");
    assert_eq!(w.graph.nodes[1].succ, Succ::Jump(2));
    assert_eq!(w.actions[&(1, 2)], vec![Action::Flip(0)]);
    assert_eq!(w.actions[&(2, END)], vec![Action::Pop(0)]);
}

/// A loop with a barrier in its body, its latch decided by `cond`.
fn barrier_loop(cond: Cond, vote_barriers: u32) -> Graph {
    use Succ::*;
    graph(vec![
        node(0, Jump(1)),
        node(1 + vote_barriers, br(cond, 1, 2)),
        node(0, End),
    ])
}

#[test]
fn a_barrier_in_a_loop_needs_a_uniform_or_voted_latch() {
    let proof = verify(&barrier_loop(Cond::Uniform, 0)).expect("uniform latch");
    assert_eq!(proof.per_path, set(&[1]));
    assert_eq!(
        proof.loops,
        vec![LoopCount {
            header: 1,
            per_iteration: set(&[1])
        }]
    );
    let voted = verify(&barrier_loop(Cond::Vote, 2)).expect("a vote of two barriers");
    assert_eq!(voted.loops[0].per_iteration, set(&[3]));
    assert_eq!(
        verify(&barrier_loop(Cond::Wave, 0)),
        Err(Refusal::Divergent { node: 1, branch: 1 })
    );
    // A predicated latch is no region: the wave has to go round or not.
    assert!(matches!(
        verify(&barrier_loop(Cond::Predicated, 0)),
        Err(Refusal::Leaves { .. })
    ));
}

/// Nested loops with barriers: an outer loop (latch `outer`) round an inner one (latch
/// `inner`), a barrier in each body.
fn nested(outer: Cond, inner: Cond) -> Graph {
    use Succ::*;
    graph(vec![
        node(0, Jump(1)),
        node(1, Jump(2)),         // outer body: barrier
        node(1, br(inner, 2, 3)), // inner body: barrier, inner latch
        node(0, br(outer, 1, 4)), // outer latch
        node(0, End),
    ])
}

#[test]
fn nested_loops_with_barriers_need_every_latch_group_uniform() {
    let proof = verify(&nested(Cond::Uniform, Cond::Vote)).expect("nested");
    assert_eq!(proof.per_path, set(&[2]));
    let mut loops = proof.loops.clone();
    loops.sort_by_key(|l| l.header);
    assert_eq!(
        loops[0],
        LoopCount {
            header: 1,
            per_iteration: set(&[2])
        }
    );
    assert_eq!(
        loops[1],
        LoopCount {
            header: 2,
            per_iteration: set(&[1])
        }
    );
    assert!(matches!(
        verify(&nested(Cond::Uniform, Cond::Wave)),
        Err(Refusal::Divergent { .. })
    ));
    assert!(matches!(
        verify(&nested(Cond::Wave, Cond::Vote)),
        Err(Refusal::Divergent { .. })
    ));
}

/// A loop with two exits to two targets that hold barriers, then a common end (B6).
fn two_exits(exit: Cond) -> Graph {
    use Succ::*;
    graph(vec![
        node(0, Jump(1)),
        node(1, br(exit, 3, 2)),       // break to 3
        node(0, br(Cond::Vote, 1, 4)), // latch, else out to 4
        node(1, Jump(5)),              // target of the break: barrier
        node(2, Jump(5)),              // target of the latch exit: two barriers
        node(0, End),
    ])
}

#[test]
fn several_exits_to_targets_with_barriers_need_group_uniform_exits() {
    let proof = verify(&two_exits(Cond::Vote)).expect("voted exits");
    // Out by the break after one round: 1 + 1; out by the latch: 1 + 2.
    assert_eq!(proof.per_path, set(&[2, 3]));
    // Negative control: the break decided per wave sends waves to different barriers.
    assert!(matches!(
        verify(&two_exits(Cond::Wave)),
        Err(Refusal::Divergent { .. })
    ));
}

#[test]
fn predicated_sides_that_share_code_are_refused() {
    use Succ::*;
    let g = graph(vec![
        node(0, br(Cond::Predicated, 1, 2)),
        node(0, br(Cond::Uniform, 3, 4)),
        node(0, Jump(3)),
        node(1, Jump(4)),
        node(0, End),
    ]);
    assert_eq!(verify(&g), Err(Refusal::Shared { branch: 0, at: 3 }));
}

#[test]
fn irreducible_and_endless_group_flow_is_refused() {
    use Succ::*;
    let irreducible = graph(vec![
        node(0, br(Cond::Uniform, 1, 2)),
        node(0, br(Cond::Uniform, 2, 3)),
        node(1, Jump(1)),
        node(0, End),
    ]);
    assert!(matches!(
        verify(&irreducible),
        Err(Refusal::Irreducible { .. })
    ));
    let endless = graph(vec![node(0, Jump(1)), node(1, Jump(1))]);
    assert!(matches!(verify(&endless), Err(Refusal::NoExit { .. })));
}

#[test]
fn nested_predicated_regions_compose_their_actions() {
    use Succ::*;
    // 0 predicated: 1 | 4; 1 predicated: 2 | 3, both to 5 = the outer join.
    let g = graph(vec![
        node(0, br(Cond::Predicated, 1, 4)),
        node(0, br(Cond::Predicated, 2, 3)),
        node(1, Jump(5)),
        node(1, Jump(5)),
        node(1, Jump(5)),
        node(0, End),
    ]);
    let w = walk(&g).expect("walk");
    assert_eq!(verify(&g).expect("nested").per_path, set(&[3]));
    // The inner not-taken side leaves the inner region and turns to the outer not-taken side.
    assert_eq!(w.graph.nodes[3].succ, Jump(4));
    assert_eq!(w.actions[&(3, 4)], vec![Action::Pop(1), Action::Flip(0)]);
}

// ---- hand-written machine code ----

/// Seeds of the interpreter bridge's branch oracles. The schedules do not change the
/// oracles' decisions, so a divergence needs enough seeds to show up.
const SEEDS: [u64; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

const S_ENDPGM: u32 = 0xBF81_0000;
const S_BARRIER: u32 = 0xBF8A_0000;
const VCC: u32 = 106;
const EXEC: u32 = 126;

const fn k(n: u32) -> u32 {
    128 + n
}

const fn v(n: u32) -> u32 {
    256 + n
}

const fn sop1(op: u32, sdst: u32, src0: u32) -> u32 {
    0xBE80_0000 | sdst << 16 | op << 8 | src0
}

const fn sop2(op: u32, sdst: u32, src0: u32, src1: u32) -> u32 {
    0x8000_0000 | op << 23 | sdst << 16 | src1 << 8 | src0
}

const fn sopc(op: u32, src0: u32, src1: u32) -> u32 {
    0xBF00_0000 | op << 16 | src1 << 8 | src0
}

/// A branch by `imm` dwords from the next instruction.
const fn sopp(op: u32, imm: i16) -> u32 {
    0xBF80_0000 | op << 16 | imm as u16 as u32
}

const fn vop1(op: u32, vdst: u32, src0: u32) -> u32 {
    0x7E00_0000 | vdst << 17 | op << 9 | src0
}

const fn vop2(op: u32, vdst: u32, src0: u32, vsrc1: u32) -> u32 {
    op << 25 | vdst << 17 | vsrc1 << 9 | src0
}

const fn vopc(op: u32, src0: u32, vsrc1: u32) -> u32 {
    0x7C00_0000 | op << 17 | vsrc1 << 9 | src0
}

const fn ds(op: u32, addr: u32, data0: u32, data1: u32, vdst: u32) -> [u32; 2] {
    [
        0xD800_0000 | op << 18,
        vdst << 24 | data1 << 16 | data0 << 8 | addr,
    ]
}

const S_MOV_B32: u32 = 0x03;
const S_MOV_B64: u32 = 0x04;
const S_AND_SAVEEXEC_B64: u32 = 0x24;
const S_ADD_U32: u32 = 0x00;
const S_AND_B64: u32 = 0x0F;
const S_CMP_LT_U32: u32 = 0x0A;
const S_CBRANCH_SCC1: u32 = 0x05;
const S_CBRANCH_VCCNZ: u32 = 0x07;
const S_CBRANCH_EXECZ: u32 = 0x08;
const S_CBRANCH_EXECNZ: u32 = 0x09;
const V_MOV_B32: u32 = 0x01;
const V_READFIRSTLANE_B32: u32 = 0x02;
const V_ADD_NC_U32: u32 = 0x25;
const V_CMP_EQ_U32: u32 = 0xC2;
const V_CMP_GT_U32: u32 = 0xC4;
const V_CMP_NE_U32: u32 = 0xC5;
const DS_WRITE_B32: u32 = 13;
const DS_WRITE2ST64_B32: u32 = 15;
const DS_CMPST_RTN_B32: u32 = 48;
const DS_READ_B32: u32 = 54;

fn program(words: &[u32]) -> Program {
    let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    ir::build(&code, true, 16).expect("builds")
}

/// A group of 128 threads (two console waves): s0..s3 user SGPRs, s4 the group id x, s5
/// the group info.
fn cs() -> ComputeIo {
    ComputeIo {
        rsrc2: 4 << 1 | 1 << 7 | 1 << 10,
        threads: [128, 1, 1],
    }
}

fn title_only<'a>(p: &'a Program, vote: &'a dyn Fn(usize) -> Option<u32>) -> Lowered<'a> {
    lowered(p, vote, false)
}

/// The title's barriers, no predicated region, the votes of `vote`, and the `LOOP_LIMIT`
/// stop out of the program or (`to_exit`) to the loop's exit.
fn lowered<'a>(
    p: &'a Program,
    vote: &'a dyn Fn(usize) -> Option<u32>,
    to_exit: bool,
) -> Lowered<'a> {
    Lowered {
        barriers: Box::leak(Box::new(|b| title_barriers(p, b))),
        predicated: &|_| false,
        vote,
        limit: if to_exit {
            LimitStop::ToExit
        } else {
            LimitStop::OutOfProgram
        },
    }
}

fn latches(p: &Program) -> Vec<usize> {
    (0..p.blocks.len())
        .filter(|&b| match p.blocks[b].exit {
            Exit::Branch { taken, not_taken } => taken <= b || not_taken <= b,
            _ => false,
        })
        .collect()
}

/// `s6` counts rounds of a loop with a barrier, up to the scalar `bound` (or `s7` set by
/// `v_readfirstlane_b32 s7, v0` when `bound` is 7).
fn counted_loop(bound: u32) -> Program {
    let mut w = vec![sop1(S_MOV_B32, 6, k(0))];
    if bound == 7 {
        w.push(vop1(V_READFIRSTLANE_B32, 7, v(0)));
    }
    w.extend([
        S_BARRIER,
        sop2(S_ADD_U32, 6, 6, k(1)),
        sopc(S_CMP_LT_U32, 6, bound),
        sopp(S_CBRANCH_SCC1, -4),
        S_ENDPGM,
    ]);
    program(&w)
}

#[test]
fn a_loop_bounded_by_a_user_sgpr_or_the_group_id_is_group_uniform() {
    for bound in [0, 4] {
        let p = counted_loop(bound);
        let proof = check(&p, &cs(), &title_only(&p, &|_| None)).expect("uniform bound");
        assert_eq!(proof.per_path, set(&[1]), "bound s{bound}");
        assert_eq!(proof.loops.len(), 1);
        assert_eq!(proof.loops[0].per_iteration, set(&[1]));
    }
}

#[test]
fn a_loop_bounded_per_wave_is_refused_unless_voted() {
    // The group info SGPR (the wave's place in the group) and the first lane's thread id.
    for bound in [5, 7] {
        let p = counted_loop(bound);
        let err = check(&p, &cs(), &title_only(&p, &|_| None)).expect_err("per wave");
        assert!(
            matches!(err, ShaderError::Unsupported { what, .. } if what == Refusal::Divergent {
                node: 0, branch: 0 }.what()),
            "bound s{bound}: {err:?}"
        );
        let latch = latches(&p)[0];
        let vote = move |b: usize| (b == latch).then_some(2);
        let proof = check(&p, &cs(), &title_only(&p, &vote)).expect("voted");
        assert_eq!(proof.loops[0].per_iteration, set(&[3]), "bound s{bound}");
    }
}

/// Wave 1 (threads 64..127) ends before the barrier wave 0 meets.
fn early_end_program() -> Program {
    program(&[
        vopc(V_CMP_GT_U32, k(64), 0),
        sop1(S_AND_SAVEEXEC_B64, 12, VCC),
        sopp(S_CBRANCH_EXECZ, 2),
        S_BARRIER,
        S_ENDPGM,
        S_ENDPGM,
    ])
}

#[test]
fn an_early_end_of_one_wave_is_refused_unless_its_region_is_predicated() {
    let p = early_end_program();
    assert!(check(&p, &cs(), &title_only(&p, &|_| None)).is_err());
    let barriers = |b| title_barriers(&p, b);
    let low = Lowered {
        barriers: &barriers,
        predicated: &|b| b == 0,
        vote: &|_| None,
        limit: LimitStop::OutOfProgram,
    };
    let proof = check(&p, &cs(), &low).expect("predicated");
    assert_eq!(proof.per_path, set(&[1]));
}

/// Wave 0 spins on LDS dword 0 until it is not 0; wave 1 skips the spin. Then a barrier
/// and, when `late`, the write of dword 0 after it; otherwise the write is before the spin.
fn spin_program(late: bool) -> Program {
    let mut w = vec![vop1(V_MOV_B32, 2, k(0)), vop1(V_MOV_B32, 3, k(1))];
    if !late {
        w.extend(ds(DS_WRITE_B32, 2, 3, 0, 0));
    }
    w.extend([
        vopc(V_CMP_GT_U32, k(64), 0),
        sop1(S_AND_SAVEEXEC_B64, 12, VCC),
        sopp(S_CBRANCH_EXECZ, 4),
    ]);
    w.extend(ds(DS_READ_B32, 2, 0, 0, 1));
    w.extend([vopc(V_CMP_EQ_U32, k(0), 1), sopp(S_CBRANCH_VCCNZ, -4)]);
    w.extend([sop1(S_MOV_B64, EXEC, 12), S_BARRIER]);
    if late {
        w.extend(ds(DS_WRITE_B32, 2, 3, 0, 0));
    }
    w.push(S_ENDPGM);
    program(&w)
}

fn waits_on_later(r: Result<GroupProof, ShaderError>) -> bool {
    matches!(r, Err(ShaderError::Unsupported { what, .. })
        if what == Refusal::WaitsOnLater { load: 0, store: 0 }.what())
}

#[test]
fn a_spin_on_a_word_another_wave_writes_after_a_barrier_is_refused() {
    // Under ToExit with the barrier the host's own (a fence where the title has none), it
    // holds the writer the console would not hold: refused (r5 and r6 alike).
    let late = spin_program(true);
    let host = |b: usize| title_barriers(&late, b) + u32::from(title_barriers(&late, b) > 0);
    let low = Lowered {
        barriers: &host,
        ..lowered(&late, &|_| None, true)
    };
    assert!(waits_on_later(check(&late, &cs(), &low)));
    // Under OutOfProgram it is refused before B7 (B1: the stop leaves the program, so the
    // barrier after the per-wave loop is not met by every wave).
    assert!(check(&late, &cs(), &title_only(&late, &|_| None)).is_err());
    // Positive control: the word is written before the spin.
    let early = spin_program(false);
    let host_early =
        |b: usize| title_barriers(&early, b) + u32::from(title_barriers(&early, b) > 0);
    let low = Lowered {
        barriers: &host_early,
        ..lowered(&early, &|_| None, true)
    };
    check(&early, &cs(), &low).expect("written before");
}

#[test]
fn b7_r6_a_title_barrier_before_the_store_holds_the_writer_on_the_console_too() {
    // ToExit: the barrier is the title's own s_barrier, emitted once where the console has
    // it. A wave spinning on a word written after it would hang the console as well, so the
    // title cannot depend on that wait; on the host the spin ends frozen at LOOP_LIMIT.
    let late = spin_program(true);
    check(&late, &cs(), &lowered(&late, &|_| None, true)).expect("only a title barrier");
    // Negative control: a host barrier beside it (r5's view, where any barrier holds):
    // refused. The wave_interp fixture `spin` (late) shows the console's side: the same
    // program ends at the step limit under every schedule, i.e. it hangs without a limit.
    let twice = |b: usize| 2 * title_barriers(&late, b);
    let r5 = Lowered {
        barriers: &twice,
        ..lowered(&late, &|_| None, true)
    };
    assert!(waits_on_later(check(&late, &cs(), &r5)));
}

#[test]
fn b7_r6_fewer_barriers_emitted_than_the_title_has_are_refused() {
    // (a) r6 subtracts the title's barriers from what the lowering emitted, so a block
    // with fewer emitted than the title's (a barrier left out or moved) is refused under
    // ToExit, not counted as 0.
    let late = spin_program(true);
    let none = |_: usize| 0;
    let low = Lowered {
        barriers: &none,
        ..lowered(&late, &|_| None, true)
    };
    let err = check(&late, &cs(), &low);
    assert!(
        matches!(err, Err(ShaderError::Unsupported { what, .. })
            if what == Refusal::FewerThanTitle { at: 0 }.what()),
        "{err:?}"
    );
    // Negative control: as many as the title's, accepted (the title barrier test above).
    check(&late, &cs(), &lowered(&late, &|_| None, true)).expect("exact");
    // Under OutOfProgram r5's rules stand: no such check (refused by B1 here, not by it).
    let out = Lowered {
        barriers: &none,
        ..title_only(&late, &|_| None)
    };
    let err = check(&late, &cs(), &out);
    assert!(
        !matches!(err, Err(ShaderError::Unsupported { what, .. })
            if what == Refusal::FewerThanTitle { at: 0 }.what()),
        "{err:?}"
    );
}

#[test]
fn b7_r6_a_barrier_only_the_host_has_still_holds_the_writer() {
    // ToExit, the same program: the lowering emits one barrier more in the title barrier's
    // block (a fence beside it), or one where the title has none (the store's block in a
    // copy without the s_barrier). Those the console does not have: refused.
    let late = spin_program(true);
    let twice = |b: usize| 2 * title_barriers(&late, b);
    let low = Lowered {
        barriers: &twice,
        ..lowered(&late, &|_| None, true)
    };
    assert!(waits_on_later(check(&late, &cs(), &low)));
    // The s_barrier taken out of the program, the lowering's own barrier left in its block.
    let mut words: Vec<u32> = vec![vop1(V_MOV_B32, 2, k(0)), vop1(V_MOV_B32, 3, k(1))];
    words.extend([
        vopc(V_CMP_GT_U32, k(64), 0),
        sop1(S_AND_SAVEEXEC_B64, 12, VCC),
        sopp(S_CBRANCH_EXECZ, 4),
    ]);
    words.extend(ds(DS_READ_B32, 2, 0, 0, 1));
    words.extend([vopc(V_CMP_EQ_U32, k(0), 1), sopp(S_CBRANCH_VCCNZ, -4)]);
    words.push(sop1(S_MOV_B64, EXEC, 12));
    words.extend(ds(DS_WRITE_B32, 2, 3, 0, 0));
    words.push(S_ENDPGM);
    let host = program(&words);
    let last = host.blocks.len() - 1;
    let own = |b: usize| u32::from(b == last);
    let low = Lowered {
        barriers: &own,
        ..lowered(&host, &|_| None, true)
    };
    assert!(waits_on_later(check(&host, &cs(), &low)));
    // Negative control: no barrier at all there, nothing holds the writer.
    check(&host, &cs(), &lowered(&host, &|_| None, true)).expect("no barrier");
}

/// The spin of [`spin_program`] (late), then a branch on s0 (group-uniform) around the
/// title's barrier, then the write.
fn spin_then_branch_around_a_barrier() -> Program {
    let mut w = vec![vop1(V_MOV_B32, 2, k(0)), vop1(V_MOV_B32, 3, k(1))];
    w.extend([
        vopc(V_CMP_GT_U32, k(64), 0),
        sop1(S_AND_SAVEEXEC_B64, 12, VCC),
        sopp(S_CBRANCH_EXECZ, 4),
    ]);
    w.extend(ds(DS_READ_B32, 2, 0, 0, 1));
    w.extend([vopc(V_CMP_EQ_U32, k(0), 1), sopp(S_CBRANCH_VCCNZ, -4)]);
    w.extend([
        sop1(S_MOV_B64, EXEC, 12),
        sopc(S_CMP_LT_U32, 0, k(1)),
        sopp(S_CBRANCH_SCC1, 1),
        S_BARRIER,
    ]);
    w.extend(ds(DS_WRITE_B32, 2, 3, 0, 0));
    w.push(S_ENDPGM);
    program(&w)
}

#[test]
fn b7_r6_a_title_barrier_in_a_walked_region_is_the_hosts() {
    // ToExit. The branch around the barrier is on s0, so as a real branch every wave takes
    // the same way and the barrier is the title's, met as on the console: accepted.
    let p = spin_then_branch_around_a_barrier();
    check(&p, &cs(), &lowered(&p, &|_| None, true)).expect("a uniform branch");
    // Walked (predicated), a wave whose own way goes round meets the barrier with its
    // predicate off, which it never does on the console: the barrier is the host's, refused.
    let branch = (0..p.blocks.len())
        .find(|&b| {
            matches!(p.blocks[b].exit, Exit::Branch { .. })
                && p.blocks[b].insts.iter().any(|i| i.name() == "s_cmp_lt_u32")
        })
        .expect("the branch on s0");
    let walked = |b: usize| b == branch;
    let low = Lowered {
        predicated: &walked,
        ..lowered(&p, &|_| None, true)
    };
    assert!(waits_on_later(check(&p, &cs(), &low)));
}

/// A compare-store retry loop on LDS dword 0: each lane adds 1. With `updated`, the compare
/// value of the next round is what the compare-store returned; without, it stays the first
/// load, and a lane that lost once never wins.
fn cas_program(updated: bool) -> Program {
    let mut w = vec![vop1(V_MOV_B32, 2, k(0))];
    w.extend(ds(DS_READ_B32, 2, 0, 0, 3));
    w.push(vop2(V_ADD_NC_U32, 4, k(1), 3));
    w.extend(ds(DS_CMPST_RTN_B32, 2, 3, 4, 5));
    w.push(vopc(V_CMP_NE_U32, v(5), 3));
    if updated {
        w.push(vop1(V_MOV_B32, 3, v(5)));
    }
    w.extend([
        sop2(S_AND_B64, EXEC, EXEC, VCC),
        sopp(S_CBRANCH_EXECNZ, if updated { -7 } else { -6 }),
    ]);
    w.push(S_ENDPGM);
    program(&w)
}

#[test]
fn a_compare_store_retry_loop_has_a_winner_each_round_only_when_it_retries_with_the_result() {
    let p = cas_program(true);
    let proof = check(&p, &cs(), &title_only(&p, &|_| None)).expect("retry loop");
    assert_eq!(proof.cas.len(), 1);
    assert!(proof.cas[0].wins, "{:?}", proof.cas);
    // Negative control: the stale compare value.
    let stale = cas_program(false);
    let proof = check(&stale, &cs(), &title_only(&stale, &|_| None)).expect("no barrier");
    assert_eq!(proof.cas.len(), 1);
    assert!(!proof.cas[0].wins);
}


/// Case (1): `v_mov_b32 v5, 1` under a per-wave EXEC leaves the lanes outside
/// with their old v5, so `v_cmp_ne vcc, 0, v5` under the full EXEC again is a mask that
/// differs per wave. With `before`, the move is under the full EXEC, and the mask is the same
/// in every wave.
fn merge_program(before: bool) -> Program {
    let mut w = Vec::new();
    if before {
        w.push(vop1(V_MOV_B32, 5, k(1)));
    }
    w.extend([
        vopc(V_CMP_GT_U32, k(64), 0),
        sop1(S_AND_SAVEEXEC_B64, 12, VCC),
    ]);
    if !before {
        w.push(vop1(V_MOV_B32, 5, k(1)));
    }
    w.extend([
        sop1(S_MOV_B64, EXEC, 12),
        vopc(V_CMP_NE_U32, k(0), 5),
        sopp(S_CBRANCH_VCCNZ, 1),
        S_BARRIER,
        S_ENDPGM,
    ]);
    program(&w)
}

#[test]
fn a_vector_written_under_a_per_wave_exec_is_not_group_uniform() {
    let p = merge_program(false);
    let err = check(&p, &cs(), &title_only(&p, &|_| None)).expect_err("a per-wave mask");
    assert!(
        matches!(err, ShaderError::Unsupported { what, .. }
            if what == Refusal::Divergent { node: 0, branch: 0 }.what()),
        "{err:?}"
    );
    // Positive control: written under the full EXEC; the restored EXEC is full again.
    let q = merge_program(true);
    check(&q, &cs(), &title_only(&q, &|_| None)).expect("the same mask in every wave");
}

/// The compare-store retry loop, then a barrier.
fn cas_then_barrier() -> Program {
    let mut w = vec![vop1(V_MOV_B32, 2, k(0))];
    w.extend(ds(DS_READ_B32, 2, 0, 0, 3));
    w.extend([sop1(S_MOV_B64, 12, EXEC)]);
    w.push(vop2(V_ADD_NC_U32, 4, k(1), 3));
    w.extend(ds(DS_CMPST_RTN_B32, 2, 3, 4, 5));
    w.extend([
        vopc(V_CMP_NE_U32, v(5), 3),
        vop1(V_MOV_B32, 3, v(5)),
        sop2(S_AND_B64, EXEC, EXEC, VCC),
        sopp(S_CBRANCH_EXECNZ, -7),
        sop1(S_MOV_B64, EXEC, 12),
        S_BARRIER,
        S_ENDPGM,
    ]);
    program(&w)
}

#[test]
fn a_barrier_after_a_per_wave_loop_needs_the_loop_limit_stop_at_the_loop_exit() {
    // Case (2): a wave stopped by LOOP_LIMIT in the retry loop leaves the
    // program, and the other waves wait at the barrier for it.
    let p = cas_then_barrier();
    let err = check(&p, &cs(), &title_only(&p, &|_| None)).expect_err("the stop ends a wave");
    assert!(
        matches!(err, ShaderError::Unsupported { what, .. }
            if what == Refusal::Divergent { node: 0, branch: 0 }.what()),
        "{err:?}"
    );
    // A lowering that sends the stop to the loop's exit meets the barrier in every wave.
    let proof = check(&p, &cs(), &lowered(&p, &|_| None, true)).expect("stop at the exit");
    assert_eq!(proof.per_path, set(&[1]));
    assert!(proof.cas[0].wins);
    // A loop decided group-uniformly needs no stop: every wave stops together.
    let q = counted_loop(0);
    check(&q, &cs(), &title_only(&q, &|_| None)).expect("uniform loop");
}

#[test]
fn an_indirect_jump_is_refused() {
    // Case (3): `s_setpc_b64 s[0:1]`.
    let p = program(&[S_BARRIER, sop1(0x20, 0, 0), S_ENDPGM]);
    let err = check(&p, &cs(), &title_only(&p, &|_| None)).expect_err("indirect");
    assert!(
        matches!(err, ShaderError::Unsupported { what, .. }
            if what == Refusal::Indirect { at: 0 }.what()),
        "{err:?}"
    );
}

/// A loop with a barrier bounded by `s_load_dword s7, s[0:1], 0`, with a buffer store after
/// it when `stores`.
fn loaded_bound(stores: bool) -> Program {
    let mut w = vec![
        0x3D << 26 | 7 << 6, // s_load_dword s7, s[0:1], 0
        125 << 25,
        sop1(S_MOV_B32, 6, k(0)),
        S_BARRIER,
        sop2(S_ADD_U32, 6, 6, k(1)),
        sopc(S_CMP_LT_U32, 6, 7),
        sopp(S_CBRANCH_SCC1, -4),
    ];
    if stores {
        // buffer_store_dword v1, v0, s[8:11], 0 offen
        w.extend([0xE070_1000, 0x8002_0000 | 1 << 8]);
    }
    w.push(S_ENDPGM);
    program(&w)
}

#[test]
fn a_scalar_load_is_group_uniform_only_where_the_program_writes_no_memory() {
    // Case (4).
    let p = loaded_bound(false);
    check(&p, &cs(), &title_only(&p, &|_| None)).expect("read-only memory");
    let q = loaded_bound(true);
    assert!(check(&q, &cs(), &title_only(&q, &|_| None)).is_err());
}

#[test]
fn the_machine_code_fixtures_run_as_proved_in_the_interpreter() {
    // B8 on the real group graphs of the IR fixtures (`group_graph`, LOOP_LIMIT stops
    // included): what the verifier proves runs clean for 2 waves under every schedule and 3
    // seeds; what it refuses, the runs catch.
    use super::super::wave_interp::run_graph;
    let latch_vote = |p: &Program| {
        let l = latches(p)[0];
        move |b: usize| (b == l).then_some(2)
    };
    let per_wave_bound = counted_loop(5);
    let voted = latch_vote(&per_wave_bound);
    let early = early_end_program();
    let early_barriers = |b| title_barriers(&early, b);
    let predicated = Lowered {
        barriers: &early_barriers,
        predicated: &|b| b == 0,
        vote: &|_| None,
        limit: LimitStop::OutOfProgram,
    };
    let (user, tgid, cas, merged, loaded) = (
        counted_loop(0),
        counted_loop(4),
        cas_then_barrier(),
        merge_program(true),
        loaded_bound(false),
    );
    let proved: Vec<(&str, &Program, Lowered)> = vec![
        ("user bound", &user, title_only(&user, &|_| None)),
        ("group id bound", &tgid, title_only(&tgid, &|_| None)),
        (
            "voted per-wave bound",
            &per_wave_bound,
            title_only(&per_wave_bound, &voted),
        ),
        ("predicated early end", &early, predicated),
        (
            "retry loop, stop at its exit",
            &cas,
            lowered(&cas, &|_| None, true),
        ),
        ("full exec mask", &merged, title_only(&merged, &|_| None)),
        (
            "loaded bound, no stores",
            &loaded,
            title_only(&loaded, &|_| None),
        ),
    ];
    for (name, p, low) in &proved {
        check(p, &cs(), low).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let g = group_graph(p, &cs(), low).expect("a graph");
        let runs = run_graph(&g, 2, &SEEDS, 200_000).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(runs.runs, 8 * SEEDS.len(), "{name}");
    }
    let refused: Vec<(&str, &Program, Lowered)> = vec![
        (
            "per-wave bound",
            &per_wave_bound,
            title_only(&per_wave_bound, &|_| None),
        ),
        ("early end", &early, title_only(&early, &|_| None)),
        (
            "retry loop, stop out of the program",
            &cas,
            title_only(&cas, &|_| None),
        ),
    ];
    for (name, p, low) in &refused {
        assert!(check(p, &cs(), low).is_err(), "{name}");
        let g = group_graph(p, &cs(), low).expect("a graph");
        assert!(
            run_graph(&g, 2, &SEEDS, 200_000).is_err(),
            "{name}: not caught"
        );
    }
}


/// The compare-store retry loop with an unconditional back edge (`s_cbranch_execz` out,
/// `s_branch` round), then a barrier; with `uniform_loop_after`, a barrier in a loop bounded
/// by s0 after it.
fn jump_latch(uniform_loop_after: bool) -> Program {
    let mut w = vec![vop1(V_MOV_B32, 2, k(0))];
    w.extend(ds(DS_READ_B32, 2, 0, 0, 3));
    w.extend([sop1(S_MOV_B64, 12, EXEC)]);
    w.push(vop2(V_ADD_NC_U32, 4, k(1), 3));
    w.extend(ds(DS_CMPST_RTN_B32, 2, 3, 4, 5));
    w.extend([
        vopc(V_CMP_NE_U32, v(5), 3),
        vop1(V_MOV_B32, 3, v(5)),
        sop2(S_AND_B64, EXEC, EXEC, VCC),
        sopp(S_CBRANCH_EXECZ, 1),
        sopp(0x02, -8), // s_branch to the loop's first word
        sop1(S_MOV_B64, EXEC, 12),
        S_BARRIER,
    ]);
    if uniform_loop_after {
        w.extend([
            sop1(S_MOV_B32, 6, k(0)),
            S_BARRIER,
            sop2(S_ADD_U32, 6, 6, k(1)),
            sopc(S_CMP_LT_U32, 6, 0),
            sopp(S_CBRANCH_SCC1, -4),
        ]);
    }
    w.push(S_ENDPGM);
    program(&w)
}

#[test]
fn a_stop_at_an_unconditional_back_edge_leaves_frozen_by_an_exit() {
    // ToExit-frozen: the wave stopped by LOOP_LIMIT in the retry loop (an s_branch
    // round) leaves by the loop's exit with its predicate off and meets the barrier after it.
    use super::super::wave_interp::run_graph;
    for uniform_loop_after in [false, true] {
        let p = jump_latch(uniform_loop_after);
        let low = lowered(&p, &|_| None, true);
        let proof = check(&p, &cs(), &low).expect("frozen at the exit");
        let g = group_graph(&p, &cs(), &low).expect("a graph");
        run_graph(&g, 2, &SEEDS, 200_000).expect("runs clean");
        if !uniform_loop_after {
            assert_eq!(proof.per_path, set(&[1]));
        }
        // Negative control: the stopped wave leaves the program, the others wait for it.
        let out = title_only(&p, &|_| None);
        assert!(check(&p, &cs(), &out).is_err());
        let g = group_graph(&p, &cs(), &out).expect("a graph");
        let f = run_graph(&g, 2, &SEEDS, 200_000).expect_err("deadlocks");
        assert!(
            matches!(f.2, super::super::wave_interp::Failure::Deadlock { .. }),
            "{f:?}"
        );
    }
}

#[test]
fn a_loop_with_no_exit_cannot_stop_at_an_exit() {
    use Succ::*;
    let g = graph(vec![
        node(0, Jump(1)),
        node(0, br(Cond::Wave, 1, 2)),
        node(0, Jump(1)),
    ]);
    assert!(matches!(
        with_limit_stops(&g, LimitStop::ToExit),
        Err(Refusal::NoExit { at: 1 })
    ));
}

#[test]
fn the_uniformity_the_lowering_reads_is_the_verifiers() {
    // m3r's use: which wave branches need predication.
    let p = counted_loop(0);
    let t = not_group_uniform(&p, &cs(), &title_only(&p, &|_| None));
    let latch = latches(&p)[0];
    assert!(uniform_branch(&p, &t, latch));
    assert!(!uniform_branch(&p, &t, 0), "block 0 closes with no branch");
    let q = counted_loop(5);
    let t = not_group_uniform(&q, &cs(), &title_only(&q, &|_| None));
    assert!(!uniform_branch(&q, &t, latches(&q)[0]));
}

#[test]
fn a_store_only_after_a_per_wave_loop_waits_for_no_one_under_to_exit() {
    // B7 r5 : every wave spins on LDS dword 0, written only after the loop. Under
    // ToExit, a writer passes its own loop on its own and a mutual spin ends frozen at the
    // limit: accepted. Under OutOfProgram the old rule refuses it.
    let mut w = vec![vop1(V_MOV_B32, 2, k(0)), vop1(V_MOV_B32, 3, k(1))];
    w.extend(ds(DS_READ_B32, 2, 0, 0, 1));
    w.extend([vopc(V_CMP_EQ_U32, k(0), 1), sopp(S_CBRANCH_VCCNZ, -4)]);
    w.extend(ds(DS_WRITE_B32, 2, 3, 0, 0));
    w.push(S_ENDPGM);
    let p = program(&w);
    check(&p, &cs(), &lowered(&p, &|_| None, true)).expect("ToExit");
    let err = check(&p, &cs(), &title_only(&p, &|_| None)).expect_err("OutOfProgram");
    assert!(
        matches!(err, ShaderError::Unsupported { what, .. }
            if what == Refusal::WaitsOnLater { load: 0, store: 0 }.what()),
        "{err:?}"
    );
}

// ---- r7: voted loops hold their exits until the vote (group loops) ----

/// `g` as a ToExit lowering runs it: the voted latches' exits held ([`hold_exits`]) or not,
/// then the LOOP_LIMIT stops; the verifier's verdict and B8 over 2 and 4 waves.
fn held_or_not(g: &Graph, vote: &dyn Fn(usize) -> Option<u32>, held: bool) -> (bool, bool) {
    let g = if held {
        hold_exits(g.nodes.len(), g.clone(), vote)
    } else {
        g.clone()
    };
    let (limited, _) = with_limit_stops(&g, LimitStop::ToExit).expect("stops");
    let proved = verify(&limited).is_ok();
    let clean = [2, 4].iter().all(|&waves| {
        super::super::wave_interp::run_graph(&limited, waves, &SEEDS, 200_000).is_ok()
    });
    (proved, clean)
}

#[test]
fn r7_a_voted_loop_holds_a_per_wave_exit_until_the_vote() {
    use Succ::*;
    // 1: the header with a barrier and a break decided per wave; 2: the latch, a jump whose
    // vote (one barrier) the lowering puts there (02384a60's shape); 3: the break's target.
    let g = graph(vec![
        node(0, Jump(1)),
        node(1, br(Cond::Wave, 3, 2)),
        node(1, Jump(1)),
        node(1, Jump(4)),
        node(0, End),
    ]);
    let vote = |b: usize| (b == 2).then_some(1);
    assert_eq!(
        held_or_not(&g, &vote, true),
        (true, true),
        "held: proved and clean"
    );
    // Negative control: the exit taken at once, before the vote (a frozen wave that leaves
    // the group loop early): refused, and the schedules fail by result.
    assert_eq!(held_or_not(&g, &vote, false), (false, false), "not held");
}

#[test]
fn r7_nested_voted_loops_hold_a_break_out_of_both() {
    use Succ::*;
    // 1: the outer header (barrier); 2: the inner header (barrier) with a break out of both
    // loops to 6, per wave; 3: the inner latch, voted, else on in the outer body; 4: the
    // outer latch, voted, else out to 5; 7: the join after both ways out (barrier).
    let g = graph(vec![
        node(0, Jump(1)),
        node(1, Jump(2)),
        node(1, br(Cond::Wave, 6, 3)),
        node(1, br(Cond::Vote, 2, 4)),
        node(1, br(Cond::Vote, 1, 5)),
        node(0, Jump(7)),
        node(0, Jump(7)),
        node(1, End),
    ]);
    let vote = |b: usize| (b == 3 || b == 4).then_some(1);
    assert_eq!(
        held_or_not(&g, &vote, true),
        (true, true),
        "held: proved and clean"
    );
    assert_eq!(held_or_not(&g, &vote, false), (false, false), "not held");
}

#[test]
fn r7_a_voted_loop_with_a_per_wave_loop_inside_a_walked_region() {
    use Succ::*;
    // 0: a branch walked by every wave (the region 1..6, its join 7). In it a group loop:
    // 2 its header (barrier), 3 a per-wave loop of its own (no barrier), 4 a per-wave break
    // to 6, 5 the voted latch (one barrier), else out to 6. A wave with its predicate off
    // walks the group loop as often as the group and leaves the per-wave loop at once.
    let g = graph(vec![
        node(0, br(Cond::Predicated, 1, 7)),
        node(0, Jump(2)),
        node(1, Jump(3)),
        node(0, br(Cond::Wave, 3, 4)),
        node(0, br(Cond::Wave, 6, 5)),
        node(1, br(Cond::Vote, 2, 6)),
        node(0, Jump(7)),
        node(1, End),
    ]);
    let vote = |b: usize| (b == 5).then_some(1);
    assert_eq!(
        held_or_not(&g, &vote, true),
        (true, true),
        "held: proved and clean"
    );
    // Negative control: the break leaves the group loop per wave inside the region.
    assert_eq!(held_or_not(&g, &vote, false), (false, false), "not held");
}

#[test]
fn r7_exit_targets_with_barriers_after_a_per_wave_dispatch_are_refused() {
    use Succ::*;
    // As the first, but the break's target and the latch's own exit each hold a barrier
    // before the join: after the vote each wave goes to its own target, so the waves meet
    // different barriers. Held or not, refused.
    let g = graph(vec![
        node(0, Jump(1)),
        node(1, br(Cond::Wave, 3, 2)),
        node(1, br(Cond::Vote, 1, 4)),
        node(1, Jump(5)),
        node(2, Jump(5)),
        node(0, End),
    ]);
    let vote = |b: usize| (b == 2).then_some(1);
    assert!(
        !held_or_not(&g, &vote, true).0,
        "held: per-wave targets with barriers"
    );
    // Positive control: the same without the targets' barriers.
    let mut ok = g.clone();
    ok.nodes[3].barriers = 0;
    ok.nodes[4].barriers = 0;
    assert_eq!(held_or_not(&ok, &vote, true), (true, true));
}

// ---- B7 r8: counted exits (r7b conditions 1-7 and 4b), hand-written machine code ----

/// One item of a hand-written program: a dword, a branch to a label, or a label.
#[derive(Clone, Copy)]
enum Asm {
    W(u32),
    Br(u32, u8),
    At(u8),
}

fn assemble(items: &[Asm]) -> Program {
    let mut at = HashMap::new();
    let mut pos = 0i32;
    for it in items {
        match *it {
            Asm::At(l) => {
                at.insert(l, pos);
            }
            _ => pos += 1,
        }
    }
    let mut words = Vec::new();
    for it in items {
        match *it {
            Asm::W(w) => words.push(w),
            Asm::Br(op, l) => {
                let next = words.len() as i32 + 1;
                words.push(sopp(op, (at[&l] - next) as i16));
            }
            Asm::At(_) => {}
        }
    }
    program(&words)
}

const S_SUB_I32: u32 = 0x03;
const S_ADD_I32: u32 = 0x02;
const S_OR_B64: u32 = 0x11;
const S_ANDN2_B64: u32 = 0x15;
const S_CMP_GE_U32: u32 = 0x09;
const S_CBRANCH_SCC0: u32 = 0x04;
const S_CBRANCH_VCCZ: u32 = 0x06;
const V_CMP_GE_U32: u32 = 0xC6;
const V_CMPX_LT_U32: u32 = 0xD1;
const V_CMPX_EQ_U32: u32 = 0xD2;
const V_CMPX_LE_U32: u32 = 0xD3;
const V_CMPX_GT_U32: u32 = 0xD4;
const V_CMPX_NE_U32: u32 = 0xD5;
const V_CMPX_GE_U32: u32 = 0xD6;
const V_CMPX_GT_I32: u32 = 0x94;
const V_CMPX_GE_I32: u32 = 0x96;

/// The shapes of the counted scan: what is accepted, and each break of a condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scan {
    /// 4b, the sticky scalar mask (the form read in 02384a60's loop; this code is
    /// written by hand): `v_cmpx_<kind> s6, v0`, `s_andn2_b64 s8, s8, exec`,
    /// `s_cbranch_scc0` out, then `exec = saved & M'`.
    Mask(u32),
    /// 4b with `v_cmp_ge_u32 vcc` and `s_andn2_b64 s8, s8, vcc`.
    MaskVcc,
    /// 4b counting down: `s_sub_i32 s6, s6, 1` against `le`.
    MaskDown,
    /// Condition 4, a sticky EXEC: `v_cmp_ge_u32 vcc`, `s_andn2_b64 exec, exec, vcc`, execz.
    Exec,
    /// Condition 4, a scalar compare: `s_cmp_ge_u32 s6, s5`, `s_cbranch_scc1` out.
    Scalar,
    // Refused, each with the condition it breaks:
    /// 1: the counter is fed by the load (`v_readfirstlane_b32 s6, v1` before the step).
    LoadCounter,
    /// 1/3: a step of 2.
    Step2,
    /// 2: the bound v4 is stepped in the loop.
    BoundInLoop,
    /// 4: the sticky EXEC is widened in the loop (`s_or_b64 exec, exec, s12`).
    ExecOr,
    /// 4b (c): EXEC narrowed before the compare.
    NarrowCmp,
    /// 4b (d): M on entry is the wider EXEC from before an `s_and_b64 exec`.
    WideFirst,
    /// 4b (c): the EXEC going round narrower than M'.
    NarrowBack,
    /// 4b (c): the EXEC going round widened (`s_or_b64 exec, exec, s12`).
    MaskExecOr,
    /// 4b (a): an OR into M.
    MaskOr,
    /// 4b (a)/(b): the andn2 not on every way round.
    NotEveryRound,
}

/// A per-wave counted scan over LDS dword 0 with a data-fed early exit, then the write of
/// dword 0 after a barrier (the host's own, see [`host_barrier`]): without r8, B7 refuses it
/// like the spin. Every lane leaves once the counter s6 reaches its thread id v0.
fn counted_scan(s: Scan) -> Program {
    use Asm::*;
    const L: u8 = 0;
    const JOIN: u8 = 1;
    const SKIP: u8 = 2;
    let mut a = vec![
        W(vop1(V_MOV_B32, 2, k(0))),
        W(vop1(V_MOV_B32, 3, k(1))),
        W(sop1(S_MOV_B64, 12, EXEC)),
        W(sop1(S_MOV_B32, 6, k(0))),
    ];
    let bound = if s == Scan::BoundInLoop { 4 } else { 0 };
    if s == Scan::BoundInLoop {
        a.push(W(vop1(V_MOV_B32, 4, v(0))));
    }
    let mask = !matches!(s, Scan::Exec | Scan::ExecOr | Scan::Scalar);
    if s == Scan::WideFirst {
        a.push(W(vopc(V_CMP_GT_U32, k(32), 0)));
        a.push(W(sop2(S_AND_B64, EXEC, EXEC, VCC)));
        a.push(W(sop1(S_MOV_B64, 8, 12)));
    } else if mask {
        a.push(W(sop1(S_MOV_B64, 8, EXEC)));
    }
    a.push(At(L));
    a.extend(ds(DS_READ_B32, 2, 0, 0, 1).map(W));
    if s == Scan::LoadCounter {
        a.push(W(vop1(V_READFIRSTLANE_B32, 6, v(1))));
    }
    a.push(W(match s {
        Scan::Step2 => sop2(S_ADD_I32, 6, 6, k(2)),
        Scan::MaskDown => sop2(S_SUB_I32, 6, 6, k(1)),
        _ => sop2(S_ADD_I32, 6, 6, k(1)),
    }));
    if s == Scan::BoundInLoop {
        a.push(W(vop2(V_ADD_NC_U32, 4, k(1), 4)));
    }
    match s {
        Scan::Scalar => {
            a.push(W(sopc(S_CMP_GE_U32, 6, 5)));
            a.push(Br(S_CBRANCH_SCC1, JOIN));
        }
        Scan::Exec | Scan::ExecOr => {
            a.push(W(vopc(V_CMP_GE_U32, 6, 0)));
            a.push(W(sop2(S_ANDN2_B64, EXEC, EXEC, VCC)));
            a.push(Br(S_CBRANCH_EXECZ, JOIN));
            if s == Scan::ExecOr {
                a.push(W(sop2(S_OR_B64, EXEC, EXEC, 12)));
            }
        }
        _ => {
            a.push(W(sop1(S_MOV_B64, 10, EXEC)));
            if s == Scan::NarrowCmp {
                a.push(W(sop2(S_AND_B64, EXEC, EXEC, 0)));
            }
            if s == Scan::NotEveryRound {
                a.push(W(vopc(V_CMP_NE_U32, k(0), 1)));
                a.push(Br(S_CBRANCH_VCCNZ, SKIP));
            }
            let (cmp, removed) = match s {
                Scan::Mask(op) => (vopc(op, 6, bound), EXEC),
                Scan::MaskVcc => (vopc(V_CMP_GE_U32, 6, bound), VCC),
                Scan::MaskDown => (vopc(V_CMPX_LE_U32, 6, bound), EXEC),
                _ => (vopc(V_CMPX_GE_U32, 6, bound), EXEC),
            };
            a.push(W(cmp));
            a.push(W(sop2(S_ANDN2_B64, 8, 8, removed)));
            a.push(Br(S_CBRANCH_SCC0, JOIN));
            a.push(At(SKIP));
            a.push(W(sop2(S_AND_B64, EXEC, 10, 8)));
            match s {
                Scan::NarrowBack => a.push(W(sop2(S_AND_B64, EXEC, EXEC, 0))),
                Scan::MaskExecOr => a.push(W(sop2(S_OR_B64, EXEC, EXEC, 12))),
                Scan::MaskOr => a.push(W(sop2(S_OR_B64, 8, 8, 0))),
                _ => {}
            }
        }
    }
    a.push(W(vopc(V_CMP_NE_U32, k(0), 1)));
    a.push(Br(S_CBRANCH_VCCZ, L));
    a.push(At(JOIN));
    a.push(W(sop1(S_MOV_B64, EXEC, 12)));
    a.push(W(S_BARRIER));
    a.extend(ds(DS_WRITE_B32, 2, 3, 0, 0).map(W));
    a.push(W(S_ENDPGM));
    assemble(&a)
}

/// The host's barriers: every title `s_barrier` plus one beside it (a fence the title does
/// not have), so B7 sees the barrier after the loop holding the writer.
fn host_barrier(p: &Program) -> impl Fn(usize) -> u32 + '_ {
    |b| title_barriers(p, b) + u32::from(title_barriers(p, b) > 0)
}

#[test]
fn r8_a_counted_scan_waits_for_no_one_in_every_accepted_form() {
    use super::super::wave_interp::run_graph;
    let accepted = [
        Scan::Mask(V_CMPX_GE_U32),
        Scan::Mask(V_CMPX_LE_U32),
        Scan::Mask(V_CMPX_EQ_U32),
        Scan::Mask(V_CMPX_NE_U32),
        Scan::Mask(V_CMPX_GE_I32),
        Scan::MaskVcc,
        Scan::MaskDown,
        Scan::Exec,
        Scan::Scalar,
    ];
    for s in accepted {
        let p = counted_scan(s);
        let host = host_barrier(&p);
        let low = Lowered {
            barriers: &host,
            ..lowered(&p, &|_| None, true)
        };
        let loops = counted_exits(&p, &cs(), &low);
        assert_eq!(loops.len(), 1, "{s:?}: one per-wave loop");
        let form = match s {
            Scan::Exec => Form::StickyExec,
            Scan::Scalar => Form::Scalar,
            _ => Form::StickyMask,
        };
        let step = if s == Scan::MaskDown { -1 } else { 1 };
        let got = loops[0].1.unwrap_or_else(|e| panic!("{s:?}: {e}"));
        assert_eq!((got.form, got.step), (form, step), "{s:?}");
        let proof = check(&p, &cs(), &low).unwrap_or_else(|e| panic!("{s:?}: {e:?}"));
        assert_eq!(proof.per_path, set(&[2]), "{s:?}");
        // B8: the barrier after the scan is met by both waves under every schedule.
        let g = group_graph(&p, &cs(), &low).expect("a graph");
        let runs = run_graph(&g, 2, &SEEDS, 200_000).unwrap_or_else(|e| panic!("{s:?}: {e:?}"));
        assert_eq!(runs.runs, 8 * SEEDS.len(), "{s:?}");
        // Under OutOfProgram r8 does not apply (B1 refuses the barrier after the loop first).
        assert!(
            check(&p, &cs(), &lowered(&p, &|_| None, false)).is_err(),
            "{s:?}"
        );
    }
}

#[test]
fn r8_each_broken_condition_is_refused_as_a_wait_on_a_later_write() {
    use not_counted as why;
    let refused = [
        (Scan::Mask(V_CMPX_GT_U32), why::KIND),
        (Scan::Mask(V_CMPX_LT_U32), why::KIND),
        (Scan::Mask(V_CMPX_GT_I32), why::KIND),
        (Scan::LoadCounter, why::COUNTER),
        (Scan::Step2, why::COUNTER),
        (Scan::BoundInLoop, why::BOUND),
        (Scan::ExecOr, why::BACK_EXEC),
        (Scan::NarrowCmp, why::EXEC),
        (Scan::WideFirst, why::FIRST),
        (Scan::NarrowBack, why::BACK_EXEC),
        (Scan::MaskExecOr, why::BACK_EXEC),
        (Scan::MaskOr, why::STICKY),
        (Scan::NotEveryRound, why::STICKY),
    ];
    for (s, reason) in refused {
        let p = counted_scan(s);
        let host = host_barrier(&p);
        let low = Lowered {
            barriers: &host,
            ..lowered(&p, &|_| None, true)
        };
        let loops = counted_exits(&p, &cs(), &low);
        assert_eq!(loops.len(), 1, "{s:?}: one per-wave loop");
        assert_eq!(loops[0].1, Err(reason), "{s:?}");
        assert!(
            waits_on_later(check(&p, &cs(), &low)),
            "{s:?}: not refused by B7"
        );
    }
}

#[test]
fn r8_a_counted_scan_with_a_barrier_in_it_is_not_exempt() {
    // Condition 5: a group barrier in the loop (here a host fence in its header).
    let p = counted_scan(Scan::Mask(V_CMPX_GE_U32));
    let header = counted_exits(&p, &cs(), &lowered(&p, &|_| None, true))[0].0;
    let host = host_barrier(&p);
    let fenced = |b: usize| host(b) + u32::from(b == header);
    let low = Lowered {
        barriers: &fenced,
        ..lowered(&p, &|_| None, true)
    };
    let loops = counted_exits(&p, &cs(), &low);
    assert_eq!(loops[0].1, Err(not_counted::BARRIER));
    assert!(check(&p, &cs(), &low).is_err());
}

// ---- 3b(i) (condition before 02384a60's group loops): B7 over a vote ----

/// Where the lock of [`lock_program`] is released.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Release {
    /// After the voted loop, at the lock's word (refused).
    AfterAtTheLock,
    /// After the voted loop, at another word (no alias).
    AfterElsewhere,
    /// Before the loop: no store after it.
    Before,
}

/// A lock on LDS dword 0 taken with a compare-store in a voted loop (the latch `vote`d); the
/// loop goes round while a lane's compare-store returned a word other than 0. `release` says
/// where the word 0 is written back.
fn lock_program(release: Release) -> Program {
    let mut w = vec![
        vop1(V_MOV_B32, 2, k(0)),
        vop1(V_MOV_B32, 3, k(1)),
        vop1(V_MOV_B32, 4, k(0)),
        vop1(V_MOV_B32, 8, k(64)),
    ];
    if release == Release::Before {
        w.extend(ds(DS_WRITE_B32, 2, 4, 0, 0));
    }
    w.push(sop1(S_MOV_B64, 12, EXEC));
    w.extend(ds(DS_CMPST_RTN_B32, 2, 4, 3, 5));
    w.extend([
        vopc(V_CMP_NE_U32, k(0), 5),
        sop2(S_AND_B64, EXEC, EXEC, VCC),
        sopp(S_CBRANCH_EXECNZ, -5),
        sop1(S_MOV_B64, EXEC, 12),
    ]);
    match release {
        Release::AfterAtTheLock => w.extend(ds(DS_WRITE_B32, 2, 4, 0, 0)),
        Release::AfterElsewhere => w.extend(ds(DS_WRITE_B32, 8, 4, 0, 0)),
        Release::Before => {}
    }
    w.push(S_ENDPGM);
    program(&w)
}

fn vote_waits_on_later(r: &Result<GroupProof, ShaderError>) -> bool {
    matches!(r, Err(ShaderError::Unsupported { what, .. })
        if *what == Refusal::VoteWaitsOnLater { load: 0, store: 0 }.what())
}

#[test]
fn b3i_a_lock_released_after_a_voted_loop_is_refused() {
    for release in [Release::AfterAtTheLock, Release::AfterElsewhere, Release::Before] {
        let p = lock_program(release);
        let latch = latches(&p)[0];
        let vote = move |b: usize| (b == latch).then_some(2);
        let r = check(&p, &cs(), &lowered(&p, &vote, true));
        if release == Release::AfterAtTheLock {
            assert!(vote_waits_on_later(&r), "{r:?}");
            // Negative control: without 3b(i) the verifier of before proves it. Its CPU side
            // (wave_interp_tests, `a_lock_released_after_a_voted_loop_holds_the_group_to_the_
            // loop_limit`) reaches the group's limit with a turn lost.
            NO_VOTE_B7.set(true);
            let before = check(&p, &cs(), &lowered(&p, &vote, true));
            NO_VOTE_B7.set(false);
            before.expect("the verifier of before");
        } else {
            r.expect("no store after the loop at the lock's word");
        }
        // Per wave (no vote), B7 under ToExit lets it through as before (r5): 3b(i) is for
        // voted loops only.
        check(&p, &cs(), &lowered(&p, &|_| None, true)).expect("per wave, ToExit");
    }
}

#[test]
fn b3i_a_flag_read_by_the_vote_and_set_after_the_loop_is_refused() {
    // The vote reads LDS dword 0 (a ds_read, not an atomic) and goes round while it is 0; the
    // flag is set after the loop. Control: set before the loop, accepted.
    for late in [true, false] {
        let mut w = vec![vop1(V_MOV_B32, 2, k(0)), vop1(V_MOV_B32, 3, k(1))];
        if !late {
            w.extend(ds(DS_WRITE_B32, 2, 3, 0, 0));
        }
        w.push(sop1(S_MOV_B64, 12, EXEC));
        w.extend(ds(DS_READ_B32, 2, 0, 0, 1));
        w.extend([
            vopc(V_CMP_EQ_U32, k(0), 1),
            sop2(S_AND_B64, EXEC, EXEC, VCC),
            sopp(S_CBRANCH_EXECNZ, -5),
            sop1(S_MOV_B64, EXEC, 12),
        ]);
        if late {
            w.extend(ds(DS_WRITE_B32, 2, 3, 0, 0));
        }
        w.push(S_ENDPGM);
        let p = program(&w);
        let latch = latches(&p)[0];
        let vote = move |b: usize| (b == latch).then_some(2);
        let r = check(&p, &cs(), &lowered(&p, &vote, true));
        assert_eq!(vote_waits_on_later(&r), late, "late {late}: {r:?}");
        if !late {
            r.expect("set before");
        }
    }
}

#[test]
fn b3i_lds_ranges_are_exact_for_one_and_two_address_accesses() {
    // The flag of the test above at byte 256, read as base 0 + offset 256 and set after the
    // loop as base 256 + offset 0: the same word. The range of before (every name with a `2`
    // a two-address access) put the read at bytes 0..12 and the store at 256..264: no alias,
    // and the vote's wait went through. Exact: both 256..260, and the vote is refused.
    let at = |[w0, w1]: [u32; 2], off: u32| [w0 | (off & 0xFF) | (off >> 8) << 8, w1];
    let mut w = vec![
        vop1(V_MOV_B32, 2, k(0)),
        vop1(V_MOV_B32, 3, k(1)),
        vop1(V_MOV_B32, 8, 0xFF),
        256,
        sop1(S_MOV_B64, 12, EXEC),
    ];
    w.extend(at(ds(DS_READ_B32, 2, 0, 0, 1), 256));
    w.extend([
        vopc(V_CMP_EQ_U32, k(0), 1),
        sop2(S_AND_B64, EXEC, EXEC, VCC),
        sopp(S_CBRANCH_EXECNZ, -5),
        sop1(S_MOV_B64, EXEC, 12),
    ]);
    w.extend(ds(DS_WRITE_B32, 8, 3, 0, 0));
    w.extend(at(ds(DS_WRITE2ST64_B32, 2, 3, 3, 0), 1 << 8 | 1));
    w.push(S_ENDPGM);
    let p = program(&w);
    let (loads, stores, _) = accesses(&p);
    assert_eq!(loads.iter().map(|a| a.range).collect::<Vec<_>>(), [Some((256, 260))]);
    // (ds_write2st64_b32 with offsets 1 and 1: two dwords at 256 * 1)
    assert_eq!(
        stores.iter().map(|a| a.range).collect::<Vec<_>>(),
        [Some((256, 260)), Some((256, 260))]
    );
    let latch = latches(&p)[0];
    let vote = move |b: usize| (b == latch).then_some(2);
    assert!(vote_waits_on_later(&check(&p, &cs(), &lowered(&p, &vote, true))));
    assert_eq!(ds_element_bytes("ds_read_u8_d16_hi"), Some(1));
    assert_eq!(ds_element_bytes("ds_read2st64_b64"), Some(8));
    assert_eq!(ds_element_bytes("ds_read_b128"), Some(16));
    assert_eq!(ds_element_bytes("ds_swizzle_b32"), Some(4));
    assert_eq!(ds_element_bytes("ds_nop"), None);
}

/// The lock of [`lock_program`] released after an `s_barrier` of the title.
fn lock_past_a_title_barrier() -> Program {
    let mut w = vec![
        vop1(V_MOV_B32, 2, k(0)),
        vop1(V_MOV_B32, 3, k(1)),
        vop1(V_MOV_B32, 4, k(0)),
        sop1(S_MOV_B64, 12, EXEC),
    ];
    w.extend(ds(DS_CMPST_RTN_B32, 2, 4, 3, 5));
    w.extend([
        vopc(V_CMP_NE_U32, k(0), 5),
        sop2(S_AND_B64, EXEC, EXEC, VCC),
        sopp(S_CBRANCH_EXECNZ, -5),
        sop1(S_MOV_B64, EXEC, 12),
        S_BARRIER,
    ]);
    w.extend(ds(DS_WRITE_B32, 2, 4, 0, 0));
    w.push(S_ENDPGM);
    program(&w)
}

#[test]
fn b3i_a_release_past_a_title_barrier_is_the_consoles_wait_too() {
    // B7 r6 on the vote: the lock released after an `s_barrier` of the title. A wave that left
    // the loop waits at that barrier for the spinning wave on the console too, so the title
    // cannot need the release to leave the loop: accepted.
    let p = lock_past_a_title_barrier();
    let latch = latches(&p)[0];
    let vote = move |b: usize| (b == latch).then_some(2);
    check(&p, &cs(), &lowered(&p, &vote, true)).expect("past a title barrier");
    // Negative control: the same release with only a host barrier before it (a fence the
    // lowering adds where the title has none): the console does not wait there, refused.
    let lock = lock_program(Release::AfterAtTheLock);
    let after = lock.blocks.len() - 1;
    let fence = |b: usize| title_barriers(&lock, b) + u32::from(b == after);
    let latch = latches(&lock)[0];
    let vote = move |b: usize| (b == latch).then_some(2);
    let low = Lowered {
        barriers: &fence,
        ..lowered(&lock, &vote, true)
    };
    assert!(vote_waits_on_later(&check(&lock, &cs(), &low)));
}

#[test]
fn b3i_r1_a_release_past_a_title_barrier_is_refused_out_of_the_program() {
    // condition on (b): ToExit only. Under OutOfProgram every barrier still blocks, so
    // the release past the title's barrier is a store after the loop like any other: refused.
    // Control: the same program and vote under ToExit is accepted (the test above), so the
    // refusal comes from the limit mode alone.
    let p = lock_past_a_title_barrier();
    let latch = latches(&p)[0];
    let vote = move |b: usize| (b == latch).then_some(2);
    let r = check(&p, &cs(), &lowered(&p, &vote, false));
    assert!(vote_waits_on_later(&r), "{r:?}");
    check(&p, &cs(), &lowered(&p, &vote, true)).expect("the same under ToExit");
}

#[test]
fn b3i_r1_a_title_barrier_with_a_host_fence_beside_it_does_not_count() {
    // literal rule for r1: a console barrier is a block whose emitted barriers are the
    // title's alone (`host_added_barriers` 0). The block of the title's `s_barrier` with one host
    // fence more: not a console barrier, so the release after it is refused. Control: the title's
    // barriers alone, accepted (the test above).
    let p = lock_past_a_title_barrier();
    let at = (0..p.blocks.len())
        .find(|&b| title_barriers(&p, b) > 0)
        .expect("the title's barrier");
    let fenced = |b: usize| title_barriers(&p, b) + u32::from(b == at);
    let latch = latches(&p)[0];
    let vote = move |b: usize| (b == latch).then_some(2);
    let low = Lowered {
        barriers: &fenced,
        ..lowered(&p, &vote, true)
    };
    let r = check(&p, &cs(), &low);
    assert!(vote_waits_on_later(&r), "{r:?}");
}
