// SPDX-License-Identifier: GPL-3.0-or-later
//! Fixtures of the wave-schedule interpreter, written by hand: divergent early
//! ends, nested loops with barriers, a compare-store retry loop, several exits, LDS across a
//! barrier, a spin on a later write, a vote's slot, and `LOOP_LIMIT`. Each has its expected
//! result and a negative control that fails by result, never by hanging. Where the fixture
//! is in B1's domain, the verifier's verdict on its graph is checked against the run.

use super::*;
use crate::emit::verify_groups::verify;

use Op::*;

fn block(ops: Vec<Op>, term: Term) -> Block {
    Block { ops, term }
}

fn branch(kind: Cond, test: Test, taken: usize, not_taken: usize) -> Term {
    Term::Branch {
        kind,
        test,
        taken,
        not_taken,
        loop_id: 0,
    }
}

fn vote(test: usize, taken: usize, not_taken: usize, loop_id: usize) -> Term {
    Term::Branch {
        kind: Cond::Vote,
        test: Test::S(test),
        taken,
        not_taken,
        loop_id,
    }
}

const STEPS: u64 = 200_000;

/// Wave 0 (threads below 64) writes its lane's LDS dword and goes on; wave 1 ends at once.
/// Then a barrier, and every thread that runs stores the dword of its lane. With `kind`
/// Wave, wave 1 really ends and wave 0 waits at the barrier forever; with Predicated, wave
/// 1 walks the other side with its predicate off and meets the barrier.
fn early_end(kind: Cond) -> Prog {
    Prog {
        blocks: vec![
            block(
                vec![VThread(0), VLtK(1, 0, 64), SAny(0, 1), VMulK(2, 0, 4)],
                branch(kind, Test::S(0), 1, 2),
            ),
            block(
                vec![VAddK(3, 0, 1), LdsWrite { addr: 2, data: 3 }],
                Term::Jump(3),
            ),
            block(vec![], Term::End),
            block(
                vec![
                    Barrier,
                    VAndK(4, 0, 63),
                    VMulK(4, 4, 4),
                    LdsRead { dst: 5, addr: 4 },
                    Store { index: 0, data: 5 },
                ],
                Term::End,
            ),
        ],
        lds_words: 64,
        out_words: 128,
        vote_barriers: 2,
        wave_stop: LimitStop::ToExit,
        check_decisions: true,
    }
}

#[test]
fn a_divergent_early_end_deadlocks_and_its_predicated_form_matches_the_console() {
    let bad = early_end(Cond::Wave);
    assert!(verify(&bad.graph()).is_err());
    let (_, f) = run_all(&bad, 2, STEPS, None).expect_err("wave 0 waits for the ended wave");
    assert!(matches!(f, Failure::Deadlock { .. }), "{f:?}");
    let good = early_end(Cond::Predicated);
    let proof = verify(&good.graph()).expect("predicated");
    let o = same_under_every_schedule(&good, 2, None);
    // The console: wave 1 ends, wave 0 passes the barrier alone and stores t + 1.
    let expected: Vec<u32> = (0..128).map(|t| if t < 64 { t + 1 } else { 0 }).collect();
    assert_eq!(o.out, expected);
    assert_eq!(o.barriers, vec![1, 1]);
    assert_eq!(proof.per_path.iter().copied().collect::<Vec<_>>(), vec![1]);
}

/// Three rounds of an outer group-uniform loop; in round r, wave w goes (w + 1)(r + 1)
/// times round an inner loop (`inner`: a vote, or per wave), a barrier in each body. Lane 0
/// of each wave adds 1 to LDS dword 0 in every inner iteration it runs.
fn nested(inner: Cond) -> Prog {
    let inner_term = match inner {
        Cond::Vote => vote(6, 2, 3, 1),
        k => branch(k, Test::S(6), 2, 3),
    };
    Prog {
        blocks: vec![
            block(
                vec![
                    SWave(0),
                    SConst(1, 0),
                    VLane(0),
                    VEqK(7, 0, 0),
                    VConst(5, 0),
                    VConst(6, 1),
                    VThread(8),
                ],
                Term::Jump(1),
            ),
            block(
                vec![
                    Barrier,
                    SConst(2, 0),
                    SAddK(4, 1, 1),
                    SAddK(5, 0, 1),
                    SMul(3, 4, 5),
                ],
                Term::Jump(2),
            ),
            block(
                vec![
                    Barrier,
                    ExecPush(7),
                    LdsAdd {
                        addr: 5,
                        data: 6,
                        dst: None,
                    },
                    ExecPop,
                    SAddK(2, 2, 1),
                    SLt(6, 2, 3),
                ],
                inner_term,
            ),
            block(
                vec![SAddK(1, 1, 1), SLtK(7, 1, 3)],
                branch(Cond::Uniform, Test::S(7), 1, 4),
            ),
            block(
                vec![
                    Barrier,
                    LdsRead { dst: 9, addr: 5 },
                    Store { index: 8, data: 9 },
                ],
                Term::End,
            ),
        ],
        lds_words: 4,
        out_words: 256,
        vote_barriers: 2,
        wave_stop: LimitStop::ToExit,
        check_decisions: true,
    }
}

#[test]
fn nested_loops_with_barriers_need_a_vote_on_the_inner_latch() {
    let good = nested(Cond::Vote);
    verify(&good.graph()).expect("voted inner loop");
    let o = same_under_every_schedule(&good, 2, None);
    // sum over rounds and waves of (w + 1)(r + 1) = 3 * 6
    assert_eq!(o.lds[0], 18);
    assert!(o.out[..128].iter().all(|&x| x == 18));
    // Per round: the outer barrier, then the longest wave's 2(r + 1) inner rounds of a
    // barrier and a two-barrier vote; and the last barrier.
    let per_wave = (0..3).map(|r| 1 + 2 * (r + 1) * 3).sum::<u32>() + 1;
    assert_eq!(o.barriers, vec![per_wave; 2]);
    assert!(!o.limit_hit);
    // Negative control: the inner latch decided per wave.
    let bad = nested(Cond::Wave);
    assert!(verify(&bad.graph()).is_err());
    let (_, f) = run_all(&bad, 2, STEPS, None).expect_err("waves apart");
    assert!(matches!(f, Failure::DifferentBarriers { .. }), "{f:?}");
}

#[test]
fn a_low_loop_limit_on_the_vote_leaves_together_and_is_reported() {
    // B4: the group-uniform back edge is cut at the limit, every wave together, and
    // the cut is visible.
    let o = same_under_every_schedule(&nested(Cond::Vote), 2, Some(2));
    assert!(o.limit_hit);
    assert_eq!(o.barriers[0], o.barriers[1]);
    assert!(o.lds[0] < 18, "the cut loses iterations: {}", o.lds[0]);
    // Three waves, for a group of 192.
    let three = same_under_every_schedule(&nested(Cond::Vote), 3, None);
    assert_eq!(three.lds[0], 6 * 6);
}

/// Each lane adds 1 to LDS dword 0 in a compare-store retry loop and stores the value it
/// replaced (its ticket). With `retry_with_result`, a lane that lost compares against what
/// the compare-store returned in the next round; without, against its first load.
fn cas(retry_with_result: bool) -> Prog {
    let mut body = vec![
        VAddK(4, 3, 1),
        LdsCmpst {
            dst: 5,
            addr: 2,
            cmp: 3,
            new: 4,
        },
        VNe(6, 5, 3),
        VEq(7, 5, 3),
        ExecPush(7),
        Store { index: 8, data: 3 },
        ExecPop,
    ];
    if retry_with_result {
        body.push(VMov(3, 5));
    }
    body.push(ExecKeep(6));
    Prog {
        blocks: vec![
            block(
                vec![VConst(2, 0), LdsRead { dst: 3, addr: 2 }, VThread(8)],
                Term::Jump(1),
            ),
            block(body, branch(Cond::Wave, Test::ExecAny, 1, 2)),
            block(vec![], Term::End),
        ],
        lds_words: 1,
        out_words: 256,
        vote_barriers: 2,
        wave_stop: LimitStop::ToExit,
        check_decisions: true,
    }
}

#[test]
fn a_compare_store_retry_loop_hands_out_every_ticket_once_under_every_schedule() {
    for waves in [1, 2, 4] {
        let all = run_all(&cas(true), waves, STEPS, None).unwrap_or_else(|e| panic!("{e:?}"));
        for o in &all {
            let n = 64 * waves as u32;
            assert_eq!(o.lds[0], n);
            let mut tickets = o.out[..n as usize].to_vec();
            tickets.sort_unstable();
            assert_eq!(tickets, (0..n).collect::<Vec<_>>(), "{waves} waves");
            // A single wave in lockstep has a winner in every round.
            if waves == 1 {
                assert_eq!(o.cas_rounds_without_win, 0);
                assert_eq!(o.cas_rounds, 64);
            }
        }
    }
}

#[test]
fn a_retry_loop_with_a_stale_compare_value_is_caught_without_hanging() {
    for waves in [1, 2] {
        let (_, f) = run_all(&cas(false), waves, STEPS, None).expect_err("no progress");
        assert!(
            matches!(f, Failure::CasNoProgress { .. } | Failure::StepLimit { .. }),
            "{f:?}"
        );
        assert!(
            matches!(f, Failure::CasNoProgress { .. }),
            "caught by result: {f:?}"
        );
    }
}

/// A loop with two exits whose targets hold barriers (B6). Wave 0 asks to break
/// after its first round; wave 1 goes round twice and leaves by the latch. With `routed`,
/// both exits are votes to one router, a predicated branch on the wave's exit (s9 = w + 1)
/// to the two targets; without, each wave goes by its own branch to its own target.
fn two_exits(routed: bool) -> Prog {
    let (brk, latch) = if routed {
        (vote(5, 2, 3, 1), vote(6, 1, 3, 1))
    } else {
        (
            branch(Cond::Wave, Test::S(5), 2, 4),
            branch(Cond::Wave, Test::S(6), 1, 5),
        )
    };
    Prog {
        blocks: vec![
            block(
                vec![SWave(0), SConst(1, 0), SAddK(9, 0, 1), VThread(0)],
                Term::Jump(1),
            ),
            block(
                vec![Barrier, SAddK(1, 1, 1), SEqK(3, 0, 0), SNot(5, 3)],
                brk,
            ),
            block(vec![SLtK(6, 1, 2)], latch),
            block(
                vec![SEqK(7, 9, 1)],
                branch(Cond::Predicated, Test::S(7), 4, 5),
            ),
            block(
                vec![Barrier, VAddK(1, 0, 100), Store { index: 0, data: 1 }],
                Term::Jump(6),
            ),
            block(
                vec![Barrier, VAddK(1, 0, 200), Store { index: 0, data: 1 }],
                Term::Jump(6),
            ),
            block(vec![], Term::End),
        ],
        lds_words: 1,
        out_words: 128,
        vote_barriers: 2,
        wave_stop: LimitStop::ToExit,
        check_decisions: true,
    }
}

#[test]
fn several_exits_reach_their_own_targets_through_a_predicated_router() {
    let good = two_exits(true);
    verify(&good.graph()).expect("routed");
    let o = same_under_every_schedule(&good, 2, None);
    let expected: Vec<u32> = (0..128)
        .map(|t| if t < 64 { 100 + t } else { 200 + t })
        .collect();
    assert_eq!(o.out, expected);
    // Two rounds of the body barrier and both votes, then both targets' barriers.
    assert_eq!(o.barriers, vec![2 * (1 + 2 + 2) + 2; 2]);
    let bad = two_exits(false);
    assert!(verify(&bad.graph()).is_err());
    let (_, f) = run_all(&bad, 2, STEPS, None).expect_err("waves at different barriers");
    assert!(matches!(f, Failure::DifferentBarriers { .. }), "{f:?}");
}

/// Wave 0 writes LDS dword t (t + 1); then, with `barrier`, the group meets; then every
/// thread reads the dword of t mod 64. Without the barrier wave 1 can read before wave 0
/// writes.
fn lds_sync(barrier: bool) -> Prog {
    let mut ops = vec![
        VThread(0),
        VLtK(1, 0, 64),
        ExecPush(1),
        VMulK(2, 0, 4),
        VAddK(3, 0, 1),
        LdsWrite { addr: 2, data: 3 },
        ExecPop,
    ];
    if barrier {
        ops.push(Barrier);
    }
    ops.extend([
        VAndK(4, 0, 63),
        VMulK(4, 4, 4),
        LdsRead { dst: 5, addr: 4 },
        Store { index: 0, data: 5 },
    ]);
    Prog {
        blocks: vec![block(ops, Term::End)],
        lds_words: 64,
        out_words: 128,
        vote_barriers: 2,
        wave_stop: LimitStop::ToExit,
        check_decisions: true,
    }
}

#[test]
fn lds_written_before_a_barrier_is_read_by_the_other_wave_after_it() {
    let o = same_under_every_schedule(&lds_sync(true), 2, None);
    assert_eq!(o.out, (0..128).map(|t| (t & 63) + 1).collect::<Vec<_>>());
    // Negative control, by result: wave 1 first reads zeros.
    let o = run(&lds_sync(false), 2, Schedule::First(1), STEPS, None).expect("runs");
    assert_eq!(o.out[64..], [0; 64]);
}

/// Wave 0 spins until LDS dword 0 is not 0; wave 1 skips the spin. Then a barrier, and with
/// `late` the write of dword 0 after it, otherwise before the spin.
fn spin(late: bool) -> Prog {
    let mut first = vec![VConst(2, 0), VConst(3, 1)];
    if !late {
        first.push(LdsWrite { addr: 2, data: 3 });
    }
    first.extend([SWave(0), SEqK(1, 0, 0)]);
    let mut last = vec![Barrier];
    if late {
        last.push(LdsWrite { addr: 2, data: 3 });
    }
    Prog {
        blocks: vec![
            block(first, branch(Cond::Wave, Test::S(1), 1, 2)),
            block(
                vec![LdsRead { dst: 4, addr: 2 }, SReadFirst(2, 4), SEqK(3, 2, 0)],
                branch(Cond::Wave, Test::S(3), 1, 2),
            ),
            block(last, Term::End),
        ],
        lds_words: 1,
        out_words: 1,
        vote_barriers: 2,
        wave_stop: LimitStop::ToExit,
        check_decisions: true,
    }
}

#[test]
fn a_spin_on_a_word_written_after_a_barrier_ends_at_the_step_limit_not_in_a_hang() {
    // B7: the static check refuses it (verify_groups' spin test); here the run
    // shows why.
    for s in schedules() {
        let f = run(&spin(true), 2, s, STEPS, None).expect_err("spins");
        assert!(matches!(f, Failure::StepLimit { .. }), "{s:?}: {f:?}");
    }
    let o = same_under_every_schedule(&spin(false), 2, None);
    assert_eq!(o.lds[0], 1);
}

/// A group vote written out in LDS (B2): lane 0 of each wave clears the slot, a
/// barrier, lane 0 adds its wave's "again", a barrier, and every wave reads the slot. Wave w
/// wants 2(w + 1) rounds. With `alternate`, the slot alternates by round parity; with one
/// slot, a fast wave's clear for the next round can overtake a slow wave's read.
fn vote_slot(alternate: bool) -> Prog {
    let mut body = vec![SAddK(2, 2, 1), SLt(6, 2, 3)];
    if alternate {
        body.extend([
            SAndK(9, 2, 1),
            SAddK(9, 9, 1),
            VFromS(10, 9),
            VMulK(10, 10, 4),
        ]);
    } else {
        body.push(VConst(10, 4));
    }
    body.extend([
        ExecPush(7),
        LdsWrite { addr: 10, data: 11 },
        ExecPop,
        Barrier,
        VFromS(12, 6),
        ExecPush(7),
        LdsAdd {
            addr: 10,
            data: 12,
            dst: None,
        },
        ExecPop,
        Barrier,
        LdsRead { dst: 13, addr: 10 },
        SReadFirst(13, 13),
    ]);
    Prog {
        blocks: vec![
            block(
                vec![
                    SWave(0),
                    SConst(2, 0),
                    SAddK(4, 0, 1),
                    SAdd(3, 4, 4),
                    VLane(0),
                    VEqK(7, 0, 0),
                    VConst(11, 0),
                    VThread(8),
                ],
                Term::Jump(1),
            ),
            block(body, branch(Cond::Uniform, Test::S(13), 1, 2)),
            block(
                vec![Barrier, VFromS(14, 2), Store { index: 8, data: 14 }],
                Term::End,
            ),
        ],
        lds_words: 4,
        out_words: 128,
        vote_barriers: 2,
        wave_stop: LimitStop::ToExit,
        check_decisions: true,
    }
}

#[test]
fn a_vote_slot_needs_two_slots_or_a_third_barrier() {
    let o = same_under_every_schedule(&vote_slot(true), 2, None);
    // The group goes round as long as wave 1 wants: 4 rounds for both.
    assert!(o.out.iter().all(|&r| r == 4), "{:?}", &o.out[..4]);
    // Negative control: one slot. Wave 0 first clears the slot of the next round before
    // wave 1 reads this one, and wave 1 leaves while wave 0 goes round.
    let (_, f) = run_all(&vote_slot(false), 2, STEPS, None).expect_err("the slot race");
    assert!(
        matches!(
            f,
            Failure::DifferentBarriers { .. } | Failure::NotUniform { .. }
        ),
        "{f:?}"
    );
}

#[test]
fn the_verifier_and_the_interpreter_agree_on_the_group_fixtures() {
    // Each of B1's fixtures: the verifier accepts its graph exactly when every schedule
    // runs it to the end with equal barrier counts.
    for (name, prog, waves) in [
        ("early end per wave", early_end(Cond::Wave), 2),
        ("early end predicated", early_end(Cond::Predicated), 2),
        ("nested voted", nested(Cond::Vote), 2),
        ("nested per wave", nested(Cond::Wave), 2),
        ("nested voted, 4 waves", nested(Cond::Vote), 4),
        ("two exits routed", two_exits(true), 2),
        ("two exits per wave", two_exits(false), 2),
    ] {
        let proved = verify(&prog.graph()).is_ok();
        let ran = run_all(&prog, waves, STEPS, None).is_ok();
        assert_eq!(proved, ran, "{name}");
    }
}

/// A random structured group graph: barriers, ifs, do-while loops and early ends, each
/// branch of a kind drawn from what a lowering of one host wave per console wave has (no vote outside a latch, no
/// predicated latch).
fn random_graph(seed: u64) -> Graph {
    struct R(u64);
    impl R {
        fn next(&mut self, n: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) % n
        }
    }
    fn frag(r: &mut R, depth: u32, nodes: &mut Vec<Node>, cont: usize) -> usize {
        let push = |nodes: &mut Vec<Node>, barriers, succ| {
            nodes.push(Node { barriers, succ });
            nodes.len() - 1
        };
        let pick = if depth == 0 { r.next(2) } else { r.next(7) };
        match pick {
            0 => push(nodes, 1, Succ::Jump(cont)),
            1 => push(nodes, 0, Succ::Jump(cont)),
            2 => {
                let second = frag(r, depth - 1, nodes, cont);
                frag(r, depth - 1, nodes, second)
            }
            3 => {
                let cond = [Cond::Uniform, Cond::Wave, Cond::Predicated][r.next(3) as usize];
                let t = frag(r, depth - 1, nodes, cont);
                let f = if r.next(2) == 0 {
                    cont
                } else {
                    frag(r, depth - 1, nodes, cont)
                };
                push(
                    nodes,
                    0,
                    Succ::Branch {
                        cond,
                        taken: t,
                        not_taken: f,
                    },
                )
            }
            4 => {
                let cond = [Cond::Uniform, Cond::Wave, Cond::Vote][r.next(3) as usize];
                let h = push(nodes, 0, Succ::End);
                let latch = push(
                    nodes,
                    u32::from(cond == Cond::Vote) * 2,
                    Succ::Branch {
                        cond,
                        taken: h,
                        not_taken: cont,
                    },
                );
                let body = frag(r, depth - 1, nodes, latch);
                nodes[h].succ = Succ::Jump(body);
                h
            }
            6 => {
                // A loop left from inside, round by an unconditional back edge.
                let cond = [Cond::Uniform, Cond::Wave, Cond::Vote][r.next(3) as usize];
                let h = push(nodes, 0, Succ::End);
                let round = push(nodes, 0, Succ::Jump(h));
                let test = push(
                    nodes,
                    u32::from(cond == Cond::Vote) * 2,
                    Succ::Branch {
                        cond,
                        taken: round,
                        not_taken: cont,
                    },
                );
                let body = frag(r, depth - 1, nodes, test);
                nodes[h].succ = Succ::Jump(body);
                h
            }
            _ => {
                let cond = [Cond::Uniform, Cond::Wave, Cond::Predicated][r.next(3) as usize];
                let end = push(nodes, 0, Succ::End);
                push(
                    nodes,
                    0,
                    Succ::Branch {
                        cond,
                        taken: end,
                        not_taken: cont,
                    },
                )
            }
        }
    }
    let mut r = R(seed);
    let mut nodes = vec![Node {
        barriers: 0,
        succ: Succ::End,
    }];
    let end = nodes.len();
    nodes.push(Node {
        barriers: 0,
        succ: Succ::End,
    });
    let entry = frag(&mut r, 4, &mut nodes, end);
    nodes[0].succ = Succ::Jump(entry);
    Graph { nodes }
}

#[test]
fn every_random_graph_the_verifier_proves_runs_clean_under_every_schedule() {
    // Soundness of B1 against B8: a graph the verifier accepts never deadlocks, never meets
    // at different sites and never ends with unequal counts, for 2 and 3 waves, 8
    // schedules and 3 seeds of the branch oracles. Refused graphs are counted, and how many
    // of them the runs catch.
    let (mut proved, mut refused, mut caught) = (0, 0, 0);
    use crate::emit::verify_groups::{LimitStop, with_limit_stops};
    let modes = [None, Some(LimitStop::OutOfProgram), Some(LimitStop::ToExit)];
    for (seed, mode) in (0..400u64).flat_map(|s| modes.map(|m| (s, m))) {
        let plain = random_graph(seed);
        let g = match mode {
            None => plain,
            Some(m) => match with_limit_stops(&plain, m) {
                Ok((g, _)) => g,
                Err(_) => {
                    refused += 1;
                    continue;
                }
            },
        };
        let ok = verify(&g).is_ok();
        let mut failed = None;
        for waves in [2, 3] {
            if let Err(e) = run_graph(&g, waves, &[seed, seed ^ 0xa5a5, !seed], STEPS) {
                failed = Some(e);
                break;
            }
        }
        if ok {
            proved += 1;
            assert!(
                failed.is_none(),
                "graph {seed}: proved, but {failed:?}\n{g:?}"
            );
        } else {
            refused += 1;
            caught += usize::from(failed.is_some());
        }
    }
    eprintln!("random graphs: {proved} proved, {refused} refused, {caught} of them caught");
    assert!(
        proved > 50 && refused > 50,
        "{proved} proved, {refused} refused"
    );
    assert!(caught > 0);
}

/// Wave w goes 3(w + 1) times round a loop decided per wave (lane 0 adds 1 to LDS dword w
/// each round), then a barrier, then every thread stores both dwords.
fn limited_lane_loop(stop: LimitStop) -> Prog {
    Prog {
        blocks: vec![
            block(
                vec![
                    SWave(0),
                    SAddK(1, 0, 1),
                    SConst(2, 3),
                    SMul(3, 1, 2),
                    SConst(4, 0),
                    VLane(0),
                    VEqK(7, 0, 0),
                    VFromS(5, 0),
                    VMulK(5, 5, 4),
                    VConst(6, 1),
                    VThread(8),
                    VAddK(14, 8, 256),
                ],
                Term::Jump(1),
            ),
            block(
                vec![
                    ExecPush(7),
                    LdsAdd {
                        addr: 5,
                        data: 6,
                        dst: None,
                    },
                    ExecPop,
                    SAddK(4, 4, 1),
                    SLt(9, 4, 3),
                ],
                Term::Branch {
                    kind: Cond::Wave,
                    test: Test::S(9),
                    taken: 1,
                    not_taken: 2,
                    loop_id: 1,
                },
            ),
            block(
                vec![
                    Barrier,
                    VConst(10, 0),
                    LdsRead { dst: 11, addr: 10 },
                    VConst(12, 4),
                    LdsRead { dst: 13, addr: 12 },
                    Store { index: 8, data: 11 },
                    Store {
                        index: 14,
                        data: 13,
                    },
                ],
                Term::End,
            ),
        ],
        lds_words: 2,
        out_words: 512,
        vote_barriers: 2,
        wave_stop: stop,
        check_decisions: true,
    }
}

#[test]
fn a_wave_stopped_at_the_loop_limit_walks_on_frozen_and_meets_the_barrier() {
    // Without the limit: 3 and 6 rounds.
    let o = same_under_every_schedule(&limited_lane_loop(LimitStop::ToExit), 2, None);
    assert!(!o.limit_hit);
    assert_eq!((o.out[0], o.out[256], o.out[64], o.out[320]), (3, 6, 3, 6));
    // The limit at 2 rounds in a row: wave 1 stops after its third pass, leaves frozen by the
    // loop's exit, meets the barrier, and stores nothing (its predicate is off); the cut is
    // reported.
    let o = same_under_every_schedule(&limited_lane_loop(LimitStop::ToExit), 2, Some(2));
    assert!(o.limit_hit);
    assert_eq!(o.barriers, vec![1, 1]);
    assert_eq!(o.lds, vec![3, 3]);
    assert_eq!((o.out[0], o.out[256], o.out[64], o.out[320]), (3, 3, 0, 0));
    // Negative control: the stopped wave leaves the program, and wave 0 waits at the barrier.
    let (_, f) = run_all(
        &limited_lane_loop(LimitStop::OutOfProgram),
        2,
        STEPS,
        Some(2),
    )
    .expect_err("deadlock");
    assert!(matches!(f, Failure::Deadlock { .. }), "{f:?}");
}

/// Every wave spins in a loop decided per wave until LDS dword 0 is not 0, which is written
/// only after the loop (mutual spin, B7 r5): a deadlock on the console too.
fn mutual_spin(stop: LimitStop) -> Prog {
    Prog {
        blocks: vec![
            block(vec![VConst(2, 0), VConst(3, 1)], Term::Jump(1)),
            block(
                vec![LdsRead { dst: 4, addr: 2 }, SReadFirst(5, 4), SEqK(6, 5, 0)],
                Term::Branch {
                    kind: Cond::Wave,
                    test: Test::S(6),
                    taken: 1,
                    not_taken: 2,
                    loop_id: 1,
                },
            ),
            block(vec![LdsWrite { addr: 2, data: 3 }], Term::End),
        ],
        lds_words: 1,
        out_words: 1,
        vote_barriers: 2,
        wave_stop: stop,
        check_decisions: true,
    }
}

#[test]
fn a_mutual_spin_ends_at_the_step_limit_or_frozen_at_the_loop_limit() {
    for s in schedules() {
        let f = run(&mutual_spin(LimitStop::ToExit), 2, s, STEPS, None).expect_err("spins");
        assert!(matches!(f, Failure::StepLimit { .. }), "{s:?}: {f:?}");
    }
    // With the limit, every wave leaves frozen; the flag reports it, and nothing is written.
    let o = same_under_every_schedule(&mutual_spin(LimitStop::ToExit), 2, Some(4));
    assert!(o.limit_hit);
    assert_eq!(o.lds, vec![0]);
}

// ---- 3b(i) : a voted loop waiting on a word written only after it ----

/// Lane 0 of each wave takes a test-and-test-and-set lock on LDS dword 0 (read; where free,
/// a compare-store of 1), going round until it has it. After the loop, the holder counts its
/// turn in dword 1 and releases the lock; then every thread stores 1. `kind` is the latch's:
/// Wave (the console: each wave leaves on its own) or Vote (a group loop of one host wave per console wave).
fn lock_released_after_the_loop(kind: Cond) -> Prog {
    let latch = Term::Branch {
        kind,
        test: Test::S(0),
        taken: 1,
        not_taken: 2,
        loop_id: 1,
    };
    Prog {
        blocks: vec![
            block(
                vec![
                    VThread(0),
                    VAndK(1, 0, 63),
                    VEqK(1, 1, 0),
                    VConst(2, 0),
                    VConst(3, 1),
                    VConst(4, 0),
                    VConst(11, 4),
                    ExecPush(1),
                ],
                Term::Jump(1),
            ),
            block(
                vec![
                    VConst(8, 0),
                    LdsRead { dst: 5, addr: 2 },
                    VEqK(6, 5, 0),
                    ExecPush(6),
                    LdsCmpst {
                        dst: 7,
                        addr: 2,
                        cmp: 4,
                        new: 3,
                    },
                    VEqK(8, 7, 0),
                    ExecPop,
                    VEqK(9, 8, 0),
                    SAny(0, 9),
                ],
                latch,
            ),
            block(
                vec![
                    ExecPush(8),
                    LdsAdd {
                        addr: 11,
                        data: 3,
                        dst: None,
                    },
                    LdsWrite { addr: 2, data: 4 },
                    ExecPop,
                    ExecPop,
                    Store { index: 0, data: 3 },
                ],
                Term::End,
            ),
        ],
        lds_words: 2,
        out_words: 128,
        vote_barriers: 2,
        wave_stop: LimitStop::ToExit,
        check_decisions: true,
    }
}

#[test]
fn a_lock_released_after_a_voted_loop_holds_the_group_to_the_loop_limit() {
    // The console (each wave leaves on its own): both waves take the lock in turn, under
    // every schedule, with no limit hit.
    let console =
        same_under_every_schedule(&lock_released_after_the_loop(Cond::Wave), 2, Some(4096));
    assert!(!console.limit_hit);
    assert_eq!(console.lds, vec![0, 2]);
    assert!(console.out.iter().all(|&o| o == 1));
    // The control (the voted form the verifier's 3b(i) refuses): the wave that took the lock
    // is held frozen by the vote and never releases it; the other goes round to the group's
    // limit (LIMIT_GROUP in the lowering) and leaves without its turn. Fails by result under
    // every schedule, never by hanging.
    let voted = lock_released_after_the_loop(Cond::Vote);
    let all = run_all(&voted, 2, 1 << 20, Some(64)).unwrap_or_else(|e| panic!("{e:?}"));
    for o in &all {
        assert!(o.limit_hit);
        assert_eq!(o.lds, vec![0, 1], "one turn lost");
    }
    // Without a limit it does not end: the step limit stops it.
    assert!(matches!(
        run(&voted, 2, Schedule::RoundRobin, 100_000, None),
        Err(Failure::StepLimit { .. })
    ));
}
