//! A console wave64 compute program as a wave32 program in which each thread runs two of the
//! console's lanes, h and 32 + h, one after the other at every vector instruction ("two
//! slots").
//!
//! On a host of 32-lane waves a console wave of 64 otherwise runs as two host waves, which
//! exchange through group-shared memory and meet at group barriers, or, where no such form
//! translates, as two half-waves that do not exchange (approximate: a tile-wide result
//! becomes two half-tile ones), or not at all. A group of 64 threads (one console wave)
//! here becomes a host group of 32 threads (one host wave), and the program is rewritten so
//! that the rest of the translator sees an ordinary wave32 program:
//!
//! - Slot 0 is lanes 0-31 in v0..v(V-1), with the low dwords of the lane masks (EXEC's in
//!   `exec_lo`). Slot 1 is lanes 32-63 in v(V)..v(2V-1), with the high dwords (EXEC's in a
//!   free SGPR, [`Temps::xh`]).
//! - Scalar code is the console's. A 64-bit operation on bits (moves, selects, the logical
//!   operations and their `saveexec`/`wrexec` forms) becomes two 32-bit ones, so that each
//!   dword is a wave32 lane mask; SCC is set again from both dwords by an `s_or_b32`.
//! - A vector instruction runs twice: as it is for slot 0, and for slot 1 with its VGPRs
//!   moved by V, the high dwords of its lane masks, and EXEC's high dword in `exec_lo`,
//!   swapped in and out by `s_mov_b32` (which leaves SCC alone).
//! - A branch on EXEC or VCC (`s_cbranch_execz`...) tests both dwords, also without SCC.
//! - Cross-lane instructions: `v_readlane_b32` reads the slot of the lane named,
//!   `v_readfirstlane_b32` slot 0's first lane if slot 0 has a lane, else slot 1's, and
//!   `v_mbcnt_lo/hi_u32_b32` count all of slot 0's mask in slot 1. DPP, `v_permlane*` and
//!   `ds_swizzle_b32` never leave their half of 32 lanes, so stay within their slot.
//!
//! The caller structures the result with every branch taken wave-wide
//! ([`crate::structure::structure_wide`]), as the console takes them. One host wave holds
//! the whole console wave, so every lane is at every instruction (a cross-lane read finds
//! its lane there), with no group barrier.

use std::collections::HashMap;

use crate::gfx10::{self, Encoding, Fields, Instruction, NULL, Operand, Valu};
use crate::native::{HwStage, NativeProgram, StageIo};

/// Why a program does not take this form: where, and what.
pub type Refusal = (usize, &'static str);

const VCC: u8 = 106;
const VCC_HI: u8 = 107;
const EXEC: u8 = 126;
const EXEC_HI: u8 = 127;
/// Inline constants 0, 1 and -1.
const ZERO: u8 = 128;
const ONE: u8 = 129;
const MINUS_ONE: u8 = 193;
/// The source code of a literal.
const LITERAL: u32 = 0xFF;
/// SGPRs past the last one the program names, taken by the rewrite.
const TEMPS: u8 = 9;
/// The first trap temporary (`ttmp0`).
const TTMP: u8 = 108;

/// The SGPRs the rewrite keeps for itself, above every SGPR the program names.
#[derive(Debug, Clone, Copy)]
struct Temps {
    /// The console's EXEC, high dword.
    xh: u8,
    /// `exec_lo` while slot 1 runs.
    xs: u8,
    /// `vcc_lo` while slot 1 runs an instruction that reads or writes VCC unnamed.
    vs: u8,
    a: u8,
    b: u8,
    /// SCC kept across a select.
    k: u8,
    /// A dword written only to set SCC.
    t: u8,
    /// An even pair: EXEC as one 64-bit operand.
    p: u8,
}

/// A scalar source: an operand code (SGPR, special register, inline constant) or a literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Src {
    C(u8),
    Lit(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Label {
    /// The console instruction at this byte offset.
    At(usize),
    Local(u32),
}

#[derive(Debug)]
enum Item {
    Words(Vec<u32>),
    Label(Label),
    /// A SOPP branch (opcode) to a label.
    Branch(u16, Label),
    /// The `s_add_u32` (`s_sub_u32`: `sub`) of a literal to an `s_getpc_b64` value: its
    /// literal moved so that the address lands in the console's code, which follows the
    /// rewrite (the getpc's next instruction is at `pc` here, at `next` there).
    PcAdd {
        words: Vec<u32>,
        pc: Label,
        next: usize,
        sub: bool,
    },
}

/// One slot's copy of a vector instruction.
struct Copy {
    words: Vec<u32>,
    /// It reads or writes VCC without naming it.
    vcc: bool,
    /// It writes EXEC (`v_cmpx`).
    exec: bool,
}

/// How the host's thread ids give each slot its console thread ids.
#[derive(Debug, Clone, Copy)]
enum Ids {
    /// A group of one console wave: the host's group is the console's with dimension `d`
    /// halved; slot 1 is `half` further along it.
    Split { d: usize, half: u32 },
    /// A group of several console waves, each dimension a power of two (log2 of each): the
    /// host's group is one dimension of half the threads, and host thread i of host wave w
    /// (i = 32 w + h) is console thread 64 w + h in slot 0, 64 w + 32 + h in slot 1.
    Linear([u32; 3]),
}

/// Rewrites `native` (a console wave64 compute program whose thread group is whole console
/// waves) as the wave32 program described in the module notes, for a host group of half
/// its threads, one host wave per console wave.
pub fn rewrite(native: &NativeProgram) -> Result<NativeProgram, Refusal> {
    let StageIo::Cs(cs) = &native.io else {
        return Err((0, "a program that is not compute"));
    };
    if native.stage != HwStage::Cs || !native.wave64 {
        return Err((0, "a program that is not wave64 compute"));
    }
    let threads = cs.threads.iter().product::<u32>();
    if threads % 64 != 0 || threads > 1024 {
        return Err((0, "a thread group that is not whole console waves"));
    }
    if cs.rsrc2 & 1 != 0 {
        return Err((0, "scratch memory"));
    }
    // The console's lane t is x + X (y + Y z); t + 32 is one step of half the outermost
    // dimension of more than one thread.
    let ids = if threads == 64 {
        let d = (0..3)
            .rev()
            .find(|&d| cs.threads[d] > 1)
            .ok_or((0, "an empty thread group"))?;
        Ids::Split {
            d,
            half: cs.threads[d] / 2,
        }
    } else if cs.threads.iter().all(|n| n.is_power_of_two()) {
        Ids::Linear(cs.threads.map(u32::trailing_zeros))
    } else {
        return Err((
            0,
            "a group of several console waves whose sizes are not powers of two",
        ));
    };
    let v = u8::try_from(native.vgprs)
        .ok()
        .filter(|&v| (1..=128).contains(&v))
        .ok_or((0, "more than 128 VGPRs"))?;
    let list = gfx10::decode(&native.code).map_err(|_| (0, "code that does not decode"))?;
    // The SGPRs the hardware sets up or the program names; past those, or else in the trap
    // handler's temporaries (which a program that names none of them leaves alone).
    let mut top = cs.initialized_sgprs();
    let mut ttmps = false;
    for inst in &list {
        for op in scalars(&inst.fields(true)) {
            if let Operand::Scalar { code, dwords } = op {
                if code < VCC {
                    top = top.max(code + dwords);
                }
                ttmps |= (TTMP..TTMP + 16).contains(&code);
            }
        }
    }
    if top + TEMPS + 1 > VCC {
        if ttmps {
            return Err((0, "no free SGPRs"));
        }
        top = TTMP;
    }
    let p = (top + 7).next_multiple_of(2);
    let t = Temps {
        xh: top,
        xs: top + 1,
        vs: top + 2,
        a: top + 3,
        b: top + 4,
        k: top + 5,
        t: top + 6,
        p,
    };
    let mut out = Out {
        items: Vec::new(),
        tail: Vec::new(),
        next: 0,
        t,
        v,
        vtemps: false,
        kept: Vec::new(),
        run: Vec::new(),
        pc: None,
        far: None,
    };
    out.prologue(cs.thread_id_vgprs(), ids)?;
    // (a run of copies is not entered in its middle: it ends before a branch target)
    let targets: std::collections::HashSet<usize> = list
        .iter()
        .filter(|i| {
            i.encoding == Encoding::Sopp
                && i.name()
                    .is_some_and(|n| n == "s_branch" || n.starts_with("s_cbranch_"))
        })
        .map(|i| (i.offset as i64 + 4 + 4 * i64::from(i.words[0] as u16 as i16)) as usize)
        .collect();
    for inst in &list {
        if targets.contains(&inst.offset) {
            out.flush();
        }
        out.items.push(Item::Label(Label::At(inst.offset)));
        out.inst(inst)?;
    }
    out.flush();
    let tail = std::mem::take(&mut out.tail);
    out.items.extend(tail);
    let words = out.assemble()?;
    let mut code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    code.extend_from_slice(&native.code);
    gfx10::decode(&code).map_err(|_| (0, "a rewrite that does not decode"))?;
    let mut io = *cs;
    match ids {
        Ids::Split { d, .. } => io.threads[d] /= 2,
        Ids::Linear(_) => io.threads = [threads / 2, 1, 1],
    }
    Ok(NativeProgram {
        stage: native.stage,
        wave64: false,
        vgprs: 2 * u16::from(v) + if out.vtemps { u16::from(VTEMPS) } else { 0 },
        layout: native.layout.clone(),
        used: native.used.clone(),
        io: StageIo::Cs(io),
        code,
    })
}

/// The scalar operands of decoded fields.
fn scalars(f: &Fields) -> Vec<Operand> {
    let mut all = Vec::new();
    match f {
        Fields::Sop { dst, src, .. } => {
            all.extend(dst.iter().copied());
            all.extend(src.iter().copied());
        }
        Fields::Smem {
            data,
            base,
            soffset,
            ..
        } => {
            all.extend(data.iter().copied());
            all.extend([*base, *soffset]);
        }
        Fields::Valu(v) => {
            all.extend(v.dst.iter().copied());
            all.extend(v.carry.iter().copied());
            all.extend(v.src.iter().copied());
        }
        Fields::Buffer { rsrc, soffset, .. } => all.extend([*rsrc, *soffset]),
        Fields::Image { rsrc, sampler, .. } => {
            all.push(*rsrc);
            all.extend(sampler.iter().copied());
        }
        Fields::Flat { saddr, .. } => all.extend(saddr.iter().copied()),
        _ => {}
    }
    all.retain(|o| matches!(o, Operand::Scalar { .. }));
    all
}

/// The VGPR operands of decoded fields, in order: (register, dwords).
fn vectors(f: &Fields) -> Vec<(u8, u8)> {
    let mut all = Vec::new();
    let mut add = |o: &Operand| {
        if let Operand::Vector { reg, dwords } = *o {
            all.push((reg, dwords));
        }
    };
    match f {
        Fields::Valu(v) => {
            v.dst.iter().for_each(&mut add);
            v.src.iter().for_each(&mut add);
        }
        Fields::Ds {
            dst, addr, data, ..
        } => {
            dst.iter().for_each(&mut add);
            addr.iter().for_each(&mut add);
            data.iter().for_each(&mut add);
        }
        Fields::Buffer {
            data,
            addr,
            offen,
            idxen,
            ..
        } => {
            data.iter().for_each(&mut add);
            if *offen || *idxen {
                add(addr);
            }
        }
        Fields::Image { data, addr, .. } => {
            add(data);
            addr.iter().for_each(&mut add);
        }
        Fields::Flat {
            dst, addr, data, ..
        } => {
            dst.iter().for_each(&mut add);
            addr.iter().for_each(&mut add);
            data.iter().for_each(&mut add);
        }
        _ => {}
    }
    all
}

fn op(encoding: Encoding, name: &str) -> u32 {
    u32::from(gfx10::opcode(encoding, name).unwrap_or_else(|| panic!("no opcode for {name}")))
}

fn code_of(s: Src) -> (u32, Option<u32>) {
    match s {
        Src::C(c) => (u32::from(c), None),
        Src::Lit(x) => (LITERAL, Some(x)),
    }
}

fn sop1(name: &str, sdst: u8, s0: Src) -> Vec<u32> {
    let (c0, lit) = code_of(s0);
    let mut w = vec![0xBE80_0000 | u32::from(sdst) << 16 | op(Encoding::Sop1, name) << 8 | c0];
    w.extend(lit);
    w
}

fn sop2(name: &str, sdst: u8, s0: Src, s1: Src) -> Vec<u32> {
    let ((c0, l0), (c1, l1)) = (code_of(s0), code_of(s1));
    assert!(l0.is_none() || l1.is_none() || l0 == l1, "two literals");
    let mut w =
        vec![0x8000_0000 | op(Encoding::Sop2, name) << 23 | u32::from(sdst) << 16 | c1 << 8 | c0];
    w.extend(l0.or(l1));
    w
}

fn sopc(name: &str, s0: Src, s1: Src) -> Vec<u32> {
    let ((c0, l0), (c1, l1)) = (code_of(s0), code_of(s1));
    let mut w = vec![0xBF00_0000 | op(Encoding::Sopc, name) << 16 | c1 << 8 | c0];
    w.extend(l0.or(l1));
    w
}

/// `v_cndmask_b32_e64 vdst, src0, src1, mask` (9-bit source codes).
fn cndmask(vdst: u32, src0: u32, src1: u32, mask: u8) -> Vec<u32> {
    vec![
        0xD400_0000 | op(Encoding::Vop3, "v_cndmask_b32") << 16 | vdst,
        u32::from(mask) << 18 | src1 << 9 | src0,
    ]
}

/// A VOP2 instruction `vdst = src0 op vsrc1`; a literal src0 small enough is inline.
fn vop2(name: &str, vdst: u32, src0: Src, vsrc1: u32) -> Vec<u32> {
    let src0 = match src0 {
        Src::Lit(x) if x <= 64 => Src::C(128 + x as u8),
        s => s,
    };
    let (c0, lit) = code_of(src0);
    let mut w = vec![op(Encoding::Vop2, name) << 25 | vdst << 17 | vsrc1 << 9 | c0];
    w.extend(lit);
    w
}

fn sopp(name: &str) -> u16 {
    op(Encoding::Sopp, name) as u16
}

/// A register field of `width` bits at `lo`.
fn get(w: u32, lo: u32, width: u32) -> u32 {
    w >> lo & ((1 << width) - 1)
}

fn put(w: &mut u32, lo: u32, width: u32, value: u32) {
    let m = ((1u32 << width) - 1) << lo;
    *w = *w & !m | (value << lo & m);
}

/// The two dwords of a 64-bit scalar operand: the high one of EXEC is [`Temps::xh`], of a
/// constant its sign. `None`: a constant the split cannot halve (a float, or a literal whose
/// sign bit is set: its extension to 64 bits is not certain).
fn halves(o: &Operand, xh: u8) -> Option<(Src, Src)> {
    Some(match *o {
        Operand::Scalar { code: EXEC, .. } => (Src::C(EXEC), Src::C(xh)),
        Operand::Scalar { code: NULL, .. } => (Src::C(NULL), Src::C(NULL)),
        Operand::Scalar { code, .. } if code <= VCC || (108..124).contains(&code) => {
            (Src::C(code), Src::C(code + 1))
        }
        Operand::Const(c @ 128..=192) => (Src::C(c), Src::C(ZERO)),
        Operand::Const(c @ 193..=208) => (Src::C(c), Src::C(MINUS_ONE)),
        Operand::Literal(x) if x >> 31 == 0 => (Src::Lit(x), Src::C(ZERO)),
        _ => return None,
    })
}

/// The 64-bit operations on bits, by their 32-bit forms.
enum Bits {
    Mov,
    Cmov,
    Select,
    /// `s_not_b64` (SOP1) or a SOP2 logical operation: its 32-bit form.
    Logic(&'static str),
    /// `D = EXEC; EXEC = f(S0, EXEC)` (or `D` the new EXEC, `wrexec`): the 32-bit form, and
    /// f for the high dword as a SOP2 operation with its operands in that order (`swap`:
    /// EXEC first).
    Exec {
        lo: &'static str,
        hi: &'static str,
        swap: bool,
        wrexec: bool,
    },
}

fn bits(name: &str) -> Option<Bits> {
    let base = name.strip_suffix("_b64")?;
    Some(match base {
        "s_mov" => Bits::Mov,
        "s_cmov" => Bits::Cmov,
        "s_cselect" => Bits::Select,
        "s_not" => Bits::Logic("s_not_b32"),
        // (quads never cross a dword)
        "s_wqm" => Bits::Logic("s_wqm_b32"),

        "s_and" => Bits::Logic("s_and_b32"),
        "s_or" => Bits::Logic("s_or_b32"),
        "s_xor" => Bits::Logic("s_xor_b32"),
        "s_andn2" => Bits::Logic("s_andn2_b32"),
        "s_orn2" => Bits::Logic("s_orn2_b32"),
        "s_nand" => Bits::Logic("s_nand_b32"),
        "s_nor" => Bits::Logic("s_nor_b32"),
        "s_xnor" => Bits::Logic("s_xnor_b32"),
        _ => {
            let (f, wrexec) = match (base.strip_suffix("_saveexec"), base.strip_suffix("_wrexec")) {
                (Some(f), _) => (f, false),
                (_, Some(f)) => (f, true),
                _ => return None,
            };
            let (hi, swap) = match f {
                "s_and" => ("s_and_b32", false),
                "s_or" => ("s_or_b32", false),
                "s_xor" => ("s_xor_b32", false),
                "s_andn2" => ("s_andn2_b32", false),
                "s_orn2" => ("s_orn2_b32", false),
                "s_nand" => ("s_nand_b32", false),
                "s_nor" => ("s_nor_b32", false),
                "s_xnor" => ("s_xnor_b32", false),
                // ~S0 & EXEC = EXEC & ~S0
                "s_andn1" => ("s_andn2_b32", true),
                "s_orn1" => ("s_orn2_b32", true),
                _ => return None,
            };
            let lo = match (f, wrexec) {
                ("s_and", false) => "s_and_saveexec_b32",
                ("s_or", false) => "s_or_saveexec_b32",
                ("s_xor", false) => "s_xor_saveexec_b32",
                ("s_andn2", false) => "s_andn2_saveexec_b32",
                ("s_orn2", false) => "s_orn2_saveexec_b32",
                ("s_nand", false) => "s_nand_saveexec_b32",
                ("s_nor", false) => "s_nor_saveexec_b32",
                ("s_xnor", false) => "s_xnor_saveexec_b32",
                ("s_andn1", false) => "s_andn1_saveexec_b32",
                ("s_orn1", false) => "s_orn1_saveexec_b32",
                ("s_andn1", true) => "s_andn1_wrexec_b32",
                ("s_andn2", true) => "s_andn2_wrexec_b32",
                _ => return None,
            };
            Bits::Exec {
                lo,
                hi,
                swap,
                wrexec,
            }
        }
    })
}

struct Out {
    items: Vec<Item>,
    /// Placed after the program: each restores a dword a branch test borrowed, then jumps.
    tail: Vec<Item>,
    next: u32,
    t: Temps,
    /// VGPRs of one slot (V): slot 1's registers are v(V) up.
    v: u8,
    /// Whether [`VTEMPS`] VGPRs past both slots' are used.
    vtemps: bool,
    /// SGPRs the copies of the instruction at hand read from a copy made before it
    /// ([`Out::hazard`]): (SGPR, its copy).
    kept: Vec<(u8, u8)>,
    /// A run of vector instructions that write VGPRs only (and no EXEC, VCC unnamed, or
    /// register by M0): their slot 0 copies, then their slot 1 copies under one swap of EXEC
    /// ([`Out::flush`]). The slots' VGPRs are apart and the run writes no SGPR, so neither
    /// slot's copies see the other's.
    run: Vec<(Vec<u32>, Vec<u32>)>,
    /// After an `s_getpc_b64`: its low dword's SGPR, the label after it, and the console's
    /// offset of its next instruction.
    pc: Option<(u8, Label, usize)>,
    /// After the add of an `s_getpc_b64` value: its SGPR and the console's code offset it
    /// names (a far jump's target, if `s_setpc_b64` follows).
    far: Option<(u8, usize)>,
}

/// VGPRs past both slots' a lane permute takes.
const VTEMPS: u8 = 7;

impl Out {
    fn w(&mut self, words: Vec<u32>) {
        self.items.push(Item::Words(words));
    }

    fn mov(&mut self, dst: u8, src: u8) {
        self.w(sop1("s_mov_b32", dst, Src::C(src)));
    }

    fn label(&mut self) -> Label {
        self.next += 1;
        Label::Local(self.next)
    }

    fn branch(&mut self, name: &str, to: Label) {
        self.items.push(Item::Branch(sopp(name), to));
    }

    /// Slot 1's EXEC high dword (all lanes, as the console starts a full group) and the
    /// slots' thread ids (`count` of them: x, y, z).
    fn prologue(&mut self, count: u8, ids: Ids) -> Result<(), Refusal> {
        self.w(sop1("s_mov_b32", self.t.xh, Src::C(MINUS_ONE)));
        let v = u32::from(self.v);
        match ids {
            Ids::Split { d, half } => {
                for c in 0..u32::from(count) {
                    let words = if c as usize == d {
                        vop2("v_add_nc_u32", v + c, Src::Lit(half), c)
                    } else {
                        // v_mov_b32 v(V+c), v(c)
                        vec![
                            0x7E00_0000
                                | (v + c) << 17
                                | op(Encoding::Vop1, "v_mov_b32") << 9
                                | (256 + c),
                        ]
                    };
                    self.w(words);
                }
            }
            Ids::Linear([lx, ly, _]) => {
                let base = 2 * v;
                if base + u32::from(VTEMPS) > 256 {
                    return Err((0, "no VGPRs left for the thread ids"));
                }
                self.vtemps = true;
                let (t0, t1) = (base, base + 1);
                // t0 = i + (i & ~31) (slot 0's console thread), t1 = t0 + 32
                self.w(vop2("v_and_b32", t1, Src::Lit(!31), 0));
                self.w(vop2("v_add_nc_u32", t0, Src::C(0), t1));
                put(self.last(), 0, 9, 256);
                self.w(vop2("v_add_nc_u32", t1, Src::Lit(32), t0));
                for (slot, t) in [(0, t0), (1, t1)] {
                    let at = slot * v;
                    if count >= 1 {
                        self.w(vop2("v_and_b32", at, Src::Lit((1 << lx) - 1), t));
                    }
                    if count >= 2 {
                        // v_bfe_u32 v(at+1), t, lx, ly
                        self.w(vec![
                            0xD400_0000 | op(Encoding::Vop3, "v_bfe_u32") << 16 | (at + 1),
                            (128 + ly) << 18 | (128 + lx) << 9 | (256 + t),
                        ]);
                    }
                    if count >= 3 {
                        self.w(vop2("v_lshrrev_b32", at + 2, Src::Lit(lx + ly), t));
                    }
                }
            }
        }
        Ok(())
    }

    /// The words of the last item written.
    fn last(&mut self) -> &mut u32 {
        match self.items.last_mut() {
            Some(Item::Words(w)) => &mut w[0],
            _ => unreachable!("no words last"),
        }
    }

    fn assemble(&self) -> Result<Vec<u32>, Refusal> {
        // Branches out of the 16-bit reach become far jumps (`far`, by item), laid out again
        // until every short one reaches.
        let mut far = std::collections::HashSet::new();
        loop {
            match self.lay_out(&far)? {
                Ok(words) => return Ok(words),
                Err(more) => far.extend(more),
            }
        }
    }

    /// The code with the branches of `far` as far jumps, or the branches that do not reach.
    ///
    /// A far jump: `s_cselect_b32 k, 1, 0` (SCC kept), `s_getpc_b64 p`, `s_add_u32 p, p,
    /// delta`, `s_addc_u32 p+1, p+1, sign`, `s_setpc_b64 p` (the form the decoder follows),
    /// behind the opposite branch when conditional. It lands on a pad before its target,
    /// `s_cmp_lg_u32 k, 0`, which the way in from above skips.
    fn lay_out(
        &self,
        far: &std::collections::HashSet<usize>,
    ) -> Result<Result<Vec<u32>, Vec<usize>>, Refusal> {
        const JUMP: usize = 6;
        let pads: std::collections::HashSet<Label> = far
            .iter()
            .filter_map(|&i| match &self.items[i] {
                Item::Branch(_, to) => Some(*to),
                _ => None,
            })
            .collect();
        let mut at = HashMap::new();
        let mut pad_at = HashMap::new();
        let mut n = 0usize;
        for (i, item) in self.items.iter().enumerate() {
            match item {
                Item::Words(w) => n += w.len(),
                Item::Label(l) => {
                    if pads.contains(l) {
                        pad_at.insert(*l, n + 1);
                        n += 2;
                    }
                    at.insert(*l, n);
                }
                Item::Branch(op, _) if far.contains(&i) => {
                    n += JUMP + usize::from(*op != sopp("s_branch"));
                }
                Item::Branch(..) => n += 1,
                Item::PcAdd { words, .. } => n += words.len(),
            }
        }
        // (the console's code, constant tables and all, after the rewrite)
        let console = 4 * n as u32;
        let (k, p) = (self.t.k, self.t.p);
        let mut out = Vec::with_capacity(n);
        let mut short = Vec::new();
        for (i, item) in self.items.iter().enumerate() {
            match item {
                Item::Words(w) => out.extend_from_slice(w),
                Item::Label(l) => {
                    if pads.contains(l) {
                        out.push(0xBF80_0000 | u32::from(sopp("s_branch")) << 16 | 1);
                        out.extend(sopc("s_cmp_lg_u32", Src::C(k), Src::C(ZERO)));
                    }
                }
                Item::Branch(op, to) if far.contains(&i) => {
                    let pad = *pad_at.get(to).ok_or((0, "a far jump without its pad"))?;
                    if *op != sopp("s_branch") {
                        let opposite = match gfx10::opcode_name(*op) {
                            "s_cbranch_scc0" => "s_cbranch_scc1",
                            "s_cbranch_scc1" => "s_cbranch_scc0",
                            "s_cbranch_execz" => "s_cbranch_execnz",
                            "s_cbranch_execnz" => "s_cbranch_execz",
                            "s_cbranch_vccz" => "s_cbranch_vccnz",
                            "s_cbranch_vccnz" => "s_cbranch_vccz",
                            _ => return Err((0, "a far branch on an unknown condition")),
                        };
                        out.push(0xBF80_0000 | u32::from(sopp(opposite)) << 16 | JUMP as u32);
                    }
                    out.extend(sop2("s_cselect_b32", k, Src::C(ONE), Src::C(ZERO)));
                    let pc = out.len() + 1;
                    out.extend(sop1("s_getpc_b64", p, Src::C(0)));
                    let delta = 4 * (pad as i64 - pc as i64);
                    out.extend(sop2("s_add_u32", p, Src::C(p), Src::Lit(delta as u32)));
                    let sign = if delta < 0 { MINUS_ONE } else { ZERO };
                    out.extend(sop2("s_addc_u32", p + 1, Src::C(p + 1), Src::C(sign)));
                    out.extend(sop1("s_setpc_b64", 0, Src::C(p)));
                }
                Item::Branch(op, to) => {
                    let target = *at
                        .get(to)
                        .ok_or((0, "a branch to code the decoder did not reach"))?;
                    let delta = target as i64 - (out.len() as i64 + 1);
                    match i16::try_from(delta) {
                        Ok(d) => out.push(0xBF80_0000 | u32::from(*op) << 16 | u32::from(d as u16)),
                        Err(_) => {
                            short.push(i);
                            out.push(0);
                        }
                    }
                }
                Item::PcAdd {
                    words,
                    pc,
                    next,
                    sub,
                } => {
                    let here = 4 * *at
                        .get(pc)
                        .ok_or((0, "a code address without its counter"))?
                        as u32;
                    let moved = console.wrapping_add(*next as u32).wrapping_sub(here);
                    let mut w = words.clone();
                    w[1] = if *sub {
                        w[1].wrapping_sub(moved)
                    } else {
                        w[1].wrapping_add(moved)
                    };
                    out.extend(w);
                }
            }
        }
        Ok(if short.is_empty() {
            Ok(out)
        } else {
            Err(short)
        })
    }

    /// Emits the run of copies held ([`Out::run`]).
    fn flush(&mut self) {
        if self.run.is_empty() {
            return;
        }
        let run = std::mem::take(&mut self.run);
        let mut one = Vec::new();
        for (zero, words) in run {
            self.w(zero);
            one.extend(words);
        }
        self.slot1(Copy {
            words: one,
            vcc: false,
            exec: false,
        });
    }

    fn inst(&mut self, inst: &Instruction) -> Result<(), Refusal> {
        let at = inst.offset;
        let name = inst.name().ok_or((at, "an unknown opcode"))?;
        if !matches!(
            inst.encoding,
            Encoding::Vop1 | Encoding::Vop2 | Encoding::Vopc | Encoding::Vop3 | Encoding::Vop3p
        ) {
            self.flush();
        }
        if self.pc.is_some() && !matches!(inst.encoding, Encoding::Sop2) {
            return Err((at, "a code address used otherwise than by an add"));
        }
        match inst.encoding {
            Encoding::Sopp => self.sopp(inst, name),
            Encoding::Sop1 | Encoding::Sop2 | Encoding::Sopc | Encoding::Sopk => {
                self.salu(inst, name)
            }
            Encoding::Smem => {
                if let Fields::Smem {
                    data: Some(Operand::Scalar { code, .. }),
                    ..
                } = inst.fields(true)
                    && code >= EXEC
                {
                    return Err((at, "a scalar load into EXEC"));
                }
                self.w(inst.words.clone());
                Ok(())
            }
            Encoding::Vop1 | Encoding::Vop2 | Encoding::Vopc | Encoding::Vop3 | Encoding::Vop3p => {
                self.valu(inst, name)
            }
            Encoding::Ds => self.ds(inst, name),
            Encoding::Mubuf
            | Encoding::Mtbuf
            | Encoding::Mimg
            | Encoding::Flat
            | Encoding::Global => self.memory(inst),
            Encoding::Scratch => Err((at, "scratch memory")),
            Encoding::Vintrp | Encoding::Exp => Err((at, "a pixel or vertex instruction")),
        }
    }

    fn sopp(&mut self, inst: &Instruction, name: &str) -> Result<(), Refusal> {
        let next = inst.offset + 4 * inst.words.len();
        let target = Label::At((next as i64 + 4 * i64::from(inst.words[0] as u16 as i16)) as usize);
        let exec = name.contains("exec");
        let (lo, hi, save) = if exec {
            (EXEC, self.t.xh, self.t.xs)
        } else {
            (VCC, VCC_HI, self.t.vs)
        };
        let (z, nz) = if exec {
            ("s_cbranch_execz", "s_cbranch_execnz")
        } else {
            ("s_cbranch_vccz", "s_cbranch_vccnz")
        };
        // The low dword's test, then the high dword's in its place; the low dword is back
        // before any way on (a branch out goes through a block of the tail that restores it).
        let borrow = |out: &mut Self, test: &str, to: Label| {
            out.mov(save, lo);
            out.mov(lo, hi);
            let restore = out.label();
            out.branch(test, restore);
            out.mov(lo, save);
            out.tail.push(Item::Label(restore));
            out.tail
                .push(Item::Words(sop1("s_mov_b32", lo, Src::C(save))));
            out.tail.push(Item::Branch(sopp("s_branch"), to));
        };
        match name {
            "s_branch" | "s_cbranch_scc0" | "s_cbranch_scc1" => self.branch(name, target),
            // to the target when neither dword has a lane
            "s_cbranch_execz" | "s_cbranch_vccz" => {
                let go = self.label();
                self.branch(nz, go);
                borrow(self, z, target);
                self.items.push(Item::Label(go));
            }
            // to the target when either has one
            "s_cbranch_execnz" | "s_cbranch_vccnz" => {
                self.branch(nz, target);
                borrow(self, nz, target);
            }
            n if n.starts_with("s_cbranch_") => {
                return Err((inst.offset, "a branch on a debug condition"));
            }
            _ => self.w(inst.words.clone()),
        }
        Ok(())
    }

    fn salu(&mut self, inst: &Instruction, name: &str) -> Result<(), Refusal> {
        let at = inst.offset;
        if let Some((reg, pc, next)) = self.pc.take() {
            // the add of the table's offset that must follow
            let Fields::Sop {
                dst: Some(Operand::Scalar { code: d, .. }),
                src,
                ..
            } = inst.fields(true)
            else {
                return Err((at, "a code address used otherwise than by an add"));
            };
            let sub = name == "s_sub_u32";
            if !(name == "s_add_u32" || sub)
                || d != reg
                || src.first()
                    != Some(&Operand::Scalar {
                        code: reg,
                        dwords: 1,
                    })
                || !matches!(src.get(1), Some(Operand::Literal(_)))
                || inst.words.len() != 2
            {
                return Err((at, "a code address used otherwise than by an add"));
            }
            // (where the code address points in the console's code: a far jump's target)
            let lit = inst.words[1] as i32 as i64;
            let target = next as i64 + if sub { -lit } else { lit };
            self.far = usize::try_from(target).ok().map(|t| (reg, t));
            self.items.push(Item::PcAdd {
                words: inst.words.clone(),
                pc,
                next,
                sub,
            });
            return Ok(());
        }
        if !matches!(name, "s_addc_u32" | "s_subb_u32" | "s_setpc_b64") {
            self.far = None;
        }
        // The console's far jump (`s_getpc_b64`, an add, `s_setpc_b64` of the same pair): a
        // branch to its target, reached as the code is laid out.
        if name == "s_setpc_b64"
            && let Some((reg, target)) = self.far.take()
            && matches!(inst.fields(true), Fields::Sop { ref src, .. }
                if src.first() == Some(&Operand::Scalar { code: reg, dwords: 2 }))
        {
            self.branch("s_branch", Label::At(target));
            return Ok(());
        }
        if name == "s_getpc_b64" {
            let Fields::Sop {
                dst: Some(Operand::Scalar { code, .. }),
                ..
            } = inst.fields(true)
            else {
                return Err((at, "a code address without its register"));
            };
            self.w(inst.words.clone());
            let pc = self.label();
            self.items.push(Item::Label(pc));
            self.pc = Some((code, pc, at + 4));
            return Ok(());
        }
        if matches!(
            name,
            "s_setpc_b64" | "s_swappc_b64" | "s_rfe_b64" | "s_call_b64"
        ) || name.starts_with("s_cbranch_")
        {
            return Err((at, "code addresses (the code moves)"));
        }
        if name.starts_with("s_movrel") {
            return Err((at, "M0-relative SGPRs"));
        }

        let Fields::Sop { dst, src, .. } = inst.fields(true) else {
            return Err((at, "a scalar instruction without fields"));
        };
        if let Some(b) = bits(name) {
            return self.bits(inst, b, dst, &src);
        }
        // Any other: EXEC's high dword by its own name is xh, and EXEC as one 64-bit operand
        // the pair p.
        let t = self.t;
        let mut w = inst.words.clone();
        let mut pair_in = false;
        let mut pair_out = false;
        let map = |code: u8, dwords: u8, pair: &mut bool| match (code, dwords) {
            (EXEC_HI, _) => t.xh,
            (EXEC, 2..) => {
                *pair = true;
                t.p
            }
            (c, _) => c,
        };
        let fields: &[(u32, u32)] = match inst.encoding {
            Encoding::Sop2 | Encoding::Sopc => &[(0, 8), (8, 8)],
            Encoding::Sop1 => &[(0, 8)],
            _ => &[],
        };
        for (k, &(lo, width)) in fields.iter().enumerate() {
            if let Some(Operand::Scalar { code, dwords }) = src.get(k).copied() {
                put(
                    &mut w[0],
                    lo,
                    width,
                    u32::from(map(code, dwords, &mut pair_in)),
                );
            }
        }
        // (SOPK's register is its destination, or for compares a source, in the same field)
        if inst.encoding == Encoding::Sopk
            && let Some(Operand::Scalar { code, dwords }) = dst.or(src.first().copied())
        {
            put(&mut w[0], 16, 7, u32::from(map(code, dwords, &mut pair_in)));
            if dwords > 1 && code == EXEC {
                return Err((at, "EXEC as a 64-bit SOPK operand"));
            }
        } else if let Some(Operand::Scalar { code, dwords }) = dst {
            put(
                &mut w[0],
                16,
                7,
                u32::from(map(code, dwords, &mut pair_out)),
            );
        }
        if pair_in {
            self.mov(t.p, EXEC);
            self.mov(t.p + 1, t.xh);
        }
        self.w(w);
        if pair_out {
            self.mov(EXEC, t.p);
            self.mov(t.xh, t.p + 1);
        }
        Ok(())
    }

    /// A 64-bit operation on bits as two 32-bit ones (the high dword into a temporary first,
    /// so that no source is overwritten before it is read), then SCC from both.
    fn bits(
        &mut self,
        inst: &Instruction,
        b: Bits,
        dst: Option<Operand>,
        src: &[Operand],
    ) -> Result<(), Refusal> {
        let at = inst.offset;
        let t = self.t;
        const HALVES: Refusal = (0, "a 64-bit constant the split cannot halve");
        let half = |k: usize| -> Result<(Src, Src), Refusal> {
            let o = src.get(k).ok_or((at, "a missing operand"))?;
            halves(o, t.xh).ok_or((at, HALVES.1))
        };
        let (dlo, dhi) = match dst {
            Some(Operand::Scalar { code: EXEC, .. }) => (EXEC, t.xh),
            Some(Operand::Scalar { code: NULL, .. }) | None => (t.b, t.a),
            Some(Operand::Scalar { code, .. }) if code <= VCC || (108..124).contains(&code) => {
                (code, code + 1)
            }
            _ => return Err((at, "a 64-bit destination the split cannot halve")),
        };
        let c = |s: Src| s;
        match b {
            Bits::Mov => {
                let (lo, hi) = half(0)?;
                self.w(sop1("s_mov_b32", t.a, hi));
                self.w(sop1("s_mov_b32", dlo, lo));
                self.mov(dhi, t.a);
            }
            Bits::Cmov => {
                let (lo, hi) = half(0)?;
                self.w(sop2("s_cselect_b32", t.a, hi, Src::C(dhi)));
                self.w(sop1("s_cmov_b32", dlo, lo));
                self.mov(dhi, t.a);
            }
            Bits::Select => {
                let ((l0, h0), (l1, h1)) = (half(0)?, half(1)?);
                self.w(sop2("s_cselect_b32", t.a, h0, h1));
                self.w(sop2("s_cselect_b32", dlo, l0, l1));
                self.mov(dhi, t.a);
            }
            Bits::Logic(name) => {
                if inst.encoding == Encoding::Sop1 {
                    let (lo, hi) = half(0)?;
                    self.w(sop1(name, t.a, hi));
                    self.w(sop1(name, dlo, lo));
                } else {
                    let ((l0, h0), (l1, h1)) = (half(0)?, half(1)?);
                    self.w(sop2(name, t.a, h0, h1));
                    self.w(sop2(name, dlo, l0, l1));
                }
                self.mov(dhi, t.a);
                self.w(sop2("s_or_b32", t.t, Src::C(dlo), Src::C(dhi)));
            }
            Bits::Exec {
                lo,
                hi,
                swap,
                wrexec,
            } => {
                if dlo == EXEC {
                    return Err((at, "EXEC saved into EXEC"));
                }
                let (l0, h0) = half(0)?;
                let x = Src::C(t.xh);
                let (s0, s1) = if swap { (x, h0) } else { (h0, x) };
                // a: EXEC's new high dword; b: its old one
                self.w(sop2(hi, t.a, c(s0), c(s1)));
                if !wrexec {
                    self.mov(t.b, t.xh);
                }
                self.w(sop1(lo, if dlo == t.b { NULL } else { dlo }, l0));
                if dlo != t.b {
                    self.mov(dhi, if wrexec { t.a } else { t.b });
                }
                self.mov(t.xh, t.a);
                self.w(sop2("s_or_b32", t.t, Src::C(EXEC), Src::C(t.xh)));
            }
        }
        Ok(())
    }

    fn valu(&mut self, inst: &Instruction, name: &str) -> Result<(), Refusal> {
        let at = inst.offset;
        let Fields::Valu(f) = inst.fields(true) else {
            return Err((at, "a vector instruction without fields"));
        };
        let plain = !matches!(
            name,
            "v_nop"
                | "v_pipeflush"
                | "v_clrexcp"
                | "v_readfirstlane_b32"
                | "v_readlane_b32"
                | "v_writelane_b32"
        ) && !name.starts_with("v_movrel")
            && name != "v_swaprel_b32"
            && !matches!(f.dst, Some(Operand::Scalar { .. }))
            && f.carry.is_none();
        if !plain {
            self.flush();
        }
        match name {
            "v_nop" | "v_pipeflush" | "v_clrexcp" => {
                self.w(inst.words.clone());
                return Ok(());
            }
            "v_readfirstlane_b32" => return self.readfirstlane(inst, &f),
            "v_readlane_b32" => return self.readlane(inst, &f),
            "v_writelane_b32" => return self.writelane(inst, &f),
            "v_mbcnt_lo_u32_b32" | "v_mbcnt_hi_u32_b32" => {
                let zero = self.copy(inst, &f, 0)?;
                let mut one = self.copy(inst, &f, 1)?;
                // slot 1 (lanes 32 up): all of the low dword's bits are below it; of the
                // high dword's, those below its lane in the slot
                let to = if name == "v_mbcnt_lo_u32_b32" {
                    "v_bcnt_u32_b32"
                } else {
                    "v_mbcnt_lo_u32_b32"
                };
                put(&mut one.words[0], 16, 10, op(Encoding::Vop3, to));
                self.run.push((zero.words, one.words));
                return Ok(());
            }
            "v_permlane16_b32" | "v_permlanex16_b32" => {}
            n if n.starts_with("v_interp_") => return Err((at, "an interpolation")),
            _ => {}
        }
        let both = Self::hazard(inst, &f)?;
        let t = self.t;
        let kept: Vec<(u8, u8)> = both.iter().zip([t.a, t.b]).map(|(&c, k)| (c, k)).collect();
        if !kept.is_empty() {
            self.flush();
        }
        for &(c, k) in &kept {
            self.mov(k, c);
        }
        self.kept = kept;
        let zero = self.copy(inst, &f, 0);
        let one = self.copy(inst, &f, 1);
        self.kept.clear();
        let (zero, one) = (zero?, one?);
        if plain && !one.vcc && !one.exec && both.is_empty() {
            self.run.push((zero.words, one.words));
            return Ok(());
        }
        self.flush();
        self.w(zero.words);
        self.slot1(one);
        Ok(())
    }

    /// The SGPRs an instruction's slot 0 copy writes and its slot 1 copy reads as numbers
    /// (`v_cmp_eq_u32 s[8:9], s8, 0`): the console reads every source before it writes, so
    /// both copies read a copy made before. (A lane mask's high dword, which slot 1 reads,
    /// is not written by slot 0.)
    fn hazard(inst: &Instruction, f: &Valu) -> Result<Vec<u8>, Refusal> {
        let name = inst.name().unwrap_or("");
        let carry_in = name == "v_cndmask_b32" || name.ends_with("_co_ci_u32");
        let written: Vec<u8> = f
            .dst
            .iter()
            .chain(f.carry.iter())
            .filter_map(|o| match *o {
                Operand::Scalar { code, .. } if code != NULL && code != EXEC => Some(code),
                _ => None,
            })
            .collect();
        let mut both = Vec::new();
        for (i, s) in f.src.iter().enumerate() {
            if i == 2 && carry_in {
                continue;
            }
            if let Operand::Scalar { code, dwords } = *s
                && (0..dwords).any(|k| written.contains(&(code + k)))
            {
                if dwords > 1 || code > VCC {
                    return Err((
                        inst.offset,
                        "an SGPR one vector instruction both writes and reads",
                    ));
                }
                if !both.contains(&code) {
                    both.push(code);
                }
            }
        }
        if both.len() > 2 {
            return Err((
                inst.offset,
                "an SGPR one vector instruction both writes and reads",
            ));
        }
        Ok(both)
    }

    /// Slot 1's copy, with EXEC's high dword (and VCC's, for an instruction that uses VCC
    /// unnamed) in place of the low one around it.
    fn slot1(&mut self, one: Copy) {
        let t = self.t;
        self.mov(t.xs, EXEC);
        self.mov(EXEC, t.xh);
        if one.vcc {
            self.mov(t.vs, VCC);
            self.mov(VCC, VCC_HI);
        }
        self.w(one.words);
        if one.vcc {
            self.mov(VCC_HI, VCC);
            self.mov(VCC, t.vs);
        }
        if one.exec {
            self.mov(t.xh, EXEC);
        }
        self.mov(EXEC, t.xs);
    }

    /// A vector instruction's copy for `slot`: slot 1's VGPRs moved by V and its lane masks'
    /// high dwords; in both, EXEC's high dword by name is xh, and in slot 1 (which runs with
    /// that dword in `exec_lo`) the low one read as a number is the copy in xs.
    fn copy(&self, inst: &Instruction, f: &Valu, slot: u8) -> Result<Copy, Refusal> {
        let at = inst.offset;
        let name = inst.name().unwrap_or("");
        let t = self.t;
        let shift = if slot == 1 { u32::from(self.v) } else { 0 };
        let enc = inst.encoding;
        let cmpx = name.starts_with("v_cmpx");
        let compare = enc == Encoding::Vopc || enc == Encoding::Vop3 && inst.opcode < 0x100;
        let carry_in = name == "v_cndmask_b32" || name.ends_with("_co_ci_u32");
        let mut vcc = match enc {
            Encoding::Vopc => !cmpx,
            Encoding::Vop2 => carry_in,
            _ => false,
        } || name.starts_with("v_div_fmas");
        let mut w = inst.words.clone();
        let vreg = |r: u32| -> Result<u32, Refusal> {
            let r = r + shift;
            if r > 255 {
                Err((at, "a VGPR past 255 once doubled"))
            } else {
                Ok(r)
            }
        };
        // a scalar source read as a number
        let kept = &self.kept;
        let data = |code: u32, vcc: bool| -> Result<u32, Refusal> {
            if let Some(&(_, k)) = kept
                .iter()
                .find(|&&(c, _)| code < 128 && u32::from(c) == code)
            {
                return Ok(u32::from(k));
            }
            Ok(match (slot, code as u8) {
                (_, EXEC_HI) if code < 128 => u32::from(t.xh),
                (1, EXEC) if code < 128 => u32::from(t.xs),
                (1, VCC) if code < 128 && vcc => u32::from(t.vs),
                _ => code,
            })
        };
        // a lane mask's dword for this slot
        let mask = |code: u32| -> Result<u32, Refusal> {
            if slot == 0 {
                return Ok(code);
            }
            Ok(match code {
                c if c == u32::from(EXEC) => u32::from(t.xh),
                c if c == u32::from(VCC) => u32::from(VCC_HI),
                c if c == u32::from(NULL) => c,
                c if c < u32::from(VCC) && c % 2 == 0 => c + 1,
                128 => 128,
                129..=192 => u32::from(ZERO),
                193..=208 => u32::from(MINUS_ONE),
                _ => return Err((at, "a lane mask the split cannot halve")),
            })
        };
        // EXEC as one 64-bit number
        if f.src.iter().any(|s| {
            matches!(
                *s,
                Operand::Scalar {
                    code: EXEC,
                    dwords: 2..
                }
            )
        }) && !(carry_in && matches!(f.src.get(2), Some(Operand::Scalar { code: EXEC, .. })))
        {
            return Err((at, "EXEC read as a 64-bit number"));
        }
        match enc {
            Encoding::Vop1 | Encoding::Vop2 | Encoding::Vopc => {
                let src0 = get(w[0], 0, 9);
                let has_vsrc1 = enc != Encoding::Vop1;
                let mut vsrc1_sgpr = false;
                match src0 {
                    0xF9 => {
                        let ext = w[1];
                        if get(ext, 23, 1) == 0 {
                            put(&mut w[1], 0, 8, vreg(get(ext, 0, 8))?);
                        } else {
                            put(&mut w[1], 0, 8, data(get(ext, 0, 8), vcc)?);
                        }
                        vsrc1_sgpr = get(ext, 31, 1) == 1;
                        if enc == Encoding::Vopc && get(ext, 15, 1) == 1 {
                            put(&mut w[1], 8, 7, mask(get(ext, 8, 7))?);
                            vcc = false;
                        }
                    }
                    0xFA => {
                        let r = vreg(get(w[1], 0, 8))?;
                        put(&mut w[1], 0, 8, r);
                        if slot == 1 {
                            // rows 2 and 3 of the console wave are rows 0 and 1 of slot 1
                            let rows = get(w[1], 28, 4);
                            put(&mut w[1], 28, 4, rows >> 2 | 0xC);
                        }
                    }
                    0xE9 | 0xEA => {
                        let r = vreg(get(w[1], 0, 8))?;
                        put(&mut w[1], 0, 8, r);
                    }
                    LITERAL => {}
                    c if c >= 256 => put(&mut w[0], 0, 9, 256 + vreg(c - 256)?),
                    c => put(&mut w[0], 0, 9, data(c, vcc)?),
                }
                if has_vsrc1 {
                    let r = get(w[0], 9, 8);
                    put(
                        &mut w[0],
                        9,
                        8,
                        if vsrc1_sgpr { data(r, vcc)? } else { vreg(r)? },
                    );
                }
                if enc != Encoding::Vopc {
                    match f.dst {
                        Some(Operand::Vector { .. }) => {
                            let r = get(w[0], 17, 8);
                            put(&mut w[0], 17, 8, vreg(r)?);
                        }
                        None => {}
                        _ => return Err((at, "a scalar destination")),
                    }
                }
            }
            Encoding::Vop3 | Encoding::Vop3p => {
                if compare {
                    if !cmpx {
                        let m = mask(get(w[0], 0, 8))?;
                        put(&mut w[0], 0, 8, m);
                    }
                } else {
                    match f.dst {
                        Some(Operand::Vector { .. }) => {
                            let r = get(w[0], 0, 8);
                            put(&mut w[0], 0, 8, vreg(r)?);
                        }
                        None => {}
                        _ => return Err((at, "a scalar destination")),
                    }
                }
                if enc == Encoding::Vop3 && f.carry.is_some() {
                    let m = mask(get(w[0], 8, 7))?;
                    put(&mut w[0], 8, 7, m);
                }
                for (i, s) in f.src.iter().enumerate() {
                    let lo = 9 * i as u32;
                    let code = get(w[1], lo, 9);
                    let new = match *s {
                        Operand::Vector { .. } => 256 + vreg(code - 256)?,
                        Operand::Attr { .. } => return Err((at, "an interpolation")),
                        _ if i == 2 && carry_in => mask(code)?,
                        _ if code == LITERAL => code,
                        _ => data(code, vcc)?,
                    };
                    put(&mut w[1], lo, 9, new);
                }
            }
            _ => unreachable!("not a vector encoding"),
        }
        self.check(inst, &w, shift)?;
        Ok(Copy {
            words: w,
            vcc,
            exec: cmpx,
        })
    }

    /// The copy's VGPR operands are the console instruction's, moved by `shift`.
    fn check(&self, inst: &Instruction, words: &[u32], shift: u32) -> Result<(), Refusal> {
        let new = Instruction::new(0, inst.encoding, inst.opcode, words.to_vec()).fields(false);
        let want: Vec<(u8, u8)> = vectors(&inst.fields(true))
            .into_iter()
            .map(|(r, n)| ((u32::from(r) + shift) as u8, n))
            .collect();
        if vectors(&new) == want {
            Ok(())
        } else {
            Err((inst.offset, "a VGPR field the rewrite does not know"))
        }
    }

    fn readfirstlane(&mut self, inst: &Instruction, f: &Valu) -> Result<(), Refusal> {
        let at = inst.offset;
        let t = self.t;
        let Some(Operand::Scalar { code: d, .. }) = f.dst else {
            return Err((at, "a first-lane read without a destination"));
        };
        let dst_field = |w: &mut Vec<u32>, code: u8| match inst.encoding {
            Encoding::Vop1 => put(&mut w[0], 17, 8, u32::from(code)),
            _ => put(&mut w[0], 0, 8, u32::from(code)),
        };
        let mut zero = self.copy_lane(inst, f, 0)?;
        if !matches!(f.src.first(), Some(Operand::Vector { .. })) {
            // the same in every lane
            self.w(zero);
            return Ok(());
        }
        let mut one = self.copy_lane(inst, f, 1)?;
        dst_field(&mut zero, t.a);
        dst_field(&mut one, t.b);
        self.w(zero);
        self.slot1(Copy {
            words: one,
            vcc: false,
            exec: false,
        });
        let d = if d == EXEC_HI { t.xh } else { d };
        self.select(d, || sopc("s_cmp_lg_u32", Src::C(EXEC), Src::C(ZERO)));
        Ok(())
    }

    /// `d = SCC' ? a : b`, where SCC' is what `test` sets; SCC itself is kept.
    fn select(&mut self, d: u8, test: impl FnOnce() -> Vec<u32>) {
        let t = self.t;
        self.w(sop2("s_cselect_b32", t.k, Src::C(ONE), Src::C(ZERO)));
        self.w(test());
        self.w(sop2("s_cselect_b32", d, Src::C(t.a), Src::C(t.b)));
        self.w(sopc("s_cmp_lg_u32", Src::C(t.k), Src::C(ZERO)));
    }

    /// The words of a lane read or write for `slot`: the VGPR moved, a scalar destination
    /// or source left (EXEC's high dword: xh).
    fn copy_lane(&self, inst: &Instruction, f: &Valu, slot: u8) -> Result<Vec<u32>, Refusal> {
        let at = inst.offset;
        let shift = if slot == 1 { u32::from(self.v) } else { 0 };
        let mut w = inst.words.clone();
        let xh = u32::from(self.t.xh);
        let fix = |c: u32| if c == u32::from(EXEC_HI) { xh } else { c };
        match inst.encoding {
            Encoding::Vop1 => {
                let src0 = get(w[0], 0, 9);
                match src0 {
                    c if c >= 256 => put(&mut w[0], 0, 9, c + shift),
                    0xF9 | 0xFA | 0xE9 | 0xEA => return Err((at, "a lane read with SDWA or DPP")),
                    c => put(&mut w[0], 0, 9, fix(c)),
                }
                let d = get(w[0], 17, 8);
                put(&mut w[0], 17, 8, fix(d));
            }
            Encoding::Vop3 => {
                for (i, s) in f.src.iter().enumerate() {
                    let lo = 9 * i as u32;
                    let c = get(w[1], lo, 9);
                    put(
                        &mut w[1],
                        lo,
                        9,
                        if matches!(s, Operand::Vector { .. }) {
                            c + shift
                        } else {
                            fix(c)
                        },
                    );
                }
                match f.dst {
                    Some(Operand::Vector { .. }) => {
                        let d = get(w[0], 0, 8);
                        put(&mut w[0], 0, 8, d + shift);
                    }
                    _ => {
                        let d = get(w[0], 0, 8);
                        put(&mut w[0], 0, 8, fix(d));
                    }
                }
            }
            _ => return Err((at, "a lane instruction in an unknown encoding")),
        }
        if u32::from(self.v) + shift > 256 {
            return Err((at, "a VGPR past 255 once doubled"));
        }
        self.check(inst, &w, shift)?;
        Ok(w)
    }

    /// The lane of a constant lane operand, or `None` for one in an SGPR.
    fn constant_lane(o: &Operand) -> Option<u32> {
        match *o {
            Operand::Const(c @ 128..=192) => Some(u32::from(c - 128) & 63),
            Operand::Literal(x) => Some(x & 63),
            _ => None,
        }
    }

    fn readlane(&mut self, inst: &Instruction, f: &Valu) -> Result<(), Refusal> {
        let at = inst.offset;
        let t = self.t;
        let (Some(Operand::Scalar { code: d, .. }), Some(lane)) = (f.dst, f.src.get(1)) else {
            return Err((at, "a lane read without its operands"));
        };
        if inst.encoding != Encoding::Vop3
            || inst.words.len() > 2 && !matches!(lane, Operand::Literal(_))
        {
            return Err((at, "a lane read in an unknown encoding"));
        }
        let d = if d == EXEC_HI { t.xh } else { d };
        if let Some(l) = Self::constant_lane(lane) {
            let mut w = self.copy_lane(inst, f, u8::from(l >= 32))?;
            // the lane within its slot, as an inline constant
            put(&mut w[1], 9, 9, 128 + (l & 31));
            w.truncate(2);
            put(&mut w[0], 0, 8, u32::from(d));
            self.w(w);
            return Ok(());
        }
        let Operand::Scalar { code: s, .. } = *lane else {
            return Err((at, "a lane read of an unknown lane"));
        };
        let s = if s == EXEC_HI { t.xh } else { s };
        let mut zero = self.copy_lane(inst, f, 0)?;
        let mut one = self.copy_lane(inst, f, 1)?;
        for (w, r) in [(&mut zero, t.a), (&mut one, t.b)] {
            put(&mut w[0], 0, 8, u32::from(r));
            put(&mut w[1], 9, 9, u32::from(t.t));
        }
        // t: the lane within its slot; then a (slot 0) or b (slot 1) by the lane's bit 5
        self.w(sop2("s_cselect_b32", t.k, Src::C(ONE), Src::C(ZERO)));
        self.w(sop2("s_and_b32", t.t, Src::C(s), Src::C(128 + 31)));
        self.w(zero);
        self.w(one);
        self.w(sopc("s_bitcmp1_b32", Src::C(s), Src::C(128 + 5)));
        self.w(sop2("s_cselect_b32", d, Src::C(t.b), Src::C(t.a)));
        self.w(sopc("s_cmp_lg_u32", Src::C(t.k), Src::C(ZERO)));
        Ok(())
    }

    fn writelane(&mut self, inst: &Instruction, f: &Valu) -> Result<(), Refusal> {
        let at = inst.offset;
        let Some(lane) = f.src.get(1) else {
            return Err((at, "a lane write without its lane"));
        };
        if inst.encoding != Encoding::Vop3
            || inst.words.len() > 2 && !matches!(lane, Operand::Literal(_))
        {
            return Err((at, "a lane write in an unknown encoding"));
        }
        if let Some(l) = Self::constant_lane(lane) {
            let mut w = self.copy_lane(inst, f, u8::from(l >= 32))?;
            put(&mut w[1], 9, 9, 128 + (l & 31));
            w.truncate(2);
            self.w(w);
            return Ok(());
        }
        let Operand::Scalar { code: s, .. } = *lane else {
            return Err((at, "a lane write to an unknown lane"));
        };
        // the slot by the lane's bit 5, the same in every lane: a branch (SCC kept around it)
        let t = self.t;
        let s = if s == EXEC_HI { t.xh } else { s };
        let mut zero = self.copy_lane(inst, f, 0)?;
        let mut one = self.copy_lane(inst, f, 1)?;
        put(&mut zero[1], 9, 9, u32::from(t.t));
        put(&mut one[1], 9, 9, u32::from(t.t));
        self.w(sop2("s_cselect_b32", t.k, Src::C(ONE), Src::C(ZERO)));
        self.w(sop2("s_and_b32", t.t, Src::C(s), Src::C(128 + 31)));
        self.w(sopc("s_bitcmp1_b32", Src::C(s), Src::C(128 + 5)));
        let (high, join) = (self.label(), self.label());
        self.branch("s_cbranch_scc1", high);
        self.w(zero);
        self.branch("s_branch", join);
        self.items.push(Item::Label(high));
        self.w(one);
        self.items.push(Item::Label(join));
        self.w(sopc("s_cmp_lg_u32", Src::C(t.k), Src::C(ZERO)));
        Ok(())
    }

    /// `ds_bpermute_b32`: each lane takes the data of the lane its address names, of 64
    /// (a source lane outside EXEC gives 0). With every lane on, each slot's addresses read
    /// both slots' data (masked by their EXEC dwords) within 32 lanes, and bit 5 of the lane
    /// named picks one.
    fn bpermute(&mut self, inst: &Instruction) -> Result<(), Refusal> {
        let at = inst.offset;
        let Fields::Ds {
            dst: Some(Operand::Vector { reg: d, .. }),
            addr: Some(Operand::Vector { reg: a, .. }),
            data,
            ..
        } = inst.fields(true)
        else {
            return Err((at, "a lane permute without its operands"));
        };
        let Some(Operand::Vector { reg: x, .. }) = data.first().copied() else {
            return Err((at, "a lane permute without its data"));
        };
        let (v, t) = (u32::from(self.v), self.t);
        let base = 2 * v;
        if base + u32::from(VTEMPS) > 256 {
            return Err((at, "no VGPRs left for a lane permute"));
        }
        self.vtemps = true;
        let (m0, m1, vx) = (base, base + 1, base + 6);
        let (d, a, x) = (u32::from(d), u32::from(a), u32::from(x));
        let offset = get(inst.words[0], 0, 16);
        let permute = |dst: u32, addr: u32, data: u32| {
            let mut w = inst.words.clone();
            put(&mut w[1], 0, 8, addr);
            put(&mut w[1], 8, 8, data);
            put(&mut w[1], 24, 8, dst);
            w
        };
        self.mov(t.xs, EXEC);
        self.w(sop1("s_mov_b32", EXEC, Src::C(MINUS_ONE)));
        self.w(cndmask(m0, u32::from(ZERO), 256 + x, t.xs));
        self.w(cndmask(m1, u32::from(ZERO), 256 + x + v, t.xh));
        for (slot, mask) in [(0, t.a), (1, t.b)] {
            let addr = a + slot * v;
            let (lo, hi) = (base + 2 + 2 * slot, base + 3 + 2 * slot);
            self.w(permute(lo, addr, m0));
            self.w(permute(hi, addr, m1));
            // bit 5 of the lane named: bit 7 of the byte address
            self.w(vop2("v_add_nc_u32", vx, Src::Lit(offset), addr));
            self.w(vop2("v_and_b32", vx, Src::Lit(0x80), vx));
            // v_cmp_ne_u32_e64 mask, 0, vx
            self.w(vec![
                0xD400_0000 | op(Encoding::Vop3, "v_cmp_ne_u32") << 16 | u32::from(mask),
                (256 + vx) << 9 | u32::from(ZERO),
            ]);
        }
        self.mov(EXEC, t.xs);
        self.w(cndmask(d, 256 + base + 2, 256 + base + 3, t.a));
        let one = cndmask(d + v, 256 + base + 4, 256 + base + 5, t.b);
        if d + v > 255 {
            return Err((at, "a VGPR past 255 once doubled"));
        }
        self.slot1(Copy {
            words: one,
            vcc: false,
            exec: false,
        });
        Ok(())
    }

    fn ds(&mut self, inst: &Instruction, name: &str) -> Result<(), Refusal> {
        let at = inst.offset;
        if name == "ds_bpermute_b32" {
            return self.bpermute(inst);
        }
        if matches!(
            name,
            "ds_permute_b32" | "ds_append" | "ds_consume" | "ds_ordered_count"
        ) || name.starts_with("ds_gws")
            || name.contains("addtid")
        {
            return Err((at, "a wave-wide LDS instruction"));
        }
        let Fields::Ds {
            dst,
            addr,
            data,
            gds,
            ..
        } = inst.fields(true)
        else {
            return Err((at, "an LDS instruction without fields"));
        };
        if gds {
            return Err((at, "GDS"));
        }
        let mut w = inst.words.clone();
        let v = u32::from(self.v);
        let mut shift = |lo: u32| {
            let r = get(w[1], lo, 8) + v;
            put(&mut w[1], lo, 8, r);
        };
        if addr.is_some() {
            shift(0);
        }
        for k in 0..data.len() as u32 {
            shift(8 + 8 * k);
        }
        if dst.is_some() {
            shift(24);
        }
        self.memory_copies(inst, w)
    }

    fn memory(&mut self, inst: &Instruction) -> Result<(), Refusal> {
        let at = inst.offset;
        let mut w = inst.words.clone();
        let v = u32::from(self.v);
        let shift = |w: &mut Vec<u32>, word: usize, lo: u32| {
            let r = get(w[word], lo, 8);
            put(&mut w[word], lo, 8, r + v);
        };
        match inst.fields(true) {
            Fields::Buffer {
                data,
                offen,
                idxen,
                lds,
                ..
            } => {
                if lds {
                    return Err((at, "a buffer load into LDS"));
                }
                if offen || idxen {
                    shift(&mut w, 1, 0);
                }
                if data.is_some() {
                    shift(&mut w, 1, 8);
                }
            }
            Fields::Image { addr, .. } => {
                shift(&mut w, 1, 0);
                shift(&mut w, 1, 8);
                for i in 1..addr.len() {
                    shift(&mut w, 2 + (i - 1) / 4, 8 * ((i as u32 - 1) % 4));
                }
            }
            Fields::Flat {
                dst,
                addr,
                data,
                lds,
                ..
            } => {
                if lds {
                    return Err((at, "a global load into LDS"));
                }
                if addr.is_some() {
                    shift(&mut w, 1, 0);
                }
                if data.is_some() {
                    shift(&mut w, 1, 8);
                }
                if dst.is_some() {
                    shift(&mut w, 1, 24);
                }
            }
            _ => return Err((at, "a memory instruction without fields")),
        }
        self.memory_copies(inst, w)
    }

    fn memory_copies(&mut self, inst: &Instruction, one: Vec<u32>) -> Result<(), Refusal> {
        let v = u32::from(self.v);
        if vectors(&inst.fields(true))
            .iter()
            .any(|&(r, n)| u32::from(r) + u32::from(n) + v > 256)
        {
            return Err((inst.offset, "a VGPR past 255 once doubled"));
        }
        self.check(inst, &one, v)?;
        self.w(inst.words.clone());
        self.slot1(Copy {
            words: one,
            vcc: false,
            exec: false,
        });
        Ok(())
    }
}
