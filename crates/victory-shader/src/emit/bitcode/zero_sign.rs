//! Exact float value-range and zero-sign-insensitivity simplifications for [`Module`].
//!
//! On hosts that do not promise RDNA2's `-0 < +0` ordering for `FMax`/`FMin` or
//! `0 * x = +0` for `v_mul_legacy_f32`, the lowering emits guard sequences:
//! - `legacy_mul(a, b)`: `select(a == 0 || b == 0, +0.0, a * b)` (5 insts)
//! - `max_min(a, b)`: `select(((|a| | |b|) & 0x7fff_ffff) == 0, signed_zero, fmax/fmin)` (9 insts)
//! - `med3(a, b, c)` with a `±0.0` bound: general 5-call + NaN-select sequence
//!
//! All rewrites here are exact on every host (both FTZ hardware and non-FTZ WARP):
//! 1. Static float properties (`FloatProps`: finite, non-NaN, non-zero bits,
//!    normal non-zero, non-negative) prove a guard or NaN test (`UNO`/`ORD`)
//!    can never change any bit, or
//! 2. A backward liveness pass proves no downstream consumer can ever observe
//!    the difference between `+0.0` and `-0.0` (and for `legacy_mul`, neither
//!    `0 * inf` nor `0 * NaN` can occur).
//!
//! Every bit in [`FloatProps`] is invariant under stripping guard selects, so
//! rewriting all proven-redundant guards simultaneously is sound by induction.

use super::opt::{Effect, effect, map_operands};
use super::{Bin, Cast, Inst, Module, Op, Term, TypeDef, V, for_each_operand, pred};

/// Guaranteed properties of a float value that hold even after stripping
/// zero-sign / legacy-mul guard selects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct FloatProps(u8);

impl FloatProps {
    /// Never `±inf` or `NaN`.
    pub(crate) const FINITE: u8 = 1 << 0;
    /// Never `NaN` (superset of `FINITE`; includes `±inf`).
    pub(crate) const NON_NAN: u8 = 1 << 1;
    /// Magnitude bits `(bits & 0x7FFF_FFFF) != 0` (never `+0.0` or `-0.0`;
    /// denormals, normals, `±inf`, and `NaN` all qualify for integer-bit tests).
    pub(crate) const NON_ZERO_BITS: u8 = 1 << 2;
    /// Exponent bits `(bits & 0x7F80_0000) != 0` (never `±0.0` and never a
    /// denormal that FTZ hardware could flush to `±0.0`).
    pub(crate) const NORMAL_NON_ZERO: u8 = 1 << 3;
    /// Sign bit is `0` whenever non-NaN (never `< 0.0`, never `-0.0`, never a
    /// negative denormal).
    pub(crate) const NON_NEG: u8 = 1 << 4;

    pub(crate) fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }

    fn intersect(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// True if this value can never be `-0.0` (nor a negative denormal under FTZ).
    fn no_neg_zero(self) -> bool {
        self.has(Self::NON_NEG) || self.has(Self::NORMAL_NON_ZERO)
    }
}

/// Float properties of a constant f32 bit pattern.
fn const_float_props(bits: u32) -> FloatProps {
    let mag = bits & 0x7FFF_FFFF;
    let exp = bits & 0x7F80_0000;
    let mut p = 0u8;
    if exp != 0x7F80_0000 {
        p |= FloatProps::FINITE | FloatProps::NON_NAN;
    } else if mag == 0x7F80_0000 {
        p |= FloatProps::NON_NAN;
    }
    if mag != 0 {
        p |= FloatProps::NON_ZERO_BITS;
    }
    if exp != 0 {
        p |= FloatProps::NORMAL_NON_ZERO;
    }
    if bits & 0x8000_0000 == 0 {
        p |= FloatProps::NON_NEG;
    }
    FloatProps(p)
}

fn normal_neg_const(m: &Module, v: V) -> bool {
    m.float_k(v).is_some_and(|k| {
        let bits = k.to_bits();
        bits & 0x8000_0000 != 0 && (bits & 0x7F80_0000) != 0 && (bits & 0x7FFF_FFFF) <= 0x7F80_0000
    })
}

fn is_pos_zero(m: &Module, v: V) -> bool {
    m.float_k(v).is_some_and(|k| k.to_bits() == 0)
}

fn is_any_zero(m: &Module, v: V) -> bool {
    m.float_k(v).is_some_and(|k| k.to_bits() & 0x7FFF_FFFF == 0)
}

fn is_neg_zero(m: &Module, v: V) -> bool {
    m.float_k(v).is_some_and(|k| k.to_bits() == 0x8000_0000)
}

/// DXIL opcode of an `Op::Call`, if its first argument is an integer constant.
fn call_opcode(m: &Module, args: &[V]) -> Option<u64> {
    m.int_k(*args.first()?).map(|(_, code)| code)
}

fn is_float_inst(m: &Module, i: usize) -> bool {
    matches!(m.types.get(m.insts[i].ty.0 as usize), Some(TypeDef::Float))
}

/// Recognized `max_min` zero-sign guard:
/// - Two-variable form: `Select(EQ(And(Or(ia, ib), 0x7fff_ffff), 0), bitcast(And|Or(ia, ib)), FMax|FMin(a, b))`
/// - Folded zero-constant form: `Select(EQ(And(ia [| 0x8000_0000], 0x7fff_ffff), 0), signed_v, FMax|FMin(x, ±0.0))`
#[derive(Clone, Copy)]
struct MaxMinGuard {
    fm: V,
    a: V,
    b: V,
}

/// Recognized `legacy_mul` guard:
/// - `Select(Or(OEQ(a, 0), OEQ(b, 0)), +0.0, Mul(a, b))` (two-sided), or
/// - `Select(OEQ(x, 0), +0.0, Mul(a, b))` where `x == a` or `x == b` (one-sided).
#[derive(Clone, Copy)]
struct LegacyMulGuard {
    mul: V,
    a: V,
    b: V,
    /// `Some((cmp_a, cmp_b))` for two-sided `Or(OEQ(a, 0), OEQ(b, 0))`,
    /// `None` for single-sided `OEQ(x, 0)`.
    two_sided: Option<(V, V)>,
    /// For single-sided `OEQ(x, 0)`, `true` if `x == a`, `false` if `x == b`.
    single_is_a: bool,
}

/// Recognized general `med3(x, zero, bound)` where one bound is `±0.0` and the
/// other is a normal/infinity constant.
#[derive(Clone, Copy)]
struct ZeroBoundMed3 {
    x: V,
    lo_bits: u32,
    hi_bits: u32,
    zero_is_pos: bool,
    /// Existing `t = FMin(FMax(x, lo), hi)` if the operands were already in
    /// canonical `(x, lo, hi)` or `(lo, x, hi)` order.
    reuse_clamp: Option<V>,
    /// `dx.op.binary.f32` function id for emitting `FMax`/`FMin` when not reusable.
    binary_fn: u32,
    /// Block containing this `Select`.
    block: usize,
}

fn as_bitcast_of_float(m: &Module, v: V) -> Option<(u32, V)> {
    let V::Inst(i) = v else { return None };
    let Op::Cast(Cast::Bitcast, src) = m.insts[i as usize].op else {
        return None;
    };
    Some((i, src))
}

/// True if integer value `iv` holds the exact IEEE-754 bits of float value `fv`
/// (either `iv = bitcast(fv)` or `fv = bitcast(iv)` after `FOLD` collapses
/// `bitcast(bitcast(iv))`). When `iv` is a `bitcast(fv)` instruction, returns
/// `Some(Some(iv_inst_id))`; when `fv = bitcast(iv)`, returns `Some(None)`.
fn match_float_bits(m: &Module, iv: V, fv: V) -> Option<Option<u32>> {
    if let Some((i, src)) = as_bitcast_of_float(m, iv)
        && src == fv
    {
        return Some(Some(i));
    }
    if let V::Inst(fi) = fv
        && let Op::Cast(Cast::Bitcast, src) = m.insts[fi as usize].op
        && src == iv
    {
        return Some(None);
    }
    None
}

fn match_zero_cmp(m: &Module, v: V) -> Option<V> {
    let V::Inst(i) = v else { return None };
    let Op::Cmp(pred::OEQ, x, y) = m.insts[i as usize].op else {
        return None;
    };
    if is_any_zero(m, y) {
        Some(x)
    } else if is_any_zero(m, x) {
        Some(y)
    } else {
        None
    }
}

fn match_max_min_guard(m: &Module, i: usize) -> Option<MaxMinGuard> {
    let Op::Select(cond, signed_v, fm) = m.insts[i].op else {
        return None;
    };
    let V::Inst(fm_i) = fm else { return None };
    let Op::Call(_, fm_args) = &m.insts[fm_i as usize].op else {
        return None;
    };
    let code = call_opcode(m, fm_args)?;
    if !matches!(code, 35 | 36) || fm_args.len() != 3 {
        return None;
    }
    let (a, b) = (fm_args[1], fm_args[2]);
    let expected_sign_op = if code == 35 { Bin::And } else { Bin::Or };

    // cond = EQ(And(either_v, 0x7FFF_FFFF), 0)
    let V::Inst(c_i) = cond else { return None };
    let Op::Cmp(pred::EQ, lhs, rhs) = m.insts[c_i as usize].op else {
        return None;
    };
    let mag_v = if m.int_k(rhs) == Some((32, 0)) {
        lhs
    } else if m.int_k(lhs) == Some((32, 0)) {
        rhs
    } else {
        return None;
    };
    let V::Inst(mag_i) = mag_v else { return None };
    let Op::Bin(Bin::And, m1, m2) = m.insts[mag_i as usize].op else {
        return None;
    };
    let either_v = if m.int_k(m2) == Some((32, 0x7FFF_FFFF)) {
        m1
    } else if m.int_k(m1) == Some((32, 0x7FFF_FFFF)) {
        m2
    } else {
        return None;
    };

    // Case 1: two-variable form where `either_v = Or(sa, sb)` and `signed_v = bitcast(And|Or(sa, sb))`.
    if let V::Inst(sv_i) = signed_v
        && let Op::Cast(Cast::Bitcast, V::Inst(si_i)) = m.insts[sv_i as usize].op
        && let Op::Bin(sop, sa, sb) = m.insts[si_i as usize].op
        && sop == expected_sign_op
        && let V::Inst(e_i) = either_v
        && let Op::Bin(Bin::Or, e1, e2) = m.insts[e_i as usize].op
        && ((e1 == sa && e2 == sb) || (e1 == sb && e2 == sa))
        && ((match_float_bits(m, sa, a).is_some() && match_float_bits(m, sb, b).is_some())
            || (match_float_bits(m, sa, b).is_some() && match_float_bits(m, sb, a).is_some()))
    {
        return Some(MaxMinGuard { fm, a, b });
    }

    // Case 2: folded zero-constant form `max_min(x, ±0.0)` where `merge`
    // folded `bitcast(±0.0)` to an integer constant and simplified `or`/`and`.
    let (x, z) = if is_any_zero(m, b) {
        (a, b)
    } else if is_any_zero(m, a) {
        (b, a)
    } else {
        return None;
    };
    let ia_val = if match_float_bits(m, either_v, x).is_some() {
        either_v
    } else if let V::Inst(e_i) = either_v
        && let Op::Bin(Bin::Or, e1, e2) = m.insts[e_i as usize].op
    {
        if m.int_k(e2) == Some((32, 0x8000_0000)) && match_float_bits(m, e1, x).is_some() {
            e1
        } else if m.int_k(e1) == Some((32, 0x8000_0000)) && match_float_bits(m, e2, x).is_some() {
            e2
        } else {
            return None;
        }
    } else {
        return None;
    };
    let neg_z = is_neg_zero(m, z);
    let signed_ok = match (code == 35, neg_z) {
        // max(x, +0.0): signed zero is +0.0
        (true, false) => is_pos_zero(m, signed_v),
        // min(x, +0.0): signed zero is x (or bitcast(ia_val))
        (false, false) => {
            signed_v == x
                || matches!(signed_v, V::Inst(sv) if matches!(m.insts[sv as usize].op, Op::Cast(Cast::Bitcast, s) if s == ia_val))
        }
        // max(x, -0.0): signed zero is bitcast(ia_val & 0x8000_0000)
        (true, true) => {
            let V::Inst(sv) = signed_v else { return None };
            let Op::Cast(Cast::Bitcast, V::Inst(si)) = m.insts[sv as usize].op else {
                return None;
            };
            let Op::Bin(Bin::And, s1, s2) = m.insts[si as usize].op else {
                return None;
            };
            (s1 == ia_val && m.int_k(s2) == Some((32, 0x8000_0000)))
                || (s2 == ia_val && m.int_k(s1) == Some((32, 0x8000_0000)))
        }
        // min(x, -0.0): signed zero is -0.0 or bitcast(ia_val | 0x8000_0000)
        (false, true) => {
            is_neg_zero(m, signed_v)
                || matches!(signed_v, V::Inst(sv) if matches!(m.insts[sv as usize].op, Op::Cast(Cast::Bitcast, V::Inst(si))
                    if matches!(m.insts[si as usize].op, Op::Bin(Bin::Or, s1, s2)
                        if (s1 == ia_val && m.int_k(s2) == Some((32, 0x8000_0000)))
                        || (s2 == ia_val && m.int_k(s1) == Some((32, 0x8000_0000))))))
        }
    };
    signed_ok.then_some(MaxMinGuard { fm, a, b })
}

fn match_legacy_mul_guard(m: &Module, i: usize) -> Option<LegacyMulGuard> {
    let Op::Select(cond, z_val, mul) = m.insts[i].op else {
        return None;
    };
    if !is_pos_zero(m, z_val) {
        return None;
    }
    let V::Inst(mul_i) = mul else { return None };
    let Op::Bin(Bin::Mul, a, b) = m.insts[mul_i as usize].op else {
        return None;
    };
    if let Some(x) = match_zero_cmp(m, cond) {
        if x == a {
            return Some(LegacyMulGuard { mul, a, b, two_sided: None, single_is_a: true });
        }
        if x == b {
            return Some(LegacyMulGuard { mul, a, b, two_sided: None, single_is_a: false });
        }
        return None;
    }
    let V::Inst(c_i) = cond else { return None };
    let Op::Bin(Bin::Or, c1, c2) = m.insts[c_i as usize].op else {
        return None;
    };
    let (x1, x2) = (match_zero_cmp(m, c1)?, match_zero_cmp(m, c2)?);
    if x1 == a && x2 == b {
        Some(LegacyMulGuard { mul, a, b, two_sided: Some((c1, c2)), single_is_a: false })
    } else if x1 == b && x2 == a {
        Some(LegacyMulGuard { mul, a, b, two_sided: Some((c2, c1)), single_is_a: false })
    } else {
        None
    }
}

fn as_fminmax(m: &Module, v: V, expected_code: u64) -> Option<(u32, V, V)> {
    let V::Inst(i) = v else { return None };
    let Op::Call(f, args) = &m.insts[i as usize].op else {
        return None;
    };
    if args.len() != 3 || call_opcode(m, args) != Some(expected_code) {
        return None;
    }
    Some((*f, args[1], args[2]))
}

/// Matches `is_nan_f32(x)` (`IUGT(And(bitcast(x), 0x7FFF_FFFF), 0x7F80_0000)`)
/// or `UNO(x, x)` and returns the float value `x`.
fn match_is_nan_f32(m: &Module, v: V) -> Option<V> {
    let V::Inst(i) = v else { return None };
    match m.insts[i as usize].op {
        Op::Cmp(pred::UNO, a, b) if a == b => Some(a),
        Op::Cmp(pred::IUGT, lhs, rhs) if m.int_k(rhs) == Some((32, 0x7F80_0000)) => {
            let V::Inst(ai) = lhs else { return None };
            let Op::Bin(Bin::And, m1, m2) = m.insts[ai as usize].op else {
                return None;
            };
            let bc = if m.int_k(m2) == Some((32, 0x7FFF_FFFF)) {
                m1
            } else if m.int_k(m1) == Some((32, 0x7FFF_FFFF)) {
                m2
            } else {
                return None;
            };
            as_bitcast_of_float(m, bc).map(|(_, src)| src)
        }
        _ => None,
    }
}

/// Matches `is_nan_f32(x)` (`IUGT(And(bits, 0x7FFF_FFFF), 0x7F80_0000)`)
/// or `UNO(x, x)` and returns `true` if it tests the exact bits of `x`.
fn is_nan_check_of(m: &Module, cond: V, x: V) -> bool {
    let V::Inst(i) = cond else { return false };
    match m.insts[i as usize].op {
        Op::Cmp(pred::UNO, a, b) => a == x && b == x,
        Op::Cmp(pred::IUGT, lhs, rhs) if m.int_k(rhs) == Some((32, 0x7F80_0000)) => {
            let V::Inst(ai) = lhs else { return false };
            let Op::Bin(Bin::And, m1, m2) = m.insts[ai as usize].op else {
                return false;
            };
            let bits = if m.int_k(m2) == Some((32, 0x7FFF_FFFF)) {
                m1
            } else if m.int_k(m1) == Some((32, 0x7FFF_FFFF)) {
                m2
            } else {
                return false;
            };
            match_float_bits(m, bits, x).is_some()
        }
        _ => false,
    }
}

/// Recognizes the general `med3` form (`Select(is_nan_f32(x), least, median)`)
/// when two of its three operands are constants: one `±0.0` and one normal/inf.
fn match_zero_bound_med3(m: &Module, i: usize, block: usize) -> Option<ZeroBoundMed3> {
    let Op::Select(cond, least, median) = m.insts[i].op else {
        return None;
    };

    // median = FMax(lo, t) or FMax(t, lo); least = FMin(lo, third) or FMin(third, lo)
    let (binary_fn, m1, m2) = as_fminmax(m, median, 35)?;
    let (_, l1, l2) = as_fminmax(m, least, 36)?;

    // Identify `(lo, t, third)` from `median` and `least`.
    let try_order = |lo: V, t: V| -> Option<(V, V, V, V)> {
        let third = if l1 == lo {
            l2
        } else if l2 == lo {
            l1
        } else {
            return None;
        };
        let (_, a, b) = as_fminmax(m, lo, 36)?;
        let (_, t1, t2) = as_fminmax(m, t, 36)?;
        let hi = if t1 == third {
            t2
        } else if t2 == third {
            t1
        } else {
            return None;
        };
        let (_, h1, h2) = as_fminmax(m, hi, 35)?;
        if (h1 == a && h2 == b) || (h1 == b && h2 == a) {
            Some((a, b, third, t))
        } else {
            None
        }
    };

    let (a, b, third, t) = try_order(m1, m2).or_else(|| try_order(m2, m1))?;

    let k = [a, b, third].map(|v| m.float_k(v).map(f32::to_bits));
    let (x, c1, c2) = match k {
        [None, Some(p), Some(q)] => (a, p, q),
        [Some(p), None, Some(q)] => (b, p, q),
        [Some(p), Some(q), None] => (third, p, q),
        _ => return None,
    };
    if !is_nan_check_of(m, cond, x) {
        return None;
    }

    let is_zero = |bits: u32| bits & 0x7FFF_FFFF == 0;
    let is_normal_or_inf = |bits: u32| {
        bits & 0x7F80_0000 != 0 && (bits & 0x7FFF_FFFF) <= 0x7F80_0000
    };
    let (zero_bits, other_bits) = if is_zero(c1) && is_normal_or_inf(c2) {
        (c1, c2)
    } else if is_zero(c2) && is_normal_or_inf(c1) {
        (c2, c1)
    } else {
        return None;
    };

    let (lo_bits, hi_bits) = if other_bits & 0x8000_0000 != 0 {
        (other_bits, zero_bits)
    } else {
        (zero_bits, other_bits)
    };

    // If `third == hi_bits` (so `{a, b} = {x, lo_bits}`), `t = FMin(FMax(x, lo_bits), hi_bits)`
    // is ALREADY computed in the module!
    let reuse_clamp = (m.float_k(third).map(f32::to_bits) == Some(hi_bits)).then_some(t);

    Some(ZeroBoundMed3 {
        x,
        lo_bits,
        hi_bits,
        zero_is_pos: zero_bits == 0,
        reuse_clamp,
        binary_fn,
        block,
    })
}

fn compute_inst_props(
    m: &Module,
    i: usize,
    max_mins: &[Option<MaxMinGuard>],
    med3s: &[Option<ZeroBoundMed3>],
    get: impl Fn(V) -> FloatProps,
    fin: impl Fn(V) -> Option<f32>,
) -> FloatProps {
    if !is_float_inst(m, i) {
        return FloatProps::default();
    }
    // A `max_min` zero-sign guard has the exact same FloatProps as its inner
    // FMax/FMin (only differs on the sign bit of ±0.0 when both inputs are 0).
    if let Some(g) = max_mins[i] {
        return get(g.fm);
    }
    // A zero-bound `med3(x, lo, hi)` with finite bounds is always finite & non-NaN.
    if let Some(g) = med3s[i] {
        let mut p = FloatProps::NON_NAN;
        let lo_f = f32::from_bits(g.lo_bits);
        let hi_f = f32::from_bits(g.hi_bits);
        if lo_f.is_finite() && hi_f.is_finite() {
            p |= FloatProps::FINITE;
        }
        if g.lo_bits == 0 && get(g.x).no_neg_zero() {
            p |= FloatProps::NON_NEG;
        }
        return FloatProps(p);
    }
    let mut p = 0u8;
    let v = V::Inst(i as u32);
    match &m.insts[i].op {
        Op::Cast(Cast::UiToFp, _) => {
            p = FloatProps::FINITE | FloatProps::NON_NAN | FloatProps::NON_NEG;
        }
        Op::Cast(Cast::SiToFp, _) => {
            p = FloatProps::FINITE | FloatProps::NON_NAN;
        }
        Op::Cast(Cast::Bitcast, x) => {
            if let V::Inst(j) = *x
                && let Op::Cast(Cast::Bitcast, y) = m.insts[j as usize].op
                && m.type_of(y) == m.type_of(v)
            {
                return get(y);
            }
        }
        Op::Bin(Bin::Mul, a, b) => {
            let (pa, pb) = (get(*a), get(*b));
            if *a == *b {
                p |= FloatProps::NON_NEG;
                if pa.has(FloatProps::NON_NAN) {
                    p |= FloatProps::NON_NAN;
                }
            } else if pa.has(FloatProps::NON_NEG) && pb.has(FloatProps::NON_NEG) {
                p |= FloatProps::NON_NEG;
            }
            if let (Some(ba), Some(bb)) = (fin(*a), fin(*b))
                && ba + bb < 126.0
            {
                p |= FloatProps::FINITE | FloatProps::NON_NAN;
            }
        }
        Op::Bin(Bin::Add, a, b) => {
            let (pa, pb) = (get(*a), get(*b));
            if pa.has(FloatProps::NON_NEG) && pb.has(FloatProps::NON_NEG) {
                p |= FloatProps::NON_NEG;
                if pa.has(FloatProps::NON_NAN) && pb.has(FloatProps::NON_NAN) {
                    p |= FloatProps::NON_NAN;
                }
                if pa.has(FloatProps::NORMAL_NON_ZERO) || pb.has(FloatProps::NORMAL_NON_ZERO) {
                    p |= FloatProps::NORMAL_NON_ZERO | FloatProps::NON_ZERO_BITS;
                }
            }
            if let (Some(ba), Some(bb)) = (fin(*a), fin(*b))
                && ba.max(bb) + 1.0 < 126.0
            {
                p |= FloatProps::FINITE | FloatProps::NON_NAN;
            }
        }
        Op::Bin(Bin::Sub, a, b) => {
            if is_neg_zero(m, *a) {
                // Negation `-b`: preserves finiteness, non-NaN, and non-zero.
                let pb = get(*b);
                p |= pb.0
                    & (FloatProps::FINITE
                        | FloatProps::NON_NAN
                        | FloatProps::NON_ZERO_BITS
                        | FloatProps::NORMAL_NON_ZERO);
            }
            if let (Some(ba), Some(bb)) = (fin(*a), fin(*b))
                && ba.max(bb) + 1.0 < 126.0
            {
                p |= FloatProps::FINITE | FloatProps::NON_NAN;
            }
        }
        Op::Select(_, a, b) => {
            // Pure intersection (never assumes guard select semantics) so
            // FloatProps stays invariant if guards are stripped.
            return get(*a).intersect(get(*b));
        }
        Op::Call(_, args) => {
            if let Some(code) = call_opcode(m, args) {
                match (code, &args[1..]) {
                    (6, [x]) => {
                        // FAbs: always clears sign bit.
                        let px = get(*x);
                        p = FloatProps::NON_NEG
                            | (px.0
                                & (FloatProps::FINITE
                                    | FloatProps::NON_NAN
                                    | FloatProps::NON_ZERO_BITS
                                    | FloatProps::NORMAL_NON_ZERO));
                    }
                    (7, [x]) => {
                        // Saturate: finite and non-NaN; preserves sign of -0 on some hosts.
                        let px = get(*x);
                        p = FloatProps::FINITE | FloatProps::NON_NAN | (px.0 & FloatProps::NON_NEG);
                    }
                    (12 | 13 | 22, [x]) => {
                        // Cos / Sin / Frc of finite input is finite and non-NaN.
                        if fin(*x).is_some() {
                            p = FloatProps::FINITE | FloatProps::NON_NAN;
                        }
                    }
                    (21, [x]) => {
                        // Exp (2^x): never negative / never -0.0; normal & finite when |x| <= 64.
                        p = FloatProps::NON_NEG;
                        if let Some(bx) = fin(*x)
                            && bx <= 6.0
                        {
                            p |= FloatProps::FINITE
                                | FloatProps::NON_NAN
                                | FloatProps::NORMAL_NON_ZERO
                                | FloatProps::NON_ZERO_BITS;
                        }
                    }
                    (24, [x]) => {
                        // Sqrt: only NON_NEG/NON_NAN/FINITE when input is NON_NEG.
                        let px = get(*x);
                        if px.has(FloatProps::NON_NEG) {
                            p = FloatProps::NON_NEG | (px.0 & (FloatProps::FINITE | FloatProps::NON_NAN));
                        }
                    }
                    (26..=29, [x]) => {
                        // Round_ne/ni/pi/z.
                        let px = get(*x);
                        p = px.0 & FloatProps::NON_NEG;
                        if let Some(bx) = fin(*x)
                            && bx + 1.0 < 126.0
                        {
                            p |= FloatProps::FINITE | FloatProps::NON_NAN;
                        }
                    }
                    (35, [a, b]) => {
                        // FMax: skips NaN.
                        let (pa, pb) = (get(*a), get(*b));
                        let pos_non_nan = |px: FloatProps| {
                            px.has(FloatProps::NON_NEG)
                                && px.has(FloatProps::NON_NAN)
                                && px.has(FloatProps::NORMAL_NON_ZERO)
                        };
                        if pa.has(FloatProps::NON_NAN) || pb.has(FloatProps::NON_NAN) {
                            p |= FloatProps::NON_NAN;
                        }
                        if (pa.has(FloatProps::NON_NEG) && pb.has(FloatProps::NON_NEG))
                            || pos_non_nan(pa)
                            || pos_non_nan(pb)
                        {
                            p |= FloatProps::NON_NEG;
                        }
                        if pos_non_nan(pa)
                            || pos_non_nan(pb)
                            || (pa.has(FloatProps::NORMAL_NON_ZERO) && pb.has(FloatProps::NORMAL_NON_ZERO))
                        {
                            p |= FloatProps::NORMAL_NON_ZERO | FloatProps::NON_ZERO_BITS;
                        } else if pa.has(FloatProps::NON_ZERO_BITS) && pb.has(FloatProps::NON_ZERO_BITS) {
                            p |= FloatProps::NON_ZERO_BITS;
                        }
                        if fin(v).is_some() {
                            p |= FloatProps::FINITE | FloatProps::NON_NAN;
                        }
                    }
                    (36, [a, b]) => {
                        // FMin: skips NaN.
                        let (pa, pb) = (get(*a), get(*b));
                        if pa.has(FloatProps::NON_NAN) || pb.has(FloatProps::NON_NAN) {
                            p |= FloatProps::NON_NAN;
                        }
                        if pa.has(FloatProps::NON_NEG) && pb.has(FloatProps::NON_NEG) {
                            p |= FloatProps::NON_NEG;
                        }
                        if normal_neg_const(m, *a)
                            || normal_neg_const(m, *b)
                            || (pa.has(FloatProps::NORMAL_NON_ZERO) && pb.has(FloatProps::NORMAL_NON_ZERO))
                        {
                            p |= FloatProps::NORMAL_NON_ZERO | FloatProps::NON_ZERO_BITS;
                        } else if pa.has(FloatProps::NON_ZERO_BITS) && pb.has(FloatProps::NON_ZERO_BITS) {
                            p |= FloatProps::NON_ZERO_BITS;
                        }
                        if fin(v).is_some() {
                            p |= FloatProps::FINITE | FloatProps::NON_NAN;
                        }
                    }
                    (46, [a, b, c]) => {
                        // FMad(a, b, c).
                        let (pa, pb, pc) = (get(*a), get(*b), get(*c));
                        let prod_nn = *a == *b || (pa.has(FloatProps::NON_NEG) && pb.has(FloatProps::NON_NEG));
                        if prod_nn && pc.has(FloatProps::NON_NEG) {
                            p |= FloatProps::NON_NEG;
                            if pc.has(FloatProps::NORMAL_NON_ZERO) {
                                p |= FloatProps::NORMAL_NON_ZERO | FloatProps::NON_ZERO_BITS;
                            }
                        }
                        if let (Some(ba), Some(bb), Some(bc)) = (fin(*a), fin(*b), fin(*c))
                            && (ba + bb).max(bc) + 1.0 < 126.0
                        {
                            p |= FloatProps::FINITE | FloatProps::NON_NAN;
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    FloatProps(p)
}

impl Module {
    /// [`FOLD`] (under [`crate::emit::cost::Rewrite::FloatGuards`]): eliminates
    /// redundant `legacy_mul`, `max_min`, zero-bound `med3`, and `UNO`/`ORD`
    /// guards using exact static float properties and backward
    /// zero-sign-insensitivity analysis.
    pub(super) fn simplify_float_guards(&mut self) -> bool {
        let n = self.insts.len();
        if n == 0 || self.blocks.is_empty() {
            return false;
        }
        let reached = self.reached();
        let mut max_mins: Vec<Option<MaxMinGuard>> = vec![None; n];
        let mut leg_muls: Vec<Option<LegacyMulGuard>> = vec![None; n];
        let mut med3s: Vec<Option<ZeroBoundMed3>> = vec![None; n];
        let mut any_target = false;
        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &id in &blk.body {
                let i = id as usize;
                match self.insts[i].op {
                    Op::Select(..) => {
                        if let Some(g) = match_max_min_guard(self, i) {
                            max_mins[i] = Some(g);
                            any_target = true;
                        } else if let Some(g) = match_legacy_mul_guard(self, i) {
                            leg_muls[i] = Some(g);
                            any_target = true;
                        } else if let Some(g) = match_zero_bound_med3(self, i, b) {
                            med3s[i] = Some(g);
                            any_target = true;
                        }
                    }
                    Op::Cmp(pred::UNO | pred::ORD | pred::IUGT, ..) => {
                        any_target = true;
                    }
                    _ => {}
                }
            }
        }
        if !any_target {
            return false;
        }

        // 1. Forward RPO pass: compute FloatProps and exponent bounds in O(N).
        let rpo = self.rpo_blocks();
        let mut props = vec![FloatProps::default(); n];
        let mut bounds: Vec<Option<f32>> = vec![None; n];
        for &b in &rpo {
            for &id in &self.blocks[b].body {
                let i = id as usize;
                let bnd = compute_inst_bound(
                    self,
                    i,
                    &max_mins,
                    &med3s,
                    |x| value_props(self, &props, x),
                    |x| value_bound(self, &bounds, x),
                );
                bounds[i] = bnd;
                props[i] = compute_inst_props(
                    self,
                    i,
                    &max_mins,
                    &med3s,
                    |x| value_props(self, &props, x),
                    |x| value_bound(self, &bounds, x),
                );
            }
        }

        // 2. Compute instruction liveness so dead `write_f` bitcasts and dead
        //    guards do not spuriously mark float values as zero-sign-observed.
        let mut live = vec![false; n];
        let mut live_work: Vec<u32> = Vec::new();
        let mark_live = |v: V, live: &mut [bool], work: &mut Vec<u32>| {
            if let V::Inst(j) = v
                && !live[j as usize]
            {
                live[j as usize] = true;
                work.push(j);
            }
        };
        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &id in &blk.body {
                let is_root = match self.insts[id as usize].op {
                    Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) | Op::VolatileLoad(_) => {
                        true
                    }
                    Op::Call(f, _) => effect(&self.funcs[f as usize]) == Effect::Writes,
                    _ => false,
                };
                if is_root {
                    mark_live(V::Inst(id), &mut live, &mut live_work);
                }
            }
            if let Some(Term::CondBr(c, ..)) = blk.term {
                mark_live(c, &mut live, &mut live_work);
            }
        }
        while let Some(id) = live_work.pop() {
            for_each_operand(&self.insts[id as usize].op, |v| {
                mark_live(v, &mut live, &mut live_work);
            });
        }

        // 3. Identify `f32 -> i32` bitcasts whose live uses never read bit 31
        //    (sign bit) outside `max_min` guard internal ops (verified to have
        //    no external live users) or sign-clearing `And(_, mask)` with
        //    `mask & 0x8000_0000 == 0`.
        let mut live_uses = vec![0u32; n];
        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &id in blk.phis.iter().chain(&blk.body) {
                if !live[id as usize] {
                    continue;
                }
                for_each_operand(&self.insts[id as usize].op, |v| {
                    if let V::Inst(j) = v {
                        live_uses[j as usize] = live_uses[j as usize].saturating_add(1);
                    }
                });
            }
            if let Some(Term::CondBr(V::Inst(j), ..)) = blk.term {
                live_uses[j as usize] = live_uses[j as usize].saturating_add(1);
            }
        }
        let mut guard_int_uses = vec![0u32; n];
        let mut guard_internal = vec![false; n];
        for i in 0..n {
            if !live[i] || max_mins[i].is_none() {
                continue;
            }
            if let Op::Select(cond, signed_v, _) = self.insts[i].op {
                if let V::Inst(sv) = signed_v {
                    guard_int_uses[sv as usize] = guard_int_uses[sv as usize].saturating_add(1);
                    if let Op::Cast(Cast::Bitcast, V::Inst(si)) = self.insts[sv as usize].op {
                        guard_int_uses[si as usize] = guard_int_uses[si as usize].saturating_add(1);
                    }
                }
                if let V::Inst(ci) = cond {
                    guard_int_uses[ci as usize] = guard_int_uses[ci as usize].saturating_add(1);
                    if let Op::Cmp(_, a, b) = self.insts[ci as usize].op {
                        for v in [a, b] {
                            if let V::Inst(mi) = v
                                && let Op::Bin(Bin::And, m1, m2) = self.insts[mi as usize].op
                            {
                                guard_int_uses[mi as usize] =
                                    guard_int_uses[mi as usize].saturating_add(1);
                                for mv in [m1, m2] {
                                    if let V::Inst(ei) = mv
                                        && matches!(self.insts[ei as usize].op, Op::Bin(Bin::Or, ..))
                                    {
                                        guard_int_uses[ei as usize] =
                                            guard_int_uses[ei as usize].saturating_add(1);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        for i in 0..n {
            if guard_int_uses[i] > 0 && guard_int_uses[i] == live_uses[i] {
                guard_internal[i] = true;
            }
        }
        let mut bitcast_observes_sign = vec![false; n];
        let is_sign_masked_and = |op: &Op| -> bool {
            let Op::Bin(Bin::And, a, b) = *op else {
                return false;
            };
            self.int_k(a).is_some_and(|(bits, k)| bits == 32 && k & 0x8000_0000 == 0)
                || self.int_k(b).is_some_and(|(bits, k)| bits == 32 && k & 0x8000_0000 == 0)
        };
        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &id in blk.phis.iter().chain(&blk.body) {
                let i = id as usize;
                if !live[i] || guard_internal[i] || is_sign_masked_and(&self.insts[i].op) {
                    continue;
                }
                for_each_operand(&self.insts[i].op, |v| {
                    if let V::Inst(j) = v
                        && matches!(self.insts[j as usize].op, Op::Cast(Cast::Bitcast, _))
                    {
                        bitcast_observes_sign[j as usize] = true;
                    }
                });
            }
            if let Some(Term::CondBr(V::Inst(j), ..)) = blk.term
                && matches!(self.insts[j as usize].op, Op::Cast(Cast::Bitcast, _))
            {
                bitcast_observes_sign[j as usize] = true;
            }
        }

        // 4. Backward zero-sign observation dataflow over live instructions.
        let mut observes = vec![false; n];
        let mut work: Vec<u32> = Vec::new();
        let mark = |v: V, observes: &mut [bool], work: &mut Vec<u32>| {
            if let V::Inst(j) = v
                && !observes[j as usize]
            {
                observes[j as usize] = true;
                work.push(j);
            }
        };

        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &id in &blk.body {
                let i = id as usize;
                if !live[i] {
                    continue;
                }
                let flt = is_float_inst(self, i);
                match &self.insts[i].op {
                    Op::Cmp(p, ..) if *p <= pred::TRUE => {
                        // Float comparison ignores sign of zero (`+0.0 == -0.0`).
                    }
                    Op::Cast(Cast::FpToSi | Cast::FpToUi, _) => {
                        // Float-to-int ignores sign of zero (`(int)+0 == (int)-0 == 0`).
                    }
                    Op::Cast(Cast::Bitcast, src) => {
                        if bitcast_observes_sign[i] {
                            mark(*src, &mut observes, &mut work);
                        }
                    }
                    Op::Bin(Bin::Add | Bin::Sub | Bin::Mul, ..) | Op::Select(..) if flt => {
                        // Pure float propagators: propagate lazily when observed.
                    }
                    Op::Call(_, args) => {
                        let handled = call_opcode(self, args).is_some_and(|code| {
                            matches!(code, 6 | 7 | 12 | 13 | 21 | 22 | 24 | 26..=29 | 35 | 36 | 46)
                        });
                        if !handled {
                            for &arg in args {
                                mark(arg, &mut observes, &mut work);
                            }
                        }
                    }
                    Op::Bin(Bin::SDiv | Bin::UDiv | Bin::URem, a, b) => {
                        // Float division observes `1 / +0 = +inf` vs `1 / -0 = -inf`.
                        mark(*a, &mut observes, &mut work);
                        mark(*b, &mut observes, &mut work);
                    }
                    Op::Store(v, p) => {
                        mark(*v, &mut observes, &mut work);
                        mark(*p, &mut observes, &mut work);
                    }
                    op => {
                        for_each_operand(op, |v| mark(v, &mut observes, &mut work));
                    }
                }
            }
            if let Some(Term::CondBr(c, ..)) = blk.term {
                mark(c, &mut observes, &mut work);
            }
        }

        while let Some(id) = work.pop() {
            let i = id as usize;
            if let Some(g) = max_mins[i] {
                mark(g.a, &mut observes, &mut work);
                mark(g.b, &mut observes, &mut work);
                continue;
            }
            if let Some(g) = leg_muls[i] {
                // Only operands explicitly tested against 0.0 have their zero
                // sign forced to `+0.0`; an untested operand's zero sign flows.
                if g.two_sided.is_none() {
                    if g.single_is_a {
                        mark(g.b, &mut observes, &mut work);
                    } else {
                        mark(g.a, &mut observes, &mut work);
                    }
                }
                continue;
            }
            let flt = is_float_inst(self, i);
            match &self.insts[i].op {
                Op::Cmp(p, ..) if *p <= pred::TRUE => {}
                Op::Cast(Cast::FpToSi | Cast::FpToUi, _) => {}
                Op::Bin(Bin::Add, a, b) if flt => {
                    let (pa, pb) = (value_props(self, &props, *a), value_props(self, &props, *b));
                    if !pb.no_neg_zero() {
                        mark(*a, &mut observes, &mut work);
                    }
                    if !pa.no_neg_zero() {
                        mark(*b, &mut observes, &mut work);
                    }
                }
                Op::Bin(Bin::Sub, a, b) if flt => {
                    let (pa, pb) = (value_props(self, &props, *a), value_props(self, &props, *b));
                    if !(pb.has(FloatProps::NORMAL_NON_ZERO) || is_neg_zero(self, *b)) {
                        mark(*a, &mut observes, &mut work);
                    }
                    if !pa.no_neg_zero() {
                        mark(*b, &mut observes, &mut work);
                    }
                }
                Op::Bin(Bin::Mul, a, b) if flt => {
                    mark(*a, &mut observes, &mut work);
                    mark(*b, &mut observes, &mut work);
                }
                Op::Select(_, a, b) if flt => {
                    mark(*a, &mut observes, &mut work);
                    mark(*b, &mut observes, &mut work);
                }
                Op::Phi(inc) => {
                    for &(v, _) in inc {
                        mark(v, &mut observes, &mut work);
                    }
                }
                Op::Call(_, args) => {
                    if let Some(code) = call_opcode(self, args) {
                        match (code, &args[1..]) {
                            (6 | 12 | 21, [_]) => {
                                // FAbs, Cos, Exp kill zero sign bit-for-bit.
                            }
                            (7 | 13 | 22 | 24 | 26..=29, [x]) => {
                                // Saturate, Sin, Frc, Sqrt, Round_* may preserve zero sign.
                                mark(*x, &mut observes, &mut work);
                            }
                            (35, [a, b]) => {
                                // FMax(a, b): positive non-NaN normal kills the other's zero sign.
                                let (pa, pb) = (value_props(self, &props, *a), value_props(self, &props, *b));
                                let pos_nn = |px: FloatProps| {
                                    px.has(FloatProps::NON_NEG)
                                        && px.has(FloatProps::NON_NAN)
                                        && px.has(FloatProps::NORMAL_NON_ZERO)
                                };
                                if !pos_nn(pb) {
                                    mark(*a, &mut observes, &mut work);
                                }
                                if !pos_nn(pa) {
                                    mark(*b, &mut observes, &mut work);
                                }
                            }
                            (36, [a, b]) => {
                                // FMin(a, b): normal negative constant kills the other's zero sign.
                                if !normal_neg_const(self, *b) {
                                    mark(*a, &mut observes, &mut work);
                                }
                                if !normal_neg_const(self, *a) {
                                    mark(*b, &mut observes, &mut work);
                                }
                            }
                            (46, [a, b, c]) => {
                                // FMad(a, b, c).
                                let (pa, pb, pc) = (
                                    value_props(self, &props, *a),
                                    value_props(self, &props, *b),
                                    value_props(self, &props, *c),
                                );
                                if !pc.no_neg_zero() {
                                    mark(*a, &mut observes, &mut work);
                                    mark(*b, &mut observes, &mut work);
                                }
                                if !(*a == *b || (pa.has(FloatProps::NON_NEG) && pb.has(FloatProps::NON_NEG))) {
                                    mark(*c, &mut observes, &mut work);
                                }
                            }
                            _ => {
                                for &arg in args {
                                    mark(arg, &mut observes, &mut work);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // 4. Rewrite proven-redundant guards, zero-bound `med3`, and `UNO`/`ORD`.
        let mut replace: Vec<Option<V>> = vec![None; n];
        let mut changed = false;
        let mut zero_const: Option<V> = None;
        let mut bool_false: Option<V> = None;
        let mut bool_true: Option<V> = None;
        // New `(block, before_inst, [fmax_id, fmin_id])` clamps to splice for
        // non-canonical zero-bound `med3` orders.
        let mut splice_clamps: Vec<(usize, u32, [u32; 2])> = Vec::new();
        let f32_ty = self.float();

        for i in 0..n {
            if !live[i] {
                continue;
            }
            if let Some(g) = max_mins[i] {
                let (pa, pb) = (value_props(self, &props, g.a), value_props(self, &props, g.b));
                let exact_static = g.a == g.b
                    || pa.has(FloatProps::NON_ZERO_BITS)
                    || pb.has(FloatProps::NON_ZERO_BITS)
                    || (pa.has(FloatProps::NON_NEG) && pb.has(FloatProps::NON_NEG));
                if exact_static || !observes[i] {
                    replace[i] = Some(g.fm);
                    changed = true;
                }
                continue;
            }
            if let Some(g) = leg_muls[i] {
                if is_any_zero(self, g.a) || is_any_zero(self, g.b) {
                    let z = *zero_const.get_or_insert_with(|| self.f32(0));
                    replace[i] = Some(z);
                    changed = true;
                    continue;
                }
                let (pa, pb) = (value_props(self, &props, g.a), value_props(self, &props, g.b));
                let fa = pa.has(FloatProps::FINITE);
                let fb = pb.has(FloatProps::FINITE);
                let nza = pa.has(FloatProps::NORMAL_NON_ZERO);
                let nzb = pb.has(FloatProps::NORMAL_NON_ZERO);
                let nna = pa.has(FloatProps::NON_NEG);
                let nnb = pb.has(FloatProps::NON_NEG);

                // Never 0 * inf or 0 * NaN.
                let no_zero_nonfinite = (fa && fb) || (fa && nza) || (fb && nzb);
                // Always bit-exact (even sign of zero).
                let exact_static = g.a == g.b
                    || (nza && nzb)
                    || (nna && nnb && no_zero_nonfinite);

                if exact_static || (!observes[i] && no_zero_nonfinite) {
                    replace[i] = Some(g.mul);
                    changed = true;
                } else if let Some((cmp_a, cmp_b)) = g.two_sided {
                    // Narrow two-sided `Or(OEQ(a, 0), OEQ(b, 0))` to one side:
                    // - if `a` is normal non-zero, `OEQ(a, 0)` is always false;
                    // - if `b` is finite and zero sign cannot differ (either
                    //   unobserved or both non-negative), `a == 0` can never
                    //   meet `inf`/`NaN` so `OEQ(a, 0)` is redundant.
                    let sign_ok = !observes[i] || (nna && nnb);
                    let drop_a = nza || (fb && sign_ok);
                    let drop_b = nzb || (fa && sign_ok);
                    if drop_a {
                        if let Op::Select(ref mut cond, ..) = self.insts[i].op {
                            *cond = cmp_b;
                            changed = true;
                        }
                    } else if drop_b
                        && let Op::Select(ref mut cond, ..) = self.insts[i].op
                    {
                        *cond = cmp_a;
                        changed = true;
                    }
                } else {
                    // Single-sided `OEQ(x, 0)`: redundant when `x` is normal
                    // non-zero, or when the other operand is finite and zero
                    // sign cannot differ.
                    let sign_ok = !observes[i] || (nna && nnb);
                    let redundant = if g.single_is_a {
                        nza || (fb && sign_ok)
                    } else {
                        nzb || (fa && sign_ok)
                    };
                    if redundant {
                        replace[i] = Some(g.mul);
                        changed = true;
                    }
                }
                continue;
            }
            if let Some(g) = med3s[i] {
                let exact_static = g.zero_is_pos && value_props(self, &props, g.x).no_neg_zero();
                if exact_static || !observes[i] {
                    if let Some(t) = g.reuse_clamp {
                        replace[i] = Some(t);
                    } else {
                        let c35 = self.i32(35);
                        let c36 = self.i32(36);
                        let lo_v = self.f32(g.lo_bits);
                        let hi_v = self.f32(g.hi_bits);
                        let fmax_id = self.insts.len() as u32;
                        self.insts.push(Inst {
                            ty: f32_ty,
                            op: Op::Call(g.binary_fn, vec![c35, g.x, lo_v]),
                        });
                        let fmin_id = self.insts.len() as u32;
                        self.insts.push(Inst {
                            ty: f32_ty,
                            op: Op::Call(g.binary_fn, vec![c36, V::Inst(fmax_id), hi_v]),
                        });
                        splice_clamps.push((g.block, i as u32, [fmax_id, fmin_id]));
                        replace[i] = Some(V::Inst(fmin_id));
                    }
                    changed = true;
                }
                continue;
            }
            if let Some(x) = match_is_nan_f32(self, V::Inst(i as u32))
                && value_props(self, &props, x).has(FloatProps::NON_NAN)
            {
                let k = *bool_false.get_or_insert_with(|| self.bool(false));
                replace[i] = Some(k);
                changed = true;
                continue;
            }
            if let Op::Cmp(p @ (pred::UNO | pred::ORD), a, b) = self.insts[i].op
                && value_props(self, &props, a).has(FloatProps::NON_NAN)
                && value_props(self, &props, b).has(FloatProps::NON_NAN)
            {
                let k = if p == pred::UNO {
                    *bool_false.get_or_insert_with(|| self.bool(false))
                } else {
                    *bool_true.get_or_insert_with(|| self.bool(true))
                };
                replace[i] = Some(k);
                changed = true;
            }
        }

        if !changed {
            return false;
        }

        // Splice any newly emitted clamp calls right before their `med3` Select.
        for (b, before_id, [fmax_id, fmin_id]) in splice_clamps {
            if let Some(pos) = self.blocks[b].body.iter().position(|&id| id == before_id) {
                self.blocks[b].body.splice(pos..pos, [fmax_id, fmin_id]);
            }
        }

        // Extend `replace` for any newly pushed instructions.
        replace.resize(self.insts.len(), None);

        let resolve = |mut v: V| -> V {
            while let V::Inst(j) = v {
                if let Some(next) = replace[j as usize] {
                    v = next;
                } else {
                    break;
                }
            }
            v
        };
        for (b, blk) in self.blocks.iter_mut().enumerate() {
            if !reached[b] {
                continue;
            }
            for &id in blk.phis.iter().chain(&blk.body) {
                map_operands(&mut self.insts[id as usize].op, resolve);
            }
            if let Some(Term::CondBr(ref mut c, ..)) = blk.term {
                *c = resolve(*c);
            }
        }
        true
    }

    fn rpo_blocks(&self) -> Vec<usize> {
        let n = self.blocks.len();
        let mut seen = vec![false; n];
        let mut post = Vec::with_capacity(n);
        let mut stack = vec![(0usize, 0usize)];
        seen[0] = true;
        while let Some(top) = stack.last_mut() {
            let b = top.0;
            let succs = super::successors(self.blocks[b].term);
            if top.1 < succs.len() {
                let s = succs[top.1];
                top.1 += 1;
                if !seen[s] {
                    seen[s] = true;
                    stack.push((s, 0));
                }
            } else {
                stack.pop();
                post.push(b);
            }
        }
        post.reverse();
        post
    }
}

fn value_props(m: &Module, props: &[FloatProps], x: V) -> FloatProps {
    match x {
        V::Inst(j) => props[j as usize],
        _ => m.float_k(x).map_or(FloatProps::default(), |k| const_float_props(k.to_bits())),
    }
}

fn value_bound(m: &Module, bounds: &[Option<f32>], x: V) -> Option<f32> {
    match x {
        V::Inst(j) => bounds[j as usize],
        _ => m.float_k(x).and_then(|k| k.is_finite().then(|| k.abs().max(1e-30).log2().ceil())),
    }
}

fn compute_inst_bound(
    m: &Module,
    i: usize,
    max_mins: &[Option<MaxMinGuard>],
    med3s: &[Option<ZeroBoundMed3>],
    get_p: impl Fn(V) -> FloatProps,
    get: impl Fn(V) -> Option<f32>,
) -> Option<f32> {
    if !is_float_inst(m, i) {
        return None;
    }
    if let Some(g) = max_mins[i] {
        return get(g.fm);
    }
    if let Some(g) = med3s[i] {
        let lo = f32::from_bits(g.lo_bits);
        let hi = f32::from_bits(g.hi_bits);
        return (lo.is_finite() && hi.is_finite())
            .then(|| lo.abs().max(hi.abs()).max(1e-30).log2().ceil());
    }
    let held = |b: f32| (b < 126.0).then_some(b);
    let v = V::Inst(i as u32);
    match &m.insts[i].op {
        Op::Cast(Cast::UiToFp | Cast::SiToFp, _) => Some(32.0),
        Op::Cast(Cast::Bitcast, x) => match *x {
            V::Inst(j) => match m.insts[j as usize].op {
                Op::Cast(Cast::Bitcast, y) if m.type_of(y) == m.type_of(v) => get(y),
                _ => None,
            },
            _ => None,
        },
        Op::Bin(Bin::Mul, a, b) => held(get(*a)? + get(*b)?),
        Op::Bin(Bin::Add, a, b) => held(get(*a)?.max(get(*b)?) + 1.0),
        Op::Bin(Bin::Sub, a, b) => {
            if is_neg_zero(m, *a) {
                get(*b)
            } else {
                held(get(*a)?.max(get(*b)?) + 1.0)
            }
        }
        Op::Select(_, a, b) => Some(get(*a)?.max(get(*b)?)),
        Op::Call(_, args) => {
            let code = call_opcode(m, args)?;
            match (code, &args[1..]) {
                (7, [_]) => Some(0.0),
                (6, [x]) => get(*x),
                (21, [x]) => (get(*x)? <= 6.0).then_some(64.0),
                (22 | 12 | 13, [x]) => get(*x).map(|_| 0.0),
                (24, [x]) => {
                    if get_p(*x).has(FloatProps::NON_NEG) {
                        get(*x).map(|bx| (bx * 0.5).ceil().max(0.0))
                    } else {
                        None
                    }
                }
                (26..=29, [x]) => held(get(*x)? + 1.0),
                (35 | 36, [a, b]) => match (get(*a), get(*b)) {
                    (Some(x), Some(y)) => Some(x.max(y)),
                    _ => {
                        let other = if code == 35 { 36 } else { 35 };
                        let (inner, k) = if m.float_k(*b).is_some() { (*a, *b) } else { (*b, *a) };
                        let k = m.float_k(k).and_then(|_| get(k))?;
                        // Unwrap a `max_min` zero-sign guard select to see its inner FMax/FMin.
                        let inner_unwrapped = match inner {
                            V::Inst(j) => max_mins[j as usize].map_or(inner, |g| g.fm),
                            _ => inner,
                        };
                        let V::Inst(j) = inner_unwrapped else { return None };
                        let Op::Call(_, inner) = &m.insts[j as usize].op else {
                            return None;
                        };
                        let ic = call_opcode(m, inner)?;
                        let low = inner[1..].iter().find(|x| m.float_k(**x).is_some())?;
                        (ic == other).then_some(())?;
                        Some(k.max(get(*low)?))
                    }
                },
                (46, [a, b, c]) => held((get(*a)? + get(*b)?).max(get(*c)?) + 1.0),
                _ => None,
            }
        }
        _ => None,
    }
}
