//! Console wave64 compute programs rewritten as one host wave of two lanes per thread
//! ([`crate::two_slots`]), lowered with every branch wave-wide, validated by `dxil.dll` when
//! present, and run on the host GPU when it takes waves of 32. Each result is the console's.

use super::wave64_tests::{
    buffer_store_uav, dispatched_words, ds_enc_w, native, native_lds64, native_of, program,
};
use super::{HostShader, lower, validator};
use crate::native::{ComputeIo, HwStage, NativeProgram, StageIo};
use crate::{io, resource};

/// `native` rewritten, structured with every branch wave-wide, and lowered for a host of
/// 32-lane waves.
fn two_slots(native: &NativeProgram) -> HostShader {
    let two = crate::two_slots::rewrite(native).expect("rewrite");
    let p = crate::spill::build(&two).expect("spill::build");
    let st = super::structure_two_slots(&p).expect("structure");
    let res = resource::track(&p, &two.layout, two.stage, Some(&st)).expect("resource::track");
    let io = io::raise(&p, &two).expect("io::raise");
    let was = lower::TEST_HOST_WAVE.replace(Some(32));
    let lowered = lower::with_two_slots(|| {
        lower::lower(&lower::Parts {
            native: &two,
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
    assert_ne!(lowered.wave_size, Some(64));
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

#[test]
fn a_wave_or_inside_a_lane_branch_is_the_consoles() {
    for (skip, name) in [
        (0xBF88_0000, "s_cbranch_execz"),
        (0xBF84_0000, "s_cbranch_scc0"),
    ] {
        let shader = two_slots(&program(skip));
        // (threads below s0 take the branch; thread t gives bit t >> 1)
        for (below, expected) in [
            (64u32, u32::MAX),
            (40, 0x000F_FFFF),
            (33, 0x0001_FFFF),
            (10, 0x1F),
            (1, 1),
        ] {
            let Some(out) = dispatched_words(&shader, &[below], 1) else {
                return;
            };
            assert_eq!(out[0], expected, "{name}: {below} threads in the branch");
        }
    }
}

#[test]
fn a_tree_sum_of_halves_is_the_consoles_bit_for_bit() {
    // thread t holds the 16-bit float with bits 0x3C00 + 37 t; all of them store the sum
    // (as in `wave64_tests`: the wave OR's steps with v_add_f16 for v_or_b32)
    let mut words = vec![
        0x340C_0085, // v_lshlrev_b32 v6, 5, v0
        0x340E_0082, // v_lshlrev_b32 v7, 2, v0
        0x4A0E_0F06, // v_add_nc_u32 v7, v6, v7
        0x4A0E_0F00, // v_add_nc_u32 v7, v0, v7
        0x4A0E_0EFF,
        0x0000_3C00, // v_add_nc_u32 v7, 0x3c00, v7
    ];
    words.extend(super::wave::WAVE_OR_V7_TO_S7.iter().map(|&w| {
        if w >> 25 == 28 {
            w & 0x01FF_FFFF | 50 << 25
        } else {
            w
        }
    }));
    words.extend_from_slice(&[
        0x7E00_0207, // v_mov_b32 v0, s7
        0x38 << 26 | 0x1C << 18,
        0x80 << 24 | 2 << 16, // buffer_store_dword v0, off, s[8:11], 0
    ]);
    // Each step is lowered as it runs (no section simulation here), so each addition rounds
    // as the lowering of `v_add_f16` does: to nearest, as the console, when asked to
    // (`VICTORY_F16_NEAREST=1`; the host's own conversion rounds toward zero on NVIDIA).
    let was = lower::TEST_F16_NEAREST.replace(Some(true));
    let shader = two_slots(&native(&words));
    lower::TEST_F16_NEAREST.set(was);
    let wide =
        |h: u16| f32::from_bits((u32::from(h >> 10) + 112) << 23 | u32::from(h & 0x3FF) << 13);
    let narrow = |f: f32| {
        let b = f.to_bits();
        let h = ((b >> 23) - 112) << 10 | (b >> 13 & 0x3FF);
        let rest = b & 0x1FFF;
        (h + u32::from(rest > 0x1000 || rest == 0x1000 && h & 1 == 1)) as u16
    };
    let add = |a: u16, b: u16| narrow(wide(a) + wide(b));
    let mut tree: Vec<u16> = (0..64u16).map(|t| 0x3C00 + 37 * t).collect();
    while tree.len() > 1 {
        tree = tree.chunks(2).map(|c| add(c[0], c[1])).collect();
    }
    let Some(out) = dispatched_words(&shader, &[], 1) else {
        return;
    };
    assert_eq!(out[0], u32::from(tree[0]));
}

/// "Some lane is left" of a mask operation as a number the whole wave agrees on (an
/// upscaler's wait loop), as in `wave64_tests`.
#[test]
fn some_lane_of_a_mask_is_a_number_the_whole_wave_agrees_on() {
    let shader = two_slots(&native(&[
        0xD765_0001,
        0x0001_00C1, // v_mbcnt_lo_u32_b32 v1, -1, 0
        0xD766_0001,
        0x0002_02C1, // v_mbcnt_hi_u32_b32 v1, -1, v1
        0x7D84_0200, // v_cmp_eq_u32 vcc, s0, v1
        0x8792_7E6A, // s_and_b64 s[18:19], vcc, exec
        0x8592_80C1, // s_cselect_b64 s[18:19], -1, 0
        0xBF09_8501, // s_cmp_ge_u32 s1, 5
        0x8594_80C1, // s_cselect_b64 s[20:21], -1, 0
        0x8B92_1214, // s_orn2_b64 s[18:19], s[20:21], s[18:19]
        0x8506_8081, // s_cselect_b32 s6, 1, 0
        0x7E04_0206, // v_mov_b32 v2, s6
        0xE070_0000,
        0x8002_0200, // buffer_store_dword v2, off, s[8:11], 0
    ]));
    for (wait, rounds, done) in [
        (0, 0, 0),
        (37, 4, 0),
        (63, 4, 0),
        (64, 0, 1),
        (37, 5, 1),
        (64, 9, 1),
    ] {
        let Some(out) = dispatched_words(&shader, &[wait, rounds], 1) else {
            return;
        };
        assert_eq!(out[0], done, "lane {wait} after {rounds} rounds");
    }
}

/// Each thread stores its lane (`v_mbcnt`) at its thread id: slot 1's ids and lanes are the
/// console's threads 32-63.
#[test]
fn every_thread_counts_its_lane() {
    let mut words = vec![
        0xD765_0001,
        0x0001_00C1, // v_mbcnt_lo_u32_b32 v1, -1, 0
        0xD766_0001,
        0x0002_02C1, // v_mbcnt_hi_u32_b32 v1, -1, v1
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
    ];
    words.extend(buffer_store_uav(1, 2)); // buffer_store_dword v1, v2, s[8:11], 0 offen
    let shader = two_slots(&native(&words));
    let Some(out) = dispatched_words(&shader, &[], 64) else {
        return;
    };
    assert_eq!(out, (0..64).collect::<Vec<u32>>());
}

/// The same in a group of 8 x 8: slot 1 is rows 4-7.
#[test]
fn a_two_dimensional_group_splits_its_rows() {
    // (v0 is x on entry, v1 y)
    let mut words = vec![
        0xD765_0003,
        0x0001_00C1, // v_mbcnt_lo_u32_b32 v3, -1, 0
        0xD766_0003,
        0x0002_06C1, // v_mbcnt_hi_u32_b32 v3, -1, v3
        0x3404_0283, // v_lshlrev_b32 v2, 3, v1 (y * 8)
        0x4A04_0500, // v_add_nc_u32 v2, v0, v2
        0x3404_0482, // v_lshlrev_b32 v2, 2, v2
    ];
    words.extend(buffer_store_uav(3, 2));
    let mut n = native(&words);
    n.io = StageIo::Cs(ComputeIo {
        rsrc2: 5 << 1 | 1 << 11,
        threads: [8, 8, 1],
    });
    let shader = two_slots(&n);
    let Some(out) = dispatched_words(&shader, &[], 64) else {
        return;
    };
    assert_eq!(out, (0..64).collect::<Vec<u32>>());
}

/// A loop each lane leaves on its own (t & 7 rounds, adding t each): the wave goes round
/// while either slot has a lane left.
#[test]
fn a_loop_each_lane_leaves_on_its_own() {
    let mut words = vec![
        0x3606_0087, // v_and_b32 v3, 7, v0
        0x7E08_0280, // v_mov_b32 v4, 0
        0xBE8C_047E, // s_mov_b64 s[12:13], exec
        // loop:
        0x7D8A_0680, // v_cmp_ne_u32 vcc, 0, v3
        0x87FE_6A7E, // s_and_b64 exec, exec, vcc
        0xBF88_0003, // s_cbranch_execz done
        0x4A08_0900, // v_add_nc_u32 v4, v0, v4
        0x4A06_06C1, // v_add_nc_u32 v3, -1, v3
        0xBF82_FFFA, // s_branch loop
        // done:
        0xBEFE_040C, // s_mov_b64 exec, s[12:13]
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
    ];
    words.extend(buffer_store_uav(4, 2));
    let shader = two_slots(&native(&words));
    let Some(out) = dispatched_words(&shader, &[], 64) else {
        return;
    };
    assert_eq!(out, (0..64u32).map(|t| t * (t & 7)).collect::<Vec<u32>>());
}

/// Lanes exchange through LDS with no barrier, as a console wave may: lane t writes t,
/// then reads lane 63 - t's.
#[test]
fn lanes_exchange_through_lds_across_the_slots() {
    let mut words = vec![
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
        0x4C0A_00BF, // v_sub_nc_u32 v5, 63, v0
        0x340A_0A82, // v_lshlrev_b32 v5, 2, v5
    ];
    words.extend(ds_enc_w(0x0D, 0, 0, 2, 0, 0, 0)); // ds_write_b32 v2, v0
    words.extend(ds_enc_w(0x36, 0, 0, 5, 0, 0, 6)); // ds_read_b32 v6, v5
    words.extend(buffer_store_uav(6, 2));
    let shader = two_slots(&native_lds64(&words, 1));
    let Some(out) = dispatched_words(&shader, &[], 64) else {
        return;
    };
    assert_eq!(out, (0..64u32).map(|t| 63 - t).collect::<Vec<u32>>());
}

/// The first lane of a mask whose low dword may be empty: the threads from s0 up read v0.
#[test]
fn the_first_lane_is_in_slot_1_when_slot_0_has_none() {
    let shader = two_slots(&native(&[
        0x7D86_0000, // v_cmp_le_u32 vcc, s0, v0
        0xBE8C_246A, // s_and_saveexec_b64 s[12:13], vcc
        0x7E0E_0500, // v_readfirstlane_b32 s7, v0
        0xBEFE_040C, // s_mov_b64 exec, s[12:13]
        0x7E02_0207, // v_mov_b32 v1, s7
        0xE070_0000,
        0x8002_0100, // buffer_store_dword v1, off, s[8:11], 0
    ]));
    for first in [0u32, 5, 31, 32, 40, 63] {
        let Some(out) = dispatched_words(&shader, &[first], 1) else {
            return;
        };
        assert_eq!(out[0], first, "threads from {first}");
    }
}

/// `ds_bpermute_b32` across the slots: lane t reads lane (t + 37) & 63, within a mask of the
/// lanes below s0 (a source lane outside it gives 0; a lane outside it keeps -1).
#[test]
fn a_lane_permute_reads_either_slot() {
    let mut words = vec![
        0x7E08_02C1, // v_mov_b32 v4, -1
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
        0x4A04_04FF,
        148, // v_add_nc_u32 v2, 148, v2
        0x3604_04FF,
        252, // v_and_b32 v2, 252, v2
        0x3A06_00FF,
        0x55,        // v_xor_b32 v3, 0x55, v0
        0x7D88_0000, // v_cmp_gt_u32 vcc, s0, v0
        0xBE8C_246A, // s_and_saveexec_b64 s[12:13], vcc
    ];
    words.extend(ds_enc_w(0xB3, 0, 0, 2, 3, 0, 4)); // ds_bpermute_b32 v4, v2, v3
    words.extend([
        0xBEFE_040C, // s_mov_b64 exec, s[12:13]
        0x340A_0082, // v_lshlrev_b32 v5, 2, v0
    ]);
    words.extend(buffer_store_uav(4, 5));
    let shader = two_slots(&native(&words));
    for below in [64u32, 40, 32, 20, 1] {
        let Some(out) = dispatched_words(&shader, &[below], 64) else {
            return;
        };
        let want: Vec<u32> = (0..64u32)
            .map(|t| {
                let src = (t + 37) & 63;
                match (t < below, src < below) {
                    (false, _) => u32::MAX,
                    (true, true) => src ^ 0x55,
                    (true, false) => 0,
                }
            })
            .collect();
        assert_eq!(out, want, "lanes below {below}");
    }
}

/// `v_writelane_b32` to a lane in an SGPR: s0 goes to lane s1, of either slot.
#[test]
fn a_lane_write_to_a_lane_in_an_sgpr() {
    let mut words = vec![
        0x7E02_0280, // v_mov_b32 v1, 0
        0xD761_0001,
        0x0000_0200, // v_writelane_b32 v1, s0, s1
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
    ];
    words.extend(buffer_store_uav(1, 2));
    let shader = two_slots(&native(&words));
    for lane in [0u32, 31, 32, 63] {
        let Some(out) = dispatched_words(&shader, &[77, lane], 64) else {
            return;
        };
        let want: Vec<u32> = (0..64).map(|t| if t == lane { 77 } else { 0 }).collect();
        assert_eq!(out, want, "lane {lane}");
    }
}

/// A program that names SGPRs up to s101 leaves the rewrite no SGPR of its own: it keeps
/// EXEC's high dword and the rest in the trap temporaries.
#[test]
fn the_rewrite_takes_the_trap_temporaries_when_the_sgprs_run_out() {
    let mut words = vec![
        0xBEE5_0380, // s_mov_b32 s101, 0
        0x7D86_0000, // v_cmp_le_u32 vcc, s0, v0
        0xBE8C_246A, // s_and_saveexec_b64 s[12:13], vcc
        0x7E0E_0500, // v_readfirstlane_b32 s7, v0
        0xBEFE_040C, // s_mov_b64 exec, s[12:13]
        0x7E02_0207, // v_mov_b32 v1, s7
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
    ];
    words.extend(buffer_store_uav(1, 2));
    let n = native(&words);
    let two = crate::two_slots::rewrite(&n).expect("rewrite");
    let names_ttmp = crate::gfx10::decode(&two.code)
        .expect("decode")
        .iter()
        .any(|i| i.text(false).contains("ttmp"));
    assert!(names_ttmp, "the temporaries are trap temporaries");
    let shader = two_slots(&n);
    for first in [3u32, 33] {
        let Some(out) = dispatched_words(&shader, &[first], 64) else {
            return;
        };
        assert_eq!(out, vec![first; 64], "threads from {first}");
    }
}

/// A compare whose mask's low dword is also its scalar source (`v_cmp_eq_u32 s[12:13], s12,
/// v0`): both slots compare with the value before the instruction.
#[test]
fn a_compare_reads_the_sgpr_it_writes_as_it_was() {
    let mut words = vec![
        0xBE8C_0300, // s_mov_b32 s12, s0
        0xD4C2_000C,
        0x0002_000C, // v_cmp_eq_u32 s[12:13], s12, v0
        0xD501_0001,
        0x0031_0280, // v_cndmask_b32 v1, 0, 1, s[12:13]
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
    ];
    words.extend(buffer_store_uav(1, 2));
    let shader = two_slots(&native(&words));
    for lane in [0u32, 31, 32, 63] {
        let Some(out) = dispatched_words(&shader, &[lane], 64) else {
            return;
        };
        let want: Vec<u32> = (0..64).map(|t| u32::from(t == lane)).collect();
        assert_eq!(out, want, "lane {lane}");
    }
}

/// A group of two console waves: each is one host wave, and lane t of the group is lane
/// t % 64 of its wave.
#[test]
fn a_group_of_two_console_waves_counts_each_waves_lanes() {
    let mut words = vec![
        0xD765_0001,
        0x0001_00C1, // v_mbcnt_lo_u32_b32 v1, -1, 0
        0xD766_0001,
        0x0002_02C1, // v_mbcnt_hi_u32_b32 v1, -1, v1
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
    ];
    words.extend(buffer_store_uav(1, 2));
    let shader = two_slots(&native_of(&words, true, 128));
    let Some(out) = dispatched_words(&shader, &[], 128) else {
        return;
    };
    assert_eq!(out, (0..128).map(|t| t % 64).collect::<Vec<u32>>());
}

/// The same in a group of 16 x 8 (x + 16 y is the console's thread).
#[test]
fn a_two_dimensional_group_of_two_console_waves() {
    let mut words = vec![
        0xD765_0003,
        0x0001_00C1, // v_mbcnt_lo_u32_b32 v3, -1, 0
        0xD766_0003,
        0x0002_06C1, // v_mbcnt_hi_u32_b32 v3, -1, v3
        0x3404_0284, // v_lshlrev_b32 v2, 4, v1 (y * 16)
        0x4A04_0500, // v_add_nc_u32 v2, v0, v2
        0x3404_0482, // v_lshlrev_b32 v2, 2, v2
    ];
    words.extend(buffer_store_uav(3, 2));
    let mut n = native(&words);
    n.io = StageIo::Cs(ComputeIo {
        rsrc2: 5 << 1 | 1 << 11,
        threads: [16, 8, 1],
    });
    let shader = two_slots(&n);
    let Some(out) = dispatched_words(&shader, &[], 128) else {
        return;
    };
    assert_eq!(out, (0..128).map(|t| t % 64).collect::<Vec<u32>>());
}

/// Two console waves exchange through LDS across a group barrier: thread t writes t, then
/// reads thread 127 - t's.
#[test]
fn two_console_waves_exchange_through_lds_at_a_barrier() {
    let mut words = vec![
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
        0x4C0A_00FF,
        127,         // v_sub_nc_u32 v5, 127, v0
        0x340A_0A82, // v_lshlrev_b32 v5, 2, v5
    ];
    words.extend(ds_enc_w(0x0D, 0, 0, 2, 0, 0, 0)); // ds_write_b32 v2, v0
    words.push(0xBF8A_0000); // s_barrier
    words.extend(ds_enc_w(0x36, 0, 0, 5, 0, 0, 6)); // ds_read_b32 v6, v5
    words.extend(buffer_store_uav(6, 2));
    let mut n = native_lds64(&words, 1);
    if let StageIo::Cs(cs) = &mut n.io {
        cs.threads = [128, 1, 1];
    }
    let shader = two_slots(&n);
    let Some(out) = dispatched_words(&shader, &[], 128) else {
        return;
    };
    assert_eq!(out, (0..128u32).map(|t| 127 - t).collect::<Vec<u32>>());
}

/// `s_wqm_b64` of EXEC: every lane of a quad with a lane in EXEC (the lanes below s0).
#[test]
fn whole_quads_of_a_mask() {
    let mut words = vec![
        0x7E02_0280, // v_mov_b32 v1, 0
        0x7D88_0000, // v_cmp_gt_u32 vcc, s0, v0
        0xBE8C_246A, // s_and_saveexec_b64 s[12:13], vcc
        0xBEFE_0A7E, // s_wqm_b64 exec, exec
        0x7E02_0281, // v_mov_b32 v1, 1
        0xBEFE_040C, // s_mov_b64 exec, s[12:13]
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
    ];
    words.extend(buffer_store_uav(1, 2));
    let shader = two_slots(&native(&words));
    for below in [0u32, 1, 30, 33, 63] {
        let Some(out) = dispatched_words(&shader, &[below], 64) else {
            return;
        };
        let want: Vec<u32> = (0..64).map(|t| u32::from(t / 4 * 4 < below)).collect();
        assert_eq!(out, want, "lanes below {below}");
    }
}

/// A constant table after the code, read through `s_getpc_b64`: the rewrite keeps the
/// console's code (and the table) after its own, and the address lands there.
#[test]
fn a_table_in_the_code_is_read_where_it_was() {
    let mut words = vec![
        0xBE82_1F00, // 0x0c: s_getpc_b64 s[2:3] (0x10)
        0x8002_FF02,
        0x28,        // s_add_u32 s2, s2, 0x38 - 0x10
        0x8203_8003, // s_addc_u32 s3, s3, 0
        0xF400_0181,
        0xFA00_0000, // s_load_dword s6, s[2:3], 0
        0x7E02_0206, // v_mov_b32 v1, s6
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
    ];
    words.extend(buffer_store_uav(1, 2));
    let mut n = native(&words);
    // (s_endpgm at 0x34; the table at 0x38)
    n.code.extend_from_slice(&0xC0DE_1234u32.to_le_bytes());
    assert_eq!(n.code.len(), 0x3C);
    let shader = two_slots(&n);
    let Some(out) = dispatched_words(&shader, &[], 64) else {
        return;
    };
    assert_eq!(out, vec![0xC0DE_1234; 64]);
}

/// A branch over 20,000 instructions, past the reach of a branch once they are two slots:
/// a far jump, which keeps SCC for the code it lands in.
#[test]
fn a_branch_too_far_once_rewritten_is_a_far_jump() {
    let mut words = vec![
        0x7E02_0287, // v_mov_b32 v1, 7
        0xBF06_8000, // s_cmp_eq_u32 s0, 0
        0xBF84_4E20, // s_cbranch_scc0 +20000
    ];
    words.extend(std::iter::repeat_n(0x4A02_0281, 20_000)); // v_add_nc_u32 v1, 1, v1
    words.extend([
        0x8506_8985, // s_cselect_b32 s6, 5, 9 (the SCC of the compare)
        0x4A02_0206, // v_add_nc_u32 v1, s6, v1
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
    ]);
    words.extend(buffer_store_uav(1, 2));
    let n = native(&words);
    let two = crate::two_slots::rewrite(&n).expect("rewrite");
    assert!(
        two.code.len() > 4 * 32_768,
        "the rewrite is past a branch's reach"
    );
    let shader = two_slots(&n);
    for (s0, want) in [(0u32, 7 + 20_000 + 5), (1, 7 + 9)] {
        let Some(out) = dispatched_words(&shader, &[s0], 64) else {
            return;
        };
        assert_eq!(out, vec![want; 64], "s0 = {s0}");
    }
}
