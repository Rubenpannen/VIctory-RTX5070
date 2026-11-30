//! The one pool's buffers (`crate::one_pool`): a reserved buffer of
//! [`ARENA`] bytes for each GiB of title address space that is asked for,
//! and the card memory their 64 KiB pages are given.
//!
//! A title address lies in the buffer `address / ARENA` at the byte
//! `address % ARENA`, whoever asks: two asks for the same title bytes get
//! the same bytes of the same buffer, where today each window and each view
//! off its elements has a copy of its own (13.6 GB of windows over 6.9 GB of
//! title memory in the run of 2026-11-29).
//!
//! - **A page has memory while somebody holds it.** [`Pool::hold`] gives a
//!   range of title memory its place in a buffer and counts a hold on each
//!   of its pages; a page nobody held gets a tile of a heap of the pool's
//!   (`UpdateTileMappings`, on the queue the caller names, so the mapping is
//!   ahead of every list sent to that queue afterwards). What it returns
//!   ([`Held`]) gives the holds back when it is dropped, and a page nobody
//!   holds any more gives its tile back.
//! - **So a [`Held`] must outlive every list that reads or writes its
//!   range**, as a host copy does today (the lists keep their copies until
//!   they are reset, after their submission has run): a tile given back may
//!   be another page's with the next hold.
//! - **There is a most.** The pool has at most the bytes it was made with,
//!   in heaps of [`HEAP_TILES`] tiles made as they are needed. A hold that
//!   needs more is refused whole (`None`), and the caller keeps what it has
//!   today. In the run of 2026-11-29 buffer uses named 1.7 GB of pages a
//!   second and the card had about 1 GB free beside its 1.2 GB of copies of
//!   title buffers, so the most is what decides what the pool can hold.
//! - A page newly given a tile holds what the tile's last page left. Whoever
//!   holds a range brings it up to date before anything reads it, as a new
//!   host copy is brought up to date today.
//!
//! shortcut: a page that gave its tile back keeps its mapping until it is
//! held again (it is mapped anew then). Meanwhile two pages of the buffers
//! show one tile, and one of them is held by nobody: nothing reads it.
//! shortcut: heaps and buffers are never given back to the card. A pool that
//! was full once keeps its bytes.
//!
//! **Who is in it** (`VICTORY_ONE_POOL=1`). Each buffer of the run's pool
//! has one copy of its GiB of title memory (`Shadow::arena`), with one CPU's
//! side (address space for the GiB, memory under the pages held), one note
//! per page of what went up, one list of the ranges shaders are writing and
//! one set of hashes of what is on the card. A window of title memory
//! outside buffers (`shadow::loose`, [`window`]), and a title buffer of the
//! size that gets a copy on the card and begins on a page ([`buffer`]), is a
//! view of that copy: it has its bounds and its place, and what is asked of
//! it it asks of the copy. So:
//!
//! - title memory lies on the card once and in the PC's memory once,
//!   whatever buffers and windows the title lays over it;
//! - what the title wrote of a page goes up once, and what shaders wrote of
//!   it is found and brought back once, with the dwords the title changed
//!   beside them put in as for any copy on the card;
//! - a title buffer needs no buffer made for it on the card or in the PC's
//!   memory: its pages get tiles.
//!
//! What the pool has no room for (`VICTORY_ONE_POOL_MB`, and never past the
//! share of the card's budget such a copy may take) goes on as it does
//! without the switch, in a copy of its own; so do the windows the card has
//! no room to spare for ([`keeps_room`]), title buffers that do not
//! begin on a page or are too small for a copy on the card, and views off
//! their elements. With `VICTORY_ONE_POOL_ADDRESSES=1` memory found by
//! address has its pages here too ([`page`]).
//!
//! The copies send out of their CPU's side into a submission's own memory
//! (`VICTORY_SEND_OWN`, on by default; `crate::host::sends_title`): they
//! have no buffer the card could copy from. Without that there is no pool.
//!
//! How it came to this: the pool was built in steps that were values of the
//! switch. At the first a window was a copy of its own whose card side lay
//! in the pool's buffer (played 2026-11-29: card memory saved and no work,
//! 56 MB copied and 28.5 MB sent a frame against 35 and 12.6 without the
//! pool, since every window still filled and sent its own bytes); at the
//! second it had title memory for its CPU's side, and the windows over a
//! page shared one note of what went up. Neither could take a title buffer
//! in beside the windows without one copy's sends going over what another's
//! shaders wrote, which is why the buffer became the copy. Both are gone
//! from the code; `2` and `3` are read as `1`.
//!
//! Pages of a title buffer that is released go back to the pool, some
//! frames later (`LAG`): a submission in the air may still read or write
//! them, and its results are fetched from where they lay.
//!
//! shortcut: the last page of each GiB is in no copy (a copy on the card is
//! shorter than a GiB, `shadow::card_room_for`), so a range that touches it
//! is not held.
//! shortcut: the CPU's side keeps the memory of every page that was ever
//! held.
//!
//! shortcut: a window in the pool is never let go (`shadow::let_go_idle`
//! tells an idle window by what holds its buffer, and here that buffer is
//! every window's), so the pool fills once and what comes later is turned
//! down. Its CPU's side stays too.
//! shortcut: a window's pages are given their tiles from the thread that
//! records the list which first names it, on the queue the lists are sent
//! to by another thread. The call is ahead of that list's submission; it is
//! taken that the queue takes both at once.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::*;

use super::{ARENA, PAGE, SPACE};
use crate::shadow::Shadow;

/// Tiles of one heap of the pool (64 MiB).
pub(crate) const HEAP_TILES: u32 = 1024;
/// Pages of one buffer.
const ARENA_PAGES: u64 = ARENA / PAGE;

/// A page that is held: by how many, and its tile (heaps' tiles numbered
/// through, [`HEAP_TILES`] a heap).
#[derive(Debug, PartialEq)]
struct Page {
    holds: u32,
    tile: u32,
}

/// Which page has which tile, without the card: pages of title address
/// space by their number (`address / PAGE`), the tiles no page has, the
/// tiles there are and the most there may be.
#[derive(Default)]
struct Book {
    pages: HashMap<u64, Page>,
    free: Vec<u32>,
    tiles: u32,
    most: u32,
}

impl Book {
    /// A book of at most `most` tiles, in whole heaps.
    fn new(most: u32) -> Book {
        Book { most: most / HEAP_TILES * HEAP_TILES, ..Book::default() }
    }

    /// The pages of `first..=last` that have no tile.
    fn missing(&self, first: u64, last: u64) -> usize {
        (first..=last).filter(|page| !self.pages.contains_key(page)).count()
    }

    /// Whether another heap is within the most.
    fn may_grow(&self) -> bool {
        self.tiles + HEAP_TILES <= self.most
    }

    /// Another heap was made: its tiles are free, the lowest taken first.
    fn grown(&mut self) {
        self.free.extend((self.tiles..self.tiles + HEAP_TILES).rev());
        self.tiles += HEAP_TILES;
    }

    /// Counts a hold on every page of `first..=last` and gives those
    /// without a tile one: the pages newly given, each with its tile, in
    /// the pages' order. `None`, and nothing counted, if there are fewer
    /// free tiles than pages without one.
    fn take(&mut self, first: u64, last: u64) -> Option<Vec<(u64, u32)>> {
        if self.missing(first, last) > self.free.len() {
            return None;
        }
        let mut fresh = Vec::new();
        for page in first..=last {
            match self.pages.get_mut(&page) {
                Some(held) => held.holds += 1,
                None => {
                    let tile = self.free.pop()?;
                    self.pages.insert(page, Page { holds: 1, tile });
                    fresh.push((page, tile));
                }
            }
        }
        Some(fresh)
    }

    /// Gives back a hold on every page of `first..=last` ([`Book::take`]'s);
    /// the tiles of the pages nobody holds any more are free. How many.
    fn release(&mut self, first: u64, last: u64) -> usize {
        let before = self.free.len();
        for page in first..=last {
            let Some(held) = self.pages.get_mut(&page) else {
                continue;
            };
            held.holds = held.holds.saturating_sub(1);
            if held.holds == 0 {
                let tile = held.tile;
                self.pages.remove(&page);
                self.free.push(tile);
            }
        }
        self.free.len() - before
    }
}

/// The pages newly given a tile, by heap: for each heap that gives any, the
/// pages' places in their buffer (which is one: a hold lies in one) with
/// their tiles' places in the heap.
fn by_heap(fresh: &[(u64, u32)]) -> Vec<(usize, Vec<(u32, u32)>)> {
    let mut heaps: Vec<(usize, Vec<(u32, u32)>)> = Vec::new();
    for &(page, tile) in fresh {
        let (heap, pair) = ((tile / HEAP_TILES) as usize, ((page % ARENA_PAGES) as u32, tile % HEAP_TILES));
        match heaps.iter_mut().find(|(h, _)| *h == heap) {
            Some((_, pairs)) => pairs.push(pair),
            None => heaps.push((heap, vec![pair])),
        }
    }
    heaps
}

/// The first and last page of `[start, start + len)` if the range lies in
/// the title's address space and in one buffer.
fn pages_of(start: u64, len: u64) -> Option<(u64, u64)> {
    let end = start.checked_add(len.max(1))?;
    let (first, last) = (start / PAGE, (end - 1) / PAGE);
    (end <= SPACE && first / ARENA_PAGES == last / ARENA_PAGES).then_some((first, last))
}

/// Gives each page of `pairs` (its place in `arena`, a tile's place in
/// `heap`) that tile, in one call of `queue`.
///
/// # Safety
/// `arena` is a live reserved buffer and `heap` a live heap of buffers'
/// memory on the queue's device; every page lies in the buffer and every
/// tile in the heap.
unsafe fn map(queue: &ID3D12CommandQueue, arena: &ID3D12Resource, heap: &ID3D12Heap, pairs: &[(u32, u32)]) {
    let at: Vec<D3D12_TILED_RESOURCE_COORDINATE> =
        pairs.iter().map(|&(page, _)| D3D12_TILED_RESOURCE_COORDINATE { X: page, Y: 0, Z: 0, Subresource: 0 }).collect();
    let sizes = vec![D3D12_TILE_REGION_SIZE { NumTiles: 1, ..Default::default() }; pairs.len()];
    let flags = vec![D3D12_TILE_RANGE_FLAG_NONE; pairs.len()];
    let starts: Vec<u32> = pairs.iter().map(|&(_, tile)| tile).collect();
    let counts = vec![1u32; pairs.len()];
    // SAFETY: the caller's buffer and heap; as many regions as ranges, a
    // tile each, in five arrays of that length that live through the call.
    unsafe {
        queue.UpdateTileMappings(
            arena,
            pairs.len() as u32,
            Some(at.as_ptr()),
            Some(sizes.as_ptr()),
            heap,
            pairs.len() as u32,
            Some(flags.as_ptr()),
            Some(starts.as_ptr()),
            Some(counts.as_ptr()),
            D3D12_TILE_MAPPING_FLAG_NONE,
        );
    }
}

fn heap(device: &ID3D12Device) -> windows::core::Result<ID3D12Heap> {
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: u64::from(HEAP_TILES) * PAGE,
        Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let mut made: Option<ID3D12Heap> = None;
    // SAFETY: plain creation.
    unsafe { device.CreateHeap(&desc, &mut made)? };
    made.ok_or_else(windows::core::Error::empty)
}

/// What the pool has on the card.
struct Inner {
    book: Book,
    /// The buffers made, by the GiB of title address space they are, each
    /// with its host GPU address and, with [`Pool::copies`], the copy of its
    /// title memory.
    arenas: HashMap<u64, (ID3D12Resource, u64, Option<Arc<Shadow>>)>,
    heaps: Vec<ID3D12Heap>,
    /// Ranges of pages given back and not yet let go ([`Pool::lag`]): first
    /// and last page, and the frame they were given back in.
    limbo: Vec<(u64, u64, u64)>,
}

// SAFETY: buffers and heaps of the device, named only in queue and device
// calls, which any thread may make (as `tiles::Heap`); the rest is plain
// numbers, all of it behind the pool's lock.
unsafe impl Send for Inner {}

/// The pool: its buffers, its heaps, and which page has which tile.
pub(crate) struct Pool {
    inner: Mutex<Inner>,
    /// The card gave no buffer or no heap once: nothing more is asked of it.
    dead: std::sync::atomic::AtomicBool,
    /// Whether each buffer has a copy of its title memory that what is held
    /// is a view of ([`Held::whole`]): the run's pool does, a test's need not.
    copies: bool,
    /// Frames a range given back keeps its pages (0: none): submissions in
    /// the air may still read and write them.
    lag: u64,
    /// Since the start: holds given, holds refused for want of room, holds
    /// refused because a buffer or a heap could not be made or the range
    /// lies in no one buffer, calls that gave pages their tiles, and their
    /// microseconds.
    counted: [AtomicU64; 5],
}

/// A range of title memory in the pool, held until this is dropped.
pub(crate) struct Held {
    pool: Arc<Pool>,
    first: u64,
    last: u64,
    /// The buffer the range lies in.
    pub(crate) buffer: ID3D12Resource,
    /// Where in the buffer the range's first byte lies.
    pub(crate) bias: u64,
    /// The host GPU address of the range's first byte.
    pub(crate) gpu: u64,
    /// With [`Pool::copies`]: the pool's copy of the GiB of title memory the
    /// range lies in, which what holds the range is a view of.
    pub(crate) whole: Option<Arc<Shadow>>,
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut inner = self.pool.inner.lock().unwrap_or_else(|e| e.into_inner());
        if self.pool.lag == 0 {
            inner.book.release(self.first, self.last);
        } else {
            inner.limbo.push((self.first, self.last, crate::frame::current()));
        }
    }
}

/// What a pool holds now, and what it did since the start ([`Pool::stats`]).
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Stats {
    /// Pages with a tile, tiles there are, and the most there may be.
    pub(crate) held: u64,
    pub(crate) tiles: u64,
    pub(crate) most: u64,
    /// Buffers made.
    pub(crate) arenas: u64,
    pub(crate) given: u64,
    pub(crate) refused_for_room: u64,
    pub(crate) refused_otherwise: u64,
    pub(crate) mappings: u64,
    pub(crate) mapping_us: u64,
}

impl Pool {
    /// A pool of at most `most` bytes of the card, in whole heaps of
    /// [`HEAP_TILES`] tiles; nothing is made until something is held.
    #[cfg(test)]
    pub(crate) fn new(most: u64) -> Arc<Pool> {
        Pool::made(most, false, 0)
    }

    /// [`Pool::new`]; with `copies` each buffer has a copy of its title
    /// memory ([`Held::whole`]), and a range given back keeps its pages for
    /// `lag` frames.
    pub(crate) fn made(most: u64, copies: bool, lag: u64) -> Arc<Pool> {
        let book = Book::new(u32::try_from(most / PAGE).unwrap_or(u32::MAX));
        Arc::new(Pool {
            inner: Mutex::new(Inner { book, arenas: HashMap::new(), heaps: Vec::new(), limbo: Vec::new() }),
            dead: Default::default(),
            copies,
            lag,
            counted: [const { AtomicU64::new(0) }; 5],
        })
    }

    /// Lets go of the ranges given back `lag` frames ago or more.
    fn settle(&self, inner: &mut Inner) {
        if inner.limbo.is_empty() {
            return;
        }
        let now = crate::frame::current();
        let mut i = 0;
        while i < inner.limbo.len() {
            if inner.limbo[i].2 + self.lag <= now {
                let (first, last, _) = inner.limbo.swap_remove(i);
                inner.book.release(first, last);
            } else {
                i += 1;
            }
        }
    }

    /// Holds `[start, start + len)` of title memory: its place in a buffer
    /// of the pool, with memory under every page of it from the next list
    /// sent to `queue` on. `None` if the range lies in no one buffer, the
    /// pool is full, `room` (asked with a heap's bytes before one is made)
    /// says the card has none, or the card gives no buffer or heap; nothing
    /// is held then.
    ///
    /// `queue` must be the one the lists that use the range are sent to,
    /// and the pool's buffers and heaps are `device`'s: one device and one
    /// queue for a pool.
    pub(crate) fn hold(
        self: &Arc<Self>,
        device: &ID3D12Device,
        queue: &ID3D12CommandQueue,
        start: u64,
        len: u64,
        room: &dyn Fn(u64) -> bool,
    ) -> Option<Held> {
        if self.dead.load(Relaxed) {
            return None;
        }
        let Some((first, last)) = pages_of(start, len) else {
            self.counted[2].fetch_add(1, Relaxed);
            return None;
        };
        // (The copy of a GiB ends a page short of it.)
        if self.copies && last % ARENA_PAGES == ARENA_PAGES - 1 {
            self.counted[2].fetch_add(1, Relaxed);
            return None;
        }
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        self.settle(&mut inner);
        // The buffer first: nothing is taken if there is none.
        let arena = first / ARENA_PAGES;
        let (buffer, base, whole) = match inner.arenas.get(&arena) {
            Some(made) => made.clone(),
            None => {
                let buffer = match super::probe::reserve(device) {
                    Ok(buffer) => buffer,
                    Err(e) => {
                        tracing::warn!(error = %e, "the one pool: no reserved buffer on this device; nothing more is put in the pool");
                        self.dead.store(true, Relaxed);
                        self.counted[2].fetch_add(1, Relaxed);
                        return None;
                    }
                };
                crate::host::name(&buffer, || format!("the one pool: title memory {:#x}+{ARENA:#x}", arena * ARENA));
                // SAFETY: a live buffer.
                let gpu = unsafe { buffer.GetGPUVirtualAddress() };
                let whole = if self.copies {
                    let Some(whole) = Shadow::arena(buffer.clone(), gpu, arena * ARENA, ARENA - PAGE) else {
                        tracing::warn!("the one pool: no address space for a copy's CPU side; nothing more is put in the pool");
                        self.dead.store(true, Relaxed);
                        self.counted[2].fetch_add(1, Relaxed);
                        return None;
                    };
                    Some(whole)
                } else {
                    None
                };
                let made = (buffer, gpu, whole);
                inner.arenas.insert(arena, made.clone());
                made
            }
        };
        // The copy's CPU side under the range, before anything is counted.
        if let Some(whole) = &whole
            && !whole.arena_commit((first % ARENA_PAGES) * PAGE, (last - first + 1) * PAGE)
        {
            self.counted[1].fetch_add(1, Relaxed);
            return None;
        }
        while inner.book.missing(first, last) > inner.book.free.len() {
            if !inner.book.may_grow() || !room(u64::from(HEAP_TILES) * PAGE) {
                self.counted[1].fetch_add(1, Relaxed);
                return None;
            }
            let heap = match heap(device) {
                Ok(heap) => heap,
                Err(e) => {
                    tracing::warn!(error = %e, "the one pool: no heap for its pages; nothing more is put in the pool");
                    self.dead.store(true, Relaxed);
                    self.counted[2].fetch_add(1, Relaxed);
                    return None;
                }
            };
            inner.heaps.push(heap);
            inner.book.grown();
        }
        let fresh = inner.book.take(first, last)?;
        if !fresh.is_empty() {
            let began = std::time::Instant::now();
            for (heap, pairs) in by_heap(&fresh) {
                // SAFETY: the pool's own buffer and heap; the pages lie in
                // the buffer (`pages_of`) and the tiles in the heap
                // (`by_heap` cuts them by `HEAP_TILES`).
                unsafe { map(queue, &buffer, &inner.heaps[heap], &pairs) };
                self.counted[3].fetch_add(1, Relaxed);
            }
            self.counted[4].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
        }
        self.counted[0].fetch_add(1, Relaxed);
        drop(inner);
        // A page that got a tile now: the tile holds what its last page left
        // there, whatever the copy's notes say went up (`Shadow::page_mapped`).
        if let Some(whole) = &whole {
            for &(page, _) in &fresh {
                whole.page_mapped((page % ARENA_PAGES) * PAGE);
            }
        }
        let bias = start % ARENA;
        Some(Held { pool: self.clone(), first, last, buffer, bias, gpu: base + bias, whole })
    }

    pub(crate) fn stats(&self) -> Stats {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let [given, refused_for_room, refused_otherwise, mappings, mapping_us] = [0, 1, 2, 3, 4].map(|i| self.counted[i].load(Relaxed));
        Stats {
            held: inner.book.pages.len() as u64,
            tiles: u64::from(inner.book.tiles),
            most: u64::from(inner.book.most),
            arenas: inner.arenas.len() as u64,
            given,
            refused_for_room,
            refused_otherwise,
            mappings,
            mapping_us,
        }
    }
}

/// `VICTORY_ONE_POOL=1` (off by default, and `scripts\play.ps1` does not
/// set it): title memory takes its card side from the run's pool.
/// Each buffer of the pool has one copy of its GiB of title memory, and
/// windows and the title buffers that get a copy on the card are views of it
/// (the module's notes). `2` and `3`, the numbers of the steps the pool was
/// built in, are read as `1`; unset, `0` or anything else: off, and every
/// title buffer and window has a copy of its own as before.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| matches!(std::env::var("VICTORY_ONE_POOL").as_deref().map(str::trim), Ok("1" | "2" | "3")))
}

/// Frames a title buffer's pages stay with it after it is released: the
/// submissions in the air when it went have run and landed by then (64 lists
/// and two presents may be in the line).
const LAG: u64 = 64;

/// The most bytes of the card the run's pool may take
/// (`VICTORY_ONE_POOL_MB`; 3072 by default: the copies of title buffers on
/// the card, 2048 MB at most on a 12 GB card, and about what windows on the
/// card got there by `VICTORY_CARD_WINDOWS_MB=auto`, whose windows the pool's
/// stand in for).
fn most() -> u64 {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| std::env::var("VICTORY_ONE_POOL_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(3072) << 20)
}

/// The run's pool, once something asked for it.
static POOL: std::sync::OnceLock<Arc<Pool>> = std::sync::OnceLock::new();

/// Windows in the pool that shaders were declared to write, and the bytes
/// declared, since the last line ([`window_written`]).
static WRITTEN: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Windows left out of the pool by [`keeps_room`]'s rule, since the start.
static KEPT_OUT: AtomicU64 = AtomicU64::new(0);

/// `VICTORY_ONE_POOL_KEEP_ROOM=1` (off by default, at the owner's word of
/// 2026-11-30: the rule has not been played) has [`window`] ask a rule
/// first: a window takes room in the pool only while the card
/// would still be under eight tenths of its budget with the window's bytes
/// and with what the texture queue leaves free for render targets and for
/// card copies of title buffers that are not made yet
/// (`resource::targets_room_kept`, `shadow::card_room_kept`). Off, unset
/// or `0`: a window takes any page the pool has, and the pool makes heaps
/// for windows up to eight tenths of the budget by what is in use alone,
/// as in the runs below.
///
/// A window in the pool is card memory nothing had before the pool (its copy
/// lay in the PC's memory), and windows come in one burst with the world's
/// first frame, with its render targets and ahead of most of its textures.
/// In the two runs of 2026-11-30 with the pool it grew by 1.4 and 1.7 GB in
/// those seconds, of which the title's buffers were 0.6 and 0.8 GB at most
/// (card in use 5.3 and 6.2 GB, 3.5 GB more kept for targets and buffer
/// copies), the texture queue was then refused room in 8 of 31 and 16
/// of 34 looks against 2 of 34 without the pool, 1,102 and 2,295 of its
/// passes made no texture against 175, and surfaces stayed black. Frame
/// times were the same with and without. A title buffer in the pool stands
/// where its copy on the card stood, so buffers are not asked this.
///
/// On a card of 12 GB the rule leaves nearly every window of the world out
/// (they keep their copies in the PC's memory, as without the pool): what
/// the pool holds there is the title's buffers.
fn keeps_room() -> bool {
    crate::switch::on("VICTORY_ONE_POOL_KEEP_ROOM")
}

/// [`keeps_room`]'s rule: whether a window of `bytes` leaves the card under
/// eight tenths of `budget` with `used` in use and `kept` left free for
/// render targets and buffer copies to come.
fn spare_for_window(budget: u64, used: u64, kept: u64, bytes: u64) -> bool {
    used.saturating_add(kept).saturating_add(bytes) <= budget / 100 * 80
}

/// With [`on`]: the window `[start, start + len)` of title memory in the
/// run's pool, on the host's device and the queue its lists are sent to, as
/// a view of the pool's copy of its GiB ([`Held::whole`]). `None` without
/// the switch, without a host that has what copies on the card take, where
/// the card has no room to spare for it ([`keeps_room`]), or when the pool
/// turns it down ([`Pool::hold`]); a heap is made only while eight tenths of
/// the card's budget are not taken, as for a window on the card
/// (`shadow::window_room_for`).
pub(crate) fn window(start: u64, len: u64) -> Option<Held> {
    take(start, len, 80, true)
}

/// With [`on`]: the title buffer `[start, start + len)` in the run's pool,
/// as a view of the pool's copy of its GiB ([`Held::whole`]). `None` where
/// [`window`] gives none, but for the room windows leave; a heap is made
/// only while `hundredths` of the card's budget are not taken (what a title
/// buffer's copy on the card may take, `shadow::card_room_for`).
pub(crate) fn buffer(start: u64, len: u64, hundredths: u64) -> Option<Held> {
    take(start, len, hundredths, false)
}

/// `VICTORY_ONE_POOL_ADDRESSES=1` (off by default, `0` or unset; needs
/// `VICTORY_ONE_POOL=1`):
/// title memory that translated shaders find by raw address (`crate::memory`:
/// the ray-tracing structure builder and the programs that walk its
/// structures, so only with `VICTORY_BVH_BUILDER=1`) has its pages outside
/// title buffers in the pool, each at its own place in the pool's copy of its
/// GiB, where it had pages in arenas of 64 MiB with copies of their own. The
/// bytes a window shows are then the bytes found by address. Every copy of a
/// GiB that has such a page sends up only the dwords the title changed, for
/// all its views (`Shadow::keep_stores`). A page the pool has no room for, or
/// one shaders are declared to write through a view, is in an arena as before.
pub(crate) fn addresses() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| on() && crate::switch::on("VICTORY_ONE_POOL_ADDRESSES"))
}

/// With [`addresses`]: the 64 KiB page of title memory at `start` in the
/// run's pool, for `crate::memory`, with the pool's copy of its GiB
/// ([`Held::whole`]). `None` without the switch and where [`buffer`] gives
/// none.
pub(crate) fn page(start: u64) -> Option<Held> {
    if !addresses() {
        return None;
    }
    take(start, PAGE, 80, false)
}

/// The pool's copy of the GiB of title memory `address` lies in, if the pool
/// has made that GiB's buffer (and has copies).
pub(crate) fn copy_of(address: u64) -> Option<Arc<Shadow>> {
    let inner = POOL.get()?.inner.lock().unwrap_or_else(|e| e.into_inner());
    inner.arenas.get(&(address / ARENA)).and_then(|made| made.2.clone())
}

/// [`window`], [`buffer`] and [`page`]: the range in the run's pool, which
/// is made at the first ask that finds what its copies need. A `window` is
/// asked [`keeps_room`]'s rule first, by its own bytes and before the pool
/// is touched: the pool asks about room only when it makes a heap, and a
/// window would take the pages a buffer's heap has left, and the memory of
/// the copy's CPU side under them, without being asked.
fn take(start: u64, len: u64, hundredths: u64, window: bool) -> Option<Held> {
    if !on() {
        return None;
    }
    let host = crate::host::host()?;
    if !host.card_ready() {
        return None;
    }
    if window
        && keeps_room()
        && let Some([budget, used, ..]) = host.video_memory()
        && !spare_for_window(budget, used, crate::shadow::card_room_kept() + crate::resource::targets_room_kept(), len)
    {
        KEPT_OUT.fetch_add(1, Relaxed);
        return None;
    }
    let pool = match POOL.get() {
        Some(pool) => pool,
        None => {
            // A copy for each buffer, whose sends are taken out of its
            // CPU's side into a submission's own memory
            // (`crate::host::sends_title`): it has no buffer the card could
            // copy from. Until that can be, nothing is put in the pool.
            if !crate::host::sends_title() {
                static ONCE: std::sync::Once = std::sync::Once::new();
                ONCE.call_once(|| {
                    tracing::warn!(
                        "the one pool: VICTORY_ONE_POOL needs VICTORY_SEND_OWN and its pass; until they are there title memory \
                         has copies of its own as without the switch"
                    );
                });
                return None;
            }
            POOL.get_or_init(|| {
                tracing::info!(
                    most_mb = most() >> 20,
                    "the one pool: title memory takes its card side from it (VICTORY_ONE_POOL=1): one copy for each GiB, \
                     windows and title buffers views of it"
                );
                Pool::made(most(), true, LAG)
            })
        }
    };
    let room = |bytes: u64| host.video_memory().is_none_or(|[budget, used, ..]| used + bytes <= budget / 100 * hundredths);
    pool.hold(&host.device, host.queue(), start, len, &room).filter(|held| held.whole.is_some())
}

/// Shaders are declared to write `len` bytes of a window in the pool
/// (`Shadow::gpu_writes` says what that risks).
pub(crate) fn window_written(len: u64) {
    WRITTEN[0].fetch_add(1, Relaxed);
    WRITTEN[1].fetch_add(len, Relaxed);
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    let Some(pool) = POOL.get() else {
        return;
    };
    let s = pool.stats();
    let [written, written_bytes] = [0, 1].map(|i| WRITTEN[i].swap(0, Relaxed));
    let mb = |pages: u64| (pages * PAGE) >> 20;
    tracing::info!(
        "the one pool (VICTORY_ONE_POOL=1): {} MB of pages held in {} GiB buffers, {} MB of heaps made of at most {} MB \
         (VICTORY_ONE_POOL_MB); since the start {} windows taken, {} turned down for want of room and {} otherwise, \
         {} windows left out for the room the card keeps (VICTORY_ONE_POOL_KEEP_ROOM=1; unset: not asked), \
         {} calls gave pages their memory in {} us; shaders were declared to write windows in it {:.1} times a frame ({:.2} MB)",
        mb(s.held),
        s.arenas,
        mb(s.tiles),
        mb(s.most),
        s.given,
        s.refused_for_room,
        s.refused_otherwise,
        KEPT_OUT.load(Relaxed),
        s.mappings,
        s.mapping_us,
        written as f64 / frames,
        written_bytes as f64 / 1e6 / frames,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inplace::Rig;

    /// A window is left out while the card's use, with what is kept for
    /// render targets and buffer copies, would pass eight tenths of the
    /// budget with it (`VICTORY_ONE_POOL_KEEP_ROOM`).
    #[test]
    fn a_window_leaves_the_room_the_card_keeps() {
        const MB: u64 = 1 << 20;
        let window = 4 * MB;
        // A 12 GB card as the world's first frame comes (the run of
        // 2026-11-30): by its use alone a window would go in, with what is
        // kept it does not.
        let (budget, used, kept) = (11_176 * MB, 6_175 * MB, (1_024 + 2_597) * MB);
        assert!(spare_for_window(budget, used, 0, window));
        assert!(!spare_for_window(budget, used, kept, window));
        // The same use on a card of twice that: room to spare.
        assert!(spare_for_window(2 * budget, used, kept, window));
        // Up to the line and not past it.
        let line = budget / 100 * 80;
        assert!(spare_for_window(budget, line - kept - window, kept, window));
        assert!(!spare_for_window(budget, line - kept - window + 1, kept, window));
        assert!(!spare_for_window(budget, u64::MAX, kept, window));
    }

    /// Pages get tiles as they are first held, share them with later holds,
    /// and give them back when the last hold goes.
    #[test]
    fn pages_have_a_tile_while_they_are_held() {
        let mut book = Book::new(2 * HEAP_TILES);
        assert_eq!(book.take(10, 12), None, "no heap yet");
        book.grown();
        assert_eq!(book.take(10, 12), Some(vec![(10, 0), (11, 1), (12, 2)]));
        // A second hold over two of them and one more page.
        assert_eq!(book.take(11, 13), Some(vec![(13, 3)]));
        assert_eq!(book.release(10, 12), 1, "only page 10 was held once");
        assert_eq!(book.pages.get(&11), Some(&Page { holds: 1, tile: 1 }));
        assert_eq!(book.release(11, 13), 3);
        assert!(book.pages.is_empty());
        assert_eq!(book.free.len(), HEAP_TILES as usize);
        // A tile given back is another page's with the next hold.
        let again = book.take(500, 500).unwrap();
        assert_eq!(again.len(), 1);
        assert!([0, 1, 2, 3].contains(&again[0].1));
        // Giving back what was never held changes nothing.
        assert_eq!(book.release(900, 905), 0);
    }

    /// A hold that needs more tiles than are free counts nothing, and the
    /// book grows by whole heaps up to its most.
    #[test]
    fn a_hold_without_room_takes_nothing() {
        let mut book = Book::new(2 * HEAP_TILES + 7);
        assert_eq!(book.most, 2 * HEAP_TILES, "whole heaps");
        assert!(book.may_grow());
        book.grown();
        let all = u64::from(HEAP_TILES);
        assert!(book.take(0, all - 2).is_some());
        assert_eq!(book.missing(all - 2, all + 1), 3);
        assert_eq!(book.take(all - 2, all + 1), None, "three pages for one tile");
        assert_eq!(book.pages.get(&(all - 2)), Some(&Page { holds: 1, tile: HEAP_TILES - 2 }));
        assert_eq!(book.free.len(), 1);
        assert!(book.may_grow());
        book.grown();
        assert!(!book.may_grow());
        assert_eq!(book.take(all - 2, all + 1).map(|fresh| fresh.len()), Some(3));
        assert_eq!(book.pages[&(all - 2)].holds, 2);
    }

    /// Tiles are cut by heap, pages by their place in their buffer.
    #[test]
    fn fresh_pages_go_by_heap() {
        let page = 3 * ARENA_PAGES + 5;
        let fresh = [(page, 2), (page + 1, HEAP_TILES + 9), (page + 2, 3), (page + 3, 2 * HEAP_TILES)];
        assert_eq!(by_heap(&fresh), [(0, vec![(5, 2), (7, 3)]), (1, vec![(6, 9)]), (2, vec![(8, 0)])]);
        assert!(by_heap(&[]).is_empty());
    }

    /// A range is held only if it lies in the title's address space and in
    /// one buffer.
    #[test]
    fn a_range_lies_in_one_buffer() {
        assert_eq!(pages_of(ARENA + 100, 5 * PAGE), Some((ARENA_PAGES, ARENA_PAGES + 5)));
        assert_eq!(pages_of(ARENA - PAGE, PAGE), Some((ARENA_PAGES - 1, ARENA_PAGES - 1)));
        assert_eq!(pages_of(ARENA - PAGE, PAGE + 1), None, "across two buffers");
        assert_eq!(pages_of(SPACE - PAGE, PAGE), Some((SPACE / PAGE - 1, SPACE / PAGE - 1)));
        assert_eq!(pages_of(SPACE, 1), None);
        assert_eq!(pages_of(u64::MAX, 2), None);
        // Without a length: the page of the address.
        assert_eq!(pages_of(7 * PAGE + 3, 0), Some((7, 7)));
    }

    /// On a device (the software adapter, or the card with
    /// `VICTORY_ONE_POOL_TEST_CARD=1` and the debug layer): two holds over
    /// the same title bytes show the same bytes of one buffer, a page stays
    /// while one of them holds it, a full pool refuses whole and takes again
    /// once something is given back.
    ///
    /// Run by name, alone, no game needed:
    /// `cargo test -p victory-gpu --lib --locked the_one_pool_holds -- --ignored --nocapture`
    #[test]
    #[ignore = "makes a device of its own; run by name"]
    fn the_one_pool_holds_title_memory_once() {
        let Some((device, _)) = crate::one_pool::test_device("the one pool's buffers") else {
            return;
        };
        let mut rig = Rig::new(&device).expect("a queue of the test's own");
        let most = 2 * u64::from(HEAP_TILES);
        let pool = Pool::new(most * PAGE);
        let base = 0xd_4000_0000_u64 + 3 * PAGE;
        // Six pages: the range begins 100 bytes into its first.
        let (a_start, b_start) = (base + 100, base + PAGE);
        let a = pool.hold(&device, rig.queue(), a_start, 5 * PAGE, &|_| true).expect("room for six pages");
        assert_eq!(a.bias, a_start % ARENA);
        let b = pool.hold(&device, rig.queue(), b_start, 2 * PAGE, &|_| true).expect("two pages held already");
        assert_eq!(a.buffer, b.buffer, "one buffer for one GiB of title memory");
        assert_eq!(a.gpu - a.bias, b.gpu - b.bias);
        assert_eq!(pool.stats().held, 6);
        // What goes in through one hold is what the other shows.
        let pattern: Vec<u8> = (0..96u8).map(|i| i.wrapping_mul(29).wrapping_add(3)).collect();
        let title = base + PAGE + 64;
        rig.store(&a.buffer, a.bias + (title - a_start), &pattern).expect("stored through the first hold");
        let seen = rig.fetch(&b.buffer, b.bias + (title - b_start), pattern.len()).expect("fetched through the second");
        assert_eq!(seen, pattern);
        // The first hold goes: the pages the second holds keep their memory.
        drop(a);
        assert_eq!(pool.stats().held, 2);
        let seen = rig.fetch(&b.buffer, b.bias + (title - b_start), pattern.len()).expect("fetched again");
        assert_eq!(seen, pattern);
        // A range across two buffers is not held.
        assert!(pool.hold(&device, rig.queue(), 0xd_8000_0000 - PAGE, 2 * PAGE, &|_| true).is_none());
        // Full: all but the two pages held, in another buffer; then one more.
        let other = 0xf_0000_0000_u64;
        let big = pool.hold(&device, rig.queue(), other, (most - 2) * PAGE, &|_| true).expect("the rest of the pool");
        assert_eq!(pool.stats().held, most);
        assert!(pool.hold(&device, rig.queue(), other + most * PAGE, 1, &|_| true).is_none(), "the pool is full");
        assert_eq!(pool.stats().refused_for_room, 1);
        drop(big);
        let late = pool.hold(&device, rig.queue(), other + most * PAGE, 1, &|_| true).expect("room again");
        // A page given a tile later holds what is copied into it.
        rig.store(&late.buffer, late.bias, &pattern).expect("stored");
        assert_eq!(rig.fetch(&late.buffer, late.bias, pattern.len()).expect("fetched"), pattern);
        let stats = pool.stats();
        eprintln!("the one pool's buffers: {stats:?}");
        assert_eq!((stats.tiles, stats.most, stats.arenas, stats.refused_otherwise), (most, most, 2, 1));
        assert!(rig.run(|_| {}).is_ok(), "the device is still there");
        // With a copy for each buffer: what is held in one GiB is a view of
        // one copy, which begins with the GiB; nothing that touches the
        // GiB's last page is held.
        let pool = Pool::made(most * PAGE, true, 0);
        let gib = 0x2_4000_0000_u64;
        let a = pool.hold(&device, rig.queue(), gib + 5 * PAGE, 3 * PAGE, &|_| true).expect("held");
        let b = pool.hold(&device, rig.queue(), gib + 900 * PAGE, PAGE, &|_| true).expect("held");
        let (whole_a, whole_b) = (a.whole.clone().expect("a copy"), b.whole.clone().expect("a copy"));
        assert!(Arc::ptr_eq(&whole_a, &whole_b), "one copy for the GiB");
        assert_eq!(whole_a.span(), (gib, ARENA - PAGE));
        assert_eq!(whole_a.gpu(gib + 5 * PAGE), a.gpu);
        assert!(whole_a.carded());
        assert!(pool.hold(&device, rig.queue(), gib + ARENA - 2 * PAGE, 2 * PAGE, &|_| true).is_none(), "the GiB's last page");
        // (The queue takes the tile mappings before their buffer and heap go.)
        assert!(rig.run(|_| {}).is_ok(), "the device is still there");
    }
}
