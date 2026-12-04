//! Title view slots written past the host view heap's share. Log only,
//! always on.
//!
//! A host view heap is capped (1,000,000 on NVIDIA); the slots at its top are
//! ours for per-draw tables (`VICTORY_DYNAMIC_SLOTS`, 393,216 there), so the
//! title keeps the rest (606,783 there) and the heap sync does not mirror
//! title slots at or past that share: a shader that reads one gets our
//! per-draw tables there, or the null slot past the heap's end, not the
//! title's view (wrong or empty textures). The heap sync counts every written
//! record at or past the share (pages that straddle it too), with the highest
//! slot: a line per frame-rate line while any are, and a warning once for the
//! first range wholly past the share. It tells whether the dynamic slots cost
//! the title textures. (From foxhound a5e7922, readmet3xt-lab, after its
//! 815a762 and ea92f71; the warning as its eec45f4 has it.)

use std::sync::Once;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Since the last frame-rate line: title view slots in written ranges past
/// the share; since the start: the highest of them, and the share.
static PAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// Of the records in the written range `from..to` (byte offsets into the
/// heap, records of `step` bytes), those at or past slot `share`: how many
/// (a record that straddles an end counted) and the highest.
pub(crate) fn past(from: u64, to: u64, step: u64, share: u32) -> Option<(u64, u64)> {
    let first = from / step.max(1);
    let end = to.div_ceil(step.max(1));
    let past_from = first.max(u64::from(share));
    (end > past_from).then(|| (end - past_from, end - 1))
}

/// The heap sync found the written range `from..to` of a heap of records of
/// `step` bytes whose title share is `share` slots ([`past`]).
pub(crate) fn written(from: u64, to: u64, step: u64, share: u32) {
    let Some((n, highest)) = past(from, to, step, share) else {
        return;
    };
    PAST[0].fetch_add(n, Relaxed);
    PAST[1].fetch_max(highest, Relaxed);
    PAST[2].store(u64::from(share), Relaxed);
    // Said once, for a range wholly past the share: one that only straddles
    // it counts its slots past it, which need not hold anything (every start
    // on a card with that share writes at its edge). (From foxhound eec45f4,
    // readmet3xt-lab.)
    let first = from / step.max(1);
    if first >= u64::from(share) {
        static SAID: Once = Once::new();
        SAID.call_once(|| {
            tracing::warn!(
                first,
                share,
                "the title wrote a page of view slots wholly past the host heap's share: shaders \
                 that read those slots get our per-draw tables or the null slot, not the title's \
                 view"
            )
        });
    }
}

/// The frame-rate line's part, of `frames` frames: said while any were found.
pub(crate) fn line(frames: f64) {
    let past = PAST[0].swap(0, Relaxed);
    if past > 0 {
        tracing::info!(
            "title view slots in written pages past the host heap's share per frame: {:.0}; the \
             highest since the start {} of a share of {} (they read our per-draw tables or the \
             null slot)",
            past as f64 / frames.max(1.0),
            PAST[1].load(Relaxed),
            PAST[2].load(Relaxed),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::past;

    #[test]
    fn records_at_or_past_the_share_are_counted_with_straddling_ones() {
        // Records of 32 bytes, a share of 100 slots.
        assert_eq!(past(0, 4096, 32, 100), Some((28, 127)));
        assert_eq!(past(0, 3200, 32, 100), None);
        // Wholly past it.
        assert_eq!(past(3200 * 2, 3200 * 2 + 64, 32, 100), Some((2, 201)));
        // A record that straddles the range's end.
        assert_eq!(past(3200, 3201, 32, 100), Some((1, 100)));
    }
}
