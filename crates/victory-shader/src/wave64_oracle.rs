//! Test-only RDNA 2 oracle. No lowering or decoder dependencies.

use std::array;

mod cfg_prototype;
mod guest_producers;
mod wait_protocol;

// Version 1 freezes all existing golden outcomes and unknown classifications.
const WAVE64_ORACLE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ConsoleWave64 {
    pc: u64,
    sgpr: [u32; 108], // vcc_lo and vcc_hi alias slots 106 and 107
    exec: u64,
    scc: bool,
    vgpr: [Vec<u32>; 64],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unknown {
    PermlaneInactive { x16: bool, fi: bool, bc: bool },
    Dpp8Inactive,
    Dpp16OutOfRangeWithWrite,
    DsSwizzleRotate,
    DsBpermuteScope,
}

#[derive(Clone, Copy)]
enum Condition {
    ExecZero,
    ExecNonzero,
    VccZero,
    VccNonzero,
    SccZero,
    SccOne,
}

#[derive(Clone, Copy)]
enum Dpp {
    Eight {
        select: [u8; 8],
        fi: bool,
    },
    Quad {
        select: [u8; 4],
        fi: bool,
        rows: u8,
        banks: u8,
    },
    RowShiftRight {
        by: u8,
        fi: bool,
        bc: bool,
    },
}

#[derive(Clone, Copy)]
enum Op {
    Branch(Condition, i16),
    AndSaveExec {
        dst: usize,
        mask: u64,
    },
    MovExec {
        pair: usize,
    },
    CmpLtU32 {
        a: usize,
        b: usize,
    },
    ReadLane {
        dst: usize,
        src: usize,
        lane: u32,
    },
    ReadFirstLane {
        dst: usize,
        src: usize,
    },
    Mbcnt {
        dst: usize,
        bits: u32,
        add: usize,
        hi: bool,
    },
    Permlane {
        dst: usize,
        src: usize,
        selectors: u64,
        x16: bool,
        fi: bool,
        bc: bool,
    },
    MovDpp {
        dst: usize,
        src: usize,
        control: Dpp,
    },
    Swizzle {
        dst: usize,
        src: usize,
        offset: u16,
    },
    Bpermute {
        dst: usize,
        src: usize,
        addr: usize,
        offset: u16,
    },
}

#[derive(Clone, Copy)]
enum BpermuteScope {
    Half32,
    Mod64,
}

impl ConsoleWave64 {
    fn new(nvgpr: usize) -> Self {
        Self {
            pc: 0,
            sgpr: [0; 108],
            exec: u64::MAX,
            scc: false,
            vgpr: array::from_fn(|_| vec![0; nvgpr]),
        }
    }

    fn pair(&self, lo: usize) -> u64 {
        u64::from(self.sgpr[lo]) | (u64::from(self.sgpr[lo + 1]) << 32)
    }

    fn write_pair(&mut self, lo: usize, value: u64) {
        self.sgpr[lo] = value as u32;
        self.sgpr[lo + 1] = (value >> 32) as u32;
    }

    fn vcc(&self) -> u64 {
        self.pair(106)
    }

    fn active(&self, lane: usize) -> bool {
        self.exec & (1 << lane) != 0
    }

    // Stage the entire instruction before writing. Unknowns leave the state untouched.
    fn vector<E>(
        &mut self,
        dst: usize,
        f: impl Fn(&Self, usize) -> Result<Option<u32>, E>,
    ) -> Result<(), E> {
        let mut writes = [None; 64];
        for (lane, write) in writes.iter_mut().enumerate() {
            if self.active(lane) {
                *write = f(self, lane)?;
            }
        }
        for (lane, value) in writes.into_iter().enumerate() {
            if let Some(value) = value {
                self.vgpr[lane][dst] = value;
            }
        }
        Ok(())
    }

    fn step(&mut self, op: Op) -> Result<(), Unknown> {
        self.step_with_bpermute(op, None)
    }

    // Explicitly selectable candidates, never an implicit decision about Scarlett.
    fn step_with_bpermute(&mut self, op: Op, scope: Option<BpermuteScope>) -> Result<(), Unknown> {
        let bytes = match op {
            Op::Branch(cond, displacement) => {
                let taken = match cond {
                    Condition::ExecZero => self.exec == 0,
                    Condition::ExecNonzero => self.exec != 0,
                    Condition::VccZero => self.vcc() == 0,
                    Condition::VccNonzero => self.vcc() != 0,
                    Condition::SccZero => !self.scc,
                    Condition::SccOne => self.scc,
                };
                self.pc = self.pc.wrapping_add(4);
                if taken {
                    self.pc = self.pc.wrapping_add_signed(i64::from(displacement) * 4);
                }
                return Ok(());
            }
            Op::AndSaveExec { dst, mask } => {
                self.write_pair(dst, self.exec);
                self.exec &= mask;
                self.scc = self.exec != 0;
                4
            }
            Op::MovExec { pair } => {
                self.exec = self.pair(pair);
                4
            }
            Op::CmpLtU32 { a, b } => {
                let mask = self.vgpr.iter().enumerate().fold(0, |mask, (lane, vf)| {
                    mask | (u64::from(self.active(lane) && vf[a] < vf[b]) << lane)
                });
                self.write_pair(106, mask);
                4
            }
            Op::ReadLane { dst, src, lane } => {
                self.sgpr[dst] = self.vgpr[(lane % 64) as usize][src];
                8
            }
            Op::ReadFirstLane { dst, src } => {
                let lane = if self.exec == 0 {
                    0
                } else {
                    self.exec.trailing_zeros()
                };
                self.sgpr[dst] = self.vgpr[lane as usize][src];
                4
            }
            Op::Mbcnt { dst, bits, add, hi } => {
                self.vector::<Unknown>(dst, |w, lane| {
                    let prefix = (1u64 << lane) - 1;
                    let prefix_word = (prefix >> if hi { 32 } else { 0 }) as u32;
                    Ok(Some(
                        w.vgpr[lane][add].wrapping_add((bits & prefix_word).count_ones()),
                    ))
                })?;
                8
            }
            Op::Permlane {
                dst,
                src,
                selectors,
                x16,
                fi,
                bc,
            } => {
                self.vector::<Unknown>(dst, |w, lane| {
                    let pos = ((selectors >> ((lane % 16) * 4)) & 15) as usize;
                    let from = ((lane & !15) ^ if x16 { 16 } else { 0 }) + pos;
                    if !w.active(from) && !fi {
                        return Err(Unknown::PermlaneInactive { x16, fi, bc });
                    }
                    Ok(Some(w.vgpr[from][src]))
                })?;
                8
            }
            Op::MovDpp { dst, src, control } => {
                self.vector::<Unknown>(dst, |w, lane| {
                    let from = match control {
                        Dpp::Eight { select, fi } => {
                            let from = lane / 8 * 8 + usize::from(select[lane % 8] & 7);
                            if !w.active(from) && !fi {
                                return Err(Unknown::Dpp8Inactive);
                            }
                            return Ok(Some(w.vgpr[from][src]));
                        }
                        Dpp::Quad {
                            select,
                            rows,
                            banks,
                            ..
                        } => {
                            if rows & (1 << (lane / 16)) == 0 || banks & (1 << (lane % 16 / 4)) == 0
                            {
                                return Ok(None);
                            }
                            lane / 4 * 4 + usize::from(select[lane % 4] & 3)
                        }
                        Dpp::RowShiftRight { by, bc, .. } => {
                            if usize::from(by) > lane % 16 {
                                return if bc {
                                    Err(Unknown::Dpp16OutOfRangeWithWrite)
                                } else {
                                    Ok(None)
                                };
                            }
                            lane - usize::from(by)
                        }
                    };
                    let fi = match control {
                        Dpp::Quad { fi, .. } | Dpp::RowShiftRight { fi, .. } => fi,
                        Dpp::Eight { .. } => unreachable!(),
                    };
                    Ok(Some(if fi || w.active(from) {
                        w.vgpr[from][src]
                    } else {
                        0
                    }))
                })?;
                8
            }
            Op::Swizzle { dst, src, offset } => {
                if (0xc000..0xe000).contains(&offset) {
                    return Err(Unknown::DsSwizzleRotate);
                }
                self.vector::<Unknown>(dst, |w, lane| {
                    let base = lane & 32;
                    let local = lane & 31;
                    let mask = usize::from(offset & 31);
                    let from = if offset >= 0xe000 {
                        let reverse = (local as u8).reverse_bits() >> 3;
                        base | (usize::from(reverse) >> mask.count_ones()) | (local & mask)
                    } else if offset & 0x8000 != 0 {
                        (lane & !3) | usize::from((offset >> (2 * (lane & 3))) & 3)
                    } else {
                        let or = usize::from((offset >> 5) & 31);
                        let xor = usize::from((offset >> 10) & 31);
                        base | (((local & mask) | or) ^ xor)
                    };
                    Ok(Some(if w.active(from) { w.vgpr[from][src] } else { 0 }))
                })?;
                8
            }
            Op::Bpermute {
                dst,
                src,
                addr,
                offset,
            } => {
                let scope = scope.ok_or(Unknown::DsBpermuteScope)?;
                self.vector::<Unknown>(dst, |w, lane| {
                    let index = (w.vgpr[lane][addr].wrapping_add(u32::from(offset)) >> 2) as usize;
                    let from = match scope {
                        BpermuteScope::Half32 => (lane & 32) | (index & 31),
                        BpermuteScope::Mod64 => index & 63,
                    };
                    Ok(Some(if w.active(from) { w.vgpr[from][src] } else { 0 }))
                })?;
                8
            }
        };
        self.pc = self.pc.wrapping_add(bytes);
        Ok(())
    }
}

const EDGES: [usize; 8] = [0, 15, 16, 31, 32, 47, 48, 63];
const LOW: u64 = u32::MAX as u64;
const HIGH: u64 = LOW << 32;
const IDENTITY16: u64 = 0xfedc_ba98_7654_3210;
const SWAP_ADJACENT16: u64 = IDENTITY16 ^ 0x1111_1111_1111_1111;

fn fixture() -> ConsoleWave64 {
    let mut w = ConsoleWave64::new(4);
    for (i, regs) in w.vgpr.iter_mut().enumerate() {
        *regs = vec![100 + i as u32, 999, 0, 0];
    }
    w
}

#[test]
fn golden_branches_mask_and_scc() {
    for mask in [0, LOW, HIGH, u64::MAX] {
        for (cond, is_zero) in [(Condition::ExecZero, true), (Condition::ExecNonzero, false)] {
            let mut w = fixture();
            w.exec = mask;
            w.pc = 32;
            w.step(Op::Branch(cond, -4)).unwrap();
            assert_eq!(w.pc, if (mask == 0) == is_zero { 20 } else { 36 });
        }
        for (cond, is_zero) in [(Condition::VccZero, true), (Condition::VccNonzero, false)] {
            let mut w = fixture();
            w.exec = 0; // VCC is tested independently.
            w.write_pair(106, mask);
            w.step(Op::Branch(cond, 2)).unwrap();
            assert_eq!(w.pc, if (mask == 0) == is_zero { 12 } else { 4 });
        }
    }
    for scc in [false, true] {
        for (cond, target) in [(Condition::SccZero, !scc), (Condition::SccOne, scc)] {
            let mut w = fixture();
            w.exec = 0;
            w.scc = scc;
            w.step(Op::Branch(cond, 2)).unwrap();
            assert_eq!(w.pc, if target { 12 } else { 4 });
        }
    }
}

#[test]
fn golden_save_restore_and_compare() {
    for mask in [0, LOW, HIGH, u64::MAX] {
        let mut w = fixture();
        w.step(Op::AndSaveExec { dst: 4, mask }).unwrap();
        assert_eq!((w.pair(4), w.exec, w.scc), (u64::MAX, mask, mask != 0));
        w.step(Op::CmpLtU32 { a: 0, b: 1 }).unwrap();
        assert_eq!(w.vcc(), mask);
        assert_eq!(w.sgpr[107], (mask >> 32) as u32);
        w.step(Op::MovExec { pair: 4 }).unwrap();
        assert_eq!((w.exec, w.scc), (u64::MAX, mask != 0));
    }
}

#[test]
fn golden_readlane_and_empty_exec() {
    let mut w = fixture();
    for (exec, first) in [
        (0, 100),
        (1 << 47, 147),
        (HIGH, 132),
        (LOW, 100),
        (u64::MAX, 100),
    ] {
        w.exec = exec;
        for lane in EDGES {
            w.step(Op::ReadLane {
                dst: 2,
                src: 0,
                lane: lane as u32 + 64,
            })
            .unwrap();
            assert_eq!(w.sgpr[2], 100 + lane as u32);
        }
        w.step(Op::ReadFirstLane { dst: 3, src: 0 }).unwrap();
        assert_eq!(w.sgpr[3], first);
    }
}

#[test]
fn golden_mbcnt_low_and_high() {
    let mut w = fixture();
    w.step(Op::Mbcnt {
        dst: 2,
        bits: u32::MAX,
        add: 2,
        hi: false,
    })
    .unwrap();
    assert_eq!([w.vgpr[31][2], w.vgpr[32][2], w.vgpr[33][2]], [31, 32, 32]);
    w.step(Op::Mbcnt {
        dst: 2,
        bits: u32::MAX,
        add: 2,
        hi: true,
    })
    .unwrap();
    assert_eq!(w.vgpr.map(|regs| regs[2]), array::from_fn(|i| i as u32));
}

#[test]
fn golden_permlane_four_rows_fi_bc() {
    for x16 in [false, true] {
        for fi in [false, true] {
            for bc in [false, true] {
                let op = Op::Permlane {
                    dst: 1,
                    src: 0,
                    selectors: SWAP_ADJACENT16,
                    x16,
                    fi,
                    bc,
                };
                let mut w = fixture();
                w.step(op).unwrap();
                for lane in EDGES {
                    assert_eq!(
                        w.vgpr[lane][1],
                        100 + (lane ^ 1 ^ if x16 { 16 } else { 0 }) as u32
                    );
                }
                let mut w = fixture();
                w.exec = 1 << 31;
                let before = w.clone();
                if fi {
                    w.step(op).unwrap();
                    assert_eq!(w.vgpr[31][1], if x16 { 114 } else { 130 });
                    assert_eq!(w.vgpr[30][1], 999);
                } else {
                    assert_eq!(w.step(op), Err(Unknown::PermlaneInactive { x16, fi, bc }));
                    assert_eq!(w, before);
                }
            }
        }
    }
}

#[test]
fn golden_dpp_subset() {
    let mut w = fixture();
    w.step(Op::MovDpp {
        dst: 1,
        src: 0,
        control: Dpp::Eight {
            select: [7, 6, 5, 4, 3, 2, 1, 0],
            fi: false,
        },
    })
    .unwrap();
    for lane in EDGES {
        assert_eq!(w.vgpr[lane][1], 100 + (lane ^ 7) as u32);
    }
    let mut w = fixture();
    w.exec = 1 << 32 | 1 << 36;
    for fi in [false, true] {
        w.step(Op::MovDpp {
            dst: 1,
            src: 0,
            control: Dpp::Quad {
                select: [1, 0, 3, 2],
                fi,
                rows: 4,
                banks: 1,
            },
        })
        .unwrap();
        assert_eq!(w.vgpr[32][1], if fi { 133 } else { 0 });
        assert_eq!(w.vgpr[36][1], 999);
    }
    w.step(Op::MovDpp {
        dst: 1,
        src: 0,
        control: Dpp::RowShiftRight {
            by: 1,
            fi: false,
            bc: false,
        },
    })
    .unwrap();
    assert_eq!(w.vgpr[32][1], 133);
}

#[test]
fn golden_data_share_permute_candidates() {
    let mut w = fixture();
    w.step(Op::Swizzle {
        dst: 1,
        src: 0,
        offset: 0x401f,
    })
    .unwrap(); // xor 16
    for lane in EDGES {
        assert_eq!(w.vgpr[lane][1], 100 + (lane ^ 16) as u32);
    }
    w.exec = 1 << 32;
    w.step(Op::Swizzle {
        dst: 1,
        src: 0,
        offset: 0x80b1,
    })
    .unwrap(); // quad swaps 0↔1, 2↔3
    assert_eq!(w.vgpr[32][1], 0);
    w.exec = u64::MAX;
    w.step(Op::Swizzle {
        dst: 1,
        src: 0,
        offset: 0xe000,
    })
    .unwrap();
    assert_eq!([w.vgpr[1][1], w.vgpr[33][1]], [116, 148]);

    let mut w = fixture();
    w.vgpr[31][2] = 128;
    let op = Op::Bpermute {
        dst: 1,
        src: 0,
        addr: 2,
        offset: 0,
    };
    assert_eq!(w.step(op), Err(Unknown::DsBpermuteScope));
    assert_eq!(w.vgpr[31][1], 999);
    let mut half = w.clone();
    half.step_with_bpermute(op, Some(BpermuteScope::Half32))
        .unwrap();
    assert_eq!([half.vgpr[31][1], half.vgpr[32][1]], [100, 132]);
    w.step_with_bpermute(op, Some(BpermuteScope::Mod64))
        .unwrap();
    assert_eq!([w.vgpr[31][1], w.vgpr[32][1]], [132, 100]);
    w.exec = 1 << 31;
    w.step_with_bpermute(op, Some(BpermuteScope::Mod64))
        .unwrap();
    assert_eq!(w.vgpr[31][1], 0);
    assert_eq!(w.vgpr[32][1], 100);
}

#[cfg(windows)]
#[test]
#[ignore = "requires SDK DXC, D3D12 Wave32 hardware and Windows TDR"]
fn gpu_host_mapping_watchdog() {
    guarded_gpu_test(
        "host_mapping.hlsl",
        "wave64_oracle::gpu_host_mapping_worker",
        &[],
    );
}

#[cfg(windows)]
fn guarded_gpu_test(source: &str, worker: &str, defines: &[&str]) {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let dxc = std::env::var_os("WAVE64_DXC").expect("set WAVE64_DXC to the SDK dxc.exe");
    // A missing TdrLevel uses the Windows default (recovery). Query the key
    // itself so an inaccessible registry cannot be mistaken for that default.
    let tdr = Command::new("reg.exe")
        .args([
            "query",
            r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
        ])
        .output()
        .unwrap();
    assert!(
        tdr.status.success(),
        "could not verify the TDR configuration"
    );
    let config = String::from_utf8_lossy(&tdr.stdout);
    for line in config.lines() {
        let mut fields = line.split_whitespace();
        match fields.next().map(str::to_ascii_lowercase).as_deref() {
            Some("tdrlevel") => assert_eq!(fields.last(), Some("0x3"), "TDR recovery disabled"),
            Some("tdrdebugmode") => assert!(
                matches!(fields.last(), Some("0x2" | "0x3")),
                "TDR requires automatic recovery"
            ),
            _ => {}
        }
    }
    let output =
        std::env::temp_dir().join(format!("victory-wave64-oracle-{}.dxil", std::process::id()));
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/wave64_oracle")
        .join(source);
    let status = Command::new(dxc)
        .args(["-T", "cs_6_6", "-E", "main", "-Fo"])
        .arg(&output)
        .args(defines)
        .arg(source)
        .status()
        .unwrap();
    assert!(status.success(), "DXC failed");
    let started = Instant::now();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", worker, "--ignored", "--nocapture"])
        .env("VICTORY_WAVE64_WATCHDOG_DXIL", &output)
        .env(
            "VICTORY_WAVE64_TEST_VARIANT",
            defines.last().copied().unwrap_or(""),
        )
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() >= Duration::from_secs(20) {
            child.kill().unwrap();
            child.wait().unwrap();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    std::fs::remove_file(output).unwrap();
    assert!(
        status.is_some_and(|s| s.success()),
        "host mapping failed or exceeded the 20 s watchdog"
    );
}

#[cfg(windows)]
#[test]
#[ignore = "worker launched only by gpu_host_mapping_watchdog"]
fn gpu_host_mapping_worker() {
    use crate::HwStage;
    use crate::emit::host::{Dispatch, Host, Root, View};
    use crate::emit::{HostShader, validator::Validator};

    let Some(path) = std::env::var_os("VICTORY_WAVE64_WATCHDOG_DXIL") else {
        return;
    };
    let mut dxil = std::fs::read(path).unwrap();
    Validator::load(Validator::default_path().as_deref())
        .unwrap()
        .validate(&mut dxil)
        .expect("DXIL validation before device submission");
    let shader = HostShader {
        stage: HwStage::Cs,
        dxil,
        user_data: vec![],
        samplers: vec![],
        static_samplers: vec![],
        root_cbvs: vec![],
        root_srvs: vec![],
        root_uavs: vec![],
        root_indexed_views: vec![],
    };
    let host = Host::new(false).unwrap();
    let (root, pso) = host.compute_pipeline(&shader).unwrap();
    let values = host
        .dispatch(
            &root,
            &pso,
            &Dispatch {
                roots: vec![(0, Root::Constants(vec![0]))],
                views: &[View::RawUav(21)],
                samplers: &[],
                groups: [1, 1, 1],
            },
        )
        .unwrap();
    let got = &values[0];
    assert_eq!(got[11], 32, "hardware wave size");

    let mut w = fixture();
    w.exec = HIGH & (!0u64 << 47);
    w.step(Op::ReadFirstLane { dst: 0, src: 0 }).unwrap();
    let first = w.sgpr[0];
    w.step(Op::ReadLane {
        dst: 1,
        src: 0,
        lane: 32,
    })
    .unwrap();
    let inactive_read = w.sgpr[1];
    let exec = (w.exec >> 32) as u32;
    w.pc = 0;
    w.step(Op::Branch(Condition::ExecNonzero, 1)).unwrap();
    let exec_path = if w.pc == 8 { 2 } else { 1 };
    w.exec = 0;
    w.step(Op::ReadFirstLane { dst: 0, src: 0 }).unwrap();
    let empty_first = w.sgpr[0];
    w.write_pair(106, 1 << 39);
    let vcc = (w.vcc() >> 32) as u32;
    w.pc = 0;
    w.step(Op::Branch(Condition::VccNonzero, 1)).unwrap();
    let vcc_path = if w.pc == 8 { 8 } else { 4 };
    w.pc = 0;
    w.scc = first == 147;
    w.step(Op::Branch(Condition::SccOne, 1)).unwrap();
    let scc_path = if w.pc == 8 { 32 } else { 16 };

    let mut permute = fixture();
    permute.vgpr[31][2] = 128;
    let op = Op::Bpermute {
        dst: 1,
        src: 0,
        addr: 2,
        offset: 0,
    };
    let mut half = permute.clone();
    half.step_with_bpermute(op, Some(BpermuteScope::Half32))
        .unwrap();
    permute
        .step_with_bpermute(op, Some(BpermuteScope::Mod64))
        .unwrap();

    let mut perm = fixture();
    perm.exec = 1 << 31;
    let mut fi_values = [0; 2];
    for (index, x16) in [false, true].into_iter().enumerate() {
        for bc in [false, true] {
            perm.step(Op::Permlane {
                dst: 1,
                src: 0,
                selectors: SWAP_ADJACENT16,
                x16,
                fi: true,
                bc,
            })
            .unwrap();
            fi_values[index] = perm.vgpr[31][1];
        }
    }
    let cases = [
        ("EXEC_HIGH_HOST", "4294934528", exec),
        ("VCC_HIGH_HOST", "128", vcc),
        ("READFIRSTLANE_HIGH_HOST", "147", first),
        ("READFIRSTLANE_EXEC_ZERO_HOST", "100", empty_first),
        (
            "BPERMUTE_HALF32_HOST_31",
            "100 per §10.4.4",
            half.vgpr[31][1],
        ),
        (
            "BPERMUTE_MOD64_HOST_31",
            "132 per §12.13 pseudocode",
            permute.vgpr[31][1],
        ),
        (
            "BPERMUTE_HALF32_HOST_32",
            "132 per §10.4.4",
            half.vgpr[32][1],
        ),
        (
            "BPERMUTE_MOD64_HOST_32",
            "100 per §12.13 pseudocode",
            permute.vgpr[32][1],
        ),
        ("PERMLANE_FI_HOST", "130", fi_values[0]),
        ("PERMLANEX16_FI_HOST", "114", fi_values[1]),
        ("WIDE_BRANCH_HOST", "42", exec_path + vcc_path + scc_path),
    ];
    for (i, (id, isa, cpu)) in cases.into_iter().enumerate() {
        let verdict = if got[i] == cpu { "PASS" } else { "CONFLICT" };
        eprintln!(
            "TEST_ID={id} ISA_EXPECTED={isa:?} CPU_ORACLE={cpu} GPU_OBSERVED={} {verdict}",
            got[i]
        );
        assert_eq!(got[i], cpu, "{id}");
    }
    eprintln!(
        "TEST_ID=BPERMUTE_NATIVE_31 ISA_EXPECTED=\"HALF32=100; MOD64=132\" CPU_ORACLE=\"two candidates\" GPU_OBSERVED=unavailable UNKNOWN"
    );
    for (i, name) in ["PERMLANE", "PERMLANEX16"].into_iter().enumerate() {
        for (case, (fi, bc)) in [(0, 0), (0, 1), (1, 0), (1, 1)].into_iter().enumerate() {
            let host = got[12 + 4 * i + case];
            if fi == 0 {
                eprintln!(
                    "TEST_ID={name}_FI{fi}_BC{bc} ISA_EXPECTED=ambiguous CPU_ORACLE=refused GPU_OBSERVED_HOST_CANDIDATE={host} GPU_OBSERVED_NATIVE=unavailable UNKNOWN"
                );
            } else {
                let cpu = fi_values[i];
                let verdict = if host == cpu { "PASS" } else { "CONFLICT" };
                eprintln!(
                    "TEST_ID={name}_FI{fi}_BC{bc}_HOST ISA_EXPECTED={cpu} CPU_ORACLE={cpu} GPU_OBSERVED={host} {verdict}"
                );
                assert_eq!(host, cpu);
            }
        }
    }
    let verdict = if got[20] == inactive_read {
        "PASS"
    } else {
        "CONFLICT"
    };
    eprintln!(
        "TEST_ID=READLANE_INACTIVE_HOST ISA_EXPECTED=132 CPU_ORACLE={inactive_read} GPU_OBSERVED={} {verdict}",
        got[20]
    );
    assert_eq!(got[20], inactive_read);
}
