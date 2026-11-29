// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of the report-only wave64 checker.
//! Every fixture is hand-written GFX10 machine code; no title code. Each negative case has a
//! control that must pass by result, and the mutation probe (a checker that passes everything)
//! must be caught by the suite.

use std::collections::{HashMap, HashSet};

use super::{Form, MUTANT_ALWAYS_PASS, Run, TEST_ON, Verdict, verdict};
use crate::emit::verify_groups::{self, Graph, LimitStop, Lowered, title_barriers};
use crate::emit::{lower, wave_interp};
use crate::ir::{self, Exit, Program};
use crate::native::{ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource};
use crate::structure;

// ---- hand-written machine code (the encodings of our verify_groups_tests) ----

const S_ENDPGM: u32 = 0xBF81_0000;
const S_BARRIER: u32 = 0xBF8A_0000;
const VCC: u32 = 106;
const EXEC: u32 = 126;
const fn k(n: u32) -> u32 {
    128 + n
}
const fn sop1(op: u32, sdst: u32, src0: u32) -> u32 {
    0xBE80_0000 | sdst << 16 | op << 8 | src0
}
const fn sopp(op: u32, imm: i16) -> u32 {
    0xBF80_0000 | op << 16 | imm as u16 as u32
}
const fn vop1(op: u32, vdst: u32, src0: u32) -> u32 {
    0x7E00_0000 | vdst << 17 | op << 9 | src0
}
const fn vopc(op: u32, src0: u32, vsrc1: u32) -> u32 {
    0x7C00_0000 | op << 17 | vsrc1 << 9 | src0
}
const fn ds(op: u32, addr: u32, data0: u32, data1: u32, vdst: u32) -> [u32; 2] {
    [0xD800_0000 | op << 18, vdst << 24 | data1 << 16 | data0 << 8 | addr]
}
const S_MOV_B64: u32 = 0x04;
const S_AND_SAVEEXEC_B64: u32 = 0x24;
const S_CBRANCH_VCCNZ: u32 = 0x07;
const S_CBRANCH_EXECZ: u32 = 0x08;
const V_MOV_B32: u32 = 0x01;
const V_CMP_EQ_U32: u32 = 0xC2;
const V_CMP_GT_U32: u32 = 0xC4;
const DS_WRITE_B32: u32 = 13;
const DS_READ_B32: u32 = 54;

fn program(words: &[u32]) -> Program {
    let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    ir::build(&code, true, 16).expect("builds")
}

/// A group of `threads`: s0..s3 user SGPRs, s4 the group id x, s5 the group info.
fn cs(threads: u32) -> ComputeIo {
    ComputeIo {
        rsrc2: 4 << 1 | 1 << 7 | 1 << 10,
        threads: [threads, 1, 1],
    }
}

/// A run as the lowering notes it: the title's barriers per block (plus `extra`), wave-wide
/// branches `wide`.
fn run(p: &Program, wide: &[usize], extra: &[(usize, u32)]) -> Run {
    let mut waits: HashMap<usize, u32> = (0..p.blocks.len()).map(|b| (b, title_barriers(p, b))).collect();
    for &(b, n) in extra {
        *waits.entry(b).or_insert(0) += n;
    }
    waits.retain(|_, n| *n > 0);
    Run {
        digest: [0; 16],
        p: Some(p.clone()),
        wide: wide.iter().copied().collect(),
        host_wide: HashSet::new(),
        waits,
        spins: 0,
    }
}

fn is_pass(v: &Verdict) -> bool {
    matches!(v, Verdict::Pass { .. })
}

fn is_fail(v: &Verdict, what: verify_groups::Refusal) -> bool {
    matches!(v, Verdict::Fail { what: w, .. } if *w == what.what())
}

/// `if (lane < 64)` around a title barrier (threads 64..127 skip it): a per-lane skip.
/// `inside`: the barrier is inside the skip; otherwise after its join.
fn barrier_under_lane_branch(inside: bool) -> Program {
    let mut w = vec![vopc(V_CMP_GT_U32, k(32), 0), sop1(S_AND_SAVEEXEC_B64, 12, VCC)];
    if inside {
        w.extend([sopp(S_CBRANCH_EXECZ, 1), S_BARRIER, sop1(S_MOV_B64, EXEC, 12)]);
    } else {
        w.extend([sopp(S_CBRANCH_EXECZ, 0), sop1(S_MOV_B64, EXEC, 12), S_BARRIER]);
    }
    w.push(S_ENDPGM);
    program(&w)
}

fn branch_block(p: &Program) -> usize {
    (0..p.blocks.len()).find(|&b| matches!(p.blocks[b].exit, Exit::Branch { .. })).expect("a branch")
}

// ---- test 1: a barrier inside a per-lane branch of a widened form ----

#[test]
fn t1_a_barrier_in_a_per_lane_branch_of_a_wave_wide_form_fails() {
    let p = barrier_under_lane_branch(true);
    for form in [Form::WideAll, Form::WideFallback, Form::SafeSingleWave, Form::DriverLoop] {
        let v = verdict(form, &cs(64), &run(&p, &[], &[]));
        assert!(is_fail(&v, verify_groups::Refusal::Divergent { node: 0, branch: 0 }), "{form:?}: {v:?}");
    }
}

#[test]
fn t1_control_the_same_branch_taken_wave_wide_or_the_barrier_after_the_join_passes() {
    // control A: the branch the barrier depends on is taken by both halves together
    let p = barrier_under_lane_branch(true);
    let b = branch_block(&p);
    let v = verdict(Form::WideAll, &cs(64), &run(&p, &[b], &[]));
    assert!(is_pass(&v), "{v:?}");
    // control B: no divergent branch around the barrier
    let q = barrier_under_lane_branch(false);
    let v = verdict(Form::WideAll, &cs(64), &run(&q, &[], &[]));
    assert!(is_pass(&v), "{v:?}");
}

#[test]
fn t1_a_host_branch_each_half_decides_is_not_a_wave_wide_one() {
    // `host_wide` (the loop retry's branches each host wave takes on its own) is per wave
    let p = barrier_under_lane_branch(true);
    let b = branch_block(&p);
    let mut r = run(&p, &[b], &[]);
    r.host_wide.insert(b);
    assert!(is_fail(&verdict(Form::WideAll, &cs(64), &r), verify_groups::Refusal::Divergent { node: 0, branch: 0 }));
}

// ---- test 2: 3b(i) a wave-wide latch fed by an LDS word written only after the loop ----

/// Lanes of the wave spin on LDS dword 0 until it is not 0 (a loop whose latch the halves take
/// together); the write of dword 0 is after the loop when `late`, before it otherwise.
fn voted_spin(late: bool) -> Program {
    let mut w = vec![vop1(V_MOV_B32, 2, k(0)), vop1(V_MOV_B32, 3, k(1))];
    if !late {
        w.extend(ds(DS_WRITE_B32, 2, 3, 0, 0));
    }
    w.extend(ds(DS_READ_B32, 2, 0, 0, 1));
    w.extend([vopc(V_CMP_EQ_U32, k(0), 1), sopp(S_CBRANCH_VCCNZ, -4)]);
    if late {
        w.extend(ds(DS_WRITE_B32, 2, 3, 0, 0));
    }
    w.push(S_ENDPGM);
    program(&w)
}

fn latch(p: &Program) -> usize {
    (0..p.blocks.len())
        .find(|&b| matches!(p.blocks[b].exit, Exit::Branch { taken, not_taken } if taken <= b || not_taken <= b))
        .expect("a latch")
}

#[test]
fn t2_a_wave_wide_latch_waiting_on_a_later_lds_write_fails() {
    let p = voted_spin(true);
    let v = verdict(Form::DriverLoop, &cs(64), &run(&p, &[latch(&p)], &[]));
    assert!(is_fail(&v, verify_groups::Refusal::VoteWaitsOnLater { load: 0, store: 0 }), "{v:?}");
}

#[test]
fn t2_control_written_before_the_loop_passes() {
    let p = voted_spin(false);
    let v = verdict(Form::DriverLoop, &cs(64), &run(&p, &[latch(&p)], &[]));
    assert!(is_pass(&v), "{v:?}");
}

// ---- test 5: fold liveness (groups of two console waves, one host wave each) ----

/// Wave 1 (threads 64..127) ends before the barrier wave 0 meets.
fn early_end(end: bool) -> Program {
    let mut w = vec![vopc(V_CMP_GT_U32, k(64), 0), sop1(S_AND_SAVEEXEC_B64, 12, VCC), sopp(S_CBRANCH_EXECZ, 2)];
    if end {
        w.extend([S_BARRIER, S_ENDPGM, S_ENDPGM]);
    } else {
        w.extend([sop1(S_MOV_B64, EXEC, 12), sopp(0x02, 0), S_BARRIER, S_ENDPGM]);
    }
    program(&w)
}

#[test]
fn t5_fold_a_title_barrier_under_a_per_wave_branch_or_after_an_early_end_fails() {
    // under a per-wave branch, the branch taken wave-wide as fold does (per console wave)
    let p = barrier_under_lane_branch(true);
    let b = branch_block(&p);
    let v = verdict(Form::Folded, &cs(128), &run(&p, &[b], &[]));
    assert!(is_fail(&v, verify_groups::Refusal::Divergent { node: 0, branch: 0 }), "{v:?}");
    // an early end of one console wave before the barrier the other meets
    let q = early_end(true);
    let v = verdict(Form::Folded, &cs(128), &run(&q, &[], &[]));
    assert!(matches!(v, Verdict::Fail { .. }), "{v:?}");
}

#[test]
fn t5_control_fold_without_the_branch_or_the_end_passes_and_one_host_wave_needs_no_proof() {
    let q = barrier_under_lane_branch(false);
    assert!(is_pass(&verdict(Form::Folded, &cs(128), &run(&q, &[], &[]))));
    // a folded group of 64 console threads is 32 host threads: one host wave, nobody to wait for
    let p = barrier_under_lane_branch(true);
    assert!(is_pass(&verdict(Form::Folded, &cs(32), &run(&p, &[], &[]))));
}

// ---- test 6: spin meetings are not modelled ----

#[test]
fn t6_pair_meetings_and_half_meets_are_unmodelled() {
    let q = barrier_under_lane_branch(false);
    for form in [Form::PairMeetings, Form::HalfMeets] {
        assert!(matches!(verdict(form, &cs(128), &run(&q, &[], &[])), Verdict::Unmodelled(_)), "{form:?}");
    }
    // a spin meeting noted in any other form makes it unmodelled too
    let mut r = run(&q, &[], &[]);
    r.spins = 1;
    assert!(matches!(verdict(Form::WideAll, &cs(64), &r), Verdict::Unmodelled(_)));
    // control: the same program without the spin is decided
    assert!(is_pass(&verdict(Form::WideAll, &cs(64), &run(&q, &[], &[]))));
}

#[test]
fn t6_a_wave_wide_form_in_a_group_of_several_console_waves_is_unmodelled() {
    let q = barrier_under_lane_branch(false);
    assert!(matches!(verdict(Form::WideAll, &cs(128), &run(&q, &[], &[])), Verdict::Unmodelled(_)));
}

// ---- test 7: the wide fallback on an unprovable fixture is reported, and only reported ----

#[test]
fn t7_the_wide_fallback_on_an_unprovable_fixture_is_reported_as_failing() {
    let p = barrier_under_lane_branch(true);
    assert!(matches!(verdict(Form::WideFallback, &cs(64), &run(&p, &[], &[])), Verdict::Fail { .. }));
}

#[test]
fn t7_control_with_the_switch_off_the_checker_takes_nothing_and_notes_nothing() {
    TEST_ON.set(Some(false));
    let p = barrier_under_lane_branch(true);
    super::put_last(Some(run(&p, &[], &[])));
    super::report(&[0; 16], &native_of(&[], 64), Form::WideFallback);
    assert!(super::take_last().is_some(), "off: report takes nothing");
    super::begin();
    super::wait(0);
    super::finish();
    assert!(super::take_last().is_none(), "off: the lowering notes nothing");
    TEST_ON.set(None);
}

// ---- test 8: #42's dedup only removes barriers ----

#[test]
fn t8_removing_barriers_from_a_passing_program_keeps_it_passing_adding_one_in_a_divergent_block_fails() {
    // (dedup drops covered barriers inside one block: the CFG stays, the sites only shrink)
    let q = barrier_under_lane_branch(false);
    let full = run(&q, &[], &[(0, 2)]);
    assert!(is_pass(&verdict(Form::WideAll, &cs(64), &full)));
    for b in 0..q.blocks.len() {
        let mut fewer = full.clone();
        fewer.waits.remove(&b);
        assert!(is_pass(&verdict(Form::WideAll, &cs(64), &fewer)), "without block {b}'s barriers");
    }
    // negative control: a host barrier in the lane branch's region (a block not every lane runs)
    let p = barrier_under_lane_branch(true);
    let inner = (0..p.blocks.len()).find(|&b| title_barriers(&p, b) > 0).expect("the barrier's block");
    let mut moved = run(&barrier_under_lane_branch(false), &[], &[]);
    moved.p = Some(p.clone());
    moved.waits = [(inner, 1)].into_iter().collect();
    assert!(matches!(verdict(Form::WideAll, &cs(64), &moved), Verdict::Fail { .. }));
}

// ---- test 11 (B8): the interpreter runs the passing graphs under every schedule ----

const SEEDS: [u64; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

fn graph_of(p: &Program, r: &Run, one_console_wave: bool) -> Graph {
    let waits = |b: usize| r.waits.get(&b).copied().unwrap_or(0);
    let together = |b: usize| (r.wide.contains(&b) && !r.host_wide.contains(&b)).then_some(0);
    let alone = |_: usize| None;
    let low = Lowered {
        barriers: &waits,
        predicated: &|_| false,
        vote: if one_console_wave { &together } else { &alone },
        limit: LimitStop::OutOfProgram,
    };
    verify_groups::group_graph(p, &cs(if one_console_wave { 64 } else { 128 }), &low).expect("a graph")
}

#[test]
fn t11_b8_passing_forms_meet_under_every_schedule_and_the_divergent_control_deadlocks() {
    let pass = [
        (barrier_under_lane_branch(false), vec![], true),
        (barrier_under_lane_branch(true), vec![0usize], true),
    ];
    for (p, wide, one) in &pass {
        let wide: Vec<usize> = if wide.is_empty() { vec![] } else { vec![branch_block(p)] };
        let r = run(p, &wide, &[]);
        assert!(is_pass(&verdict(if *one { Form::WideAll } else { Form::Folded }, &cs(if *one { 64 } else { 128 }), &r)));
        let g = graph_of(p, &r, *one);
        assert!(wave_interp::run_graph(&g, 2, &SEEDS, 1 << 16).is_ok(), "two host waves meet");
    }
    let p = barrier_under_lane_branch(true);
    let g = graph_of(&p, &run(&p, &[], &[]), true);
    assert!(wave_interp::run_graph(&g, 2, &SEEDS, 1 << 16).is_err(), "the divergent control must fail by result");
}

// ---- the mutation probe ----

/// The negative cases above, as (name, verdict): each must not be a pass.
fn negatives() -> Vec<(&'static str, Verdict)> {
    let p = barrier_under_lane_branch(true);
    let s = voted_spin(true);
    let e = early_end(true);
    let mut spin = run(&barrier_under_lane_branch(false), &[], &[]);
    spin.spins = 1;
    vec![
        ("t1 divergent barrier", verdict(Form::WideAll, &cs(64), &run(&p, &[], &[]))),
        ("t2 vote waits on later", verdict(Form::DriverLoop, &cs(64), &run(&s, &[latch(&s)], &[]))),
        ("t5 fold early end", verdict(Form::Folded, &cs(128), &run(&e, &[], &[]))),
        ("t6 spin", verdict(Form::WideAll, &cs(64), &spin)),
        ("t7 fallback", verdict(Form::WideFallback, &cs(64), &run(&p, &[], &[]))),
    ]
}

#[test]
fn mutation_probe_a_checker_that_passes_everything_is_caught() {
    assert!(negatives().iter().all(|(_, v)| !is_pass(v)), "the real checker");
    MUTANT_ALWAYS_PASS.set(true);
    let caught: Vec<&str> = negatives().iter().filter(|(_, v)| is_pass(v)).map(|(n, _)| *n).collect();
    MUTANT_ALWAYS_PASS.set(false);
    assert_eq!(caught.len(), negatives().len(), "every negative case catches the mutant: {caught:?}");
}

// ---- end to end: NV's own `widen` on a hand-written program, the checker on and off ----

/// A wave64 compute program of `threads` threads (v0 the thread index), 4 root constants in
/// s0..s3 and a raw UAV's descriptor in s[8:11], then `body` (NV's wave64_tests layout).
fn native_of(body: &[u32], threads: u32) -> NativeProgram {
    let mut words = vec![0xBE85_0380, 0x3D << 26 | 0x02 << 18 | 8 << 6 | 2, 125 << 25];
    words.extend_from_slice(body);
    words.push(S_ENDPGM);
    NativeProgram {
        stage: HwStage::Cs,
        wave64: true,
        vgprs: 16,
        layout: vec![
            RootParam { root: RootType::Constants, table_offset_dwords: 0, sgprs: 4, base_register: 0, user_data: 0, slot: 0 },
            RootParam { root: RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 },
        ],
        used: vec![UsedResource {
            kind: ResourceType::Uav,
            root: RootType::Table,
            table_offset_dwords: 0,
            lower_bound: 0,
            stride: 0,
            dwords: 4,
            user_data: 4,
            slot: 1,
        }],
        io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1, threads: [threads, 1, 1] }),
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    }
}

/// NV's wave OR inside `if (t < s0)` (wave64_tests `program`), and, when `barrier`, a title
/// `s_barrier` inside a second per-lane `if (t < s1)` that nothing takes wave-wide.
fn wave_or(barrier: bool) -> NativeProgram {
    let mut words = vec![
        0x7E0A_0281, // v_mov_b32 v5, 1
        0x2C0C_0081, // v_lshrrev_b32 v6, 1, v0
        0x340E_0B06, // v_lshlrev_b32 v7, v6, v5
        0x7D88_0000, // v_cmp_gt_u32 vcc, s0, v0
        0xBE8C_246A, // s_and_saveexec_b64 s[12:13], vcc
        0xBF88_0000 | 23,
    ];
    words.extend_from_slice(&super::super::wave::WAVE_OR_V7_TO_S7);
    words.extend_from_slice(&[0x7E00_0207, 0x38 << 26 | 0x1C << 18, 0x80 << 24 | 2 << 16, 0xBEFE_040C]);
    if barrier {
        words.extend_from_slice(&[
            0x7D88_0001, // v_cmp_gt_u32 vcc, s1, v0
            0xBE8C_246A, // s_and_saveexec_b64 s[12:13], vcc
            0xBF88_0001, // s_cbranch_execz past
            S_BARRIER,
            0xBEFE_040C, // past: s_mov_b64 exec, s[12:13]
        ]);
    }
    native_of(&words, 64)
}

/// `widen` (mode All) of `native` with the checker on or off: the DXIL and the checker's run.
fn widened(native: &NativeProgram, on: bool) -> (Option<Vec<u8>>, Option<Run>) {
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let bytes = crate::dxbc::build(&[]);
    let c = crate::emit::Container::parse(&bytes).expect("an empty container");
    TEST_ON.set(Some(on));
    let was = lower::TEST_HOST_WAVE.replace(Some(32));
    lower::take_needs();
    super::put_last(None);
    let r = crate::emit::widen(&c, native, &p, false, crate::emit::WidenMode::All, false);
    lower::take_needs();
    lower::TEST_HOST_WAVE.set(was);
    // (the hook reported and put the run back)
    let last = super::take_last();
    TEST_ON.set(None);
    let _ = structure::structure(&p);
    (r.ok().map(|(s, _)| s.dxil), last)
}

#[test]
fn e2e_nvs_widened_wave_or_passes_and_the_checker_changes_no_byte() {
    let native = wave_or(false);
    let (off, none) = widened(&native, false);
    let (on, run) = widened(&native, true);
    assert!(none.is_none(), "off: nothing noted");
    let off = off.expect("NV widens it");
    assert_eq!(on.as_deref(), Some(&off[..]), "the checker changes no byte of the DXIL");
    let run = run.expect("on: the lowering noted");
    assert!(!run.wide.is_empty(), "a branch taken wave-wide");
    assert!(run.waits.values().sum::<u32>() >= 2, "exchange barriers counted: {:?}", run.waits);
    let StageIo::Cs(cs) = native.io else { unreachable!() };
    let v = verdict(Form::WideAll, &cs, &run);
    eprintln!("e2e: wave OR widened, waits {:?}, wide {:?}; checker: {v:?}", run.waits, run.wide);
    assert!(is_pass(&v), "{v:?}");
}

#[test]
fn e2e_nvs_widened_form_with_a_title_barrier_in_a_lane_branch_fails_and_is_still_emitted() {
    let native = wave_or(true);
    let (off, _) = widened(&native, false);
    let (on, run) = widened(&native, true);
    let Some(off) = off else {
        // (NV refusing it is the safe outcome too; the test then only records that)
        assert!(on.is_none());
        eprintln!("e2e: NV refuses the widened form with the lane-branch barrier");
        return;
    };
    assert_eq!(on.as_deref(), Some(&off[..]), "report only: the same bytes");
    let StageIo::Cs(cs) = native.io else { unreachable!() };
    let v = verdict(Form::WideAll, &cs, &run.expect("noted"));
    eprintln!("e2e: NV emits it; checker: {v:?}");
    assert!(matches!(v, Verdict::Fail { .. }), "{v:?}");
}

// ---- no check against another program's IR ----

#[test]
fn a_lowering_no_pending_names_is_unmodelled_and_another_programs_run_is_not_checked() {
    TEST_ON.set(Some(true));
    let p = barrier_under_lane_branch(false);
    let st = structure::structure(&p).expect("structure");
    // a note for program A, its guard dropped (emit_program_plain returned)
    drop(super::pending(&p, &st, &[1; 16]));
    // a later lowering with no note: its run carries no program
    super::begin();
    super::finish();
    let run = super::take_last().expect("a run");
    assert!(run.p.is_none(), "no stale IR (the code before the fix cloned program A's)");
    assert!(matches!(verdict(Form::WideAll, &cs(64), &run), Verdict::Unmodelled(_)));
    // a run noted for A, reported for B: unmodelled; control: reported for A, decided
    let guard = super::pending(&p, &st, &[1; 16]);
    super::begin();
    super::finish();
    drop(guard);
    let a = super::take_last();
    super::put_last(a.clone());
    super::report(&[2; 16], &native_of(&[], 64), Form::WideAll);
    let after = super::take_last().expect("put back");
    assert_eq!(after.digest, [1; 16]);
    let StageIo::Cs(c64) = native_of(&[], 64).io else { unreachable!() };
    assert!(is_pass(&verdict(Form::WideAll, &c64, &a.expect("noted"))), "control: the right program is decided");
    super::new_program();
    assert!(super::take_last().is_none());
    TEST_ON.set(None);
}

// ---- the barrier inventory ----

/// Every production `dx.op.barrier` site of the crate (outside test code), as the checker's
/// counts know them: the two that can wait for the group (bit 0) call `w64_check::wait`; the
/// others are fences (mode 8, the pair meetings' and the looped LDS fence) or the UAV fence
/// (mode 2). A new site makes this fail, so that it is classified before it can be missed.
#[test]
fn every_barrier_site_is_known_and_the_waiting_ones_are_counted() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut sites: Vec<(String, usize)> = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).expect("src").flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_owned();
            if !name.ends_with(".rs") || name.ends_with("tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("reads");
            // (production code only: up to a file's test module)
            let code = text.split("#[cfg(test)]\nmod tests").next().unwrap_or("");
            let n = code.matches("\"barrier\", Attr::NoDuplicate").count();
            if n > 0 {
                let rel = path.strip_prefix(&src).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                sites.push((rel, n));
            }
        }
    }
    sites.sort();
    assert_eq!(
        sites,
        vec![("emit/lower.rs".to_owned(), 4), ("emit/lower/pair.rs".to_owned(), 5)],
        "a barrier site was added or moved: classify it (waits for the group or not) and count it"
    );
    let lower = std::fs::read_to_string(src.join("emit/lower.rs")).expect("lower.rs");
    // the two waiting sites: group_sync and the title's s_barrier
    assert!(lower.contains("super::w64_check::wait(if block == self.s.entry { 0 } else { self.cur_ir });"));
    assert!(lower.contains("super::w64_check::wait(b);"));
    let pair = std::fs::read_to_string(src.join("emit/lower/pair.rs")).expect("pair.rs");
    assert!(pair.contains("let fence = self.s.m.i32(8);"), "the pair meetings' barriers are fences (mode 8)");
}
