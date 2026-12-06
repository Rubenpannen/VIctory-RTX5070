//! This fork's addition: two settings of the flat room kept on the card for
//! render targets (`DARNER_CARD_ROOM_FOR_TARGETS_MB` set; without it Darner
//! sizes that room by the targets' peak and these do nothing). From the old
//! tree, there from foxhound 9053666, 8c18ecd and 7fd7ea5 (readmet3xt-lab).
//!
//! - `DARNER_CARD_ROOM_FOR_TARGETS_MADE_MB=<MB>` (unset: a quarter of the
//!   reserve, Darner's rule): the targets count as made from this many bytes
//!   on, so once they have stopped growing nothing is kept. On a 12 GB card
//!   with DLSS balanced and frame generation (foxhound's runs of
//!   2026-12-01), 1,428 to 1,544 MB of targets in the world were under the
//!   old half of 3,072, so the rest stayed kept for targets that never came.
//! - `DARNER_CARD_ROOM_FOR_TARGETS_AFTER_MB=<MB>` (unset or 0: Darner's
//!   rule, the whole reserve back at any growth of 64 MiB): once the targets
//!   have settled, the reserve comes back only when they grow this far past
//!   where they settled; the record is let go when they fall under the made
//!   level (a menu or a load). In foxhound's run of 2026-12-02 the targets
//!   crept from 1.3 to 1.7 GB, and each growth of 64 MiB brought 1.3 GB of
//!   the reserve back.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// A setting in MB, as bytes, at most 8 GiB; `None` if unset or not a
/// number.
fn mb(name: &str) -> Option<u64> {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|mb| mb.min(8192) << 20)
}

/// What the flat reserve `most` keeps with `targets` bytes of targets that
/// have not grown by 64 MiB for `still_ms` (`settle` ms settles them):
/// Darner's `super::targets_kept` unless one of the two settings is set.
pub(super) fn kept(most: u64, targets: u64, still_ms: u64, settle: u64) -> u64 {
    static MADE: OnceLock<Option<u64>> = OnceLock::new();
    static AFTER: OnceLock<u64> = OnceLock::new();
    static SETTLED_AT: AtomicU64 = AtomicU64::new(0);
    let made = *MADE.get_or_init(|| mb("DARNER_CARD_ROOM_FOR_TARGETS_MADE_MB"));
    let after = *AFTER.get_or_init(|| mb("DARNER_CARD_ROOM_FOR_TARGETS_AFTER_MB").unwrap_or(0));
    if made.is_none() && after == 0 {
        return super::targets_kept(most, targets, still_ms, settle);
    }
    let made = made.unwrap_or(most / 4);
    let kept = kept_made(most, made, targets, still_ms, settle);
    let settled_at = if targets < made {
        SETTLED_AT.store(0, Relaxed);
        0
    } else {
        SETTLED_AT.load(Relaxed)
    };
    if kept == 0 && targets >= made {
        SETTLED_AT.fetch_max(targets, Relaxed);
    }
    kept_after(kept, settled_at, targets, after)
}

/// Darner's rule with the made level `made` in place of a quarter of
/// `most`: what the targets do not hold yet, or nothing once they hold
/// `made` or more and have stopped growing for `settle` ms.
fn kept_made(most: u64, made: u64, targets: u64, still_ms: u64, settle: u64) -> u64 {
    if settle > 0 && targets >= made && still_ms >= settle {
        0
    } else {
        most.saturating_sub(targets)
    }
}

/// What is kept once the targets have settled at `settled_at` bytes (0: not
/// yet): nothing while they stay within `after` of it, else `kept`. `after`
/// 0: `kept`.
fn kept_after(kept: u64, settled_at: u64, targets: u64, after: u64) -> u64 {
    if after > 0 && settled_at > 0 && targets < settled_at + after {
        0
    } else {
        kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    #[test]
    fn targets_count_as_made_from_the_level_set() {
        // 1,500 MB of targets, settled: under a quarter of 8 GB the old rule
        // keeps the rest; made from 1,024 MB, nothing is kept.
        assert_eq!(
            kept_made(8192 * MB, 2048 * MB, 1500 * MB, 30_000, 20_000),
            6692 * MB
        );
        assert_eq!(
            kept_made(3072 * MB, 1024 * MB, 1500 * MB, 30_000, 20_000),
            0
        );
        // Still growing: what they do not hold yet.
        assert_eq!(
            kept_made(3072 * MB, 1024 * MB, 1500 * MB, 5_000, 20_000),
            1572 * MB
        );
        // `settle` 0: always kept.
        assert_eq!(
            kept_made(3072 * MB, 1024 * MB, 1500 * MB, 30_000, 0),
            1572 * MB
        );
    }

    #[test]
    fn settled_targets_get_the_reserve_back_only_past_the_threshold() {
        let kept = 1300 * MB;
        // Not settled yet: as Darner's rule says.
        assert_eq!(kept_after(kept, 0, 1700 * MB, 512 * MB), kept);
        // Settled at 1,300 MB and crept to 1,700: nothing.
        assert_eq!(kept_after(kept, 1300 * MB, 1700 * MB, 512 * MB), 0);
        // 512 MB past: the reserve comes back.
        assert_eq!(kept_after(kept, 1300 * MB, 1812 * MB, 512 * MB), kept);
        // `after` 0: Darner's rule.
        assert_eq!(kept_after(kept, 1300 * MB, 1400 * MB, 0), kept);
    }
}
