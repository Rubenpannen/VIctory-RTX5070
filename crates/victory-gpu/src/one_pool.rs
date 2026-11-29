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
//!   and the most of it there may be. With `VICTORY_ONE_POOL=1` the windows of
//!   title memory outside buffers take their card side from it; everything
//!   else is as it was. The census and the probe change nothing in how the
//!   title runs.

pub(crate) mod arena;
pub(crate) mod census;
pub(crate) mod probe;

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
