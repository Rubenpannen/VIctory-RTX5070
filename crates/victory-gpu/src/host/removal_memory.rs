//! At a device removal: the memory then and in the 16 seconds before. Log
//! only.
//!
//! The memory line is one look in five seconds, so what the card and the PC
//! held before a removal was not known. Now: a look at the card's memory of
//! our own at most every tenth of a second before a submission ([`look`]), a
//! row a second ([`row`]: the card's own in use at most, its budget at least,
//! the PC's shared in use at most, the PC's commit) kept for the last 16
//! seconds, and at a removal, once and whatever else is on ([`say`]), the
//! process's private bytes, the PC's free memory, commit and limit, the looks
//! since the last row, the 16 rows, and the adapter's two memory groups.
//!
//! `VICTORY_VIDEO_LOOK` (on unless `=0`): `0`, none of this; `2`, each row
//! said as a line too (diagnostics builds; a release build takes it as on).
//!
//! (From foxhound b9fcee9, readmet3xt-lab, after fxceless a59a95c57.)

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use super::{Host, now_ms};

/// The card's memory at every look since the last [`row`]: the most of the
/// card's own in use, the least its budget was, the most of the PC's shared
/// memory in use, and the looks. A look is every asking of
/// [`Host::video_memory`] ([`seen`]).
static PEAK: [AtomicU64; 4] = [
    AtomicU64::new(0),
    AtomicU64::new(u64::MAX),
    AtomicU64::new(0),
    AtomicU64::new(0),
];

/// The last [`ROWS`] rows, oldest first: when (ms), the card's own in use at
/// most, its budget at least, the PC's shared in use at most (bytes), the
/// PC's commit (bytes) and the looks.
static HISTORY: Mutex<VecDeque<[u64; 6]>> = Mutex::new(VecDeque::new());
const ROWS: usize = 16;

/// `VICTORY_VIDEO_LOOK`: 0 off, 1 on (the default), 2 with a line a row.
fn video_look() -> u8 {
    static ON: OnceLock<u8> = OnceLock::new();
    *ON.get_or_init(|| {
        match std::env::var("VICTORY_VIDEO_LOOK")
            .as_deref()
            .map(str::trim)
        {
            Ok("0") => 0,
            // (A line a row: diagnostics builds.)
            Ok("2") if cfg!(feature = "diagnostics") => 2,
            _ => 1,
        }
    })
}

/// [`Host::video_memory`] saw this: the card's own memory in use and its
/// budget, the PC's shared memory in use, in bytes.
pub(super) fn seen(own_used: u64, own_budget: u64, shared_used: u64) {
    PEAK[0].fetch_max(own_used, Relaxed);
    PEAK[1].fetch_min(own_budget, Relaxed);
    PEAK[2].fetch_max(shared_used, Relaxed);
    PEAK[3].fetch_add(1, Relaxed);
}

/// One look at the card's memory of our own, at most every tenth of a
/// second, before a submission is prepared. Two plain questions to the
/// system.
pub(super) fn look(host: &Host) {
    if video_look() == 0 {
        return;
    }
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = now_ms();
    let last = LAST.load(Relaxed);
    if now < last + 100 || LAST.compare_exchange(last, now, Relaxed, Relaxed).is_err() {
        return;
    }
    let _ = host.video_memory();
}

/// The PC's committed bytes and their limit, the PC's free memory, and this
/// process's private bytes: two plain questions to the system.
fn commit_now() -> (u64, u64, u64, u64) {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetPerformanceInfo, K32GetProcessMemoryInfo, PERFORMANCE_INFORMATION,
        PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut p = PERFORMANCE_INFORMATION {
        cb: size_of::<PERFORMANCE_INFORMATION>() as u32,
        ..Default::default()
    };
    let mut c = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: sized structures the calls fill in, our own process.
    unsafe {
        K32GetPerformanceInfo(&mut p, p.cb);
        K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb);
    }
    let page = p.PageSize as u64;
    (
        p.CommitTotal as u64 * page,
        p.CommitLimit as u64 * page,
        p.PhysicalAvailable as u64 * page,
        c.PagefileUsage as u64,
    )
}

/// With the frame-rate line, about once a second: a row of what the looks
/// saw since the last row ([`PEAK`], taken), kept for a removal.
pub(super) fn row() {
    let on = video_look();
    if on == 0 {
        return;
    }
    let most = PEAK[0].swap(0, Relaxed);
    let least = PEAK[1].swap(u64::MAX, Relaxed);
    let shared = PEAK[2].swap(0, Relaxed);
    let looks = PEAK[3].swap(0, Relaxed);
    if looks == 0 {
        return;
    }
    let (commit, ..) = commit_now();
    let row = [now_ms(), most, least, shared, commit, looks];
    keep(&mut HISTORY.lock().unwrap_or_else(|e| e.into_inner()), row);
    if on == 2 {
        tracing::info!("video memory since the last row: {}", row_text(&row));
    }
}

/// `row` at the end of `history`, the oldest let go past [`ROWS`].
fn keep(history: &mut VecDeque<[u64; 6]>, row: [u64; 6]) {
    if history.len() == ROWS {
        history.pop_front();
    }
    history.push_back(row);
}

fn row_text(row: &[u64; 6]) -> String {
    format!(
        "at {} ms: the card's own in use at most {} MB, its budget at least {} MB, the PC's \
         shared in use at most {} MB, the PC's commit {} MB ({} looks)",
        row[0],
        row[1] >> 20,
        if row[2] == u64::MAX { 0 } else { row[2] >> 20 },
        row[3] >> 20,
        row[4] >> 20,
        row[5]
    )
}

/// The memory side of a removal, said once: the process's and the PC's
/// memory at this moment, what the looks saw since the last row (not taken),
/// the rows of the last seconds, and the adapter's two memory groups.
pub(super) fn say(host: Option<&Host>) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if video_look() == 0 || SAID.swap(true, Relaxed) {
        return;
    }
    let (commit, limit, free, private) = commit_now();
    let peak = [0, 1, 2, 3].map(|i| PEAK[i].load(Relaxed));
    tracing::error!(
        "memory when the host device went: the process {} MB private; the PC {} MB free, {} MB \
         committed of a limit of {} MB; since the last row: {}",
        private >> 20,
        free >> 20,
        commit >> 20,
        limit >> 20,
        row_text(&[now_ms(), peak[0], peak[1], peak[2], commit, peak[3]])
    );
    let rows: Vec<[u64; 6]> = HISTORY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .copied()
        .collect();
    for row in &rows {
        tracing::error!("memory before the removal, {}", row_text(row));
    }
    if let Some(host) = host {
        host.log_video_memory("where the removal was found");
    }
}

#[cfg(test)]
mod tests {
    use super::{ROWS, keep, row_text};

    #[test]
    fn the_last_sixteen_rows_are_kept_oldest_first() {
        let mut history = std::collections::VecDeque::new();
        for i in 0..20u64 {
            keep(&mut history, [i; 6]);
        }
        assert_eq!(history.len(), ROWS);
        assert_eq!(history.front().map(|r| r[0]), Some(4));
        assert_eq!(history.back().map(|r| r[0]), Some(19));
    }

    #[test]
    fn a_budget_never_seen_reads_as_nothing() {
        let text = row_text(&[7, 3 << 20, u64::MAX, 0, 1 << 30, 1]);
        assert!(text.contains("its budget at least 0 MB"), "{text}");
        assert!(text.contains("the PC's commit 1024 MB"), "{text}");
    }
}
