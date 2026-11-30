//! The console's one pool of memory, stood in for on the card: the console
//! has one memory that the CPU and the graphics processor share, and the plan
//! is one copy of the title's graphics-visible address space in the card's
//! memory, kept up to date page by page, where today every title buffer,
//! window and view has a host copy of its own (`crate::shadow`).
//! (Not "image": that word is the title's executable here, as in
//! `VICTORY_IMAGE_WATCH`.)
//!
//! The one pool is to be reserved buffers of [`ARENA`] bytes, one per GiB of
//! title address space, whose 64 KiB tiles (the console's page) get card
//! memory when a buffer use first names their page: a title address is then
//! `(address >> 30, address & (ARENA - 1))`, with no lookup and no second
//! copy of a byte.
//!
//! What there is of it:
//!
//! - [`census`] (`VICTORY_ONE_POOL_CENSUS=1`, diagnostics builds): what the
//!   title's buffer uses would ask of the one pool;
//! - [`probe`] (`VICTORY_ONE_POOL_PROBE=1`): what the card's driver makes of a
//!   reserved buffer that shaders write, and what a tile mapping costs;
//! - [`arena`]: the buffers themselves, the card memory their pages are given
//!   and the most of it there may be. With `VICTORY_ONE_POOL=1` each buffer
//!   has one copy of its GiB of title memory, and windows of title memory
//!   outside buffers and the title buffers that get a copy on the card are
//!   views of it. What the pool has no room for, and every title buffer that
//!   is small or off a page, has a copy of its own as before;
//! - [`need`] (`VICTORY_ONE_POOL_LAND_BY_NEED=1`): what shaders wrote comes
//!   back to title memory only where the title's CPU touches it;
//! - [`reads`] (`VICTORY_ONE_POOL_READS=1`, diagnostics builds): the count
//!   that says how often it does;
//! - constant buffers of tables read where they lie on the card
//!   (`VICTORY_ONE_POOL_CONSTANTS=1`, [`constants_copy`]), and memory found
//!   by address in the pool (`VICTORY_ONE_POOL_ADDRESSES=1`, `crate::memory`).
//!
//! The census and the probe change nothing in how the title runs.

pub(crate) mod arena;
pub(crate) mod census;
pub(crate) mod need;
pub(crate) mod probe;
pub(crate) mod reads;

/// With `VICTORY_ONE_POOL_CONSTANTS=1`: the host copy on the card that holds the constant
/// buffer of `size` bytes at `address`, if there is one: a title buffer's copy that is made
/// already, or, with the pool on, whatever the pool has of that memory (a window is made
/// for memory that is no buffer's). `None` for a copy in the PC's memory alone, which the
/// card would read over the bus, and for memory in place.
pub(crate) fn constants_copy(address: u64, size: u32) -> Option<std::sync::Arc<crate::shadow::Shadow>> {
    let len = u64::from(size);
    let found = crate::shadow::peek(address, len).or_else(|| arena::on().then(|| crate::shadow::find(address, len)).flatten())?;
    (found.carded() && !found.in_place()).then_some(found)
}

/// Constant buffers of tables read where they lie, and their bytes, since the last line.
static CONSTANTS: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// A table's constant buffer of `size` bytes was shown where it lies, with no copy.
pub(crate) fn constant_read(size: u32) {
    use std::sync::atomic::Ordering::Relaxed;
    CONSTANTS[0].fetch_add(1, Relaxed);
    CONSTANTS[1].fetch_add(u64::from(size), Relaxed);
}

/// For the frame-rate line.
pub(crate) fn constants_line(frames: f64) {
    use std::sync::atomic::Ordering::Relaxed;
    let [read, bytes] = [0, 1].map(|i| CONSTANTS[i].swap(0, Relaxed));
    if read > 0 {
        tracing::info!(
            "constant buffers of tables read where they lie on the card, with no copy (VICTORY_ONE_POOL_CONSTANTS=1): \
             {:.0} a frame, {:.2} MB",
            read as f64 / frames,
            bytes as f64 / 1e6 / frames
        );
    }
}

/// A page of the one pool: the console's page and the card's tile.
pub(crate) const PAGE: u64 = 64 << 10;

/// The bytes of one reserved buffer of the one pool. Not more: our compare
/// passes count a copy's bytes in 32 bits (`shadow::card_room_for`), and
/// shaders take byte offsets of 32 bits.
pub(crate) const ARENA: u64 = 1 << 30;

/// The title's addresses the card knows are below this (`xmem`'s range).
pub(crate) const SPACE: u64 = 1 << 40;

/// A device for a card test of this module: the software adapter, or the
/// card with `VICTORY_ONE_POOL_TEST_CARD=1` (the second answer). The debug
/// layer is switched on before the device is made, as the card test of
/// `tiles.rs` does: a call that is not well formed is then refused and named
/// by the runtime, not handed to the driver. None, with a line saying why,
/// where there is no device, or on the card without the layer.
#[cfg(test)]
pub(crate) fn test_device(what: &str) -> Option<(windows::Win32::Graphics::Direct3D12::ID3D12Device, bool)> {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Direct3D12::*;

    let card = std::env::var_os("VICTORY_ONE_POOL_TEST_CARD").is_some_and(|v| v == "1");
    let mut layer: Option<ID3D12Debug> = None;
    // SAFETY: plain queries before any device of the test's is made.
    let layered = unsafe {
        let layered = D3D12GetDebugInterface(&mut layer).is_ok() && layer.is_some();
        layer.iter().for_each(|l| l.EnableDebugLayer());
        layered
    };
    if card && !layered {
        eprintln!("{what}: not run on the card without the D3D12 debug layer (Windows optional feature \"Graphics Tools\")");
        return None;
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
        eprintln!("{what}: not run (no device)");
        return None;
    };
    Some((device, card))
}
