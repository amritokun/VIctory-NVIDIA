//! Byte-level fixtures for audited scalar and vector mask producers.
use super::*;

type Reject = &'static str;

#[derive(Clone, Copy)]
enum Compare {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Compare {
    fn eval<T: PartialOrd>(self, a: T, b: T) -> bool {
        match self {
            Self::Eq => a == b,
            Self::Ne => a != b,
            Self::Lt => a < b,
            Self::Le => a <= b,
            Self::Gt => a > b,
            Self::Ge => a >= b,
        }
    }
}

fn sread(w: &ConsoleWave64, code: usize, wide: bool, literal: Option<u32>) -> Result<u64, Reject> {
    let result = match code {
        0..=107 if !wide => u64::from(w.sgpr[code]),
        0..=106 if code % 2 == 0 => w.pair(code),
        126 if wide => w.exec,
        126 => u64::from(w.exec as u32),
        127 if !wide => w.exec >> 32,
        128..=192 => (code - 128) as u64,
        193..=208 => (192i64 - code as i64) as u64,
        240 if !wide => u64::from(0.5f32.to_bits()),
        242 if !wide => u64::from(1f32.to_bits()),
        243 if !wide => u64::from((-1f32).to_bits()),
        255 if !wide => u64::from(literal.ok_or("missing literal")?),
        _ => return Err("UNSUPPORTED_SEMANTICS scalar source"),
    };
    Ok(if wide {
        result
    } else {
        u64::from(result as u32)
    })
}

fn swrite(w: &mut ConsoleWave64, code: usize, wide: bool, value: u64) -> Result<(), Reject> {
    match code {
        0..=107 if !wide => w.sgpr[code] = value as u32,
        0..=106 if code % 2 == 0 => w.write_pair(code, value),
        126 if wide => w.exec = value,
        126 => w.exec = (w.exec & HIGH) | u64::from(value as u32),
        127 if !wide => w.exec = (w.exec & LOW) | (value << 32),
        _ => return Err("UNSUPPORTED_SEMANTICS scalar destination"),
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Number {
    U32,
    I32,
    F32,
}

fn vread(w: &ConsoleWave64, lane: usize, code: usize, literal: Option<u32>) -> Result<u32, Reject> {
    if code >= 256 {
        w.vgpr[lane].get(code - 256).copied().ok_or("missing VGPR")
    } else {
        sread(w, code, false, literal).map(|v| v as u32)
    }
}

fn cndmask(
    w: &mut ConsoleWave64,
    dst: usize,
    src: [usize; 2],
    mask: u64,
    literal: Option<u32>,
) -> Result<(), Reject> {
    if dst >= w.vgpr[0].len() {
        return Err("missing destination VGPR");
    }
    w.vector(dst, |wave, lane| {
        let selected = src[usize::from(mask & (1 << lane) != 0)];
        Ok(Some(vread(wave, lane, selected, literal)?))
    })
}

fn vpredicate(
    w: &ConsoleWave64,
    lane: usize,
    a: usize,
    b: usize,
    cmp: Compare,
    number: Number,
    literal: Option<u32>,
) -> Result<bool, Reject> {
    let (a, b) = (vread(w, lane, a, literal)?, vread(w, lane, b, literal)?);
    Ok(match number {
        Number::U32 => cmp.eval(a, b),
        Number::I32 => cmp.eval(a as i32, b as i32),
        Number::F32 => {
            let (a, b) = (f32::from_bits(a), f32::from_bits(b));
            if ![a, b].into_iter().all(|x| x == 0.0 || x.is_normal()) {
                return Err("UNSUPPORTED_SEMANTICS F32 mode or exceptional operand");
            }
            cmp.eval(a, b)
        }
    })
}

fn vcompare(
    w: &mut ConsoleWave64,
    opcode: u32,
    dst: usize,
    a: usize,
    b: usize,
    literal: Option<u32>,
    split: bool,
) -> Result<(), Reject> {
    let number = match opcode & 0xc0 {
        0 => Number::F32,
        0x80 => Number::I32,
        0xc0 => Number::U32,
        _ => return Err("UNSUPPORTED_SEMANTICS V_CMP type"),
    };
    // Only audited F32 and 32-bit integer ranges, never the F16/I64 variants.
    if opcode & 0x28 != 0 {
        return Err("UNSUPPORTED_SEMANTICS V_CMP width");
    }
    let cmp = match opcode & 7 {
        1 => Compare::Lt,
        2 => Compare::Eq,
        3 => Compare::Le,
        4 => Compare::Gt,
        5 => Compare::Ne,
        6 => Compare::Ge,
        _ => return Err("UNSUPPORTED_SEMANTICS V_CMP predicate"),
    };
    let vote = |lane| -> Result<bool, Reject> {
        Ok(w.active(lane) && vpredicate(w, lane, a, b, cmp, number, literal)?)
    };
    let mask = if split {
        let half = |base: usize| -> Result<u32, Reject> {
            (0..32).try_fold(0, |bits, lane| {
                Ok(bits | (u32::from(vote(base + lane)?) << lane))
            })
        };
        (u64::from(half(32)?) << 32) | u64::from(half(0)?)
    } else {
        (0..64).try_fold(0, |mask, lane| -> Result<u64, Reject> {
            Ok(mask | (u64::from(vote(lane)?) << lane))
        })?
    };
    let cmpx = opcode & 0x10 != 0;
    swrite(w, if cmpx { 126 } else { dst }, true, mask)
}

// Raw decoder restricted to audited fixtures. Width and condition are part of
// the opcode. Unknown or malformed instructions do not commit state or PC.
fn raw(w: &mut ConsoleWave64, words: &[u32], split: bool) -> Result<(), Reject> {
    let x = *words.first().ok_or("missing instruction")?;
    let lit = words.get(1).copied();
    let b = |shift| ((x >> shift) & 255u32) as usize;
    let top = x & 0xff80_0000;
    if top == 0xbf80_0000 {
        let kind = match b(16) & 127 {
            2 => {
                w.pc =
                    w.pc.wrapping_add(4)
                        .wrapping_add_signed(i64::from(x as i16) * 4);
                return Ok(());
            }
            4 => Condition::SccZero,
            5 => Condition::SccOne,
            6 => Condition::VccZero,
            7 => Condition::VccNonzero,
            8 => Condition::ExecZero,
            9 => Condition::ExecNonzero,
            _ => return Err("UNSUPPORTED_SEMANTICS SOPP"),
        };
        return w.step(Op::Branch(kind, x as i16)).map_err(|_| "SOPP");
    }
    if top == 0xbe80_0000 {
        let op = b(8);
        let dst = b(16) & 127;
        match op {
            3 | 4 => {
                let wide = op == 4;
                let src = sread(w, b(0), wide, lit)?;
                swrite(w, dst, wide, src)?;
            }
            19 | 20 => {
                let src = sread(w, b(0), op == 20, lit)?;
                let first = if src == 0 {
                    u32::MAX
                } else {
                    src.trailing_zeros()
                };
                swrite(w, dst, false, u64::from(first))?;
            }
            36 | 37 if dst < 106 => {
                let src = sread(w, b(0), true, lit)?;
                let old = w.exec;
                swrite(w, dst, true, old)?;
                w.exec = if op == 36 { old & src } else { old | src };
                w.scc = w.exec != 0;
            }
            _ => return Err("UNSUPPORTED_SEMANTICS SOP1"),
        }
    } else if top == 0xbf00_0000 {
        let op = b(16) & 127;
        let (a, b) = (
            sread(w, b(0), false, lit)? as u32,
            sread(w, b(8), false, lit)? as u32,
        );
        let cmp = match op % 6 {
            0 => Compare::Eq,
            1 => Compare::Ne,
            2 => Compare::Gt,
            3 => Compare::Ge,
            4 => Compare::Lt,
            _ => Compare::Le,
        };
        w.scc = match op {
            0..=5 => cmp.eval(a as i32, b as i32),
            6..=11 => cmp.eval(a, b),
            _ => return Err("UNSUPPORTED_SEMANTICS SOPC"),
        };
    } else if x & 0xfe00_0000 == 0x7c00_0000 {
        vcompare(
            w,
            (x >> 17) & 255,
            106,
            (x & 511) as usize,
            b(9) + 256,
            lit,
            split,
        )?;
    } else if x & 0xfc00_0000 == 0xd400_0000 {
        let second = lit.ok_or("missing VOP3")?;
        let op = (x >> 16) & 1023;
        if x & 0xff00 != 0 || second >> 27 != 0 {
            return Err("UNSUPPORTED_SEMANTICS VOP3 modifiers/opcode");
        }
        let a = (second & 511) as usize;
        let y = ((second >> 9) & 511) as usize;
        if op == 0x101 {
            let mask = sread(w, ((second >> 18) & 511) as usize, true, None)?;
            cndmask(w, b(0), [a, y], mask, words.get(2).copied())?;
        } else if op <= 255 {
            vcompare(w, op, b(0), a, y, words.get(2).copied(), split)?;
        } else {
            return Err("UNSUPPORTED_SEMANTICS VOP3 opcode");
        }
    } else if x >> 25 == 1 {
        cndmask(w, b(17), [(x & 511) as usize, b(9) + 256], w.vcc(), lit)?;
    } else if x >> 30 == 2 {
        let op = (x >> 23) & 127;
        let wide = op & 1 != 0;
        let (a, y) = (sread(w, b(0), wide, lit)?, sread(w, b(8), wide, lit)?);
        let value = match op {
            10 | 11 => {
                if w.scc {
                    a
                } else {
                    y
                }
            }
            14 | 15 => a & y,
            16 | 17 => a | y,
            18 | 19 => a ^ y,
            20 | 21 => a & !y,
            _ => return Err("UNSUPPORTED_SEMANTICS SOP2"),
        };
        swrite(w, b(16) & 127, wide, value)?;
        if op >= 14 {
            w.scc = value != 0;
        }
    } else {
        return Err("UNSUPPORTED_SEMANTICS opcode");
    }
    w.pc = w.pc.wrapping_add(words.len() as u64 * 4);
    Ok(())
}

// shader B 0x9c0..0xa0c (producers only), shader A 0x3194/0x31a8,
// and the common restore at 0x2f10/0x2aac (pairs differ at that site).
const MASK_CHAIN: &[&[u32]] = &[
    &[0x8703_ff27, 0x200],
    &[0xbf06_8003],
    &[0x8588_807e],
    &[0x7c08_4722],
    &[0x89ea_6a08],
    &[0x858c_807e],
    &[0x878c_6a0c],
    &[0xbe90_240c],
    &[0xbf88_00a6],
    &[0xbeba_147e],
    &[0x7d24_243a],
    &[0xbefe_0410],
];

pub(super) const MASK_CASES: [(u64, u32); 5] = [
    (LOW, 0),
    (HIGH, 0),
    (HIGH, 0x200),
    (u64::MAX, 0x200),
    (0, 0),
];

pub(super) fn mask_chain(exec: u64, flags: u32, split: bool) -> [u32; 16] {
    let mut w = ConsoleWave64::new(36);
    w.exec = exec;
    w.sgpr[39] = flags;
    w.write_pair(106, 0x8000_0000_0000_0001); // unrelated prior VCC
    w.scc = true;
    for (i, v) in w.vgpr.iter_mut().enumerate() {
        v[18] = i as u32;
        v[34] = (i as f32).to_bits();
        v[35] = 31.5f32.to_bits();
    }
    let mut out = [0; 16];
    for (i, words) in MASK_CHAIN.iter().enumerate() {
        let before = w.pc;
        raw(&mut w, words, split).unwrap();
        match i {
            4 => {
                out[0] = w.sgpr[106];
                out[1] = w.sgpr[107];
            }
            7 => {
                out[2] = w.exec as u32;
                out[3] = (w.exec >> 32) as u32;
                out[4] = w.scc as u32;
            }
            8 => out[5] = (w.pc == before + 4 + 0xa6 * 4) as u32,
            9 => out[6] = w.sgpr[58],
            10 => {
                out[7] = w.exec as u32;
                out[8] = (w.exec >> 32) as u32;
            }
            11 => {
                out[9] = w.exec as u32;
                out[10] = (w.exec >> 32) as u32;
            }
            _ => {}
        }
    }
    out[11] = w.scc as u32;
    out[12] = w.sgpr[106];
    out[13] = w.sgpr[107];
    out
}

#[cfg(windows)]
#[test]
#[ignore = "requires DXC and a Wave32 GPU"]
fn producers_gpu_watchdog() {
    guarded_gpu_test(
        "guest_producers.hlsl",
        "wave64_oracle::cfg_prototype::cfg_gpu_worker",
        &["-D", "GUEST_PRODUCERS=1"],
    );
}

#[test]
fn raw_producers_masks_and_selected_lane() {
    for (exec, flags, vcc, picked) in [
        (LOW, 0, LOW, 0),
        (HIGH, 0, 0, u32::MAX),
        (HIGH, 0x200, HIGH, 32),
        (u64::MAX, 0x200, HIGH, 32),
        (0, 0, 0, u32::MAX),
    ] {
        let a = mask_chain(exec, flags, false);
        assert_eq!(a, mask_chain(exec, flags, true));
        assert_eq!(
            &a[..7],
            &[
                vcc as u32,
                (vcc >> 32) as u32,
                vcc as u32,
                (vcc >> 32) as u32,
                u32::from(vcc != 0),
                u32::from(vcc == 0),
                picked
            ]
        );
        assert_eq!(&a[9..11], &[exec as u32, (exec >> 32) as u32]);
    }
}

#[test]
fn raw_width_alias_joins_backedge_and_refusal() {
    let mut w = fixture();
    w.exec = LOW | (1 << 63);
    w.write_pair(2, HIGH);
    raw(&mut w, &[0xbe82_2402], false).unwrap(); // source aliases save destination
    assert_eq!(w.pair(2), LOW | (1 << 63));
    assert_eq!(w.exec, 1 << 63);
    raw(&mut w, &[0xbeff_03c1], false).unwrap(); // only EXEC_HI
    assert_eq!(w.exec, HIGH);
    raw(&mut w, &[0x850c_0001], false).unwrap(); // cselect_b32 preserves SCC and next dword
    raw(&mut w, &[0x8882_026a], false).unwrap(); // OR pair with VCC
    raw(&mut w, &[0x8982_c102], false).unwrap(); // XOR pair with -1
    raw(&mut w, &[0x8afe_7e0a], false).unwrap(); // ANDN2 -> EXEC
    assert_eq!(w.exec, 0);
    let at = w.pc;
    raw(&mut w, &[0xbf88_fffe], false).unwrap(); // negative EXECZ edge
    assert_eq!(w.pc, at - 4);
    let before = w.clone();
    assert!(raw(&mut w, &[0x4a04_04fa, 0xff09_1102], false).is_err());
    assert_eq!(w, before);

    w.exec = 1 << 47;
    raw(&mut w, &[0xbea0_25c1], false).unwrap(); // shader B 0x2c28: OR_SAVEEXEC
    assert_eq!((w.exec, w.pair(32), w.scc), (u64::MAX, 1 << 47, true));
    raw(&mut w, &[0xbefe_0420], false).unwrap(); // 0x2c74: restore
    assert_eq!((w.exec, w.scc), (1 << 47, true));
}

#[test]
fn extracted_cndmask_prefills_vector_before_dpp() {
    let mut w = ConsoleWave64::new(8);
    w.exec = 1 << 47;
    for regs in &mut w.vgpr {
        regs[7] = 9;
    }
    raw(&mut w, &[0xbea0_25c1], false).unwrap();
    raw(&mut w, &[0xd501_0001, 0x0082_0e80], false).unwrap(); // shader B 0x2c2c
    for (lane, regs) in w.vgpr.iter().enumerate() {
        assert_eq!(regs[1], if lane == 47 { 9 } else { 0 });
    }
    assert_eq!(w.exec, u64::MAX);
}

// 0xdf4 (shader B) / 0xe04 (shader A) supply CMPX; branch immediates
// are relocated to the synthetic loop. v37 models the producer's input.
pub(super) fn extracted_loop(exec: u64, split: bool) -> [u32; 4] {
    let mut wave = ConsoleWave64::new(38);
    wave.exec = exec;
    wave.write_pair(16, exec);
    let mut rounds = 0;
    let mut trace = 0;
    while wave.pc < 16 {
        let op = match wave.pc {
            0 => {
                assert!(rounds < 4, "PROTOTYPE_BUG loop made no progress");
                for (lane, regs) in wave.vgpr.iter_mut().enumerate() {
                    regs[37] = u32::from(lane % 4 > rounds);
                }
                rounds += 1;
                0x7daa_4a80 // v_cmpx_ne_u32 exec, 0, v37
            }
            4 => 0xbf88_0001,  // exit to the single restore predecessor
            8 => 0xbf82_fffd,  // backedge to CMPX
            12 => 0xbefe_0410, // restore
            _ => unreachable!(),
        };
        if wave.pc == 4 {
            trace = (trace << 8) | wave.exec.count_ones();
        }
        raw(&mut wave, &[op], split).unwrap();
    }
    [
        rounds as u32,
        trace,
        wave.exec as u32,
        (wave.exec >> 32) as u32,
    ]
}

#[test]
fn extracted_loop_reaches_one_restore_join() {
    for (exec, trace) in [
        (0, 0),
        (LOW, 0x1810_0800),
        (HIGH, 0x1810_0800),
        (u64::MAX, 0x3020_1000),
    ] {
        let result = extracted_loop(exec, false);
        assert_eq!(
            result,
            [
                if exec == 0 { 1 } else { 4 },
                trace,
                exec as u32,
                (exec >> 32) as u32
            ]
        );
        assert_eq!(result, extracted_loop(exec, true));
    }
}

#[test]
fn local_waits_do_not_order_guest_lds_after_split() {
    #[derive(Clone, Copy)]
    enum Event {
        LowWrite,
        HighOr,
        HighRead,
    }
    let simulate = |events: [Event; 3]| {
        let mut lds = [0xdead, 0];
        let mut high_observed = None;
        for event in events {
            match event {
                Event::LowWrite => lds = [0xf00, 0],
                Event::HighOr => lds[1] |= 4,
                Event::HighRead => high_observed = Some(lds),
            }
        }
        high_observed.unwrap()
    };
    use Event::*;
    // Each event includes its issuing wave's completion. The high wave's
    // OR→READ order is identical. Only the unrelated low completion moves.
    assert_eq!(simulate([LowWrite, HighOr, HighRead]), [0xf00, 4]);
    assert_eq!(simulate([HighOr, HighRead, LowWrite]), [0xdead, 4]);
}

#[test]
fn negative_zero_literal_from_guest_compare() {
    // shader A:0xe74 (shader B:0xe64). This tests the exact literal,
    // leaving the reachability of each register FP class unclaimed.
    let words = [0xd401_006a, 0x0000_02ff, 0x8000_0000];
    let mut w = fixture();
    w.exec = 1 << 47;
    for (rhs, flags) in [(-0.0f32, 0), (0.0, 0), (1.0, 1 << 47), (-1.0, 0)] {
        w.sgpr[1] = rhs.to_bits();
        raw(&mut w, &words, false).unwrap();
        assert_eq!(w.vcc(), flags);
        assert_eq!(w.exec, 1 << 47);
    }
}
