//! Two opt-in guards of the floats a program writes: `VICTORY_NAN_SCRUB` (image stores) and
//! `VICTORY_HDR_CLAMP` (a pixel program's colour targets). A file of its own: `lower.rs`
//! stands at the asset policy's 640 KiB a file.

use super::{Bin, Lower, V, pred};

/// `VICTORY_NAN_SCRUB=1`: the floats of an image store are written as 0 where they are NaN or
/// an infinity ([`Lower::scrub_store`]); unset or anything else: as they are, as before. In
/// the shader cache key.
/// (From VIctory-NVIDIA dbe0895a, vvzxcvv, after rorodev6's victory-nvidia-megafork, and
/// ea84c54b, PsyloZ; off by default there too.)
fn nan_scrub_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_NAN_SCRUB").is_some_and(|v| v == "1"))
}

/// `VICTORY_HDR_CLAMP=1`: the floats a pixel program exports to a colour target are held to
/// +-65024 ([`Lower::clamp_hdr`]); unset or anything else: as they are, as before. In the
/// shader cache key.
/// (From VIctory-NVIDIA 2e855b0f, Wiktorxd-1, after aki-gta6/aki-runtime 01f6f31 by way of
/// ProjectLeonida/mandy 1411b6c; on unless `0` there.)
fn hdr_clamp_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HDR_CLAMP").is_some_and(|v| v == "1"))
}

impl Lower<'_> {
    /// With `VICTORY_NAN_SCRUB=1` ([`nan_scrub_on`]): each of an image store's floats, or 0
    /// where it is NaN or an infinity. One such value written into a picture the title blurs,
    /// blooms or keeps as an upscaler's history spreads into black patches that stay (seen by
    /// VIctory-NVIDIA as black blobs on faces and in the air); an infinity through bloom or
    /// the exposure turned the picture white. Not what the console does, so it is a switch.
    ///
    /// The half for the colours a pixel program exports is `VICTORY_NAN_GUARD`
    /// ([`Self::nan_guard`], on by default), which keeps an infinity as +-65504.
    ///
    /// Tested on the bits, as [`Self::nan_guard`] does and unlike VIctory-NVIDIA's unordered
    /// compare of floats, which a host driver may fold away ([`Self::is_nan_f32`]).
    /// shortcut: a store is taken to write floats ([`Self::image`]'s own shortcut): integers
    /// stored through this path whose bits read as NaN or infinity become 0 as well.
    pub(super) fn scrub_store(&mut self, vals: &mut [V]) {
        if !nan_scrub_on() {
            return;
        }
        let c = self.cur;
        for v in vals {
            let bits = self.as_int(*v);
            let mag = self.s.m.i32(0x7FFF_FFFF);
            let abs = self.s.m.bin(c, Bin::And, bits, mag);
            let inf = self.s.m.i32(0x7F80_0000);
            let bad = self.s.m.cmp(c, pred::IUGE, abs, inf);
            let zero = self.s.m.i32(0);
            let r = self.s.m.select(c, bad, zero, bits);
            *v = self.as_float(r);
        }
    }

    /// With `VICTORY_HDR_CLAMP=1` ([`hdr_clamp_on`]): a float a pixel program exports to a
    /// colour target, held to +-65024, so that a large finite value does not become an
    /// infinity in a 16-bit float target of the host (anything over 65504 does), which the
    /// title's tone mapping turns into black blobs and glitter. Not what the console does, so
    /// it is a switch.
    ///
    /// Comes after [`Self::nan_guard`], which has made a NaN 0 and an infinity +-65504 (so
    /// +-65024 here). With `VICTORY_NAN_GUARD=0` a NaN gets here: the host's maximum and
    /// minimum give the operand that is a number, so it becomes -65024 (VIctory-NVIDIA made
    /// it +65024 with a test of its own).
    pub(super) fn clamp_hdr(&mut self, f: V) -> V {
        if !hdr_clamp_on() {
            return f;
        }
        let least = self.s.m.f32((-65024f32).to_bits());
        let most = self.s.m.f32(65024f32.to_bits());
        // (35: the maximum, 36: the minimum)
        let f = self.binary(35, f, least);
        self.binary(36, f, most)
    }
}
