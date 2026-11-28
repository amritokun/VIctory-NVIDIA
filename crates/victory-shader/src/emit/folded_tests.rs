//! Console wave64 compute programs folded for a host of 32-lane waves ([`crate::fold`]):
//! raw GCN words, folded, lowered as any wave32 program, validated by `dxil.dll` when
//! present and run on the host GPU when it takes waves of 32. Each result is checked
//! against the console's semantics, lane by lane, bit for bit.

use super::host::{Dispatch, Host, Root, View};
use super::{HostShader, lower, validator};
use crate::fold::{Asm, Src, int, sgpr, vgpr};
use crate::gfx10::{self, Encoding};
use crate::native::{
    ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
};
use crate::{io, resource, structure};

const S_ENDPGM: u32 = 0xBF81_0000;
const VCC: u8 = 106;
const EXEC: u8 = 126;

fn op(e: Encoding, name: &str) -> u32 {
    u32::from(gfx10::opcode(e, name).unwrap_or_else(|| panic!("no opcode {name}")))
}

/// Console code being written, with labels for branches.
#[derive(Default)]
struct Code {
    a: Asm,
    labels: std::collections::HashMap<&'static str, usize>,
    jumps: Vec<(usize, &'static str)>,
}

impl Code {
    fn vop2(&mut self, name: &str, d: u8, s0: Src, s1: u8) {
        let (c, lit) = match s0 {
            Src::Code(c) => (u32::from(c), None),
            Src::Lit(l) => (255, Some(l)),
        };
        self.a.words.push(op(Encoding::Vop2, name) << 25 | u32::from(d) << 17 | u32::from(s1) << 9 | c);
        self.a.words.extend(lit);
    }

    fn vopc(&mut self, name: &str, s0: Src, s1: u8) {
        let Src::Code(c) = s0 else { panic!("literal") };
        self.a.words.push(0b011_1110 << 25 | op(Encoding::Vopc, name) << 17 | u32::from(s1) << 9 | u32::from(c));
    }

    /// `buffer_store_dword v<data>, v<addr>, s[8:11], 0 offen offset:<offset>`
    fn store(&mut self, data: u8, addr: u8, offset: u32) {
        self.a.words.push(0x38 << 26 | op(Encoding::Mubuf, "buffer_store_dword") << 18 | 1 << 12 | offset);
        self.a.words.push(0x80 << 24 | 2 << 16 | u32::from(data) << 8 | u32::from(addr));
    }

    fn ds(&mut self, name: &str, dst: u8, addr: u8, data: u8) {
        self.a.words.push(0b11_0110 << 26 | op(Encoding::Ds, name) << 18);
        self.a.words.push(u32::from(dst) << 24 | u32::from(data) << 8 | u32::from(addr));
    }

    fn label(&mut self, name: &'static str) {
        self.labels.insert(name, self.a.words.len());
    }

    fn branch(&mut self, name: &str, to: &'static str) {
        self.jumps.push((self.a.words.len(), to));
        self.a.sopp(name, 0);
    }

    fn words(mut self) -> Vec<u32> {
        for (at, to) in self.jumps {
            let d = self.labels[to] as i64 - at as i64 - 1;
            self.a.words[at] |= u32::from(d as i16 as u16);
        }
        self.a.words
    }
}

/// A wave64 compute program of `threads` threads (thread index in v0) with 4 root
/// constants in s0..s3 and a raw UAV's descriptor in s[8:11], then `body`; `lds` bytes of
/// LDS.
fn native(body: &[u32], threads: u32, lds: u32) -> NativeProgram {
    let mut words = vec![
        0xBE85_0380, // s_mov_b32 s5, 0
        0x3D << 26 | 0x02 << 18 | 8 << 6 | 2,
        125 << 25, // s_load_dwordx4 s[8:11], s[4:5], 0
    ];
    words.extend_from_slice(body);
    words.push(S_ENDPGM);
    NativeProgram {
        stage: HwStage::Cs,
        wave64: true,
        vgprs: 16,
        layout: vec![
            RootParam {
                root: RootType::Constants,
                table_offset_dwords: 0,
                sgprs: 4,
                base_register: 0,
                user_data: 0,
                slot: 0,
            },
            RootParam {
                root: RootType::Table,
                table_offset_dwords: 0,
                sgprs: 1,
                base_register: 0,
                user_data: 4,
                slot: 1,
            },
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
        io: StageIo::Cs(ComputeIo {
            rsrc2: 5 << 1 | lds.div_ceil(512) << 15,
            threads: [threads, 1, 1],
        }),
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    }
}

/// `native` folded, lowered for a host of 32-lane waves, validated.
fn folded(native: &NativeProgram) -> HostShader {
    let (f, _) = crate::fold::fold(native).unwrap_or_else(|(at, why)| panic!("fold at {at:#x}: {why}"));
    let p = crate::spill::build(&f).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let res = resource::track(&p, &f.layout, f.stage, Some(&st)).expect("resource::track");
    let io = io::raise(&p, &f).expect("io::raise");
    let was = lower::TEST_HOST_WAVE.replace(Some(32));
    let lowered = lower::with_folded(|| {
        lower::lower(&lower::Parts {
            native: &f,
            p: &p,
            st: &st,
            io: &io,
            res: &res,
            inputs: Vec::new(),
            outputs: Vec::new(),
            prims: Vec::new(),
            mesh_stride: 0,
        })
    });
    lower::TEST_HOST_WAVE.set(was);
    let lowered = lowered.expect("lower");
    assert_ne!(lowered.wave_size, Some(64), "a folded program needs no 64-lane waves");
    let shader = HostShader {
        stage: HwStage::Cs,
        dxil: lowered.dxil,
        user_data: lowered.user_data,
        samplers: lowered.samplers,
        static_samplers: Vec::new(),
        root_cbvs: lowered.root_cbvs,
        root_srvs: lowered.root_srvs,
        root_uavs: lowered.root_uavs,
        root_indexed_views: res.root_indexed_views,
    };
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        let mut copy = shader.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
    shader
}


/// The UAV (`dwords` dwords) after `shader` ran one group with root constants
/// `constants`; none without a device that takes it.
fn run(shader: &HostShader, constants: &[u32], dwords: u32) -> Option<Vec<u32>> {
    let _one = super::valu_tests::ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(host) = Host::new(false) else {
        eprintln!("no SM 6.6 hardware device; not run");
        return None;
    };
    let (root, pso) = match host.compute_pipeline(shader) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("the hardware device does not take this program: {e}; not run");
            return None;
        }
    };
    let mut ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
    for u in &shader.user_data {
        if u.root == RootType::Constants {
            ud[u.index as usize] = constants.get(u.dword as usize).copied().unwrap_or(0);
        }
    }
    let out = host
        .dispatch(
            &root,
            &pso,
            &Dispatch {
                roots: vec![(0, Root::Constants(ud))],
                views: &[View::RawUav(dwords)],
                samplers: &[],
                groups: [1, 1, 1],
            },
        )
        .unwrap_or_else(|e| panic!("dispatch failed: {e}"));
    eprintln!("ran on the hardware device");
    Some(out[0].clone())
}

/// Compares lane `t`'s `k` dwords of `out` (lane-major) with `want`.
fn check(out: &[u32], lanes: usize, k: usize, want: impl Fn(usize, usize) -> u32, what: &[&str]) {
    for t in 0..lanes {
        for j in 0..k {
            assert_eq!(out[t * k + j], want(t, j), "lane {t}, {}", what[j]);
        }
    }
}

/// Ballots: compares into VCC and an SGPR pair, a mask AND, its bit count and first
/// bit, and `v_cndmask_b32` on both kinds of mask, for thresholds on both halves.
#[test]
fn compares_into_masks_are_the_consoles_64_lane_ballots() {
    let mut c = Code::default();
    c.vopc("v_cmp_gt_u32", sgpr(0), 0); // vcc = s0 > t
    c.a.sop1("s_mov_b64", 12, sgpr(VCC));
    c.a.sop1("s_bcnt1_i32_b64", 14, sgpr(VCC));
    c.a.vop3("v_cmp_lt_u32", 16, 0, &[sgpr(1), vgpr(0)]); // s[16:17] = s1 < t
    c.a.sop2("s_and_b64", 18, sgpr(16), sgpr(12));
    c.a.sop1("s_ff1_i32_b64", 20, sgpr(18));
    c.a.vop3("v_cndmask_b32", 1, 0, &[int(0), int(1), sgpr(18)]);
    c.a.vop1("v_mov_b32", 3, int(7));
    c.vop2("v_cndmask_b32", 2, int(5), 3); // vcc ? 7 : 5
    c.vop2("v_lshlrev_b32", 5, int(5), 0); // 32 t
    for (k, s) in [12u8, 13, 14, 20].into_iter().enumerate() {
        c.a.vop1("v_mov_b32", 4, sgpr(s));
        c.store(4, 5, 4 * k as u32);
    }
    c.store(1, 5, 16);
    c.store(2, 5, 20);
    let shader = folded(&native(&c.words(), 64, 0));
    for (s0, s1) in [(40u32, 3u32), (17, 9), (64, 31), (0, 0), (33, 32), (63, 62)] {
        let Some(out) = run(&shader, &[s0, s1], 64 * 8) else { return };
        let vcc: u64 = (0..64).filter(|&t| s0 > t).fold(0, |m, t| m | 1 << t);
        let above: u64 = (0..64).filter(|&t| s1 < t).fold(0, |m, t| m | 1 << t);
        let both = vcc & above;
        let ff1 = if both == 0 { u32::MAX } else { both.trailing_zeros() };
        check(
            &out,
            64,
            8,
            |t, j| match j {
                0 => vcc as u32,
                1 => (vcc >> 32) as u32,
                2 => vcc.count_ones(),
                3 => ff1,
                4 => u32::from(both >> t & 1 == 1),
                5 => if vcc >> t & 1 == 1 { 7 } else { 5 },
                _ => 0,
            },
            &["vcc lo", "vcc hi", "bcnt", "ff1", "cndmask mask", "cndmask vcc", "", ""],
        );
    }
}

/// `s_and_saveexec_b64` and `s_cbranch_execz`, nested, with the inner condition on one
/// half only for some constants (the other half's lanes all skip it).
#[test]
fn saveexec_branches_run_each_lane_as_the_console_does() {
    let mut c = Code::default();
    c.vop2("v_and_b32", 1, int(3), 0);
    c.vopc("v_cmp_eq_u32", int(1), 1); // t & 3 == 1
    c.a.vop1("v_mov_b32", 2, int(100));
    c.a.sop1("s_and_saveexec_b64", 12, sgpr(VCC));
    c.branch("s_cbranch_execz", "outer");
    c.vop2("v_mul_u32_u24", 2, int(3), 0);
    c.vopc("v_cmp_le_u32", sgpr(0), 0); // s0 <= t
    c.a.sop1("s_and_saveexec_b64", 14, sgpr(VCC));
    c.branch("s_cbranch_execz", "inner");
    c.vop2("v_add_nc_u32", 2, int(1000), 2);
    c.label("inner");
    c.a.sop2("s_or_b64", EXEC, sgpr(EXEC), sgpr(14));
    c.label("outer");
    c.a.sop2("s_or_b64", EXEC, sgpr(EXEC), sgpr(12));
    c.vop2("v_lshlrev_b32", 5, int(2), 0);
    c.store(2, 5, 0);
    let shader = folded(&native(&c.words(), 64, 0));
    for s0 in [40u32, 0, 64, 32, 7] {
        let Some(out) = run(&shader, &[s0], 64) else { return };
        check(
            &out,
            64,
            1,
            |t, _| match (t & 3 == 1, s0 as usize <= t) {
                (true, true) => 3 * t as u32 + 1000,
                (true, false) => 3 * t as u32,
                _ => 100,
            },
            &["v2"],
        );
    }
}

/// Lane reads and writes at constant and computed lanes of both halves, the first lane
/// of a partial EXEC, and `v_mbcnt` of EXEC and of every lane.
#[test]
fn lane_reads_writes_and_counts_name_the_consoles_lanes() {
    let mut c = Code::default();
    c.vop2("v_mul_u32_u24", 1, int(7), 0);
    c.vop2("v_add_nc_u32", 1, int(1), 1); // v1 = 7 t + 1
    c.a.vop3("v_readlane_b32", 12, 0, &[vgpr(1), int(5)]);
    c.a.vop3("v_readlane_b32", 13, 0, &[vgpr(1), int(40)]);
    c.a.vop3("v_readlane_b32", 14, 0, &[vgpr(1), sgpr(0)]);
    c.a.vop3("v_readlane_b32", 15, 0, &[vgpr(1), sgpr(1)]);
    c.a.vop1("v_mov_b32", 3, Src::Lit(0xDEAD));
    c.vopc("v_cmp_le_u32", sgpr(2), 0); // s2 <= t
    c.a.sop1("s_and_saveexec_b64", 16, sgpr(VCC));
    c.a.vop1("v_readfirstlane_b32", 18, vgpr(1));
    c.a.vop3("v_mbcnt_lo_u32_b32", 3, 0, &[sgpr(EXEC), int(0)]);
    c.a.vop3("v_mbcnt_hi_u32_b32", 3, 0, &[sgpr(EXEC + 1), vgpr(3)]);
    c.a.sop1("s_mov_b64", EXEC, sgpr(16));
    c.a.vop3("v_mbcnt_lo_u32_b32", 4, 0, &[int(-1), int(0)]);
    c.a.vop3("v_mbcnt_hi_u32_b32", 4, 0, &[int(-1), vgpr(4)]);
    c.a.vop3("v_writelane_b32", 1, 0, &[sgpr(12), int(45)]);
    c.a.vop3("v_writelane_b32", 1, 0, &[sgpr(13), sgpr(1)]);
    c.a.vop3("v_writelane_b32", 1, 0, &[sgpr(15), sgpr(3)]);
    c.vop2("v_lshlrev_b32", 5, int(5), 0);
    for (k, s) in [12u8, 13, 14, 15, 18].into_iter().enumerate() {
        c.a.vop1("v_mov_b32", 6, sgpr(s));
        c.store(6, 5, 4 * k as u32);
    }
    c.store(3, 5, 20);
    c.store(4, 5, 24);
    c.store(1, 5, 28);
    let shader = folded(&native(&c.words(), 64, 0));
    for [s0, s1, s2, s3] in [[50u32, 9, 20, 33], [3, 63, 40, 2], [32, 31, 0, 63], [99, 64 + 7, 63, 31]] {
        let Some(out) = run(&shader, &[s0, s1, s2, s3], 64 * 8) else { return };
        let v = |t: u32| 7 * t + 1;
        let (r12, r13, r14, r15) = (v(5), v(40), v(s0 & 63), v(s1 & 63));
        check(
            &out,
            64,
            8,
            |t, j| {
                let t32 = t as u32;
                match j {
                    0 => r12,
                    1 => r13,
                    2 => r14,
                    3 => r15,
                    4 => v(s2),
                    5 => if t32 >= s2 { t32 - s2 } else { 0xDEAD },
                    6 => t32,
                    _ => {
                        // the writes in order: lane 45, lane s1, lane s3
                        let mut x = v(t32);
                        for (lane, val) in [(45, r12), (s1 & 63, r13), (s3 & 63, r15)] {
                            if lane == t32 {
                                x = val;
                            }
                        }
                        x
                    }
                }
            },
            &["readlane 5", "readlane 40", "readlane s0", "readlane s1", "readfirstlane", "mbcnt exec", "mbcnt -1", "writelanes"],
        );
    }
}

/// Two console waves exchange through LDS across a group barrier: each thread writes
/// its value, then reads another wave's, and adds an LDS atomic's sum of all threads.
#[test]
fn lds_exchanges_across_a_barrier_see_every_console_lane() {
    let mut c = Code::default();
    c.vop2("v_lshlrev_b32", 1, int(2), 0); // 4 t
    c.vop2("v_mul_u32_u24", 2, int(3), 0);
    c.vop2("v_add_nc_u32", 2, int(5), 2); // 3 t + 5
    c.ds("ds_write_b32", 0, 1, 2);
    c.a.vop1("v_mov_b32", 7, Src::Lit(512)); // the sum's dword (past the values)
    c.a.vop1("v_mov_b32", 8, int(0));
    c.ds("ds_write_b32", 0, 7, 8);
    c.a.sopp("s_barrier", 0);
    c.ds("ds_add_u32", 0, 7, 0); // += t
    c.vop2("v_sub_nc_u32", 3, int(127), 0); // 127 - t
    c.vop2("v_lshlrev_b32", 3, int(2), 3);
    c.ds("ds_read_b32", 4, 3, 0);
    c.a.sopp("s_barrier", 0);
    c.ds("ds_read_b32", 6, 7, 0);
    c.vop2("v_lshlrev_b32", 5, int(3), 0);
    c.store(4, 5, 0);
    c.store(6, 5, 4);
    let shader = folded(&native(&c.words(), 128, 1024));
    let Some(out) = run(&shader, &[], 128 * 2) else { return };
    let sum: u32 = (0..128).sum();
    check(&out, 128, 2, |t, j| if j == 0 { 3 * (127 - t as u32) + 5 } else { sum }, &["exchanged", "sum"]);
}

/// Loops whose lanes leave at different counts (the upper half later): one that tests at
/// the top and leaves through `s_cbranch_execz`, one that tests at the bottom and comes
/// back through `s_cbranch_execnz`.
#[test]
fn loops_with_divergent_exits_run_each_lanes_count() {
    let mut c = Code::default();
    c.vop2("v_and_b32", 1, int(7), 0);
    c.vop2("v_lshrrev_b32", 2, int(5), 0);
    c.vop2("v_mul_u32_u24", 2, sgpr(0), 2);
    c.vop2("v_add_nc_u32", 1, vgpr(1), 2); // limit = (t & 7) + s0 (t >> 5)
    c.a.vop1("v_mov_b32", 3, int(0));
    c.a.vop1("v_mov_b32", 4, int(0));
    c.a.sop1("s_mov_b64", 12, sgpr(EXEC));
    c.label("top");
    c.vopc("v_cmp_lt_u32", vgpr(3), 1); // i < limit
    c.a.sop2("s_and_b64", EXEC, sgpr(EXEC), sgpr(VCC));
    c.branch("s_cbranch_execz", "out");
    c.vop2("v_add_nc_u32", 4, vgpr(4), 3);
    c.vop2("v_add_nc_u32", 3, int(1), 3);
    c.branch("s_branch", "top");
    c.label("out");
    c.a.sop1("s_mov_b64", EXEC, sgpr(12));
    c.a.vop1("v_mov_b32", 6, int(0));
    c.a.vop1("v_mov_b32", 7, int(1));
    c.label("again");
    c.vop2("v_lshlrev_b32", 7, int(1), 7);
    c.vop2("v_add_nc_u32", 6, int(1), 6);
    c.vopc("v_cmp_ge_u32", vgpr(6), 1); // count >= limit
    c.a.sop2("s_andn2_b64", EXEC, sgpr(EXEC), sgpr(VCC));
    c.branch("s_cbranch_execnz", "again");
    c.a.sop1("s_mov_b64", EXEC, sgpr(12));
    c.vop2("v_lshlrev_b32", 5, int(4), 0);
    c.store(3, 5, 0);
    c.store(4, 5, 4);
    c.store(6, 5, 8);
    c.store(7, 5, 12);
    let shader = folded(&native(&c.words(), 64, 0));
    for s0 in [3u32, 0, 9] {
        let Some(out) = run(&shader, &[s0], 64 * 4) else { return };
        check(
            &out,
            64,
            4,
            |t, j| {
                let limit = (t as u32 & 7) + s0 * (t as u32 >> 5);
                let n = limit.max(1);
                match j {
                    0 => limit,
                    1 => (0..limit).sum(),
                    2 => n,
                    _ => 1u32.wrapping_shl(n),
                }
            },
            &["count", "sum", "do-while count", "do-while bits"],
        );
    }
}

/// Implicit VCC in every form: a 64-bit add (`v_add_co_u32` into VCC, `v_add_co_ci_u32` of
/// it), VOP2 `v_cndmask_b32` with a literal, and its DPP form (whose upper copy swaps
/// VCC's dwords around it).
#[test]
fn implicit_vcc_carries_and_selects_are_each_halfs_own() {
    let mut c = Code::default();
    // v[1:2] = 0xFFFF_FFF0 + t * 2^27 ... a low dword that carries for some lanes
    c.vop2("v_lshlrev_b32", 1, int(27), 0);
    c.vop2("v_add_nc_u32", 1, sgpr(0), 1); // s0 + (t << 27)
    c.a.vop1("v_mov_b32", 2, vgpr(0)); // high dword t
    c.a.vop3("v_add_co_u32", 3, VCC, &[vgpr(1), sgpr(1)]); // v3 = v1 + s1, carry into vcc
    c.vop2("v_add_co_ci_u32", 4, int(0), 2); // v4 = 0 + v2 + vcc
    c.a.vop1("v_mov_b32", 6, int(9));
    c.vopc("v_cmp_gt_u32", sgpr(2), 0); // vcc = s2 > t
    c.vop2("v_cndmask_b32", 5, Src::Lit(0x1234_5678), 6); // vcc ? 9 : 0x12345678
    // DPP (quad_perm identity) v_cndmask_b32 v7, v6, v0, vcc: vcc ? t : 9
    c.a.words.push((op(Encoding::Vop2, "v_cndmask_b32") << 25 | 7 << 17) | 0xFA);
    c.a.words.push(0xF << 28 | 0xF << 24 | 0xE4 << 8 | 6);
    c.vop2("v_lshlrev_b32", 8, int(4), 0);
    c.store(3, 8, 0);
    c.store(4, 8, 4);
    c.store(5, 8, 8);
    c.store(7, 8, 12);
    let shader = folded(&native(&c.words(), 64, 0));
    for [s0, s1, s2] in [[0xFFFF_FFF0u32, 0x20, 40], [7, 0xF000_0000, 5], [0, 0, 64]] {
        let Some(out) = run(&shader, &[s0, s1, s2], 64 * 4) else { return };
        check(
            &out,
            64,
            4,
            |t, j| {
                let lo = s0.wrapping_add((t as u32) << 27);
                let sum = u64::from(lo) + u64::from(s1);
                let gt = (s2 as usize) > t;
                match j {
                    0 => sum as u32,
                    1 => t as u32 + (sum >> 32) as u32,
                    2 => if gt { 9 } else { 0x1234_5678 },
                    _ => if gt { t as u32 } else { 9 },
                }
            },
            &["sum lo", "sum hi", "cndmask literal", "cndmask dpp"],
        );
    }
}

/// Thread ids of a two-dimensional group (8 x 16: two console waves of 8 x 8) and of a
/// group whose last console wave is half full (96 threads).
#[test]
fn thread_ids_are_the_consoles_in_two_dimensions_and_partial_groups() {
    // (x, y) stored at 8 dwords per thread of flat index y * 8 + x, with the console
    // wave's lane count
    let mut c = Code::default();
    c.vop2("v_lshlrev_b32", 2, int(3), 1);
    c.vop2("v_add_nc_u32", 2, vgpr(0), 2); // flat
    c.vop2("v_lshlrev_b32", 3, int(4), 2);
    c.a.sop1("s_bcnt1_i32_b64", 12, sgpr(EXEC));
    c.a.vop1("v_mov_b32", 4, sgpr(12));
    c.store(0, 3, 0);
    c.store(1, 3, 4);
    c.store(4, 3, 8);
    c.store(2, 3, 12);
    let mut n = native(&c.words(), 8, 0);
    if let StageIo::Cs(cs) = &mut n.io {
        cs.threads = [8, 16, 1];
        cs.rsrc2 |= 1 << 11; // thread ids x and y
    }
    let shader = folded(&n);
    if let Some(out) = run(&shader, &[], 128 * 4) {
        check(&out, 128, 4, |t, j| [t as u32 % 8, t as u32 / 8, 64, t as u32][j], &["x", "y", "lanes", "flat"]);
    }
    // 96 threads in one dimension: the second console wave has lanes 0..31 only
    let mut c = Code::default();
    c.vop2("v_lshlrev_b32", 3, int(4), 0);
    c.a.sop1("s_bcnt1_i32_b64", 12, sgpr(EXEC));
    c.a.vop1("v_mov_b32", 4, sgpr(12));
    c.a.vop3("v_mbcnt_lo_u32_b32", 5, 0, &[int(-1), int(0)]);
    c.a.vop3("v_mbcnt_hi_u32_b32", 5, 0, &[int(-1), vgpr(5)]);
    c.store(0, 3, 0);
    c.store(4, 3, 4);
    c.store(5, 3, 8);
    let shader = folded(&native(&c.words(), 96, 0));
    if let Some(out) = run(&shader, &[], 128 * 4) {
        check(
            &out,
            128,
            4,
            |t, j| match (t < 96, j) {
                (false, _) | (true, 3) => 0,
                (true, 0) => t as u32,
                (true, 1) => if t < 64 { 64 } else { 32 },
                (true, _) => t as u32 % 64,
            },
            &["x", "lanes", "lane", ""],
        );
    }
}

/// A console wave32 program with cross-lane code in a 32 x 2 group (two host waves): each
/// thread stores its ids at its flat index. NVIDIA fills 2-D groups from 16 x 2 tiles, so a
/// wave's first flat id rounded down to 32 is not its base (both waves started at 0 and
/// wrote the same slots); the waves take their console threads from a group counter
/// (`VICTORY_THREAD_TICKET`).
#[test]
fn two_dimensional_groups_of_several_host_waves_give_every_console_thread_once() {
    let mut c = Code::default();
    c.a.vop3("v_mbcnt_lo_u32_b32", 4, 0, &[int(-1), int(0)]); // the console lane
    c.vop2("v_lshlrev_b32", 2, int(5), 1);
    c.vop2("v_add_nc_u32", 2, vgpr(0), 2); // flat = y * 32 + x
    c.vop2("v_lshlrev_b32", 3, int(4), 2);
    c.store(0, 3, 0);
    c.store(1, 3, 4);
    c.store(4, 3, 8);
    c.a.vop1("v_mov_b32", 5, int(1));
    c.store(5, 3, 12);
    let mut n = native(&c.words(), 64, 0);
    n.wave64 = false;
    if let StageIo::Cs(cs) = &mut n.io {
        cs.threads = [32, 2, 1];
        cs.rsrc2 |= 1 << 11; // thread ids x and y
    }
    let p = crate::spill::build(&n).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let res = resource::track(&p, &n.layout, n.stage, Some(&st)).expect("resource::track");
    let io = io::raise(&p, &n).expect("io::raise");
    let was = lower::TEST_HOST_WAVE.replace(Some(32));
    let lowered = lower::lower(&lower::Parts {
        native: &n,
        p: &p,
        st: &st,
        io: &io,
        res: &res,
        inputs: Vec::new(),
        outputs: Vec::new(),
        prims: Vec::new(),
        mesh_stride: 0,
    });
    lower::TEST_HOST_WAVE.set(was);
    let lowered = lowered.expect("lower");
    let shader = HostShader {
        stage: HwStage::Cs,
        dxil: lowered.dxil,
        user_data: lowered.user_data,
        samplers: lowered.samplers,
        static_samplers: Vec::new(),
        root_cbvs: lowered.root_cbvs,
        root_srvs: lowered.root_srvs,
        root_uavs: lowered.root_uavs,
        root_indexed_views: res.root_indexed_views,
    };
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        let mut copy = shader.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
    let Some(out) = run(&shader, &[], 64 * 4) else { return };
    check(&out, 64, 4, |t, j| [t as u32 % 32, t as u32 / 32, t as u32 % 32, 1][j], &["x", "y", "lane", "written"]);
}

/// A group barrier inside a branch on EXEC (lanes t % 64 < 20: host lanes 20..31 have
/// neither half there): both console waves write LDS, meet, and read the other wave's.
/// The folded program takes such branches wave-wide so that the barrier waits for the group
/// (`emit/mod.rs` `folded`); here through the same lowering.
#[test]
fn a_barrier_inside_a_branch_on_exec_still_waits_for_the_group() {
    let mut c = Code::default();
    c.vop2("v_and_b32", 1, int(63), 0);
    c.a.vop1("v_mov_b32", 4, int(0));
    c.vopc("v_cmp_gt_u32", int(20), 1); // 20 > t % 64
    c.a.sop1("s_and_saveexec_b64", 12, sgpr(VCC));
    c.branch("s_cbranch_execz", "skip");
    c.vop2("v_lshlrev_b32", 2, int(2), 0);
    c.vop2("v_add_nc_u32", 3, Src::Lit(1000), 0);
    c.ds("ds_write_b32", 0, 2, 3);
    c.a.sopp("s_barrier", 0);
    c.vop2("v_add_nc_u32", 5, int(64), 0);
    c.vop2("v_and_b32", 5, Src::Lit(127), 5);
    c.vop2("v_lshlrev_b32", 5, int(2), 5);
    c.ds("ds_read_b32", 4, 5, 0);
    c.label("skip");
    c.a.sop2("s_or_b64", EXEC, sgpr(EXEC), sgpr(12));
    c.vop2("v_lshlrev_b32", 6, int(2), 0);
    c.store(4, 6, 0);
    let n = native(&c.words(), 128, 512);
    let (f, _) = crate::fold::fold(&n).expect("fold");
    let p = crate::spill::build(&f).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let wide = super::wave_wide_branches(&p, &st);
    assert!(!wide.is_empty(), "a branch on a lane mask");
    let st = structure::structure_wide(&p, &wide).expect("structure_wide");
    let res = resource::track(&p, &f.layout, f.stage, Some(&st)).expect("resource::track");
    let io = io::raise(&p, &f).expect("io::raise");
    let was = lower::TEST_HOST_WAVE.replace(Some(32));
    let lowered = lower::lower(&lower::Parts {
        native: &f,
        p: &p,
        st: &st,
        io: &io,
        res: &res,
        inputs: Vec::new(),
        outputs: Vec::new(),
        prims: Vec::new(),
        mesh_stride: 0,
    });
    lower::TEST_HOST_WAVE.set(was);
    let lowered = lowered.expect("lower");
    let shader = HostShader {
        stage: HwStage::Cs,
        dxil: lowered.dxil,
        user_data: lowered.user_data,
        samplers: lowered.samplers,
        static_samplers: Vec::new(),
        root_cbvs: lowered.root_cbvs,
        root_srvs: lowered.root_srvs,
        root_uavs: lowered.root_uavs,
        root_indexed_views: res.root_indexed_views,
    };
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        let mut copy = shader.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
    for _ in 0..20 {
        let Some(out) = run(&shader, &[], 128) else { return };
        check(&out, 128, 1, |t, _| if t % 64 < 20 { 1000 + ((t as u32 + 64) & 127) } else { 0 }, &["other wave's"]);
    }
}

/// A program of 210 VGPRs: the twins go past v255 (through the folded code's VGPR bases),
/// with lane reads and writes on both halves of a high register.
#[test]
fn programs_of_more_than_127_vgprs_fold_through_vgpr_bases() {
    let mut c = Code::default();
    c.a.vop1("v_mov_b32", 200, vgpr(0));
    c.vop2("v_add_nc_u32", 201, Src::Lit(1000), 200); // 1000 + t
    c.a.vop3("v_readlane_b32", 12, 0, &[vgpr(201), int(40)]); // 1040
    c.a.vop3("v_readlane_b32", 13, 0, &[vgpr(201), sgpr(0)]); // 1000 + s0
    c.a.vop3("v_writelane_b32", 201, 0, &[sgpr(12), int(50)]); // lane 50 = 1040
    c.a.vop3("v_writelane_b32", 201, 0, &[sgpr(13), int(3)]); // lane 3 = 1000 + s0
    c.vop2("v_lshlrev_b32", 5, int(4), 0);
    c.a.vop1("v_mov_b32", 6, sgpr(12));
    c.a.vop1("v_mov_b32", 7, sgpr(13));
    c.store(201, 5, 0);
    c.store(6, 5, 4);
    c.store(7, 5, 8);
    let mut n = native(&c.words(), 64, 0);
    n.vgprs = 210;
    let shader = folded(&n);
    for s0 in [7u32, 45] {
        let Some(out) = run(&shader, &[s0], 64 * 4) else { return };
        check(
            &out,
            64,
            4,
            |t, j| match j {
                0 => match t {
                    50 => 1040,
                    3 => 1000 + s0,
                    _ => 1000 + t as u32,
                },
                1 => 1040,
                2 => 1000 + s0,
                _ => 0,
            },
            &["v201", "readlane 40", "readlane s0", ""],
        );
    }
}

/// A mask holding lanes outside EXEC (the complement of a compare, in a group of 96 threads
/// whose second console wave has lanes 0..31 only) read as a number where every lane runs:
/// the console counts the lanes that do not exist too.
#[test]
fn a_mask_with_lanes_outside_exec_is_read_as_the_consoles_number() {
    let mut c = Code::default();
    c.vopc("v_cmp_gt_u32", sgpr(0), 0); // vcc = s0 > t
    c.a.sop1("s_not_b64", 12, sgpr(VCC));
    c.a.sop1("s_bcnt1_i32_b64", 14, sgpr(12));
    c.a.sop1("s_ff1_i32_b64", 15, sgpr(12));
    c.vop2("v_lshlrev_b32", 5, int(3), 0);
    c.a.vop1("v_mov_b32", 6, sgpr(14));
    c.a.vop1("v_mov_b32", 7, sgpr(15));
    c.store(6, 5, 0);
    c.store(7, 5, 4);
    let shader = folded(&native(&c.words(), 96, 0));
    for s0 in [0u32, 20, 70, 96] {
        let Some(out) = run(&shader, &[s0], 128 * 2) else { return };
        check(
            &out,
            128,
            2,
            |t, j| {
                if t >= 96 {
                    return 0;
                }
                let wave = t / 64 * 64;
                let not: u64 = (0..64).filter(|&l| !(wave + l < 96 && (s0 as usize) > wave + l)).fold(0, |m, l| m | 1 << l);
                if j == 0 { not.count_ones() } else if not == 0 { u32::MAX } else { not.trailing_zeros() }
            },
            &["bcnt", "ff1"],
        );
    }
}

/// A compare into an SGPR pair that reads the pair's low dword (`v_cmp_eq_u32 s[16:17],
/// s16, v0`, as the title's `CS_HairTileClassify` picks its first lane) and one that
/// reads the high dword: each half compares with the console's value, not with what the
/// other half's copy wrote.
#[test]
fn a_compare_reading_the_sgpr_it_writes_reads_the_consoles_value() {
    let mut c = Code::default();
    c.a.sop1("s_mov_b32", 16, sgpr(0));
    c.a.vop3("v_cmp_eq_u32", 16, 0, &[sgpr(16), vgpr(0)]); // s[16:17] = t == s0
    c.a.sop1("s_mov_b32", 19, sgpr(1));
    c.a.vop3("v_cmp_gt_u32", 18, 0, &[sgpr(19), vgpr(0)]); // s[18:19] = s1 > t
    c.a.vop3("v_cndmask_b32", 1, 0, &[int(0), int(1), sgpr(16)]);
    c.a.vop3("v_cndmask_b32", 2, 0, &[int(0), int(1), sgpr(18)]);
    c.vop2("v_lshlrev_b32", 5, int(4), 0); // 16 t
    for (k, s) in [16u8, 17].into_iter().enumerate() {
        c.a.vop1("v_mov_b32", 4, sgpr(s));
        c.store(4, 5, 4 * k as u32);
    }
    c.store(1, 5, 8);
    c.store(2, 5, 12);
    let shader = folded(&native(&c.words(), 64, 0));
    for (s0, s1) in [(5u32, 40u32), (37, 3), (0, 64), (63, 33), (64, 0)] {
        let Some(out) = run(&shader, &[s0, s1], 64 * 4) else { return };
        let eq: u64 = (0..64).filter(|&t| t == s0).fold(0, |m, t| m | 1 << t);
        let gt: u64 = (0..64).filter(|&t| s1 > t).fold(0, |m, t| m | 1 << t);
        check(
            &out,
            64,
            4,
            |t, j| match j {
                0 => eq as u32,
                1 => (eq >> 32) as u32,
                2 => u32::from(eq >> t & 1 == 1),
                _ => u32::from(gt >> t & 1 == 1),
            },
            &["eq lo", "eq hi", "eq lane", "gt lane"],
        );
    }
}

/// An EXEC skip is taken by the console wave. A nonempty mask must reach
/// its body, which restores EXEC before writing to all 64 lanes.
fn restore_saved_exec_shader() -> HostShader {
    let mut c = Code::default();
    c.a.vop1("v_mov_b32", 2, int(100));
    c.a.sop1("s_mov_b64", 12, sgpr(EXEC));
    c.vopc("v_cmpx_gt_u32", sgpr(0), 0);
    c.branch("s_cbranch_execz", "skip");
    c.a.sop1("s_mov_b64", EXEC, sgpr(12));
    c.a.vop1("v_mov_b32", 2, int(200));
    c.label("skip");
    c.a.sop1("s_mov_b64", EXEC, sgpr(12));
    c.vop2("v_lshlrev_b32", 5, int(2), 0);
    c.store(2, 5, 0);

    let program = native(&c.words(), 64, 0);
    assert!(super::widens_exec(&program));
    let container = crate::Container { digest: [0; 16], version: (1, 0), parts: Vec::new() };
    super::folded(&container, &program, false).expect("production folded lowering")
}

#[test]
fn restore_saved_exec_lowers_with_wave_wide_control() {
    let mut shader = restore_saved_exec_shader();
    if let Ok(mut validator) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        validator.validate(&mut shader.dxil).expect("valid folded DXIL");
    }
}

#[test]
fn restore_saved_exec_reactivates_skipped_lanes() {
    let shader = restore_saved_exec_shader();
    for (active, expected) in [(0, 100), (1, 200), (33, 200), (64, 200)] {
        let Some(out) = run(&shader, &[active], 64) else { return };
        assert_eq!(out, vec![expected; 64], "guest EXEC had {active} active lanes");
    }
}
