//! Host-memory admission for speculative texture work and reusable upload storage.
//!
//! From codec-d/cool_fox (641835a4, fabb872a, c64fc9b4, 08e4574d, e94d277a; the
//! values of the last). Only with `VICTORY_RESIDENCY=1` ([`on`]): the memory
//! of the system is then asked once a second; below 3 GiB of free RAM or 4 GiB
//! of commit (out again above 5 / 6) texture prefetch is limited to 64 MiB a
//! frame and idle scratch and staging blocks are let go; below 1.5 GiB of
//! commit to 16 MiB; the texture pass stops below 512 MiB of commit, new
//! staging blocks for textures picked by index below 1 GiB. With 32 GiB of RAM
//! or less (or `VICTORY_RESIDENCY_LIMITED=1`) the budgets of a smaller PC.
//! Off, nothing here changes anything, except that for 500 ms after the card
//! refused memory (E_OUTOFMEMORY) the texture pass stops ([`upload_refused`]).
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

const MIB: u64 = 1 << 20;

/// `VICTORY_RESIDENCY=1`: the memory budgets of this module (off by default).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_RESIDENCY").is_some_and(|v| v == "1"))
}
const GIB: u64 = 1 << 30;
static PRESSURED: AtomicBool = AtomicBool::new(false);
static HEADROOM: AtomicU64 = AtomicU64::new(u64::MAX);

fn memory_status() -> Option<MEMORYSTATUSEX> {
    // SAFETY: the API initializes the fields of a correctly sized structure.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status)
}

// The texture sweep may run for seconds inside a single submitted frame.
static NEXT_COMMIT_SAMPLE: AtomicU64 = AtomicU64::new(0);
static AVAILABLE_COMMIT: AtomicU64 = AtomicU64::new(u64::MAX);
static RETRY_UPLOAD_AT: AtomicU64 = AtomicU64::new(0);

pub(crate) fn allocation_error(error: &windows::core::Error) {
    if error.code() == windows::Win32::Foundation::E_OUTOFMEMORY {
        RETRY_UPLOAD_AT.fetch_max(
            crate::host::coarse_ms().saturating_add(500),
            Ordering::Relaxed,
        );
    }
}

thread_local! {
    static STAGING_DEFERRED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn note_staging_deferred() {
    STAGING_DEFERRED.set(true);
}

pub(crate) fn take_staging_deferred() -> bool {
    STAGING_DEFERRED.replace(false)
}

pub(crate) fn upload_refused() -> bool {
    crate::host::coarse_ms() < RETRY_UPLOAD_AT.load(Ordering::Relaxed)
}

fn sample_commit(now: u64) -> u64 {
    let next = NEXT_COMMIT_SAMPLE.load(Ordering::Relaxed);
    if now >= next
        && NEXT_COMMIT_SAMPLE
            .compare_exchange(
                next,
                now.saturating_add(32),
                Ordering::Relaxed,
                Ordering::Relaxed,
            )
            .is_ok()
        && let Some(status) = memory_status()
    {
        AVAILABLE_COMMIT.store(status.ullAvailPageFile, Ordering::Relaxed);
    }
    AVAILABLE_COMMIT.load(Ordering::Relaxed)
}

fn has_upload_reserve(commit: u64, bake: bool) -> bool {
    // Keep a protective floor against Rust/game OOM aborts without starving
    // bindless world textures or one-shot ped decoration bakes when steady-state
    // commit headroom sits in the 1-4 GiB range on 32 GiB hosts.
    commit >= if bake { 256 * MIB } else { 512 * MIB }
}

fn has_growth_reserve(commit: u64, bake: bool) -> bool {
    // Growing a fresh 64 MiB upload block for speculative bindless prefetch
    // requires more headroom than reusing slices already committed inside the
    // staging pool.
    commit >= if bake { 256 * MIB } else { 1024 * MIB }
}

/// Leave commit for game allocations and submissions already in flight while
/// still letting bindless textures and one-shot material bakes upload.
pub(crate) fn admit_texture_pass(bake: bool) -> bool {
    let now = crate::host::coarse_ms();
    if now < RETRY_UPLOAD_AT.load(Ordering::Relaxed) {
        return false;
    }
    if !on() {
        return true;
    }
    has_upload_reserve(sample_commit(now), bake)
}

/// Whether the staging allocator may commit a brand-new OS upload buffer
/// (reusing existing free ranges in already-committed pool blocks stays open
/// whenever `admit_texture_pass` is true).
pub(crate) fn allow_staging_growth(bake: bool) -> bool {
    if !on() {
        return true;
    }
    let now = crate::host::coarse_ms();
    if now < RETRY_UPLOAD_AT.load(Ordering::Relaxed) {
        return false;
    }
    has_growth_reserve(sample_commit(now), bake)
}

pub(crate) fn limited_host_ram() -> bool {
    static LIMITED: OnceLock<bool> = OnceLock::new();
    *LIMITED.get_or_init(|| {
        on() && (std::env::var_os("VICTORY_RESIDENCY_LIMITED").is_some_and(|v| v == "1")
            || memory_status().is_some_and(|s| s.ullTotalPhys <= 32 * GIB))
    })
}

/// `VICTORY_PRESSURE_RELATIVE=1` (off; with `VICTORY_RESIDENCY=1` only, as
/// the rest here): host memory pressure by the PC's own sizes
/// ([`next_pressure_relative`]) instead of the fixed 3/4 GB to enter and 5/6
/// GB to leave, which a 32 GB PC is under for all of play and a 16 GB one
/// would never leave; and under it the texture budget halves instead of a
/// flat 64 MB ([`prefetch_limit`]). Read once. Foxhound left it out of its
/// launcher at 0.8.4 (no clear gain); not measured on this fork.
/// (From foxhound 804431e, 5a1f779 and c06ef76, readmet3xt-lab.)
pub(crate) fn pressure_relative() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PRESSURE_RELATIVE").is_some_and(|v| v == "1"))
}

/// [`pressure_relative`]'s rule. Commit first (what fails: uploads refused at
/// the commit limit): entered at a headroom of max(3 GB, 8 % of the commit
/// limit) or less, left at 1.5 times that. Physical memory second, by the
/// PC's RAM (the page file takes the rest): entered at 6 % of it free or
/// less, never under 1.5 GiB, left at 10 %, never under 2.5 GiB (it was
/// measured on a 32 GB PC only, where the floors do not bind: without them
/// a 20 GB PC entered at 1.2 GB free). Either enters; both must clear to
/// leave.
fn next_pressure_relative(
    was: bool,
    physical: u64,
    commit: u64,
    total_physical: u64,
    commit_limit: u64,
) -> bool {
    let commit_line = (3 * GIB).max(commit_limit / 100 * 8);
    let (physical_in, physical_out) = (
        (total_physical / 100 * 6).max(1536 * MIB),
        (total_physical / 10).max(2560 * MIB),
    );
    if was {
        commit < commit_line / 2 * 3 || physical < physical_out
    } else {
        commit <= commit_line || physical <= physical_in
    }
}

fn next_pressure(was: bool, physical: u64, commit: u64) -> bool {
    if was {
        physical < 5 * GIB || commit < 6 * GIB
    } else {
        physical <= 3 * GIB || commit <= 4 * GIB
    }
}

/// Called by the once-per-second submission sweep. A failed sample keeps the last good state.
pub(crate) fn refresh() {
    if !on() {
        return;
    }
    let Some(status) = memory_status() else {
        return;
    };
    let (physical, commit) = (status.ullAvailPhys, status.ullAvailPageFile);
    HEADROOM.store(physical.min(commit), Ordering::Relaxed);
    let was = pressured();
    let pressure = if pressure_relative() {
        next_pressure_relative(
            was,
            physical,
            commit,
            status.ullTotalPhys,
            status.ullTotalPageFile,
        )
    } else {
        next_pressure(was, physical, commit)
    };
    // Time under pressure, by the clock (calls come at most once a second, and
    // further apart in stalls), said about once a minute: [window start ms,
    // last call ms, ms under pressure in the window]. (From foxhound 804431e
    // and 5a1f779, readmet3xt-lab.)
    {
        static WINDOW: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
        let now = crate::host::coarse_ms();
        if WINDOW[0].load(Ordering::Relaxed) == 0 {
            WINDOW[0].store(now, Ordering::Relaxed);
            WINDOW[1].store(now, Ordering::Relaxed);
        }
        let since_last = now.saturating_sub(WINDOW[1].swap(now, Ordering::Relaxed));
        if was {
            WINDOW[2].fetch_add(since_last, Ordering::Relaxed);
        }
        let seen = now.saturating_sub(WINDOW[0].load(Ordering::Relaxed));
        if seen >= 60_000 {
            let under = WINDOW[2].swap(0, Ordering::Relaxed);
            WINDOW[0].store(now, Ordering::Relaxed);
            let (seen, under) = (seen / 1000, under / 1000);
            tracing::info!(
                "host memory pressure in the last {seen} s: {under} s (physical free {} MB of {} MB, commit left {} MB of {} MB;                  VICTORY_PRESSURE_RELATIVE={})",
                physical >> 20,
                status.ullTotalPhys >> 20,
                commit >> 20,
                status.ullTotalPageFile >> 20,
                u8::from(pressure_relative()),
            );
        }
    }
    if pressure != was {
        PRESSURED.store(pressure, Ordering::Relaxed);
        if pressure {
            tracing::warn!(
                pid = std::process::id(),
                frame = crate::frame::current(),
                physical_free_mib = physical >> 20,
                available_commit_mib = commit >> 20,
                buffer_mirror_span_mib = crate::shadow::live_span_bytes() >> 20,
                texture_staging_mib = crate::texture::live_staging_bytes() >> 20,
                spare_scratch_mib = crate::host::ALIVE[4].load(Ordering::Relaxed) >> 20,
                read_back_pool_mib = crate::texback::pool_bytes() >> 20,
                game_filled_gpu_texture_mib =
                    crate::resource::KINDS[1].load(Ordering::Relaxed) >> 20,
                "host memory pressure: limiting texture prefetch and idle upload storage"
            );
        } else {
            tracing::info!(
                physical_free_mib = physical >> 20,
                available_commit_mib = commit >> 20,
                "host memory pressure cleared"
            );
        }
    }
}

pub(crate) fn headroom() -> Option<u64> {
    let bytes = HEADROOM.load(Ordering::Relaxed);
    (bytes != u64::MAX).then_some(bytes)
}

pub(crate) fn pressured() -> bool {
    PRESSURED.load(Ordering::Relaxed)
}

/// True when commit is close to running out: 4 GiB or less of it left, or
/// [`critical_commit`]; with `VICTORY_RESIDENCY=1` only, as the rest here. Not
/// "host memory pressure" ([`pressured`]), which a PC of 32 GB is under for
/// all of play; for caches whose absence costs time on every frame
/// (`shadow::snapshot_pool_cap`, `ahead`).
/// (From foxhound 1f04254, readmet3xt-lab.)
pub(crate) fn commit_close() -> bool {
    on() && (sample_commit(crate::host::coarse_ms()) <= 4 * GIB || critical_commit())
}

/// True when OS commit headroom is critically low (< 1.5 GiB) or an allocation
/// just failed with `E_OUTOFMEMORY`, requiring emergency throttling.
pub(crate) fn critical_commit() -> bool {
    if !on() {
        return false;
    }
    let now = crate::host::coarse_ms();
    now < RETRY_UPLOAD_AT.load(Ordering::Relaxed) || sample_commit(now) < 1536 * MIB
}

/// Whether memory of ours the card reads or writes every frame (the title's
/// render targets, depth and unordered access textures; buffers in the card's
/// memory) is marked high priority for residency
/// (`VICTORY_RESIDENCY_PRIORITY=1`; off unless set, and only on a PC with at
/// least `VICTORY_RESIDENCY_PRIORITY_MIN_GB` of memory, 24 unless set): when
/// the process goes over its video memory budget the system then moves
/// textures the title fills (normal priority) to the PC's memory before them.
/// Nothing is made or kept that would not be. After victory-tapin `keep_high`
/// and another port of this layer, where an 8 GB card went from 3.4 to 14.9
/// fps and a 16 GB laptop lost the device with it on: hence the gate. Not
/// measured on this fork. Apart from `VICTORY_RESIDENCY`.
/// (From foxhound e428af8 and 2e16ba2, readmet3xt-lab.)
pub(crate) fn priority_high() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        if !std::env::var_os("VICTORY_RESIDENCY_PRIORITY").is_some_and(|v| v == "1") {
            return false;
        }
        let total = memory_status().map_or(0, |m| m.ullTotalPhys);
        let min_gb = std::env::var("VICTORY_RESIDENCY_PRIORITY_MIN_GB")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(24);
        let on = total >= min_gb.saturating_mul(GIB);
        tracing::info!(
            on,
            pc_memory_mb = total >> 20,
            min_gb,
            "memory the card uses every frame marked high priority for residency (VICTORY_RESIDENCY_PRIORITY=1)"
        );
        on
    })
}

/// Objects marked by [`keep_high`], and the marks the system refused.
static PRIORITY_HIGH: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Marks `object` (a heap or committed resource) high priority for
/// residency, with [`priority_high`]. A placed resource cannot be marked
/// (its heap is): the system refuses it, counted.
/// (From foxhound e428af8, readmet3xt-lab.)
pub(crate) fn keep_high(
    device: &windows::Win32::Graphics::Direct3D12::ID3D12Device,
    object: &impl windows::core::Interface,
) {
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESIDENCY_PRIORITY_HIGH, ID3D12Device1, ID3D12Pageable,
    };
    use windows::core::Interface;
    if !priority_high() {
        return;
    }
    let (Ok(device), Ok(object)) = (
        device.cast::<ID3D12Device1>(),
        object.cast::<ID3D12Pageable>(),
    ) else {
        PRIORITY_HIGH[1].fetch_add(1, Ordering::Relaxed);
        return;
    };
    let objects = [Some(object)];
    let priorities = [D3D12_RESIDENCY_PRIORITY_HIGH];
    // SAFETY: one live object of the device's and its priority.
    let done = unsafe { device.SetResidencyPriority(1, objects.as_ptr(), priorities.as_ptr()) };
    PRIORITY_HIGH[usize::from(done.is_err())].fetch_add(1, Ordering::Relaxed);
    let n = PRIORITY_HIGH[0].load(Ordering::Relaxed) + PRIORITY_HIGH[1].load(Ordering::Relaxed);
    if n == 1 || n.is_power_of_two() && n >= 1024 {
        tracing::info!(
            marked = PRIORITY_HIGH[0].load(Ordering::Relaxed),
            refused = PRIORITY_HIGH[1].load(Ordering::Relaxed),
            "memory of ours marked high priority for residency (VICTORY_RESIDENCY_PRIORITY=1)"
        );
    }
}

/// A soft per-frame admission limit. A single texture can cross it. The
/// queue retains unserved slots so they can be retried on later frames.
pub(crate) fn prefetch_limit(
    bytes: u64,
    pressure: bool,
    critical: bool,
    limited: bool,
    staging: u64,
) -> u64 {
    if critical {
        bytes.min(16 << 20)
    } else if pressure && pressure_relative() && !(limited && staging >= GIB) {
        // (Graded: half the budget, not a cliff; `VICTORY_PRESSURE_RELATIVE=1`.)
        bytes / 2
    } else if pressure || (limited && staging >= GIB) {
        bytes.min(64 << 20)
    } else {
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bake_and_lookahead_leave_room_for_live_game_allocations() {
        for (commit, bake, lookahead, growth) in [
            (128 * MIB, false, false, false),
            (256 * MIB, true, false, false),
            (512 * MIB, true, true, false),
            (768 * MIB, true, true, false),
            (1024 * MIB, true, true, true),
        ] {
            assert_eq!(has_upload_reserve(commit, true), bake);
            assert_eq!(has_upload_reserve(commit, false), lookahead);
            assert_eq!(has_growth_reserve(commit, false), growth);
        }
    }

    #[test]
    fn either_constraint_enters_pressure_and_both_must_recover() {
        assert!(next_pressure(false, 12 * GIB, 4 * GIB));
        assert!(next_pressure(false, 3 * GIB, 16 * GIB));
        assert!(next_pressure(true, 4 * GIB, 7 * GIB));
        assert!(next_pressure(true, 6 * GIB, 5 * GIB));
        assert!(!next_pressure(true, 5 * GIB, 6 * GIB));
        assert!(!next_pressure(false, 4 * GIB, 5 * GIB));
    }

    /// The relative rule: a 32 GB PC's street drive (2.5 GB free, 26 GB of
    /// commit left of 64 GB) is not pressured; a 16 GB PC is pressured when
    /// its commit or its physical memory runs short by its own sizes (held to
    /// the floors), and leaves only when both clear. (From foxhound 804431e
    /// and c06ef76, readmet3xt-lab.)
    #[test]
    fn relative_pressure_goes_by_the_pcs_own_sizes() {
        let r = next_pressure_relative;
        // 32 GB RAM, 64 GB commit limit: commit line max(3, 5.1) = 5.1 GB; physical 1.9 / 3.2 GB.
        assert!(
            !r(false, 2560 * MIB, 26 * GIB, 32 * GIB, 64 * GIB),
            "the street drive is not pressure"
        );
        assert!(
            r(false, 1800 * MIB, 26 * GIB, 32 * GIB, 64 * GIB),
            "under 6 % of RAM free"
        );
        assert!(
            r(false, 8 * GIB, 5 * GIB, 32 * GIB, 64 * GIB),
            "commit at its line"
        );
        assert!(
            r(true, 3 * GIB, 26 * GIB, 32 * GIB, 64 * GIB),
            "physical not yet back to 10 %"
        );
        assert!(
            !r(true, 4 * GIB, 26 * GIB, 32 * GIB, 64 * GIB),
            "both clear"
        );
        assert!(
            r(true, 8 * GIB, 7 * GIB, 32 * GIB, 64 * GIB),
            "commit not yet 1.5 times its line"
        );
        // 16 GB RAM, 32 GB commit limit: commit line 3 GB; physical 0.96 / 1.6 GB, held to the
        // floors of 1.5 / 2.5 GB.
        assert!(
            !r(false, 1600 * MIB, 10 * GIB, 16 * GIB, 32 * GIB),
            "1.6 GB free and commit to spare"
        );
        assert!(
            r(false, 1200 * MIB, 10 * GIB, 16 * GIB, 32 * GIB),
            "under the floor of 1.5 GB"
        );
        assert!(
            r(true, 2 * GIB, 10 * GIB, 16 * GIB, 32 * GIB),
            "not yet back to 2.5 GB"
        );
        assert!(r(false, 4 * GIB, 3 * GIB, 16 * GIB, 32 * GIB));
        // Graded cut (with the switch read as it is in this process: off unless set).
        if pressure_relative() {
            assert_eq!(prefetch_limit(192 << 20, true, false, false, 0), 96 << 20);
        }
    }

    #[test]
    fn prefetch_respects_existing_budgets_and_resumes_after_recovery() {
        assert_eq!(prefetch_limit(512 << 20, false, false, true, GIB), 64 << 20);
        assert_eq!(
            prefetch_limit(512 << 20, false, false, true, GIB - 1),
            512 << 20
        );
        assert_eq!(
            prefetch_limit(512 << 20, false, false, false, 2 * GIB),
            512 << 20
        );
        assert_eq!(prefetch_limit(0, true, true, false, 0), 0);
        assert_eq!(prefetch_limit(8 << 20, true, true, false, 0), 8 << 20);
        assert_eq!(prefetch_limit(512 << 20, true, false, false, 0), 64 << 20);
        assert_eq!(prefetch_limit(512 << 20, true, true, false, 0), 16 << 20);
        assert_eq!(prefetch_limit(192 << 20, false, false, false, 0), 192 << 20);
    }
}
