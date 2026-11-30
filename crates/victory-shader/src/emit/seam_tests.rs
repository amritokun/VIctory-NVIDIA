//! `VICTORY_SEAM_LOADS` ([`super::seam_loads`]): accesses of several dwords
//! by title address lower, and validate, with each dword from its own page
//! when they cross one; unset, the translation is as before. On WARP (the
//! CPU's device, never the card) a copy of title memory laid out as an arena
//! shows the wrong result without the switch and the right one with it.
//!
//! Ported from BackseatDrivers-Unbound/VIctory-AMD-RT 9492b0d (GPL-3.0-or-later);
//! the WARP tests are ours.

use super::host::{Dispatch, Host, Root, View};
use super::intersect_tests::build_compute_shader;
use super::{HostShader, SEAM_LOADS_FOR_TESTS, Seams, parse_seams};
use crate::native::{
    ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
};

/// Per thread an address loaded from a buffer (title memory by address,
/// `resource::MEMORY`), then accesses of several dwords there.
fn program(accesses: &[u32]) -> Vec<u32> {
    let mut w = vec![
        0xBE85_0380, // s_mov_b32 s5, 0
        0xF408_0202,
        0xFA00_0000, // s_load_dwordx4 s[8:11], s[4:5], 0x0
        0x3428_0083, // v_lshlrev_b32 v20, 3, v0
        0xE034_1000,
        0x8002_0214, // buffer_load_dwordx2 v[2:3], v20, s[8:11], 0 offen
    ];
    w.extend(accesses);
    w.push(0xBF81_0000); // s_endpgm
    w
}

const VECTOR: &[u32] = &[
    0xDC38_8000,
    0x047D_0002, // global_load_dwordx4 v[4:7], v[2:3], off
    0xDC34_8010,
    0x087D_0002, // global_load_dwordx2 v[8:9], v[2:3], off offset:16
    0xDC78_8000,
    0x007D_0402, // global_store_dwordx4 v[2:3], v[4:7], off
    0xDC74_8020,
    0x007D_0802, // global_store_dwordx2 v[2:3], v[8:9], off offset:32
];

const SCALAR: &[u32] = &[
    0x7E20_0502, // v_readfirstlane_b32 s16, v2
    0x7E22_0503, // v_readfirstlane_b32 s17, v3
    0xF408_0508,
    0xFA00_0000, // s_load_dwordx4 s[20:23], s[16:17], 0x0
    0x7E10_0217, // v_mov_b32 v8, s23
    0xDC70_8000,
    0x007D_0802, // global_store_dword v[2:3], v8, off
];

fn native(words: &[u32]) -> NativeProgram {
    NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 22,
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
            kind: ResourceType::Srv,
            root: RootType::Table,
            table_offset_dwords: 0,
            lower_bound: 0,
            stride: 4,
            dwords: 4,
            user_data: 4,
            slot: 1,
        }],
        io: StageIo::Cs(ComputeIo {
            rsrc2: 5 << 1,
            threads: [32, 1, 1],
        }),
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    }
}

/// `native` translated with the switch as `mode` (`None`: unset).
fn translated(native: &NativeProgram, mode: Option<Seams>) -> HostShader {
    SEAM_LOADS_FOR_TESTS.with(|c| c.set(mode));
    let built = build_compute_shader(native);
    SEAM_LOADS_FOR_TESTS.with(|c| c.set(None));
    let (shader, _) = built.unwrap_or_else(|e| panic!("{mode:?}: {e:?}"));
    assert!(shader.root_srvs.contains(&super::SLOT_MEMORY), "{mode:?}: by address");
    assert!(shader.root_uavs.contains(&super::SLOT_FAULTS), "{mode:?}: the faults");
    shader
}

/// The DXIL of `accesses` with the switch as `mode` (`None`: unset).
fn dxil(accesses: &[u32], mode: Option<Seams>) -> Vec<u8> {
    translated(&native(&program(accesses)), mode).dxil
}

#[test]
fn the_switch_says_on_or_count() {
    assert_eq!(parse_seams(None, true), Seams::Off);
    assert_eq!(parse_seams(Some("0"), true), Seams::Off);
    assert_eq!(parse_seams(Some(" 1 "), false), Seams::On);
    assert_eq!(parse_seams(Some("count"), true), Seams::Count);
    // Counting needs a diagnostic build.
    assert_eq!(parse_seams(Some("count"), false), Seams::Off);
}

#[test]
fn vector_accesses_across_a_page_lower_with_each_dword_from_its_own() {
    let before = dxil(VECTOR, None);
    // Off is as unset: nothing of the switch in the translation.
    assert_eq!(dxil(VECTOR, Some(Seams::Off)), before);
    let on = dxil(VECTOR, Some(Seams::On));
    assert_ne!(on, before);
    assert!(on.len() > before.len(), "lookups per dword: {} vs {}", on.len(), before.len());
    if cfg!(feature = "diagnostics") {
        let count = dxil(VECTOR, Some(Seams::Count));
        assert_ne!(count, before);
        assert!(count.len() < on.len());
    }
}

#[test]
fn scalar_pieces_across_a_page_lower_with_each_dword_from_its_own() {
    let before = dxil(SCALAR, None);
    assert_eq!(dxil(SCALAR, Some(Seams::Off)), before);
    let on = dxil(SCALAR, Some(Seams::On));
    assert!(on.len() > before.len(), "lookups per dword: {} vs {}", on.len(), before.len());
}

/// A program whose title addresses come in user SGPRs: s[0:1] an address 8
/// bytes before the end of a 64 KiB page, s[2:3] another.
fn by_address(words: &[u32]) -> NativeProgram {
    let mut code = words.to_vec();
    code.push(0xBF81_0000); // s_endpgm
    NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 16,
        layout: vec![RootParam {
            root: RootType::Constants,
            table_offset_dwords: 0,
            sgprs: 4,
            base_register: 0,
            user_data: 0,
            slot: 0,
        }],
        used: Vec::new(),
        io: StageIo::Cs(ComputeIo {
            rsrc2: 4 << 1,
            threads: [32, 1, 1],
        }),
        code: code.iter().flat_map(|w| w.to_le_bytes()).collect(),
    }
}

const MARKS: [u32; 4] = [0xA0A0_0001, 0xB0B0_0002, 0xC0C0_0003, 0xD0D0_0004];

/// v[2:3] = s[0:1]; v4..v7 = [`MARKS`].
const SETUP: &[u32] = &[
    0x7E04_0200, // v_mov_b32 v2, s0
    0x7E06_0201, // v_mov_b32 v3, s1
    0x7E08_02FF,
    MARKS[0], // v_mov_b32 v4, MARKS[0]
    0x7E0A_02FF,
    MARKS[1], // v_mov_b32 v5, MARKS[1]
    0x7E0C_02FF,
    MARKS[2], // v_mov_b32 v6, MARKS[2]
    0x7E0E_02FF,
    MARKS[3], // v_mov_b32 v7, MARKS[3]
];

/// Title pages as the host lays them out in an arena: page 0x10 at the
/// arena's first 64 KiB, then page 0x50 (another title page), then page
/// 0x11, the one after 0x10 in title memory.
const PAGE: usize = 0x1_0000;
const PAGES: [(usize, usize); 3] = [(0x10, 0), (0x50, PAGE), (0x11, 2 * PAGE)];
/// 8 bytes before the end of title page 0x10.
const SEAM: u64 = 0x10_FFF8;

/// The arena's dwords after one group of `shader` ran on WARP, with
/// s[0:1] = [`SEAM`] and s[2:3] = the first byte of page 0x10, and dword 0
/// of the faults buffer (diagnostic builds: the accesses that crossed a
/// page). None without a WARP device.
fn on_warp(shader: &HostShader) -> Option<(Vec<u32>, u32)> {
    let mut directory = vec![0u32; 2 * (0x50 + 2)];
    for (page, start) in PAGES {
        directory[2 * page] = 1;
        directory[2 * page + 1] = start as u32;
    }
    let out = 0x10_0000u64;
    let mut ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
    for u in &shader.user_data {
        match (u.root, u.slot, u.dword) {
            (RootType::Constants, 0, 0) => ud[u.index as usize] = SEAM as u32,
            (RootType::Constants, 0, 1) => ud[u.index as usize] = (SEAM >> 32) as u32,
            (RootType::Constants, 0, 2) => ud[u.index as usize] = out as u32,
            (RootType::Constants, 0, 3) => ud[u.index as usize] = (out >> 32) as u32,
            (RootType::Other(super::USER_MEMORY_BASE), _, _) => ud[u.index as usize] = 0,
            _ => {}
        }
    }
    let _one = super::valu_tests::ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(host) = Host::new(true) else {
        eprintln!("no SM 6.6 WARP device; skipped");
        return None;
    };
    let (root, pso) = host.compute_pipeline(shader).unwrap_or_else(|e| panic!("compute_pipeline: {e}"));
    let views = host
        .dispatch(
            &root,
            &pso,
            &Dispatch {
                roots: vec![
                    (0, Root::Constants(ud)),
                    (1, Root::Uav(vec![0; super::MEMORY_FAULTS as usize])),
                    (2, Root::View { srv: true, data: directory }),
                ],
                views: &[View::RawUav(1), View::RawUav((3 * PAGE / 4) as u32)],
                samplers: &[],
                groups: [1, 1, 1],
            },
        )
        .unwrap_or_else(|e| panic!("dispatch: {e}"));
    let faults = views.last().expect("the faults")[0];
    Some((views[1].clone(), faults))
}

/// The arena's dword at byte `at` of title page `page`.
fn at(arena: &[u32], page: usize, at: usize) -> u32 {
    let start = PAGES.iter().find(|p| p.0 == page).expect("a page of the arena").1;
    arena[(start + at) / 4]
}

#[test]
fn a_store_across_a_page_writes_its_last_dwords_in_the_next_title_page_on_warp() {
    let mut words = SETUP.to_vec();
    words.extend([0xDC78_8000, 0x007D_0402]); // global_store_dwordx4 v[2:3], v[4:7], off
    let native = by_address(&words);
    let Some((before, _)) = on_warp(&translated(&native, None)) else { return };
    // Without the switch (the bug): dwords 2 and 3 went past the arena's
    // first 64 KiB, into page 0x50; page 0x11 got nothing.
    assert_eq!([at(&before, 0x10, PAGE - 8), at(&before, 0x10, PAGE - 4)], [MARKS[0], MARKS[1]]);
    assert_eq!([at(&before, 0x50, 0), at(&before, 0x50, 4)], [MARKS[2], MARKS[3]], "the bug, as it was");
    assert_eq!([at(&before, 0x11, 0), at(&before, 0x11, 4)], [0, 0]);
    let Some((on, crossed)) = on_warp(&translated(&native, Some(Seams::On))) else { return };
    // Diagnostic builds count each lane's crossing store (32 lanes).
    assert_eq!(crossed, if cfg!(feature = "diagnostics") { 32 } else { 0 });
    assert_eq!([at(&on, 0x10, PAGE - 8), at(&on, 0x10, PAGE - 4)], [MARKS[0], MARKS[1]]);
    assert_eq!([at(&on, 0x11, 0), at(&on, 0x11, 4)], [MARKS[2], MARKS[3]], "each dword in its own page");
    assert_eq!([at(&on, 0x50, 0), at(&on, 0x50, 4)], [0, 0], "another title page left alone");
}

#[test]
fn a_load_across_a_page_reads_its_last_dwords_from_the_next_title_page_on_warp() {
    let mut words = SETUP.to_vec();
    words.extend([
        0xDC70_8000,
        0x007D_0402, // global_store_dword v[2:3], v4, off
        0xDC70_8004,
        0x007D_0502, // global_store_dword v[2:3], v5, off offset:4
        0xDC70_8008,
        0x007D_0602, // global_store_dword v[2:3], v6, off offset:8
        0xDC70_800C,
        0x007D_0702, // global_store_dword v[2:3], v7, off offset:12
        0xBF8C_0070, // s_waitcnt vmcnt(0) lgkmcnt(0)
        0xDC38_8000,
        0x087D_0002, // global_load_dwordx4 v[8:11], v[2:3], off
        0xBF8C_0070, // s_waitcnt vmcnt(0) lgkmcnt(0)
        0x7E18_0202, // v_mov_b32 v12, s2
        0x7E1A_0203, // v_mov_b32 v13, s3
        0xDC78_8000,
        0x007D_080C, // global_store_dwordx4 v[12:13], v[8:11], off
    ]);
    let native = by_address(&words);
    let loaded = |arena: &[u32]| [0, 4, 8, 12].map(|b| at(arena, 0x10, b));
    let Some((before, _)) = on_warp(&translated(&native, None)) else { return };
    // The single dwords went each to its own page, both ways.
    assert_eq!([at(&before, 0x11, 0), at(&before, 0x11, 4)], [MARKS[2], MARKS[3]]);
    // Without the switch (the bug): the load's dwords 2 and 3 came from
    // page 0x50's place.
    assert_eq!(loaded(&before), [MARKS[0], MARKS[1], 0, 0], "the bug, as it was");
    let Some((on, _)) = on_warp(&translated(&native, Some(Seams::On))) else { return };
    assert_eq!(loaded(&on), MARKS, "each dword from its own page");
    if cfg!(feature = "diagnostics") {
        // Only counted: as without the switch, and the crossing load counted.
        let Some((count, crossed)) = on_warp(&translated(&native, Some(Seams::Count))) else { return };
        assert_eq!(loaded(&count), [MARKS[0], MARKS[1], 0, 0]);
        assert_eq!(crossed, 32);
    }
}
