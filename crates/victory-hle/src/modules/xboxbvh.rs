//! The platform's acceleration-structure builder library, `XboxBvhBuilder.dll`: a class whose
//! methods take the D3D12 ray-tracing structures (a build's description, its inputs, prebuild
//! and postbuild information) and record the library's own compute programs into the title's
//! list. With `VICTORY_BVH_STUB=1` ([`stub`], off by default) the title's imports of its builds,
//! copies, rehydrations and validations are bound to functions here that do nothing
//! ([`Interpose`]); otherwise the imports are bound as before.
//!
//! Bound by the library's export names only. (From foxhound 467bbf6, readmet3xt-lab, pull
//! request 418 by wellisrite.)
// Title code calls these through its import table.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use victory_loader::{ImportResolver, Provenance, Resolution};
use victory_pe::ImportSymbol;

/// The library's file name.
pub const BUILDER_DLL: &str = "XboxBvhBuilder.dll";

/// The library's exports that make or change a structure (C++ member functions; the object is
/// the first argument): build, batched build, copy, prebuild information, and three
/// rehydrations.
const NAMES: [&str; 7] = [
    "?BuildRaytracingAccelerationStructure@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList4@@PEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC@@IPEBUD3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC@@@Z",
    "?BuildRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList6@@IPEBUD3D12XBOX_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_BATCHED_DESC2@@@Z",
    "?CopyRaytracingAccelerationStructure@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList4@@_K1W4D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE@@@Z",
    "?GetRaytracingAccelerationStructurePrebuildInfo@XboxBvhBuilder@@QEAAXPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS@@PEBUD3D12XBOX_XDXR_STREAM_DESC@@PEAUD3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO@@@Z",
    "?RehydrateRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAJPEAUID3D12GraphicsCommandList8@@IPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC@@PEB_K@Z",
    "?RehydrateRaytracingAccelerationStructureBatchedX@XboxBvhBuilder@@QEAAJPEAUID3D12GraphicsCommandList8@@IPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC@@@Z",
    "?RehydrateRaytracingAccelerationStructureX@XboxBvhBuilder@@QEAAJPEAUID3D12Device11@@PEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC@@@Z",
];

/// Whether the library's builds, copies, rehydrations and validations are skipped
/// (`VICTORY_BVH_STUB=1`; off by default until drives show it; `0` or unset: they run): only
/// while nothing uses what they make, so not with the title's structure builder's programs
/// (`VICTORY_BVH_BUILDER=1`). Read once, when the imports are bound.
///
/// Why (pull request 418 by wellisrite): with the builder's programs off, the work the library
/// records is dropped on the card anyway (a stage of the structure builder is not run,
/// `crate::pipeline`'s builder in victory-gpu), while the library still allocates upload memory
/// and descriptors on the CPU for it: a report showed "Failed to allocate upload buffer" at load
/// on Series X and a null write in heavy scenes on Series S, both gone with the calls skipped.
///
/// What may differ: a build asked for post-build information (compacted size) leaves it
/// unwritten, and a copy of a skipped build copies nothing. The first of each is logged once a
/// run, so a drive shows whether the title asks for them. The prebuild information stays the
/// library's (the title sizes its memory by it).
pub fn stub() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var_os("VICTORY_BVH_STUB").is_some_and(|v| v == "1");
        let builder = std::env::var_os("VICTORY_BVH_BUILDER").is_some_and(|v| v == "1");
        asked && !builder
    })
}

/// The exports skipped with [`stub`], by name: those of [`NAMES`] that make or change a structure
/// (not the prebuild information), and the two validations.
const STUBBED: [(&str, Stub); 8] = [
    (NAMES[0], Stub::Build),
    (NAMES[1], Stub::Batched),
    (NAMES[2], Stub::Copy),
    (NAMES[4], Stub::Rehydrate),
    (NAMES[5], Stub::Rehydrate),
    (NAMES[6], Stub::Rehydrate),
    (
        "?CpuValidateResultX@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList4@@PEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC@@@Z",
        Stub::Nothing,
    ),
    (
        "?ValidateRehydrateAccelerationStructureBuildDesc@XboxBvhBuilder@@QEAAJPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC@@@Z",
        Stub::Valid,
    ),
];

/// What a skipped export does instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stub {
    /// Nothing; a request for post-build information is noted ([`stub_build`]).
    Build,
    /// Nothing.
    Batched,
    /// Nothing; noted ([`stub_copy`]).
    Copy,
    /// `S_OK`.
    Rehydrate,
    /// Nothing.
    Nothing,
    /// `S_OK`.
    Valid,
}

/// Calls skipped since the start: builds (both kinds), copies, rehydrations, validations.
static SKIPPED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Our function for a skipped export, if `name` is one.
fn stub_for(name: &str) -> Option<usize> {
    let (_, kind) = STUBBED.iter().find(|(n, _)| *n == name)?;
    let ours = match kind {
        Stub::Build => stub_build as *const () as usize,
        Stub::Batched => stub_batched as *const () as usize,
        Stub::Copy => stub_copy as *const () as usize,
        Stub::Rehydrate => stub_rehydrate as *const () as usize,
        Stub::Nothing => stub_nothing as *const () as usize,
        Stub::Valid => stub_valid as *const () as usize,
    };
    tracing::info!(
        name,
        "acceleration-structure builder: skipped (VICTORY_BVH_STUB=1; its structures are not used)"
    );
    Some(ours)
}

/// The first call of a kind skipped is logged, then one in every 65,536, with the count.
fn skip(kind: usize) -> Option<u64> {
    let n = SKIPPED[kind].fetch_add(1, Relaxed) + 1;
    (n == 1 || n.is_multiple_of(65536)).then_some(n)
}

/// The first `n` 32-bit words at `at`, for a line (nothing if `at` is null).
fn words(at: *const c_void, n: usize) -> String {
    if at.is_null() {
        return String::from("null");
    }
    (0..n)
        // SAFETY: the title passed `at` as a description of at least `n` words.
        .map(|i| {
            format!("{:#x}", unsafe {
                (at as *const u32).add(i).read_unaligned()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

extern "system" fn stub_build(
    _this: *mut c_void,
    _list: *mut c_void,
    desc: *const c_void,
    posts: u32,
    post: *const c_void,
) {
    static ASKED: std::sync::Once = std::sync::Once::new();
    if posts > 0 {
        // `D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC`: where, and which.
        ASKED.call_once(|| {
            // The build description's first field: its destination.
            // SAFETY: the title passed `desc` as a build description.
            let dest = if desc.is_null() { 0 } else { unsafe { (desc as *const u64).read_unaligned() } };
            tracing::warn!(
                posts,
                dest = format_args!("{dest:#x}"),
                first = %words(post, 4),
                "acceleration-structure builder: a skipped build asked for post-build information, which is left unwritten (VICTORY_BVH_STUB; once a run)"
            );
        });
    }
    if let Some(n) = skip(0) {
        tracing::info!(
            n,
            "acceleration-structure builder: builds skipped (VICTORY_BVH_STUB)"
        );
    }
}

extern "system" fn stub_batched(
    _this: *mut c_void,
    _list: *mut c_void,
    _count: u32,
    _descs: *const c_void,
) {
    if let Some(n) = skip(0) {
        tracing::info!(
            n,
            "acceleration-structure builder: builds skipped (VICTORY_BVH_STUB)"
        );
    }
}

extern "system" fn stub_copy(
    _this: *mut c_void,
    _list: *mut c_void,
    dest: u64,
    source: u64,
    mode: u32,
) {
    static ASKED: std::sync::Once = std::sync::Once::new();
    ASKED.call_once(|| {
        tracing::warn!(
            dest = format_args!("{dest:#x}"),
            source = format_args!("{source:#x}"),
            mode,
            "acceleration-structure builder: a copy of a skipped build copies nothing (VICTORY_BVH_STUB; once a run)"
        );
    });
    if let Some(n) = skip(1) {
        tracing::info!(
            n,
            "acceleration-structure builder: copies skipped (VICTORY_BVH_STUB)"
        );
    }
}

extern "system" fn stub_rehydrate(
    _this: *mut c_void,
    _a: *mut c_void,
    _b: u64,
    _c: *const c_void,
    _d: *const c_void,
) -> i32 {
    if let Some(n) = skip(2) {
        tracing::info!(
            n,
            "acceleration-structure builder: rehydrations skipped (VICTORY_BVH_STUB)"
        );
    }
    0
}

extern "system" fn stub_nothing(_this: *mut c_void, _list: *mut c_void, _desc: *const c_void) {
    if let Some(n) = skip(3) {
        tracing::info!(
            n,
            "acceleration-structure builder: validations skipped (VICTORY_BVH_STUB)"
        );
    }
}

extern "system" fn stub_valid(_this: *mut c_void, _desc: *const c_void) -> i32 {
    if let Some(n) = skip(3) {
        tracing::info!(
            n,
            "acceleration-structure builder: validations skipped (VICTORY_BVH_STUB)"
        );
    }
    0
}

/// Binds the title's imports of [`BUILDER_DLL`]'s builds and their kin to the functions above
/// with [`stub`]; otherwise binds as `inner` does. Only imports `inner` found are bound to ours.
pub struct Interpose<'a> {
    pub inner: &'a dyn ImportResolver,
}

impl ImportResolver for Interpose<'_> {
    fn resolve(&self, dll: &str, symbol: &ImportSymbol) -> Resolution {
        let found = self.inner.resolve(dll, symbol);
        if !dll.eq_ignore_ascii_case(BUILDER_DLL) || !stub() {
            return found;
        }
        if let (Resolution::Found { .. }, ImportSymbol::Name { name, .. }) = (&found, symbol)
            && let Some(ours) = stub_for(name)
        {
            return Resolution::Found {
                address: ours,
                provenance: Provenance::Hle,
            };
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The skipped exports: every name once, the prebuild information not among them (the title
    /// sizes its memory by it), each with its kind.
    #[test]
    fn the_skipped_exports_are_the_builds_copies_rehydrations_and_validations() {
        let names: Vec<&str> = STUBBED.iter().map(|(n, _)| *n).collect();
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), names.len());
        assert!(
            !names.contains(&NAMES[3]),
            "the prebuild information stays the library's"
        );
        assert_eq!(
            STUBBED
                .iter()
                .filter(|(_, k)| *k == Stub::Rehydrate)
                .count(),
            3
        );
        assert!(
            STUBBED
                .iter()
                .any(|(n, k)| *n == NAMES[2] && *k == Stub::Copy)
        );
        assert!(STUBBED.iter().all(|(n, _)| n.contains("@XboxBvhBuilder@@")));
    }
}
