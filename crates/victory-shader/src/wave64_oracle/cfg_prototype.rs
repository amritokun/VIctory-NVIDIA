//! Synthetic CFG runner, independent of emit/lower.
use super::*;

const DONE: u32 = 11;
const NO_EDGE: u32 = u32::MAX;
const NO_PARTNER: u32 = 1;
const WRONG_EDGE: u32 = 2;
const ROWS: u64 = 0xffff_0000_ffff_0000;
const WORDS: usize = 16 + 64 * 4;

#[derive(Clone, Copy)]
struct Case {
    exec: u64,
    lane: usize,
    fault: u32,
}

const CASES: [Case; 6] = [
    Case {
        exec: LOW,
        lane: 0,
        fault: 0,
    },
    Case {
        exec: HIGH,
        lane: 31,
        fault: 0,
    },
    Case {
        exec: LOW,
        lane: 32,
        fault: 0,
    },
    Case {
        exec: 0,
        lane: 63,
        fault: 0,
    },
    Case {
        exec: HIGH,
        lane: 31,
        fault: NO_PARTNER,
    },
    Case {
        exec: LOW,
        lane: 32,
        fault: WRONG_EDGE,
    },
];

fn oracle_branch(w: &mut ConsoleWave64, from: u32, cond: Condition, to: u32) -> u32 {
    w.pc = u64::from(from) * 4;
    w.step(Op::Branch(cond, (to as i16) - (from as i16) - 1))
        .unwrap();
    (w.pc / 4) as u32
}

fn oracle(case: Case) -> [u32; WORDS] {
    let mut out = [0; WORDS];
    if case.fault != 0 {
        out[0] = case.fault;
        return out;
    }
    let mut w = fixture();
    w.exec = case.exec;
    let entry = oracle_branch(&mut w, 0, Condition::ExecNonzero, 2);
    out[1] = entry;
    w.step(Op::CmpLtU32 { a: 0, b: 1 }).unwrap();
    let cmp = oracle_branch(&mut w, 3, Condition::VccNonzero, 5);
    out[2] = cmp;
    w.step(Op::ReadLane {
        dst: 0,
        src: 0,
        lane: case.lane as u32,
    })
    .unwrap();
    w.scc = w.sgpr[0] >= 132; // synthetic unsigned scalar compare
    let scalar = oracle_branch(&mut w, 6, Condition::SccOne, 8);
    out[3] = scalar;
    out[4] = [10, 20][(entry - 1) as usize]
        + [100, 200][(cmp - 4) as usize]
        + [1000, 2000][(scalar - 7) as usize];
    out[5] = w.sgpr[0];
    w.step(Op::ReadFirstLane { dst: 1, src: 0 }).unwrap();
    out[6] = w.sgpr[1];

    w.exec = u64::MAX;
    w.step(Op::Mbcnt {
        dst: 2,
        bits: u32::MAX,
        add: 2,
        hi: false,
    })
    .unwrap();
    w.step(Op::Mbcnt {
        dst: 2,
        bits: u32::MAX,
        add: 2,
        hi: true,
    })
    .unwrap();
    w.step(Op::Permlane {
        dst: 1,
        src: 0,
        selectors: 0,
        x16: true,
        fi: false,
        bc: false,
    })
    .unwrap();
    w.exec = ROWS;
    w.step(Op::Permlane {
        dst: 1,
        src: 0,
        selectors: u64::MAX,
        x16: true,
        fi: true,
        bc: false,
    })
    .unwrap();

    w.exec = u64::MAX;
    let mut iteration = 0;
    loop {
        let active = w.exec;
        for i in 0..64 {
            if active & (1 << i) != 0 {
                w.vgpr[i][3] += 1;
            }
        }
        let survivors = (0..64)
            .filter(|i| (i % 4) > iteration)
            .fold(0, |mask, i| mask | (1 << i));
        w.step(Op::AndSaveExec {
            dst: 4,
            mask: survivors,
        })
        .unwrap();
        iteration += 1;
        if oracle_branch(&mut w, 10, Condition::ExecNonzero, 10) == DONE {
            break;
        }
    }
    out[7] = iteration;
    w.step(Op::ReadLane {
        dst: 2,
        src: 3,
        lane: case.lane as u32,
    })
    .unwrap();
    out[8] = w.sgpr[2];
    out[9] = 10;
    out[10] = w.vcc() as u32;
    out[11] = (w.vcc() >> 32) as u32;
    out[12] = u32::from(w.scc);
    for (lane, vgpr) in w.vgpr.iter().enumerate() {
        out[16 + lane * 4..20 + lane * 4].copy_from_slice(&[vgpr[0], vgpr[1], vgpr[2], vgpr[3]]);
    }
    out
}

struct Packet {
    pc: u32,
    predecessor: u32,
    exec: u32,
    vcc: u32,
}

struct ConsoleFlowWave64 {
    pc: u32,
    predecessor: u32,
    sgpr: [u32; 3],
    exec64: u64,
    vcc64: u64,
    scc: bool,
    vgpr: [[[u32; 4]; 32]; 2],
}

impl ConsoleFlowWave64 {
    fn new(case: Case) -> Self {
        Self {
            pc: 0,
            predecessor: NO_EDGE,
            sgpr: [0; 3],
            exec64: case.exec,
            vcc64: 0,
            scc: false,
            vgpr: array::from_fn(|h| array::from_fn(|i| [100 + (h * 32 + i) as u32, 999, 0, 0])),
        }
    }

    fn slot(&self, index: usize, reg: usize) -> u32 {
        self.vgpr[index / 32][index % 32][reg]
    }

    fn collect(&self, low: Packet, high: Option<Packet>) -> Result<(u64, u64), u32> {
        let high = high.ok_or(NO_PARTNER)?;
        for packet in [&low, &high] {
            if (packet.pc, packet.predecessor) != (self.pc, self.predecessor) {
                return Err(WRONG_EDGE);
            }
        }
        Ok((
            (u64::from(high.exec) << 32) | u64::from(low.exec),
            (u64::from(high.vcc) << 32) | u64::from(low.vcc),
        ))
    }

    fn run(mut self, case: Case) -> [u32; WORDS] {
        let mut out = [0; WORDS];
        let mut iteration = 0;
        while self.pc != DONE {
            let publish = |h: u32| {
                let exec = (self.exec64 >> (h * 32)) as u32;
                let vcc = if self.pc == 3 {
                    self.vgpr[h as usize]
                        .iter()
                        .enumerate()
                        .fold(0, |mask, (i, v)| {
                            mask | ((u32::from(v[0] < 999) << i) & exec)
                        })
                } else {
                    (self.vcc64 >> (h * 32)) as u32
                };
                Packet {
                    pc: self.pc,
                    predecessor: self.predecessor,
                    exec,
                    vcc,
                }
            };
            let mut high = (self.pc != 0 || case.fault != NO_PARTNER).then(|| publish(1));
            if self.pc == 3 && case.fault == WRONG_EDGE {
                high.as_mut().unwrap().predecessor ^= 1;
            }
            let (exec, vcc) = match self.collect(publish(0), high) {
                Ok(masks) => masks,
                Err(code) => {
                    let mut failure = [0; WORDS];
                    failure[0] = code;
                    return failure;
                }
            };
            let next = match self.pc {
                0 => {
                    if exec == 0 {
                        1
                    } else {
                        2
                    }
                }
                p @ (1 | 2) => {
                    out[1] = p;
                    3
                }
                3 => {
                    self.sgpr[2] = if self.predecessor == 1 { 10 } else { 20 };
                    self.vcc64 = vcc;
                    if vcc == 0 { 4 } else { 5 }
                }
                p @ (4 | 5) => {
                    out[2] = p;
                    6
                }
                6 => {
                    self.sgpr[2] += if self.predecessor == 4 { 100 } else { 200 };
                    self.sgpr[0] = self.slot(case.lane, 0);
                    self.scc = self.sgpr[0] >= 132;
                    if self.scc { 8 } else { 7 }
                }
                p @ (7 | 8) => {
                    out[3] = p;
                    9
                }
                9 => {
                    self.sgpr[2] += if self.predecessor == 7 { 1000 } else { 2000 };
                    self.sgpr[1] = self.slot(
                        if exec == 0 {
                            0
                        } else {
                            exec.trailing_zeros() as usize
                        },
                        0,
                    );
                    for h in 0..2 {
                        for l in 0..32 {
                            let source = if l < 16 { 16 } else { 15 };
                            self.vgpr[h][l][1] = self.vgpr[h][source][0];
                            self.vgpr[h][l][2] = (32 * h + l) as u32;
                        }
                    }
                    self.exec64 = u64::MAX;
                    10
                }
                10 => {
                    assert_eq!(self.predecessor, if iteration == 0 { 9 } else { 10 });
                    let mut remaining = 0;
                    for h in 0..2 {
                        for l in 0..32 {
                            let lane = 32 * h + l;
                            if exec & (1 << lane) != 0 {
                                self.vgpr[h][l][3] += 1;
                                if l % 4 > iteration {
                                    remaining |= 1 << lane;
                                }
                            }
                        }
                    }
                    iteration += 1;
                    self.exec64 = remaining;
                    self.scc = remaining != 0;
                    if self.scc { 10 } else { DONE }
                }
                _ => unreachable!(),
            };
            self.predecessor = self.pc;
            self.pc = next;
        }
        out[4..13].copy_from_slice(&[
            self.sgpr[2],
            self.sgpr[0],
            self.sgpr[1],
            iteration as u32,
            self.slot(case.lane, 3),
            self.predecessor,
            self.vcc64 as u32,
            (self.vcc64 >> 32) as u32,
            u32::from(self.scc),
        ]);
        for (i, regs) in self.vgpr.into_iter().flatten().enumerate() {
            out[16 + i * 4..20 + i * 4].copy_from_slice(&regs);
        }
        out
    }
}

#[test]
fn cfg_oracle_and_split_cpu_agree() {
    assert_eq!(WAVE64_ORACLE_VERSION, 1);
    assert_eq!(
        &oracle(CASES[1])[1..10],
        &[2, 5, 7, 1220, 131, 132, 4, 4, 10]
    );
    assert_eq!(
        &oracle(CASES[3])[1..10],
        &[1, 4, 8, 2110, 163, 100, 4, 4, 10]
    );
    for (i, case) in CASES.into_iter().enumerate() {
        assert_eq!(
            ConsoleFlowWave64::new(case).run(case),
            oracle(case),
            "PROTOTYPE_BUG CPU {i}"
        );
    }
}

#[cfg(windows)]
#[test]
#[ignore = "requires DXC and a Wave32 GPU"]
fn cfg_gpu_watchdog() {
    for shape in ["SHAPE=0", "SHAPE=1", "SHAPE=2"] {
        guarded_gpu_test(
            "cfg_prototype.hlsl",
            "wave64_oracle::cfg_prototype::cfg_gpu_worker",
            &["-D", shape],
        );
    }
}

#[cfg(windows)]
#[test]
#[ignore = "guarded worker"]
fn cfg_gpu_worker() {
    use crate::emit::host::{Dispatch, Host, Root, View};
    use crate::emit::{HostShader, UserData, validator::Validator};
    use crate::{HwStage, RootType};

    let Some(path) = std::env::var_os("VICTORY_WAVE64_WATCHDOG_DXIL") else {
        return;
    };
    let shape = std::env::var("VICTORY_WAVE64_TEST_VARIANT").unwrap();
    let mut dxil = std::fs::read(path).unwrap();
    Validator::load(Validator::default_path().as_deref())
        .unwrap()
        .validate(&mut dxil)
        .unwrap();
    let shader = HostShader {
        stage: HwStage::Cs,
        dxil,
        user_data: vec![UserData {
            index: 0,
            slot: 0,
            root: RootType::Constants,
            dword: 0,
        }],
        samplers: vec![],
        static_samplers: vec![],
        root_cbvs: vec![],
        root_srvs: vec![],
        root_uavs: vec![],
        root_indexed_views: vec![],
    };
    let host = Host::new(false).unwrap();
    let (root, pipeline) = host.compute_pipeline(&shader).unwrap();
    if shape.starts_with("LAYOUT=") {
        let result = host
            .dispatch(
                &root,
                &pipeline,
                &Dispatch {
                    roots: vec![(0, Root::Constants(vec![0; 4]))],
                    views: &[View::RawUav(256)],
                    samplers: &[],
                    groups: [1, 1, 1],
                },
            )
            .unwrap();
        let mut waves = std::collections::BTreeMap::<u32, Vec<(u32, u32, u32)>>::new();
        for (thread, values) in result[0].chunks_exact(4).enumerate() {
            assert_eq!(values[0], thread as u32);
            assert!(values[2] < values[3]);
            if shape.as_bytes()[7] >= b'3' {
                assert_eq!(values[3], 32);
            }
            waves
                .entry(values[1])
                .or_default()
                .push((values[2], values[0], values[3]));
        }
        for (wave, lanes) in &mut waves {
            lanes.sort_unstable();
            assert!(lanes.windows(2).all(|p| p[0].0 < p[1].0));
            assert_eq!(Some(*wave), lanes.iter().map(|p| p.1).min());
            eprintln!(
                "{shape} wave={wave} width={} lane_to_thread={:?}",
                lanes[0].2,
                lanes.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>()
            );
        }
        return;
    }
    if shape == "WAIT_PROTOCOL=1" {
        for case in 0..15 {
            let result = host
                .dispatch(
                    &root,
                    &pipeline,
                    &Dispatch {
                        roots: vec![(0, Root::Constants(vec![case, 0, 0, 0]))],
                        views: &[View::RawUav(4)],
                        samplers: &[],
                        groups: [1, 1, 1],
                    },
                )
                .unwrap();
            let expected = super::wait_protocol::run(case);
            assert_eq!(result[0], expected, "WAIT_PROTOCOL case {case}");
            eprintln!(
                "WAIT_PROTOCOL case {case}: CPU={expected:?} GPU={:?}",
                result[0]
            );
        }
        return;
    }
    if shape == "GUEST_PRODUCERS=1" {
        for (exec, flags) in super::guest_producers::MASK_CASES {
            let result = host
                .dispatch(
                    &root,
                    &pipeline,
                    &Dispatch {
                        roots: vec![(
                            0,
                            Root::Constants(vec![exec as u32, (exec >> 32) as u32, flags, 0]),
                        )],
                        views: &[View::RawUav(36)],
                        samplers: &[],
                        groups: [1, 1, 1],
                    },
                )
                .unwrap();
            let cpu = super::guest_producers::mask_chain(exec, flags, false);
            let split = super::guest_producers::mask_chain(exec, flags, true);
            assert_eq!(cpu, split);
            assert_eq!(
                &result[0][..16],
                &cpu,
                "PROTOTYPE_BUG mask chain exec={exec:#018x} flags={flags:#x}"
            );
            eprintln!(
                "MASK_CHAIN exec={exec:#018x} flags={flags:#x} CPU={cpu:?} GPU={:?} PASS",
                &result[0][..16]
            );
            for (row, got) in result[0][16..32].chunks_exact(4).enumerate() {
                let lane = 16 * row as u32;
                let addend = 200 + 3 * lane;
                let candidates = [addend, addend + 100 + lane, addend + 115 + lane, 999];
                assert_eq!(got, candidates, "PROTOTYPE_BUG in DPP candidate projection");
                if exec == u64::MAX {
                    eprintln!(
                        "DPP_EDGE lane={lane} candidates={candidates:?} host={got:?} AMD_NATIVE=unavailable UNKNOWN"
                    );
                }
            }
            let cpu_loop = super::guest_producers::extracted_loop(exec, false);
            assert_eq!(cpu_loop, super::guest_producers::extracted_loop(exec, true));
            assert_eq!(&result[0][32..36], &cpu_loop, "PROTOTYPE_BUG CMPX loop");
            eprintln!(
                "CMPX_LOOP exec={exec:#018x} CPU={cpu_loop:?} GPU={:?} PASS",
                &result[0][32..36]
            );
        }
        return;
    }
    if shape == "LDS_FIXTURE=1" {
        let result = host
            .dispatch(
                &root,
                &pipeline,
                &Dispatch {
                    roots: vec![(0, Root::Constants(vec![0; 4]))],
                    views: &[View::RawUav(128)],
                    samplers: &[],
                    groups: [1, 1, 1],
                },
            )
            .unwrap();
        let expected = lds_reference();
        assert_eq!(result[0].len(), 128);
        for pair in result[0].chunks_exact(2) {
            assert_eq!(pair, expected, "PROTOTYPE_BUG LDS");
        }
        eprintln!("LDS_FIXTURE PASS: 64 lanes observed {expected:?}");
        return;
    }
    for (i, case) in CASES.into_iter().enumerate() {
        let expected = oracle(case);
        assert_eq!(
            ConsoleFlowWave64::new(case).run(case),
            expected,
            "PROTOTYPE_BUG CPU {i}"
        );
        let result = host
            .dispatch(
                &root,
                &pipeline,
                &Dispatch {
                    roots: vec![(
                        0,
                        Root::Constants(vec![
                            case.exec as u32,
                            (case.exec >> 32) as u32,
                            case.lane as u32,
                            case.fault,
                        ]),
                    )],
                    views: &[View::RawUav(WORDS as u32)],
                    samplers: &[],
                    groups: [1, 1, 1],
                },
            )
            .unwrap();
        assert_eq!(result[0].len(), WORDS);
        if result[0].as_slice() != expected {
            eprintln!(
                "header {:?}; first lanes {:?}",
                &result[0][..16],
                &result[0][16..48]
            );
        }
        for (word, (&observed, &reference)) in result[0].iter().zip(&expected).enumerate() {
            assert_eq!(
                observed, reference,
                "PROTOTYPE_BUG GPU {shape}, case {i}, word {word}"
            );
        }
        eprintln!("{shape}: case {i} parity PASS; status={}", result[0][0]);
    }
}

#[derive(Clone, Copy)]
enum LdsEffect {
    Write([u32; 2]),
    Atomic { or: u32, min: u32 },
}

#[derive(Default)]
struct LdsFixture {
    payload: [u32; 2],
    pending: [Option<LdsEffect>; 2],
    completed: [bool; 2],
    generation: u32,
}

impl LdsFixture {
    fn complete(&mut self, half: usize) {
        match self.pending[half].take() {
            Some(LdsEffect::Write(words)) => self.payload = words,
            Some(LdsEffect::Atomic { or, min }) => {
                self.payload[0] |= or;
                self.payload[1] = self.payload[1].min(min);
            }
            None => {}
        }
        self.completed[half] = true;
    }

    fn rendezvous(&mut self) -> Result<(), &'static str> {
        if !self.completed.into_iter().all(|done| done) {
            return Err("LDS_MODEL_BLOCKED: outstanding effects or missing wave");
        }
        self.completed = [false; 2];
        self.generation += 1;
        Ok(())
    }

    fn read(&self) -> Result<[u32; 2], &'static str> {
        if self.generation != 2 {
            return Err("LDS_MODEL_BLOCKED: READ before visibility rendezvous");
        }
        Ok(self.payload)
    }
}

fn lds_reference() -> [u32; 2] {
    let mut lds = LdsFixture::default();
    lds.pending[0] = Some(LdsEffect::Write([1, 99]));
    lds.complete(0);
    assert!(lds.rendezvous().is_err());
    lds.complete(1);
    lds.rendezvous().unwrap();
    lds.pending = [
        Some(LdsEffect::Atomic { or: 2, min: 40 }),
        Some(LdsEffect::Atomic { or: 4, min: 12 }),
    ];
    lds.complete(1);
    assert!(lds.rendezvous().is_err());
    assert!(lds.read().is_err());
    lds.complete(0);
    assert!(lds.read().is_err());
    lds.rendezvous().unwrap();
    lds.read().unwrap()
}

#[test]
fn lds_guarded_phases() {
    assert_eq!(lds_reference(), [7, 12]);
}

#[cfg(windows)]
#[test]
#[ignore = "requires DXC and a Wave32 GPU"]
fn lds_gpu_watchdog() {
    guarded_gpu_test(
        "lds_prototype.hlsl",
        "wave64_oracle::cfg_prototype::cfg_gpu_worker",
        &["-D", "LDS_FIXTURE=1"],
    );
}

#[cfg(windows)]
#[test]
#[ignore = "requires DXC and a D3D12 GPU"]
fn wave_layout_watchdog() {
    for shape in [
        "LAYOUT=0", "LAYOUT=1", "LAYOUT=2", "LAYOUT=3", "LAYOUT=4", "LAYOUT=5",
    ] {
        guarded_gpu_test(
            "wave_layout.hlsl",
            "wave64_oracle::cfg_prototype::cfg_gpu_worker",
            &["-D", shape],
        );
    }
}

#[test]
fn conditional_dpp_edge_model_covers_both_physical_widths() {
    use crate::gfx10::{Dpp, Encoding, Fields, Instruction, Operand};
    let inst = Instruction::new(0, Encoding::Vop2, 0x25, vec![0x4a04_04fa, 0xff09_1102]);
    assert_eq!(inst.name(), Some("v_add_nc_u32"));
    let Fields::Valu(v) = inst.fields(true) else {
        panic!("expected VALU")
    };
    assert_eq!(
        v.dpp,
        Some(Dpp::Row {
            ctrl: 0x111,
            row_mask: 15,
            bank_mask: 15,
            bound_ctrl: true,
            fi: false
        })
    );
    assert!(
        v.src
            .iter()
            .all(|op| matches!(op, Operand::Vector { reg: 2, .. }))
    );
    assert!(matches!(v.dst, Some(Operand::Vector { reg: 2, .. })));

    // Conditional on zero being confirmed. The guest row structure stays
    // fixed when its 64 logical lanes are stored in one or two host waves.
    for width in [32usize, 64] {
        for lane in 0..64usize {
            let local = lane % width;
            let inside = lane % 16 != 0;
            let safe = if inside { local - 1 } else { local };
            let guest_source = lane / width * width + safe;
            let src0 = if inside { 100 + guest_source } else { 0 };
            let out = 100 + lane + src0;
            assert_eq!(out, if inside { 199 + 2 * lane } else { 100 + lane });
        }
    }
}
