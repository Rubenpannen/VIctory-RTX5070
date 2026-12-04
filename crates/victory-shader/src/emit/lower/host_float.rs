//! Three of the console's float operations in shorter host forms that give its bits on an
//! NVIDIA card (`VICTORY_HOST_FLOAT`, off by default here). A file of its own: `lower.rs`
//! stands at the asset policy's 640 KiB a file.
//!
//! The translator spells out `v_max_f32`/`v_min_f32` (-0 ordered below +0), `v_med3_f32`
//! (the minimum of the three where one is no number) and the legacy products (0 times
//! anything is 0) in four to seven host operations each. Here they are written as the host's
//! FMax/FMin, a minimum of a maximum, and a product with one compare of its factors.
//! foxhound checked on an RTX 4070 SUPER that every form gives, to the bit, what the
//! spelled-out one gives, products that underflow and values below the normal range
//! included (the test `valu_tests::host_forms_give_what_the_spelled_out_ones_give`, which is
//! ported with this), and measured, in a replayed city capture, the title's pipelines at
//! 50.7 -> 40.3 and 44.4 -> 36.5 ms in two of four replays and unchanged in the other two.
//!
//! Fitted to this tree: there the forms follow the adapter's vendor (and AMD has forms of
//! its own, which this tree took out); here the switch alone picks them, whatever the card,
//! so that `victory shaders`, `translate`, replay and a run translate alike with nothing
//! told about the card. Checked on NVIDIA only: do not set it on another vendor's card. The
//! legacy product is always the one there called exact (its bits 2 and 16): +0 exactly where
//! a factor is 0, asked of the factors, since a product of two numbers that are not 0 may
//! round to -0 and stays -0.
//!
//! Not built, tested or run on this PC. (From foxhound 03ab739, readmet3xt-lab.)

use super::{Bin, Lower, V, pred};

/// `v_max_f32`, `v_min_f32` and what is made of them: the host's FMax and FMin as they are.
pub(in crate::emit) const MAX_MIN: u32 = 1;
/// The legacy products: one compare of the factors.
pub(in crate::emit) const LEGACY: u32 = 2;
/// `v_med3_f32` between two constants: a minimum of a maximum.
pub(in crate::emit) const MED3: u32 = 4;
const ALL: u32 = MAX_MIN | LEGACY | MED3;

#[cfg(test)]
thread_local! {
    /// A test's choice for [`host_float`], for its thread only.
    pub(in crate::emit) static TEST_HOST_FLOAT: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// `VICTORY_HOST_FLOAT`: which of the forms above are written, a set of their bits (`7`: all
/// three; decimal, or hexadecimal after `0x`); unset, `0` or unreadable: none, as before. In
/// the shader cache key.
pub(in crate::emit) fn host_float() -> u32 {
    #[cfg(test)]
    if let Some(bits) = TEST_HOST_FLOAT.get() {
        return bits;
    }
    static BITS: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BITS.get_or_init(|| parse_set(std::env::var("VICTORY_HOST_FLOAT").ok().as_deref()))
}

/// A set of the bits above; 0 where it is unset or unreadable.
fn parse_set(value: Option<&str>) -> u32 {
    let parsed = value
        .map(str::trim)
        .and_then(|v| match v.strip_prefix("0x") {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => v.parse().ok(),
        });
    parsed.map_or(0, |n: u32| n & ALL)
}

impl Lower<'_> {
    /// With [`MED3`]: the median of a value and two constants that are numbers and differ,
    /// as a minimum of a maximum; for no number it is the lower constant either way, which is
    /// the minimum of the three as the hardware gives it. `None`: spelled out as before.
    pub(super) fn med3_host(&mut self, a: V, b: V, third: V) -> Option<V> {
        if host_float() & MED3 == 0 {
            return None;
        }
        let k = [a, b, third].map(|x| self.s.m.float_k(x));
        let (v, p, q, x, y) = match k {
            [None, Some(x), Some(y)] => (a, b, third, x, y),
            [Some(x), None, Some(y)] => (b, a, third, x, y),
            [Some(x), Some(y), None] => (third, a, b, x, y),
            _ => return None,
        };
        if x.is_nan() || y.is_nan() || x == y {
            return None;
        }
        let (low, high) = if x < y { (p, q) } else { (q, p) };
        let t = self.binary(35, v, low);
        Some(self.binary(36, t, high))
    }

    /// With [`LEGACY`]: `0 × anything = 0` with one compare. A value times itself is never
    /// -0 nor a 0 times an infinity: the plain product. Else +0 where a factor is 0: asked
    /// of the other factor where one is a constant that is a number and not 0, of the lesser
    /// of the two magnitudes otherwise (the host's minimum skips what is no number, so a 0
    /// beside one is found). `None`: spelled out as before.
    pub(super) fn legacy_mul_host(&mut self, a: V, b: V) -> Option<V> {
        if host_float() & LEGACY == 0 {
            return None;
        }
        let c = self.cur;
        let m = self.s.m.bin(c, Bin::Mul, a, b);
        if a == b {
            return Some(m);
        }
        let not_zero = |l: &Self, x: V| l.s.m.float_k(x).is_some_and(|k| k != 0.0 && k.is_finite());
        let asked = if not_zero(self, a) {
            b
        } else if not_zero(self, b) {
            a
        } else {
            let (a, b) = (self.unary(6, a), self.unary(6, b));
            self.binary(36, a, b)
        };
        let zero = self.s.m.f32(0);
        let z = self.s.m.cmp(c, pred::OEQ, asked, zero);
        Some(self.s.m.select(c, z, zero, m))
    }
}

#[cfg(test)]
mod tests {
    use super::{ALL, parse_set};

    #[test]
    fn the_switch_is_a_set_of_its_bits() {
        assert_eq!(parse_set(None), 0);
        assert_eq!(parse_set(Some("")), 0);
        assert_eq!(parse_set(Some("on")), 0);
        assert_eq!(parse_set(Some("0")), 0);
        assert_eq!(parse_set(Some(" 7 ")), ALL);
        assert_eq!(parse_set(Some("0x5")), 5);
        // (There: 16 with 2. Here 2 alone says both.)
        assert_eq!(parse_set(Some("23")), ALL);
    }
}
