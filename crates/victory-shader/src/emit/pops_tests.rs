use super::container::SigElement;
use super::host::{Draw, Host};
use super::{HostShader, lower, validator};
use crate::native::{HwStage, NativeProgram, StageIo, Usage, VsInput};
use crate::{io, ir, resource, structure};

#[test]
fn pops_wait_loop_exits_immediately_for_inactive_lanes() {
    let pos_sig = |name: &str, kind: u8, interp: u8| SigElement {
        name: name.into(),
        index: 0,
        kind,
        comp: 9,
        interp,
        row: Some(0),
        col: 0,
        cols: 4,
        usage: 0xF,
        half: false,
    };
    let to_host = |native: &NativeProgram, inputs: Vec<SigElement>, outputs: Vec<SigElement>| {
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource");
        let io = io::raise(&p, native).expect("io");
        let l = lower::lower(&lower::Parts {
            native,
            p: &p,
            st: &st,
            io: &io,
            res: &res,
            inputs,
            outputs,
            prims: Vec::new(),
            mesh_stride: 0,
        })
        .expect("lower");
        if let Ok(mut v) =
            validator::Validator::load(validator::Validator::default_path().as_deref())
        {
            let mut copy = l.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        HostShader {
            stage: native.stage,
            dxil: l.dxil,
            user_data: l.user_data,
            samplers: l.samplers,
            static_samplers: Vec::new(),
            root_cbvs: l.root_cbvs,
            root_srvs: l.root_srvs,
            root_uavs: l.root_uavs,
            root_indexed_views: res.root_indexed_views,
        }
    };

    // Pass-through full-screen vertex shader (attributes in v4..v7;
    // v0..v3 hold hardware ids).
    let vs_code: [u32; 3] = [
        0xF800_08CF,
        0x0706_0504, // exp pos0, v4, v5, v6, v7 done
        0xBF81_0000, // s_endpgm
    ];
    let vs_native = NativeProgram {
        stage: HwStage::Vs,
        wave64: true,
        vgprs: 8,
        layout: Vec::new(),
        used: Vec::new(),
        io: StageIo::Vs {
            inputs: vec![VsInput {
                usage: Usage::Generic,
                row: 0,
                mask: 0xF,
                vgpr: 4,
            }],
            outputs: Vec::new(),
        },
        code: vs_code.iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    let vs = to_host(
        &vs_native,
        vec![pos_sig("POSITION", 0, 0)],
        vec![pos_sig("SV_Position", 3, 4)],
    );

    // Narrow EXEC before the title's wrap-around POPS wait loop. Lanes
    // with SV_Position.x >= 2.0 fall through the branch and export their
    // loop count in s12. The packer read and s_setreg adapt the upstream
    // regression to this tree's ordered-section detection.
    let ps_code: [u32; 31] = [
        0xBE8C_0380, // s_mov_b32 s12, 0
        0xBE94_047E, // s_mov_b64 s[20:21], exec
        0x7C28_00F4, // v_cmpx_gt_f32 exec, 2.0, v0 (active for x < 2.0)
        0x9382_FF09,
        0x000A_0000, // s_bfe_u32 s2, s9, lit(0x000a0000) (collision id)
        0x9385_FF09,
        0x000A_0010, // s_bfe_u32 s5, s9, lit(0x000a0010) (wave id)
        0x9390_FF09,
        0x0002_001C, // s_bfe_u32 s16, s9, lit(0x0002001c) (packer)
        0xB990_1019, // s_setreg_b32 hwreg(HW_REG_POPS_PACKER, 0, 3), s16
        0xBE84_0702, // s_not_b32 s4, s2
        0x9000_9F09, // s_lshr_b32 s0, s9, 31 (overlap bit)
        0x8105_0405, // s_add_i32 s5, s5, s4
        0xBF06_8000, // s_cmp_eq_u32 s0, 0
        0x8580_807E, // s_cselect_b64 s[0:1], exec, 0
        0x8102_04EF, // s_add_i32 s2, src_pops_exiting_wave_id, s4
        0xBF08_0502, // s_cmp_gt_u32 s2, s5
        0x8582_807E, // s_cselect_b64 s[2:3], exec, 0
        0x8880_0200, // s_or_b64 s[0:1], s[0:1], s[2:3]
        0x87EA_007E, // s_and_b64 vcc, exec, s[0:1]
        0xBF87_0005, // s_cbranch_vccnz +5
        0xBF8E_FFFF, // s_sleep 0xffff
        0x810C_810C, // s_add_i32 s12, s12, 1
        0x8100_04EF, // s_add_i32 s0, src_pops_exiting_wave_id, s4
        0xBF0A_0005, // s_cmp_lt_u32 s5, s0
        0xBF84_FFFB, // s_cbranch_scc0 -5
        0xBEFE_0414, // s_mov_b64 exec, s[20:21]
        0x7E08_0C0C, // v_cvt_f32_u32 v4, s12
        0xF800_180F,
        0x0404_0404, // exp mrt0, v4, v4, v4, v4 done vm
        0xBF81_0000, // s_endpgm
    ];
    let ps_native = NativeProgram {
        stage: HwStage::Ps,
        wave64: true,
        vgprs: 8,
        layout: Vec::new(),
        used: Vec::new(),
        io: StageIo::Ps {
            inputs: Vec::new(),
            input_addr: 1 << 8, // SV_Position.x in v0
            db_shader_control: 1 << 16,
            patches: Vec::new(),
        },
        code: ps_code.iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    let ps = to_host(
        &ps_native,
        vec![pos_sig("SV_Position", 3, 4)],
        vec![pos_sig("SV_Target", 16, 0)],
    );

    let host = Host::new(true).expect("WARP host");
    let (root, pso) = host.pipeline(&vs, &ps).expect("pipeline");
    let pixels = host
        .draw(
            &root,
            &pso,
            &Draw {
                roots: Vec::new(),
                textures: &[],
                samplers: &[],
                vertices: &[
                    -1.0, -1.0, 0.0, 1.0, -1.0, 3.0, 0.0, 1.0, 3.0, -1.0, 0.0, 1.0,
                ],
                stride: 16,
                size: (4, 1),
                mesh_groups: 0,
            },
        )
        .expect("draw");

    // Active pixels skip the loop (0 iterations); inactive pixels enter
    // once and leave immediately. A zero seed makes them hit LOOP_LIMIT
    // (1 << 20), because wave_id == collision_id wraps the comparison.
    assert_eq!(pixels, vec![[0.0; 4], [0.0; 4], [1.0; 4], [1.0; 4]]);
}
