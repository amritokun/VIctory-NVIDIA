//! The console's f16 arithmetic in native `half` (`lower/half.rs`), on the
//! adapters that run 16-bit operations: sums, differences, products and
//! fused multiply-adds against an exact model (integers in units of 2^-48,
//! rounded once), minima, maxima and medians against the f32 path, and the
//! 16-bit flags declared only where `half` is used.

use super::*;

/// `f` with the host's native 16-bit operations on or off, on this thread.
fn with_native16<R>(on: bool, f: impl FnOnce() -> R) -> R {
    let was = lower::TEST_NATIVE16.replace(Some(on));
    let r = f();
    lower::TEST_NATIVE16.set(was);
    r
}

/// Of `devices`, those that run native 16-bit operations.
fn native_devices(devices: &[(&'static str, bool)]) -> Vec<(&'static str, bool)> {
    devices
        .iter()
        .copied()
        .filter(|&(label, warp)| {
            let on = Host::new(warp).is_ok_and(|h| h.native16());
            if !on {
                eprintln!("{label}: no native 16-bit operations; skipped");
            }
            on
        })
        .collect()
}

/// VOP3P `op vdst, src0, src1, src2` with op_sel_hi on for every source.
const fn vop3p(op: u8, vdst: u8, src0: u16, src1: u16, src2: u16) -> [u32; 2] {
    [
        0xCC00_0000 | (op as u32 & 0x7F) << 16 | 1 << 14 | vdst as u32,
        3 << 27 | (src2 as u32 & 0x1FF) << 18 | (src1 as u32 & 0x1FF) << 9 | (src0 as u32 & 0x1FF),
    ]
}

/// The f16 `bits` as a signed count of 2^-24 (finite values only).
fn units(bits: u32) -> i128 {
    let (e, m) = (bits >> 10 & 0x1F, i128::from(bits & 0x3FF));
    let x = if e == 0 { m } else { (m | 0x400) << (e - 1) };
    if bits & 0x8000 != 0 { -x } else { x }
}

/// The f16 nearest (ties to even) to `n` × 2^-48, or toward zero; `neg_zero`
/// is the sign of an exact zero.
fn round16(n: i128, nearest: bool, neg_zero: bool) -> u32 {
    if n == 0 {
        return if neg_zero { 0x8000 } else { 0 };
    }
    let sign = if n < 0 { 0x8000 } else { 0 };
    let mag = n.unsigned_abs();
    let e = 127 - mag.leading_zeros() as i32 - 48;
    // The f16 spacing at that exponent, as a power of two of 2^-48.
    let q = (e.max(-14) - 10 + 48) as u32;
    let (k, rest) = (mag >> q, mag & ((1u128 << q) - 1));
    let half = 1u128 << (q - 1);
    let k = if nearest && (rest > half || rest == half && k & 1 == 1) {
        k + 1
    } else {
        k
    };
    let v = k << q;
    if v == 0 {
        return sign;
    }
    let e = 127 - v.leading_zeros() as i32 - 48;
    let bits = if e > 15 {
        if nearest { 0x7C00 } else { 0x7BFF }
    } else if e < -14 {
        (v >> 24) as u32
    } else {
        ((e + 15) as u32) << 10 | (v >> (e + 38)) as u32 & 0x3FF
    };
    sign | bits
}

/// `a * b + c` of f16 bits, rounded once.
fn fma_model(a: u32, b: u32, c: u32, nearest: bool) -> u32 {
    let ab = units(a) * units(b);
    let neg_zero = ab == 0 && units(c) == 0 && (a ^ b) & 0x8000 != 0 && c & 0x8000 != 0;
    round16(ab + units(c) * (1 << 24), nearest, neg_zero)
}

fn add_model(a: u32, b: u32, nearest: bool) -> u32 {
    fma_model(a, 0x3C00, b, nearest)
}

fn mul_model(a: u32, b: u32) -> u32 {
    fma_model(a, b, 0x8000, true)
}

/// `n` finite f16 values (denormals included) in sequence, either sign.
fn random_halves(n: usize, seed: u64) -> Vec<u32> {
    let mut x = seed;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let e = (x >> 16) as u32 % 31;
            x as u32 & 0x83FF | e << 10
        })
        .collect()
}

/// The inputs #2384 found to tell one rounding of a 16-bit multiply-add from
/// two (on an RTX 4070 Ti and RTX 5080), and the result rounded once. The
/// third also cancels.
const FMA_CASES: &[[u32; 4]] = &[
    [0x3C01, 0x3E00, 0x8001, 0x3E01],
    [0x3C03, 0x3E00, 0x0001, 0x3E05],
    [0x3C01, 0x3E00, 0xBE00, 0x1600],
    [0x6401, 0x3E00, 0x8400, 0x6601],
    [0x6403, 0x3E00, 0x0400, 0x6605],
];

#[test]
fn the_model_rounds_the_2384_cases_once() {
    for &[a, b, c, want] in FMA_CASES {
        assert_eq!(fma_model(a, b, c, true), want, "{a:04x} {b:04x} {c:04x}");
    }
    assert_eq!(add_model(0x3C00, 0x3C00, true), 0x4000);
    assert_eq!(add_model(0x7BFF, 0x7BFF, true), 0x7C00);
    assert_eq!(add_model(0x7BFF, 0x7BFF, false), 0x7BFF);
    assert_eq!(add_model(0x0001, 0x8001, true), 0, "an exact zero is +0");
    assert_eq!(add_model(0x8000, 0x8000, true), 0x8000);
    assert_eq!(mul_model(0x0001, 0x3800), 0, "2^-25 ties to even: 0");
    assert_eq!(mul_model(0x0003, 0x3800), 0x0002, "1.5 units ties to 2");
}

/// Sums, differences and products natively on every adapter with 16-bit
/// operations, fused multiply-adds (`v_fma_f16`, `v_fmac_f16`,
/// `v_pk_fma_f16`) on the hardware one (WARP rounds its 16-bit `FMad` in f32
/// first): each the exact result rounded once to nearest even.
#[test]
fn native_f16_arithmetic_rounds_once_to_nearest_even() {
    let all = native_devices(&[("hardware", false), ("warp", true)]);
    let hardware = native_devices(&[("hardware", false)]);
    let (a, b, c) = (
        random_halves(192, 0x2545_F491),
        random_halves(192, 0x9E37_79B9),
        random_halves(192, 0x7F4A_7C15),
    );
    let random: Vec<[u32; 4]> = (0..a.len()).map(|i| [a[i], b[i], c[i], 0]).collect();
    let mut fused = random.clone();
    fused.extend(FMA_CASES.iter().map(|&[a, b, c, _]| [a, b, c, 0]));
    type Model = fn([u32; 4]) -> u32;
    let cases: [(&str, Vec<u32>, Model, bool); 6] = [
        (
            "v_add_f16",
            vec![vop2(0x32, 0, vgpr(1), 2)],
            |i| add_model(i[0], i[1], true),
            false,
        ),
        (
            "v_sub_f16",
            vec![vop2(0x33, 0, vgpr(1), 2)],
            |i| add_model(i[0], i[1] ^ 0x8000, true),
            false,
        ),
        (
            "v_subrev_f16",
            vec![vop2(0x34, 0, vgpr(1), 2)],
            |i| add_model(i[1], i[0] ^ 0x8000, true),
            false,
        ),
        (
            "v_mul_f16",
            vec![vop2(0x35, 0, vgpr(1), 2)],
            |i| mul_model(i[0], i[1]),
            false,
        ),
        (
            "v_fma_f16",
            vop3(0x34B, 0, vgpr(1), vgpr(2), vgpr(3)).to_vec(),
            |i| fma_model(i[0], i[1], i[2], true),
            true,
        ),
        (
            "v_fmac_f16",
            vec![vop1(0x01, 0, vgpr(3)), vop2(0x36, 0, vgpr(1), 2)],
            |i| fma_model(i[0], i[1], i[2], true),
            true,
        ),
    ];
    for (name, body, model, is_fused) in cases {
        let shader = with_native16(true, || build_valu_cs(&body));
        let inputs = if is_fused { &fused } else { &random };
        let devices = if is_fused { &hardware } else { &all };
        if devices.is_empty() {
            continue;
        }
        run_cases_on(&shader, inputs, devices, |backend, _, i, got| {
            let want = model(i);
            assert_eq!(
                got & 0xFFFF,
                want,
                "{backend}: {name}({:04x}, {:04x}, {:04x})",
                i[0],
                i[1],
                i[2]
            );
        });
    }
    // Packed: both halves, each its own operands.
    let packed: Vec<[u32; 4]> = random
        .chunks(2)
        .map(|p| {
            [
                p[0][0] | p[1][0] << 16,
                p[0][1] | p[1][1] << 16,
                p[0][2] | p[1][2] << 16,
                0,
            ]
        })
        .collect();
    let halves = |x: u32| [x & 0xFFFF, x >> 16];
    let pk: [(&str, u8, Model, bool); 3] = [
        ("v_pk_add_f16", 0x0F, |i| add_model(i[0], i[1], true), false),
        ("v_pk_mul_f16", 0x10, |i| mul_model(i[0], i[1]), false),
        (
            "v_pk_fma_f16",
            0x0E,
            |i| fma_model(i[0], i[1], i[2], true),
            true,
        ),
    ];
    for (name, op, model, is_fused) in pk {
        let shader = with_native16(true, || {
            build_valu_cs(&vop3p(op, 0, vgpr(1), vgpr(2), vgpr(3)))
        });
        let devices = if is_fused { &hardware } else { &all };
        if devices.is_empty() {
            continue;
        }
        run_cases_on(&shader, &packed, devices, |backend, _, i, got| {
            let [a, b, c] = [halves(i[0]), halves(i[1]), halves(i[2])];
            let want = model([a[0], b[0], c[0], 0]) | model([a[1], b[1], c[1], 0]) << 16;
            assert_eq!(
                got, want,
                "{backend}: {name}({:08x}, {:08x}, {:08x})",
                i[0], i[1], i[2]
            );
        });
    }
}

/// Minima, maxima, medians and the clamp natively give what the f32 path
/// gives (exact either way), NaN for NaN, over zeros of both signs,
/// denormals, infinities, NaNs and ordinary numbers.
#[test]
fn native_f16_min_max_med3_and_clamp_match_the_f32_path() {
    let devices = native_devices(&[("hardware", false), ("warp", true)]);
    if devices.is_empty() {
        return;
    }
    let values = [
        0u32, 0x8000, 0x3C00, 0xBC00, 0x0001, 0x8001, 0x7C00, 0xFC00, 0x7E00, 0x7BFF, 0x3555,
    ];
    let mut pairs = Vec::new();
    for &a in &values {
        for &b in &values {
            pairs.push([a, b, 0x4000, 0]);
        }
    }
    let mut triples = Vec::new();
    for &a in &values[..7] {
        for &b in &values[..7] {
            for &c in &[0x8000u32, 0x3C00, 0x7E00, 0x0001] {
                triples.push([a, b, c, 0]);
            }
        }
    }
    let cases: [(&str, Vec<u32>, &Vec<[u32; 4]>); 7] = [
        ("v_max_f16", vec![vop2(0x39, 0, vgpr(1), 2)], &pairs),
        ("v_min_f16", vec![vop2(0x3A, 0, vgpr(1), 2)], &pairs),
        (
            "v_max3_f16",
            vop3(0x354, 0, vgpr(1), vgpr(2), vgpr(3)).to_vec(),
            &triples,
        ),
        (
            "v_min3_f16",
            vop3(0x351, 0, vgpr(1), vgpr(2), vgpr(3)).to_vec(),
            &triples,
        ),
        (
            "v_med3_f16",
            vop3(0x357, 0, vgpr(1), vgpr(2), vgpr(3)).to_vec(),
            &triples,
        ),
        (
            "v_pk_max_f16",
            vop3p(0x12, 0, vgpr(1), vgpr(2), vgpr(3)).to_vec(),
            &pairs,
        ),
        (
            "v_pk_min_f16",
            vop3p(0x11, 0, vgpr(1), vgpr(2), vgpr(3)).to_vec(),
            &pairs,
        ),
    ];
    let same = |x: u32, y: u32| x == y || is_f16_nan(x as u16) && is_f16_nan(y as u16);
    for (name, body, inputs) in cases {
        let packed = name.starts_with("v_pk_");
        // The packed forms get the same operands in both halves.
        let inputs: Vec<[u32; 4]> = if packed {
            inputs.iter().map(|i| i.map(|x| x | x << 16)).collect()
        } else {
            inputs.clone()
        };
        let mut outs = Vec::new();
        for native in [false, true] {
            let shader = with_native16(native, || build_valu_cs(&body));
            let mut got = Vec::new();
            run_cases_on(&shader, &inputs, &devices, |_, _, _, r| got.push(r));
            outs.push(got);
        }
        for (k, (&f32_path, &native)) in outs[0].iter().zip(&outs[1]).enumerate() {
            let i = inputs[k % inputs.len()];
            for half in 0..if packed { 2 } else { 1 } {
                let (x, y) = (
                    f32_path >> (16 * half) & 0xFFFF,
                    native >> (16 * half) & 0xFFFF,
                );
                assert!(
                    same(x, y),
                    "{name}({:04x}, {:04x}, {:04x}): f32 path {x:04x}, native {y:04x}",
                    i[0],
                    i[1],
                    i[2]
                );
            }
        }
    }
    // The clamp: +0 for NaN and for anything not above zero, 1 for anything
    // from 1 up (v_add_f16 with clamp, VOP3).
    let shader = with_native16(true, || {
        build_valu_cs(&vop3_mod(0x132, 0, vgpr(1), vgpr(2), 128, 0, 0, 0, true))
    });
    run_cases_on(&shader, &pairs, &devices, |backend, _, i, got| {
        let sum = if is_f16_nan(i[0] as u16)
            || is_f16_nan(i[1] as u16)
            || (i[0] | i[1]) & 0x7FFF == 0x7C00
        {
            None
        } else {
            Some(add_model(i[0], i[1], true))
        };
        let want = match sum {
            None => None,
            Some(r) if r & 0x8000 != 0 || r & 0x7FFF > 0x7C00 => Some(0),
            Some(r) if r >= 0x3C00 => Some(0x3C00),
            Some(r) => Some(r),
        };
        if let Some(want) = want {
            assert_eq!(
                got & 0xFFFF,
                want,
                "{backend}: clamp(v_add_f16({:04x}, {:04x}))",
                i[0],
                i[1]
            );
        } else {
            // A NaN or infinite sum: within [0, 1] either way.
            assert!(
                got & 0xFFFF <= 0x3C00,
                "{backend}: clamp(v_add_f16({:04x}, {:04x})) = {got:04x}",
                i[0],
                i[1]
            );
        }
    });
}

/// Whether a lowered program declares native 16-bit operations (`SFI0`).
fn declares_native16(shader: &HostShader) -> bool {
    let c = crate::dxbc::Container::parse(&shader.dxil).expect("a container");
    let sfi0 = c.part(crate::dxbc::FourCC::SFI0).expect("SFI0");
    u64::from_le_bytes(sfi0.data[..8].try_into().expect("8 bytes")) & 0x4_0000 != 0
}

/// `s_setreg_imm32_b32 hwreg(HW_REG_MODE, 2, 2), mode`: the f16 round mode.
const fn set_round16(mode: u32) -> [u32; 2] {
    [0xBA80_0881, mode]
}

/// Native 16-bit operations are declared exactly where `half` is used, and
/// a program that rounds 16-bit results toward zero keeps them in f32
/// (`half` rounds to nearest), with the result rounded toward zero.
#[test]
fn native_16bit_operations_are_declared_where_used_and_toward_zero_stays_in_f32() {
    let add = vec![vop2(0x32, 0, vgpr(1), 2)];
    let pk_fma = vop3p(0x0E, 0, vgpr(1), vgpr(2), vgpr(3)).to_vec();
    let cvt = vec![vop1(0x0A, 0, vgpr(1))];
    let mut rtz = set_round16(3).to_vec();
    rtz.extend(&add);
    for (what, body, native) in [
        ("add", &add, true),
        ("pk_fma", &pk_fma, true),
        ("cvt", &cvt, false),
        ("toward zero", &rtz, false),
    ] {
        assert!(
            !declares_native16(&with_native16(false, || build_valu_cs(body))),
            "{what}: f32 path"
        );
        assert_eq!(
            declares_native16(&with_native16(true, || build_valu_cs(body))),
            native,
            "{what}"
        );
    }
    let devices = native_devices(&[("hardware", false), ("warp", true)]);
    if devices.is_empty() {
        return;
    }
    let shader = with_native16(true, || build_valu_cs(&rtz));
    let (a, b) = (
        random_halves(96, 0x1234_5678),
        random_halves(96, 0x8765_4321),
    );
    let inputs: Vec<[u32; 4]> = a.iter().zip(&b).map(|(&a, &b)| [a, b, 0, 0]).collect();
    run_cases_on(&shader, &inputs, &devices, |backend, _, i, got| {
        // The f32 path: the sum rounded to f32 (to nearest), then that toward
        // zero, which differs from the exact sum's where a far smaller
        // operand is lost in f32.
        let f = (f64::from(f16_to_f32(i[0] as u16)) + f64::from(f16_to_f32(i[1] as u16))) as f32;
        let want = round16(
            (f64::from(f) * 2f64.powi(48)) as i128,
            false,
            f.is_sign_negative(),
        );
        assert_eq!(
            got & 0xFFFF,
            want,
            "{backend}: toward zero v_add_f16({:04x}, {:04x})",
            i[0],
            i[1]
        );
    });
}
