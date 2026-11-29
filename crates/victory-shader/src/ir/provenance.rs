//! Reaching definitions and scalar provenance on the machine SSA graph.

use std::collections::{BTreeSet, HashMap, VecDeque};

use super::{EXEC, Exit, Inst, Program, Reg, VCC, Value};
use crate::gfx10::Encoding;

const UNIFORM: u8 = 1;
const EXEC_MASK: u8 = 2;
const VCC_MASK: u8 = 4;
const LANE: u8 = 8;
const UNKNOWN: u8 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Provenance {
    UniformScalar,
    ExecDerived,
    VccDerived,
    LaneDerived,
    Mixed,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct BranchProvenance {
    pub provenance: Provenance,
    /// Equal decision if both halves reach the branch. Does not prove arrival.
    pub same_decision: bool,
}

#[derive(Default)]
struct Facts {
    definitions: BTreeSet<Value>,
    // A powerset retains the contributing classes through loops and nested joins.
    // Zero is the internal bottom; UNKNOWN absorbs all other classes at query time.
    origins: u8,
    unproven: bool,
}

struct Equation {
    inputs: Vec<Value>,
    phi: bool,
    seed: u8,
    unproven: bool,
}

pub struct ScalarProvenance {
    facts: HashMap<Value, Facts>,
}

impl ScalarProvenance {
    /// Analyze the SSA already built by the IR. The supplied SGPRs must have
    /// identical entry values in both halves (e.g. shared user data).
    pub fn analyze(program: &Program, shared_sgprs: &[u8]) -> Self {
        let mut equations = HashMap::new();
        for &(reg, value) in &program.inputs {
            let seed = match reg {
                Reg::S(r) if shared_sgprs.contains(&r) && r < VCC => UNIFORM,
                Reg::S(VCC | 107) => VCC_MASK,
                Reg::S(EXEC | 127) => EXEC_MASK,
                Reg::V(_) => LANE,
                _ => UNKNOWN,
            };
            equations.insert(
                value,
                Equation {
                    inputs: vec![],
                    phi: false,
                    seed,
                    unproven: false,
                },
            );
        }
        for block in &program.blocks {
            for phi in &block.phis {
                equations.insert(
                    phi.value,
                    Equation {
                        inputs: phi.args.clone(),
                        phi: true,
                        seed: 0,
                        // Different incoming edges can be taken by each half.
                        // This pass does not prove agreement on phi edge selection.
                        unproven: true,
                    },
                );
            }
            for inst in &block.insts {
                for &(reg, value) in &inst.writes {
                    equations.insert(value, equation(inst, reg));
                }
            }
        }

        let mut facts: HashMap<_, _> = equations.keys().map(|&v| (v, Facts::default())).collect();
        let mut users: HashMap<Value, Vec<Value>> = HashMap::new();
        for (&value, eq) in &equations {
            for &input in &eq.inputs {
                users.entry(input).or_default().push(value);
            }
        }
        let mut queue: VecDeque<_> = equations.keys().copied().collect();
        while let Some(value) = queue.pop_front() {
            let eq = &equations[&value];
            let mut origins = eq.seed;
            let mut unproven = eq.unproven;
            let mut definitions = BTreeSet::new();
            if !eq.phi {
                // An instruction kills the preceding definition of its destination.
                definitions.insert(value);
            }
            for input in &eq.inputs {
                let input_origins = facts.get(input).map_or(UNKNOWN, |f| f.origins);
                origins = if eq.phi {
                    origins | input_origins
                } else {
                    combine_operands(origins, input_origins)
                };
                if let Some(f) = facts.get(input) {
                    unproven |= f.unproven;
                    if eq.phi {
                        definitions.extend(&f.definitions);
                    }
                }
            }
            let old = facts.get_mut(&value).unwrap();
            if (old.origins, old.unproven, &old.definitions) != (origins, unproven, &definitions) {
                *old = Facts {
                    definitions,
                    origins,
                    unproven,
                };
                queue.extend(users.get(&value).into_iter().flatten().copied());
            }
        }
        Self { facts }
    }

    /// Concrete SSA definitions reaching this value through any phi edges.
    pub fn reaching_definitions(&self, value: Value) -> Option<&BTreeSet<Value>> {
        self.facts.get(&value).map(|f| &f.definitions)
    }

    pub fn provenance(&self, value: Value) -> Provenance {
        classify(self.facts.get(&value).map_or(0, |f| f.origins))
    }

    pub fn branch(&self, program: &Program, block: usize) -> Option<BranchProvenance> {
        let block = program.blocks.get(block)?;
        if !matches!(block.exit, Exit::Branch { .. }) {
            return None;
        }
        let inst = block.insts.last()?;
        let (origins, unproven) = match inst.name() {
            "s_cbranch_execz" | "s_cbranch_execnz" => (EXEC_MASK, true),
            "s_cbranch_vccz" | "s_cbranch_vccnz" => (VCC_MASK, true),
            "s_cbranch_scc0" | "s_cbranch_scc1" => inst
                .read(Reg::Scc)
                .and_then(|v| self.facts.get(&v))
                .map_or((UNKNOWN, true), |f| (f.origins, f.unproven)),
            _ => (UNKNOWN, true),
        };
        let provenance = classify(origins);
        Some(BranchProvenance {
            provenance,
            same_decision: provenance == Provenance::UniformScalar && !unproven,
        })
    }
}

fn classify(origins: u8) -> Provenance {
    match origins {
        0 => Provenance::Unknown,
        n if n & UNKNOWN != 0 => Provenance::Unknown,
        UNIFORM => Provenance::UniformScalar,
        EXEC_MASK => Provenance::ExecDerived,
        VCC_MASK => Provenance::VccDerived,
        LANE => Provenance::LaneDerived,
        _ => Provenance::Mixed,
    }
}

fn combine_operands(left: u8, right: u8) -> u8 {
    if left == 0 || right == 0 {
        return 0;
    }
    // Uniform operands contribute no mask or lane dependency. The result
    // can be uniform only if both inputs have a uniform alternative.
    ((left | right) & !UNIFORM) | (left & right & UNIFORM)
}

fn equation(inst: &Inst, reg: Reg) -> Equation {
    let mut eq = Equation {
        inputs: vec![],
        phi: false,
        seed: 0,
        unproven: false,
    };
    match reg {
        Reg::V(_) => eq.seed = LANE,
        Reg::S(VCC | 107) => eq.seed = VCC_MASK,
        Reg::S(EXEC | 127) => eq.seed = EXEC_MASK,
        _ => {
            let name = inst.name();
            if matches!(name, "v_readlane_b32" | "v_readfirstlane_b32") {
                eq.seed = LANE;
            } else if matches!(inst.machine.encoding, Encoding::Smem) && name.contains("_load_") {
                // The address gives the nominal origin. The pass does not prove
                // that two independent memory reads observe the same value.
                eq.unproven = true;
                scalar_inputs(inst, &mut eq);
            } else if deterministic_scalar(inst) {
                scalar_inputs(inst, &mut eq);
            } else {
                eq.seed = UNKNOWN;
            }
        }
    }
    eq
}

fn scalar_inputs(inst: &Inst, eq: &mut Equation) {
    eq.inputs.extend(inst.reads.iter().map(|&(_, value)| value));
    eq.seed = UNIFORM;
}

fn deterministic_scalar(inst: &Inst) -> bool {
    use Encoding::{Sop1, Sop2, Sopc, Sopk};
    let name = inst.name();
    if !matches!(inst.machine.encoding, Sop1 | Sop2 | Sopc | Sopk) || name == "s_mov_fed_b32" {
        return false;
    }
    let stem = name.split('_').nth(1).unwrap_or("");
    matches!(
        stem,
        "mov"
            | "movk"
            | "cmov"
            | "cmovk"
            | "cmp"
            | "cmpk"
            | "bitcmp0"
            | "bitcmp1"
            | "cselect"
            | "add"
            | "addc"
            | "addk"
            | "sub"
            | "subb"
            | "mul"
            | "mulk"
            | "min"
            | "max"
            | "and"
            | "or"
            | "xor"
            | "nand"
            | "nor"
            | "xnor"
            | "andn2"
            | "orn2"
            | "not"
            | "lshl"
            | "lshr"
            | "ashr"
            | "lshl1"
            | "lshl2"
            | "lshl3"
            | "lshl4"
            | "bfe"
            | "bfi"
            | "bfm"
            | "abs"
            | "absdiff"
            | "bcnt0"
            | "bcnt1"
            | "bitset0"
            | "bitset1"
            | "bitreplicate"
            | "brev"
            | "ff0"
            | "ff1"
            | "flbit"
            | "sext"
            | "pack"
            | "wqm"
            | "quadmask"
    ) || name.contains("saveexec")
        || name.contains("wrexec")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::build;

    const END: u32 = 0xBF81_0000;
    const CMP: u32 = 0xBF06_8002; // s_cmp_eq_u32 s2, 0
    const MOV_CONST: u32 = 0xBE82_0381; // s_mov_b32 s2, 1
    const MOV_EXEC: u32 = 0xBE82_037E; // s_mov_b32 s2, exec_lo
    const MOV_VCC: u32 = 0xBE82_036A; // s_mov_b32 s2, vcc_lo

    fn program(words: &[u32]) -> Program {
        let code: Vec<_> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        build(&code, true, 8).unwrap()
    }

    fn branch(provenance: Provenance, same_decision: bool) -> Option<BranchProvenance> {
        Some(BranchProvenance {
            provenance,
            same_decision,
        })
    }

    #[test]
    fn straight_line_branch_uses_the_last_definition_and_tracks_mask_origin() {
        for (word, origin, equal) in [
            (MOV_CONST, Provenance::UniformScalar, true),
            (MOV_EXEC, Provenance::ExecDerived, false),
            (MOV_VCC, Provenance::VccDerived, false),
            (0xBE82_0300, Provenance::Unknown, false), // s_mov_b32 s2, s0
        ] {
            let p = program(&[MOV_EXEC, word, CMP, 0xBF85_0001, END, END]);
            let a = ScalarProvenance::analyze(&p, &[]);
            let insts = &p.blocks[0].insts;
            let read = insts[2].read(Reg::S(2)).unwrap();
            let last_write = insts[1].write(Reg::S(2)).unwrap();
            assert_eq!(
                a.reaching_definitions(read),
                Some(&BTreeSet::from([last_write]))
            );
            assert_eq!(a.branch(&p, 0), branch(origin, equal));
        }
        let p = program(&[0xBE82_0300, CMP, 0xBF85_0001, END, END]);
        assert_eq!(
            ScalarProvenance::analyze(&p, &[0]).branch(&p, 0),
            branch(Provenance::UniformScalar, true)
        );
    }

    #[test]
    fn diamond_tracks_both_definitions_without_assuming_phi_edge_agreement() {
        for (alternative, origin) in [
            (MOV_CONST, Provenance::UniformScalar),
            (MOV_EXEC, Provenance::Mixed),
            (0xBE82_0300, Provenance::Unknown),
        ] {
            let p = program(&[
                MOV_CONST,
                0xBF88_0001,
                alternative,
                CMP,
                0xBF85_0001,
                END,
                END,
            ]);
            let a = ScalarProvenance::analyze(&p, &[]);
            let phi = &p.blocks[2].phis[0];
            assert_eq!(phi.reg, Reg::S(2));
            assert_eq!(
                a.reaching_definitions(phi.value),
                Some(&phi.args.iter().copied().collect())
            );
            assert_eq!(a.provenance(phi.value), origin);
            assert_eq!(a.branch(&p, 0), branch(Provenance::ExecDerived, false));
            assert_eq!(a.branch(&p, 2), branch(origin, false));
        }
    }

    #[test]
    fn backedge_definitions_reach_the_header_and_the_exit() {
        let p = program(&[
            MOV_CONST,
            CMP,
            0xBF85_0002, // loop header: branch to exit
            0x8902_7E02, // s_xor_b32 s2, s2, exec_lo (loop-carried s2)
            0xBF82_FFFC, // backedge to CMP
            CMP,
            0xBF85_0001,
            END,
            END,
        ]);
        let a = ScalarProvenance::analyze(&p, &[]);
        let phi = &p.blocks[1].phis[0];
        let expected = BTreeSet::from([
            p.blocks[0].insts[0].write(Reg::S(2)).unwrap(),
            p.blocks[2].insts[0].write(Reg::S(2)).unwrap(),
        ]);
        assert_eq!(a.reaching_definitions(phi.value), Some(&expected));
        let backedge = &p.blocks[2].insts[0];
        assert_eq!(backedge.read(Reg::S(2)), Some(phi.value));
        assert_eq!(
            a.provenance(backedge.write(Reg::S(2)).unwrap()),
            Provenance::ExecDerived
        );
        assert_eq!(a.branch(&p, 1), branch(Provenance::Mixed, false));
        assert_eq!(a.branch(&p, 3), branch(Provenance::Mixed, false));
    }

    #[test]
    fn lane_read_flows_into_scc() {
        let p = program(&[
            0xD760_0002,
            0x0000_0101, // v_readlane_b32 s2, v1, s0 (not a parked scalar)
            CMP,
            0xBF85_0001,
            END,
            END,
        ]);
        assert_eq!(p.blocks[0].insts[0].name(), "v_readlane_b32");
        assert_eq!(
            ScalarProvenance::analyze(&p, &[]).branch(&p, 0),
            branch(Provenance::LaneDerived, false)
        );
    }

    /// Offline diagnostic. Set SCALAR_CFG_PROBE to the shader container.
    #[test]
    #[ignore]
    fn scalar_cfg_probe() {
        use crate::dxbc::{Container, FourCC};
        use crate::native::StageIo;

        let path = std::env::var("SCALAR_CFG_PROBE").expect("SCALAR_CFG_PROBE");
        let bytes = std::fs::read(&path).unwrap();
        let container = Container::parse(&bytes).unwrap();
        let part = container
            .part(FourCC::DXIL)
            .or(container.part(FourCC::ACCC))
            .unwrap();
        let entry = crate::native_programs(part.data)
            .unwrap()
            .into_iter()
            .find(|p| matches!(p.io, StageIo::Cs(_)))
            .unwrap();
        let StageIo::Cs(io) = entry.io else {
            unreachable!()
        };
        let shared: Vec<_> = (0..io.user_sgprs())
            .chain(io.system_sgprs().0.into_iter().flatten())
            .collect();
        let p = crate::spill::build(&entry).unwrap();
        let a = ScalarProvenance::analyze(&p, &shared);
        let u2 = match p.blocks.len() {
            658 => [623, 625],
            240 => [219, 221],
            n => panic!("unexpected CFG ({n} blocks) for {path}"),
        };
        for (start, stop) in [(0, 18), (18, u2[0]), (18, u2[1])] {
            let mut pending = vec![start];
            let mut seen = BTreeSet::new();
            let mut exits = Vec::new();
            let mut counts = std::collections::BTreeMap::new();
            let mut first_unproven_scc = None;
            while let Some(b) = pending.pop() {
                if b == stop || !seen.insert(b) {
                    continue;
                }
                let block = &p.blocks[b];
                let successors = block.exit.successors();
                if successors.is_empty() {
                    exits.push(b);
                }
                pending.extend(successors);
                if let Some(result) = a.branch(&p, b) {
                    *counts.entry(result).or_insert(0) += 1;
                    if !result.same_decision
                        && let Some(scc) = block.insts.last().unwrap().read(Reg::Scc)
                    {
                        let witness = (b, result, a.reaching_definitions(scc).unwrap().len());
                        first_unproven_scc =
                            first_unproven_scc.min(Some(witness)).or(Some(witness));
                    }
                }
            }
            eprintln!(
                "B{start}→B{stop}: {counts:?}, exits before target {exits:?}, first unproven SCC {first_unproven_scc:?}; target {:?}",
                a.branch(&p, stop)
            );
        }
    }
}
