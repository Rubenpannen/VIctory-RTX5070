//! D3D12.X on host D3D12.
//!
//! D3D12.X records commands from code inlined into the title, which writes
//! packets into the command list while its put pointer is below a limit and
//! calls the list's method otherwise. Our lists keep the limits at zero, so
//! every command arrives here as a call, to be run on host D3D12. The
//! title's GPU addresses are CPU addresses (console memory is unified).
//!
//! [`device`] is the device object titles create, [`dxgi`] its adapter side,
//! [`resource`] heaps and resources, [`fence`] fences, [`queue`] command
//! queues, [`list`] command allocators and lists, [`descriptor`]
//! descriptor heaps, [`root`] root signatures, [`query`] query heaps,
//! [`signature`] command signatures, [`pipeline`] pipeline states,
//! [`frame`] frame pacing, [`object`] what all console graphics objects
//! share, [`console`] which console model the title sees. Planned:
//! `present` (swap chain).

#[cfg(windows)]
mod ahead;
#[cfg(windows)]
mod ambient;
#[cfg(windows)]
mod lightprobe;
#[cfg(windows)]
mod pooled;
#[cfg(windows)]
mod texlate;
#[cfg(all(windows, feature = "diagnostics"))]
mod texmiss;
// (Without the feature: the same names, doing nothing.)
#[cfg(all(windows, feature = "diagnostics"))]
mod book;
#[cfg(all(windows, feature = "diagnostics"))]
mod capture;
#[cfg(windows)]
mod cardmeter;
#[cfg(windows)]
mod compose;
pub mod console;
#[cfg(all(windows, feature = "diagnostics"))]
mod copystat;
#[cfg(windows)]
mod cores;
pub mod descriptor;
pub mod device;
#[cfg(windows)]
mod draw;
#[cfg(all(windows, feature = "diagnostics"))]
mod drawstats;
pub mod dxgi;
#[cfg(windows)]
mod external;
#[cfg(all(windows, feature = "diagnostics"))]
mod faultbook;
pub mod fence;
#[cfg(windows)]
pub(crate) mod fetchmem;
pub mod frame;
#[cfg(windows)]
mod heap_share;
#[cfg(windows)]
mod host;
mod hot;
#[cfg(windows)]
mod indirect;
#[cfg(windows)]
mod inplace;
#[cfg(windows)]
mod land;
#[cfg(windows)]
mod laps;
#[cfg(windows)]
mod launch;
pub mod list;
#[cfg(windows)]
mod loopcuts;
#[cfg(windows)]
mod memory;
pub mod object;
#[cfg(windows)]
mod picked;
pub mod pipeline;
#[cfg(windows)]
mod pool;
#[cfg(all(windows, feature = "diagnostics"))]
mod popwatch;
#[cfg(windows)]
pub mod port_descriptors;
#[cfg(windows)]
mod primitive;
pub mod query;
pub mod queue;
#[cfg(all(windows, feature = "diagnostics"))]
pub mod replay;
#[cfg(windows)]
mod residency;
pub mod resource;
pub mod root;
#[cfg(windows)]
mod safecopy;
#[cfg(windows)]
mod sampler;
#[cfg(windows)]
pub mod shader_cache;
#[cfg(windows)]
mod shadow;
pub mod signature;
#[cfg(windows)]
pub mod streamline;
mod switch;
#[cfg(all(windows, not(feature = "diagnostics")))]
#[path = "texmiss_off.rs"]
mod texmiss;
#[cfg(windows)]
mod texstore;
#[cfg(windows)]
mod tiles;
// Also in builds with the `ab` feature alone (A/B in a release build; from VIctory-NVIDIA 30576a42, Sadounet01).
#[cfg(all(windows, any(feature = "diagnostics", feature = "ab")))]
mod ab;
#[cfg(windows)]
mod tdr;
#[cfg(windows)]
mod texback;
#[cfg(windows)]
mod texture;
pub mod timeline;
#[cfg(windows)]
pub mod titlewrite;
#[cfg(windows)]
mod upload;
#[cfg(windows)]
mod watch;

#[cfg(windows)]
pub use host::on_failure;
/// Where the F1 settings menu saves (`host/menu.rs`); passed on by
/// `victory-hle` for the program.
#[cfg(windows)]
pub use host::set_settings_file;

/// The F1 settings menu is shown (`host/menu.rs`): the input module gives
/// the title no keyboard meanwhile. (From VIctory-NVIDIA 22c6be2,
/// trustno1-coder.)
#[cfg(windows)]
pub static SETTINGS_MENU_OPEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Reserves the address space for memory shaders read by address; call it
/// first thing, before the process's other allocations can fill [4 GiB, 2^37).
#[cfg(windows)]
pub use upload::reserve_space as reserve_upload_space;

/// What the frame is at (`copystat::phase`), for the sampling profiler.
#[cfg(all(windows, feature = "diagnostics"))]
pub fn frame_phase() -> u32 {
    copystat::phase()
}

/// How many milliseconds ago the last frame was presented (`None` before the
/// first), for the stack dumps on a stall (`VICTORY_STALL_STACKS`).
#[cfg(all(windows, feature = "diagnostics"))]
pub fn since_present_ms() -> Option<u64> {
    copystat::since_presented_ms()
}

/// Frames the title has begun (its frame waits that ended), for logs.
pub fn frames_begun() -> u64 {
    frame::current()
}

/// When the first frame of 500 draws or more was presented: the world, past
/// the menus and loading screens (the same test as `VICTORY_CAPTURE_WORLD`).
/// Scripted keys count from it with `VICTORY_KEYS_FROM=world`.
pub fn world_since() -> Option<std::time::Instant> {
    WORLD_SINCE.get().copied()
}

static WORLD_SINCE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// At a present: the draws run on the host so far.
#[cfg(windows)]
pub(crate) fn world_frame(drawn: u64) {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static LAST: AtomicU64 = AtomicU64::new(0);
    let before = LAST.swap(drawn, Relaxed);
    if WORLD_SINCE.get().is_none()
        && world_reached(before, drawn)
        && WORLD_SINCE.set(std::time::Instant::now()).is_ok()
    {
        tracing::info!(
            frames = frames_begun(),
            "the world: the first frame of 500 draws or more"
        );
    }
}

/// Whether a frame that ran the draws from `before` to `drawn` is one of the world's.
fn world_reached(before: u64, drawn: u64) -> bool {
    drawn.saturating_sub(before) >= 500
}

#[cfg(windows)]
pub use inplace::{
    title_memory_freeing, title_memory_section, title_memory_section_gone, title_memory_view,
};
#[cfg(windows)]
pub use shadow::{card_may_have_written, title_memory_write_combined};
#[cfg(windows)]
pub use watch::{
    kernel_writing, title_memory_allocated, title_memory_decommitted, title_memory_freed,
    title_memory_freeing_span, title_memory_notes_gathered, title_memory_protecting,
    title_memory_reading, title_memory_remapped, title_memory_remapping, title_memory_splitting,
    title_memory_unmapping, title_memory_written, writing as kernel_will_write,
};

#[cfg(test)]
mod world_tests {
    #[test]
    fn a_frame_of_500_draws_is_the_world() {
        assert!(!super::world_reached(0, 499));
        assert!(super::world_reached(0, 500));
        assert!(super::world_reached(10_000, 10_600));
        // A counter that went back (never expected) is not a world frame.
        assert!(!super::world_reached(10_000, 20));
    }
}

/// What of the lock file the translator's fingerprint takes (`build.rs`), here for its tests.
#[cfg(test)]
#[path = "../lockfile.rs"]
mod lockfile;

#[cfg(test)]
mod lockfile_tests {
    const LOCK: &str = r#"
[[package]]
name = "victory-shader"
version = "0.1.0"
dependencies = [
 "thiserror",
 "zlib-rs",
]

[[package]]
name = "thiserror"
version = "2.0.1"
checksum = "aa"
dependencies = [
 "thiserror-impl",
]

[[package]]
name = "thiserror-impl"
version = "2.0.1"
checksum = "bb"

[[package]]
name = "zlib-rs"
version = "0.4.0"
checksum = "cc"

[[package]]
name = "victory-core"
version = "0.1.0"
dependencies = [
 "anyhow",
]

[[package]]
name = "anyhow"
version = "1.0.0"
checksum = "dd"
"#;

    /// The translator's packages, however deep, and nothing else.
    #[test]
    fn only_the_translators_packages_count() {
        let got = super::lockfile::built_from(LOCK, "victory-shader");
        assert_eq!(
            got,
            "thiserror 2.0.1 aa\nthiserror-impl 2.0.1 bb\nvictory-shader 0.1.0 \nzlib-rs 0.4.0 cc"
        );
    }

    /// A dependency added to another crate, or another crate's dependency changed, leaves the
    /// translator's packages as they were; a change of one of them does not.
    #[test]
    fn another_crates_dependencies_do_not_count() {
        let before = super::lockfile::built_from(LOCK, "victory-shader");
        let added = LOCK
            .replace(" \"anyhow\",\n", " \"anyhow\",\n \"victory-shader\",\n")
            .replace("checksum = \"dd\"", "checksum = \"ee\"");
        assert_ne!(added, LOCK);
        assert_eq!(
            super::lockfile::built_from(&added, "victory-shader"),
            before
        );
        let changed = LOCK.replace("checksum = \"cc\"", "checksum = \"ff\"");
        assert_ne!(
            super::lockfile::built_from(&changed, "victory-shader"),
            before
        );
    }
}
