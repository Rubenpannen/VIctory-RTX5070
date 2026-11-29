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
//! So far only what says whether that can work on this card and for this
//! title, with nothing changed in how the title runs:
//!
//! - [`census`] (`VICTORY_ONE_POOL_CENSUS=1`, diagnostics builds): what the
//!   title's buffer uses would ask of the one pool;
//! - [`probe`] (`VICTORY_ONE_POOL_PROBE=1`): what the card's driver makes of a
//!   reserved buffer that shaders write, and what a tile mapping costs.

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
