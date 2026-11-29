//! What this PC's card makes of the one pool's buffers (`crate::one_pool`): a
//! reserved buffer of a GiB that shaders may write, card memory given to
//! its 64 KiB tiles as they are needed, and what giving it costs.
//!
//! Its first run on a driver belongs in a process that can lose its device:
//! the ignored test at the end of this file, on the software adapter and
//! then, with `VICTORY_ONE_POOL_TEST_CARD=1`, on the card with the debug
//! layer. `VICTORY_ONE_POOL_PROBE=1` runs it once, at the first sweep of a run, on
//! buffers, a heap and a queue of its own on the title's device, and logs
//! what it found ("one pool probe: ..."). Nothing of the title's is touched,
//! but the device is the one the title draws with: a driver that takes one
//! of these calls badly removes it, and the run ends. So it is asked for,
//! never on by itself, and to be run once per driver, not in a run that is
//! measured (it holds the submitting thread while it runs).
//!
//! What it tries, in this order, stopping at the first refusal:
//!
//! 1. what the device says: the tier of tiled resources, and the bits of
//!    address space a resource and the process may have;
//! 2. a reserved buffer of [`ARENA`] bytes with unordered access, and
//!    sixteen more (the one pool has one per GiB of title memory in use);
//! 3. a heap of buffers' memory, and its first tiles given to the buffer's
//!    first pages in one call;
//! 4. bytes copied into those pages, a compute shader that reads two words
//!    and stores a third through a root unordered-access view, and the
//!    bytes copied out: the buffer goes from the common state to a copy's
//!    and a shader's and back with no barrier of ours, as every host copy
//!    of a title buffer does today;
//! 5. a page that has no memory, read (tier 2 and up promise zeros);
//! 6. [`SCATTERED`] pages given a tile each, a call a page and then all in
//!    one call: the microseconds of the calls and of the queue taking them.
//!
//! Not tried here: the buffer as vertex and index data and behind views in
//! a table. Those need pipelines of the probe's own and belong to the card
//! test of the first buffer that is really made this way.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;

use super::{ARENA, PAGE};
use crate::inplace::{Rig, buffer_desc, hr};

/// Tiles of the probe's heap (64 MiB).
const HEAP_TILES: u32 = 1024;
/// Tiles given in the first call, to the buffer's first pages.
const FIRST: u32 = 16;
/// Pages given a tile each, twice: a call a page, and all in one call.
const SCATTERED: u32 = 256;

/// `VICTORY_ONE_POOL_PROBE=1`: the probe runs at the first sweep.
fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_ONE_POOL_PROBE").is_some_and(|v| v == "1"))
}

/// Called once a second by the thread that submits, before a submission
/// (`host::sweep`): the probe, once, if asked for.
pub(crate) fn tick() {
    if !wanted() {
        return;
    }
    static DONE: AtomicBool = AtomicBool::new(false);
    let Some(host) = crate::host::host() else {
        return;
    };
    if DONE.swap(true, Relaxed) {
        return;
    }
    let took = Instant::now();
    let found = probe(&host.device);
    for line in &found.lines {
        tracing::info!("one pool probe: {line}");
    }
    tracing::info!("one pool probe: took {:.0} ms", took.elapsed().as_secs_f64() * 1000.0);
}

/// What the probe found. The lines are the whole account.
#[derive(Default)]
pub(crate) struct Probe {
    pub(crate) lines: Vec<String>,
    /// A reserved buffer with unordered access was made and its pages
    /// given memory.
    pub(crate) made: bool,
    /// What was copied in came out, and with it what the shader stored.
    pub(crate) reads_and_writes: bool,
    /// A page given memory later, among others, holds what is copied in.
    pub(crate) scattered: bool,
}

/// Gives the pages of `arena` named by `pages` a tile of `heap` each, the
/// tiles from `tile` on, in one call of `queue`.
///
/// # Safety
/// `arena` is a live reserved buffer and `heap` a live heap of buffers'
/// memory on the queue's device; every page lies in the buffer and
/// `tile + pages.len()` tiles lie in the heap.
unsafe fn give(queue: &ID3D12CommandQueue, arena: &ID3D12Resource, heap: &ID3D12Heap, pages: &[u32], tile: u32) {
    let at: Vec<D3D12_TILED_RESOURCE_COORDINATE> =
        pages.iter().map(|&page| D3D12_TILED_RESOURCE_COORDINATE { X: page, Y: 0, Z: 0, Subresource: 0 }).collect();
    let sizes = vec![D3D12_TILE_REGION_SIZE { NumTiles: 1, ..Default::default() }; pages.len()];
    let flags = vec![D3D12_TILE_RANGE_FLAG_NONE; pages.len()];
    let starts: Vec<u32> = (0..pages.len() as u32).map(|i| tile + i).collect();
    let counts = vec![1u32; pages.len()];
    // SAFETY: the caller's buffer and heap; as many regions as ranges, a
    // tile each, in five arrays of that length that live through the call.
    unsafe {
        queue.UpdateTileMappings(
            arena,
            pages.len() as u32,
            Some(at.as_ptr()),
            Some(sizes.as_ptr()),
            heap,
            pages.len() as u32,
            Some(flags.as_ptr()),
            Some(starts.as_ptr()),
            Some(counts.as_ptr()),
            D3D12_TILE_MAPPING_FLAG_NONE,
        );
    }
}

fn reserve(device: &ID3D12Device) -> windows::core::Result<ID3D12Resource> {
    let desc = buffer_desc(ARENA, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation; a reserved resource takes no memory.
    unsafe { device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made)? };
    made.ok_or_else(windows::core::Error::empty)
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks_exact(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect()
}

/// Tries the one pool's buffers on `device`, with a queue of the probe's own.
pub(crate) fn probe(device: &ID3D12Device) -> Probe {
    let mut p = Probe::default();
    let us = |began: Instant| began.elapsed().as_secs_f64() * 1e6;

    // 1. What the device says.
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    let mut space = D3D12_FEATURE_DATA_GPU_VIRTUAL_ADDRESS_SUPPORT::default();
    // SAFETY: plain queries that fill our structures.
    unsafe {
        let _ = device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, (&raw mut options).cast(), size_of_val(&options) as u32);
        let _ = device.CheckFeatureSupport(D3D12_FEATURE_GPU_VIRTUAL_ADDRESS_SUPPORT, (&raw mut space).cast(), size_of_val(&space) as u32);
    }
    let tier = options.TiledResourcesTier.0;
    p.lines.push(format!(
        "the device: tiled resources tier {tier} (1: reserved buffers; 2: a page without memory reads zeros), heap tier {}, \
         {} bits of address space a resource, {} a process (the one pool: 30 bits a buffer)",
        options.ResourceHeapTier.0, space.MaxGPUVirtualAddressBitsPerResource, space.MaxGPUVirtualAddressBitsPerProcess
    ));
    if tier < 1 {
        p.lines.push("VERDICT: no reserved buffers on this device; the one pool cannot be made this way".to_owned());
        return p;
    }

    // 2. The buffers.
    let began = Instant::now();
    let arena = reserve(device);
    p.lines.push(format!("a reserved buffer of {} MiB that shaders may write: {} in {:.0} us", ARENA >> 20, hr(&arena), us(began)));
    let Ok(arena) = arena else {
        p.lines.push("VERDICT: the reserved buffer was refused".to_owned());
        return p;
    };
    let began = Instant::now();
    let more: Vec<_> = (0..16).map(|_| reserve(device)).collect();
    p.lines.push(format!(
        "sixteen more: {} made in {:.0} us each",
        more.iter().filter(|m| m.is_ok()).count(),
        us(began) / 16.0
    ));
    drop(more);

    // 3. A heap, and its first tiles given.
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: u64::from(HEAP_TILES) * PAGE,
        Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let mut heap: Option<ID3D12Heap> = None;
    let began = Instant::now();
    // SAFETY: plain creation.
    let made = unsafe { device.CreateHeap(&desc, &mut heap) };
    p.lines.push(format!("a heap of {} MiB of buffers' memory: {} in {:.0} us", desc.SizeInBytes >> 20, hr(&made), us(began)));
    let (Ok(()), Some(heap)) = (made, heap) else {
        p.lines.push("VERDICT: no heap for the buffer's pages".to_owned());
        return p;
    };
    let mut rig = match Rig::new(device) {
        Ok(rig) => rig,
        Err(e) => {
            p.lines.push(format!("no queue of its own: {e}"));
            return p;
        }
    };
    let first: Vec<u32> = (0..FIRST).collect();
    let began = Instant::now();
    // SAFETY: the buffer and heap above; `FIRST` pages and tiles from 0.
    unsafe { give(rig.queue(), &arena, &heap, &first, 0) };
    let call = us(began);
    let began = Instant::now();
    let taken = rig.run(|_| {});
    p.lines.push(format!(
        "its first {FIRST} pages given the heap's first tiles in one call: {call:.0} us, and the queue took it: {} after {:.0} us",
        hr(&taken),
        us(began)
    ));
    if taken.is_err() {
        p.lines.push("VERDICT: the first tile mapping failed".to_owned());
        return p;
    }
    p.made = true;

    // 4. Copied into, written by a shader, copied out of.
    // SAFETY: a live buffer.
    let gpu = unsafe { arena.GetGPUVirtualAddress() };
    let mut bytes = Vec::new();
    for word in [3u32, 4, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    let stored = rig.store(&arena, 0, &bytes);
    let shaded = stored.clone().and_then(|()| rig.shade(gpu));
    let got = shaded.clone().and_then(|()| rig.fetch(&arena, 0, bytes.len()));
    p.reads_and_writes = got.as_ref().is_ok_and(|got| words(got) == [3, 4, 7]);
    p.lines.push(format!(
        "the words 3, 4, 0 copied into its first page: {}; a shader's store of their sum through a root unordered-access view at {gpu:#x}: {}; \
         copied out: {} ({})",
        hr(&stored),
        hr(&shaded),
        hr(&got),
        match &got {
            Ok(got) => format!("{:?}, {}", words(got), if p.reads_and_writes { "as it should be" } else { "NOT 3, 4, 7" }),
            Err(_) => "nothing".to_owned(),
        }
    ));
    if got.is_err() {
        p.lines.push("VERDICT: a reserved buffer could not be copied into, written by a shader and copied out of".to_owned());
        return p;
    }

    // 5. A page without memory.
    if tier >= 2 {
        let got = rig.fetch(&arena, u64::from(FIRST + 84) * PAGE, 16);
        p.lines.push(format!(
            "a page without memory, copied out: {} ({})",
            hr(&got),
            match &got {
                Ok(got) if got.iter().all(|&b| b == 0) => "zeros".to_owned(),
                Ok(got) => format!("NOT zeros: {got:?}"),
                Err(_) => "nothing".to_owned(),
            }
        ));
        if got.is_err() {
            p.lines.push("VERDICT: reading a page without memory failed".to_owned());
            return p;
        }
    }

    // 6. Pages here and there, a call each, then as many in one call.
    let apart: Vec<u32> = (0..SCATTERED).map(|i| 1024 + i * 37).collect();
    let began = Instant::now();
    for (i, page) in apart.iter().enumerate() {
        // SAFETY: the buffer and heap above; the page lies below the
        // buffer's 16,384, the tile below the heap's `HEAP_TILES`.
        unsafe { give(rig.queue(), &arena, &heap, std::slice::from_ref(page), FIRST + i as u32) };
    }
    let calls = us(began);
    let began = Instant::now();
    let taken = rig.run(|_| {});
    p.lines.push(format!(
        "{SCATTERED} pages apart given a tile each, a call a page: {:.1} us a call, and the queue took them: {} after {:.0} us",
        calls / f64::from(SCATTERED),
        hr(&taken),
        us(began)
    ));
    let together: Vec<u32> = (0..SCATTERED).map(|i| 11_000 + i * 2).collect();
    let began = Instant::now();
    // SAFETY: as above; the tiles follow those of the calls before.
    unsafe { give(rig.queue(), &arena, &heap, &together, FIRST + SCATTERED) };
    let call = us(began);
    let began = Instant::now();
    let taken_together = rig.run(|_| {});
    p.lines.push(format!(
        "{SCATTERED} more in one call: {call:.0} us ({:.1} us a page), and the queue took it: {} after {:.0} us",
        call / f64::from(SCATTERED),
        hr(&taken_together),
        us(began)
    ));
    if taken.is_ok() && taken_together.is_ok() {
        // One page of each kind holds what is copied into it.
        let pattern: Vec<u8> = (0..64u8).map(|i| i.wrapping_mul(31).wrapping_add(7)).collect();
        let mut held = true;
        for page in [apart[5], together[200]] {
            let at = u64::from(page) * PAGE + 4096;
            let got = rig.store(&arena, at, &pattern).and_then(|()| rig.fetch(&arena, at, pattern.len()));
            held &= got.is_ok_and(|got| got == pattern);
        }
        p.scattered = held;
        p.lines.push(format!("a page of each kind holds what is copied into it: {held}"));
    }
    p.lines.push(format!(
        "VERDICT: a reserved buffer shaders write, with memory given page by page: made {}, copied and written through a root view {}, \
         pages given later hold their bytes {}",
        p.made, p.reads_and_writes, p.scattered
    ));
    p
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;

    use super::*;

    /// The probe on the software adapter, or on the card with
    /// `VICTORY_ONE_POOL_TEST_CARD=1`: it says what it found and, where the
    /// buffer could be made at all, what was copied in and what a shader
    /// stored came out.
    ///
    /// Run by name, alone, no game needed:
    /// `cargo test -p victory-gpu --lib --locked the_one_pool_probe -- --ignored --nocapture`
    #[test]
    #[ignore = "makes a device of its own; run by name"]
    fn the_one_pool_probe_says_what_reserved_buffers_do() {
        let card = std::env::var_os("VICTORY_ONE_POOL_TEST_CARD").is_some_and(|v| v == "1");
        // The debug layer, before the device is made (as the card test of
        // `tiles.rs`): a call that is not well formed is then refused and
        // named by the runtime, not handed to the driver. Not on the card
        // without it.
        let mut layer: Option<ID3D12Debug> = None;
        // SAFETY: plain queries before any device of the test's is made.
        let layered = unsafe {
            let layered = D3D12GetDebugInterface(&mut layer).is_ok() && layer.is_some();
            layer.iter().for_each(|l| l.EnableDebugLayer());
            layered
        };
        if card && !layered {
            eprintln!("the one pool probe: not run on the card without the D3D12 debug layer (Windows optional feature \"Graphics Tools\")");
            return;
        }
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain creation of a device of the test's own.
        let made = unsafe {
            if card {
                D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device)
            } else {
                match crate::host::warp_adapter() {
                    Ok(adapter) => D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device),
                    Err(e) => Err(e),
                }
            }
        };
        let (Ok(()), Some(device)) = (made, device) else {
            eprintln!("the one pool probe: not run (no device)");
            return;
        };
        let found = probe(&device);
        for line in &found.lines {
            eprintln!("one pool probe, {}: {line}", if card { "ON THE CARD" } else { "on the software adapter" });
        }
        assert!(found.lines.last().is_some_and(|l| l.starts_with("VERDICT")));
        if found.made {
            assert!(found.reads_and_writes, "what was copied in and stored did not come out");
            assert!(found.scattered, "a page given memory later did not hold its bytes");
        }
    }
}
