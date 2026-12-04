//! Host memory for the textures the title fills, and for their staging
//! buffers, cut from blocks made once.
//!
//! Each such texture had an allocation of its own and its staging buffer
//! another.
//! A piece given back is used again only two seconds later (nothing the card
//! was told before that is still running: Windows resets a card that takes
//! that long over one submission), and by then no list names it (the owners' rule, as for allocations of their own): a
//! texture's piece comes back when the last reference to the host texture
//! goes (an object of ours the texture holds says so), a staging buffer's
//! when the last list that recorded its copy is reset.

use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

/// Bytes of a block; pieces of more than half of one are not pooled (with
/// blocks made ahead, [`ahead`]: of more than one).
const BLOCK: u64 = 64 << 20;
/// Blocks with nothing in them that are kept.
const SPARE: usize = 2;
/// The same while the card has room ([`room`]): 4 GiB of them.
const SPARE_KEPT: usize = 64;
/// The same of blocks of staging buffers, which are the PC's memory: run
/// crash-1 held 5.2 GB of them.
const STAGING_KEPT: usize = 8;
/// How many are kept now.
static SPARES: AtomicUsize = AtomicUsize::new(SPARE);

/// `VICTORY_POOL_RECLAIM`: sweep empty 64 MiB texture blocks as soon as VRAM
/// reaches 85 % of budget (even without `VICTORY_RESIDENCY=1`; `0`: as before;
/// on by default).
pub(crate) fn reclaim_on() -> bool {
    #[cfg(any(feature = "diagnostics", feature = "ab"))]
    if let Some(on) = crate::ab::pick("VICTORY_POOL_RECLAIM") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_POOL_RECLAIM").is_none_or(|v| v != "0"))
}

/// Sets how many empty blocks stay, by the card's memory (budget and use):
/// [`SPARE_KEPT`] below 85 % ([`crate::host::keep_freed`]), else [`SPARE`].
/// Asked once a second.
pub(crate) fn room(memory: Option<[u64; 4]>) {
    if stats_on() {
        static ASKED: AtomicU64 = AtomicU64::new(0);
        if ASKED.fetch_add(1, Ordering::Relaxed).is_multiple_of(5) {
            stats();
        }
    }
    if !crate::residency::on() {
        let limit = spares(memory, crate::host::keep_freed());
        SPARES.store(limit, Ordering::Relaxed);
        if reclaim_on()
            && limit < SPARE_KEPT
            && let Ok(mut pool) = TEXTURES.try_lock()
        {
            pool.reclaim(now(), limit, true);
        }
        return;
    }
    // (`VICTORY_RESIDENCY=1`, codec-d/cool_fox c64fc9b4/e94d277a: fewer
    // spares while the system is short of memory, and idle blocks let go now,
    // not at the pool's next allocation.)
    let pressure = crate::residency::pressured();
    let limit = spares(memory, crate::host::keep_freed() && !pressure);
    SPARES.store(limit, Ordering::Relaxed);
    let tick = now();
    if let Ok(mut pool) = TEXTURES.try_lock() {
        pool.reclaim(tick, limit, true);
    }
    if let Ok(mut pool) = STAGING.try_lock() {
        let staging_limit = if crate::residency::critical_commit() {
            0
        } else if pressure {
            1
        } else {
            limit
        };
        pool.reclaim(tick, staging_limit, true);
    }
}

/// How many empty blocks are kept: it follows the card's headroom below
/// 85 % of its budget, where it was all or nothing, the 4 GiB of
/// [`SPARE_KEPT`] below 85 %. A 16 GB card 12 GB in held 4 GiB of empty
/// blocks with about a GB of its budget left, and the paging that followed
/// ran at about a frame a second (#94; #76's 8-16 GB runs). At most half of
/// what is left is kept, in blocks, so what the title makes next has room; a
/// 24 GB card 10 GB in keeps all 64 blocks, and one at 85 % or past it, or
/// asked not to keep (memory pressure, [`room`]), keeps [`SPARE`].
fn spares(memory: Option<[u64; 4]>, keep: bool) -> usize {
    let Some([budget, used, ..]) = memory else {
        return SPARE;
    };
    if !keep {
        return SPARE;
    }
    let ceiling = u128::from(budget) * 85 / 100;
    let headroom = ceiling.saturating_sub(u128::from(used));
    ((headroom / 2 / u128::from(BLOCK)) as usize).clamp(SPARE, SPARE_KEPT)
}

/// Milliseconds a block stays marked to be emptied ([`Pool::drain`]): three
/// walks of a play's 300,000 textures by the pass that empties it
/// (`crate::resource::drain_sparse`, 16,384 a second). And milliseconds it
/// is not marked again after that.
const MARKED_MS: u64 = 60_000;
const PASSED_MS: u64 = 120_000;

/// Milliseconds until a piece given back is used again. (It was three
/// frames, a tenth of a second while the title shows a loading screen at 30
/// a second, with up to 18 submissions in the air.)
const REST: u64 = 2500;

fn now() -> u64 {
    crate::host::now_ms()
}

pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_TEXTURE_POOL").is_none_or(|v| v != "0"))
}

/// How many blocks of textures are made ahead, so that one has been there
/// for a while when its first piece is taken (`VICTORY_RIPE_BLOCKS`, 12;
/// 0: none, and new blocks are used at once, as before).
///
/// A page fault of lists already on the card, in a texture made the same
/// tenth of a second as the first piece of a block made for it, lost the
/// device in runs n08 and n11 (2026-11-25): the title gives a slot that
/// those lists read by index a new texture. Why the card does not have the
/// new block's addresses yet is not known (n11 waited for `MakeResident`;
/// `indirect::tests::new_blocks_under_readers` never loses it). A block that
/// every submission begun before its making has left behind ([`Ripe`]) has
/// no such lists: pieces are cut from those first.
fn ahead() -> usize {
    static AHEAD: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *AHEAD.get_or_init(|| {
        std::env::var("VICTORY_RIPE_BLOCKS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(12)
    })
}

/// Submissions begun and finished ([`crate::host::submissions`]), and how
/// many blocks to make ahead (0: every block is ripe at once).
#[derive(Clone, Copy)]
struct Ripe {
    started: u64,
    finished: u64,
    ahead: usize,
}

impl Ripe {
    const ALL: Ripe = Ripe {
        started: 0,
        finished: 0,
        ahead: 0,
    };

    fn now() -> Ripe {
        let (started, finished) = crate::host::submissions();
        // Not more than are kept ([`room`]): they would go and be made again.
        Ripe {
            started,
            finished,
            ahead: ahead().min(SPARES.load(Ordering::Relaxed)),
        }
    }

    fn is<B>(self, block: &Block<B>) -> bool {
        self.ahead == 0 || block.made <= self.finished
    }
}

/// Pieces cut from blocks that were not ripe, for want of a ripe one.
static UNRIPE: AtomicU64 = AtomicU64::new(0);

/// The free ranges of a block: start and length, never two that touch; and
/// their bytes in all.
struct Ranges(BTreeMap<u64, u64>, u64);

impl Ranges {
    fn new(size: u64) -> Ranges {
        Ranges(BTreeMap::from([(0, size)]), size)
    }

    /// The free bytes, in all its ranges.
    fn bytes(&self) -> u64 {
        self.1
    }

    /// The tightest place for `len` bytes at a multiple of `align`: the free
    /// range with the least left over after the alignment, the lowest such on
    /// a tie; an exact fit ends the look. The lowest place that fits was
    /// taken before, so small pieces were cut from a block's big ranges while
    /// its small holes stayed: the holes never joined into a whole block to
    /// give back, and 1.1 to 1.9 GB stood free in blocks there while the card
    /// was past its budget (RTX 4070 SUPER). The free range's start and
    /// length, and the place.
    /// (From foxhound b90bb90, hatefulpineapple by way of readmet3xt-lab,
    /// foxhound PR 54.)
    fn place(&self, len: u64, align: u64) -> Option<(u64, u64, u64)> {
        let mut best: Option<(u64, u64, u64, u64)> = None;
        for (&start, &size) in self.0.iter() {
            let at = start.next_multiple_of(align);
            if at + len > start + size {
                continue;
            }
            let leftover = start + size - at - len;
            if leftover == 0 {
                return Some((start, size, at));
            }
            // Ascending starts: a strict less keeps the lowest on a tie.
            if best.is_none_or(|(left, ..)| leftover < left) {
                best = Some((leftover, start, size, at));
            }
        }
        best.map(|(_, start, size, at)| (start, size, at))
    }

    /// Takes the tightest place for `len` bytes at a multiple of `align`
    /// ([`Self::place`]).
    fn take(&mut self, len: u64, align: u64) -> Option<u64> {
        let (start, size, at) = self.place(len, align)?;
        self.0.remove(&start);
        if at > start {
            self.0.insert(start, at - start);
        }
        if at + len < start + size {
            self.0.insert(at + len, start + size - at - len);
        }
        self.1 -= len;
        Some(at)
    }

    fn give(&mut self, mut start: u64, mut len: u64) {
        self.1 += len;
        if let Some((&before, &size)) = self.0.range(..start).next_back()
            && before + size == start
        {
            self.0.remove(&before);
            (start, len) = (before, len + size);
        }
        if let Some(size) = self.0.remove(&(start + len)) {
            len += size;
        }
        self.0.insert(start, len);
    }

    fn whole(&self, size: u64) -> bool {
        self.0.get(&0) == Some(&size)
    }
}

/// A part of a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Piece {
    block: usize,
    start: u64,
    len: u64,
}

struct Block<B> {
    memory: B,
    free: Ranges,
    /// The end of the highest piece ever taken: above it the memory is as
    /// it was made (zeros).
    used_to: u64,
    /// The newest submission begun when it was made ([`Ripe`]).
    made: u64,
    /// When that was (ms).
    #[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
    since: u64,
    /// Being emptied ([`Pool::drain`]): no piece is cut from it while
    /// another block has room.
    draining: bool,
    /// When it was marked so, and until when it is not marked again after
    /// a mark that did not empty it (ms).
    marked_at: u64,
    passed_until: u64,
}

struct Pool<B> {
    /// `None`: a block let go, its place to be used again.
    blocks: Vec<Option<Block<B>>>,
    /// Pieces given back, and when each may be used again.
    resting: VecDeque<(u64, Piece)>,
    /// Bytes reserved by pieces, including those still resting after release.
    unavailable: u64,
    /// The empty blocks it was last told to keep, and the most it keeps.
    spare: usize,
    most: usize,
    /// No new block is asked for before this time after one was refused
    /// ([`Pool::grow`]).
    retry_growth_at: u64,
    /// Blocks being made ahead by a thread outside the lock ([`take_from`],
    /// `VICTORY_POOL_GROW_UNLOCKED=1`), counted as empty ones so that no two
    /// threads make the same one.
    making_ahead: usize,
}

impl<B: Clone> Pool<B> {
    const fn new(most: usize) -> Pool<B> {
        Pool {
            blocks: Vec::new(),
            resting: VecDeque::new(),
            unavailable: 0,
            spare: 0,
            most,
            retry_growth_at: 0,
            making_ahead: 0,
        }
    }

    /// A piece of `len` bytes and the memory it lies in, and whether that
    /// part was ever used before; `make` makes a block when none has room.
    /// (`make` runs with the pool borrowed, so under its lock; with
    /// `VICTORY_POOL_GROW_UNLOCKED=1` the pools of the process are taken
    /// from with [`take_from`] instead, which makes blocks with the lock
    /// let go.)
    fn take(
        &mut self,
        len: u64,
        align: u64,
        now: u64,
        make: impl FnMut() -> Option<B>,
    ) -> Option<(Piece, B, bool)> {
        self.take_ripe(len, align, now, Ripe::ALL, make)
    }

    /// The same from a block that is ripe, if one has room; `make` makes one
    /// ahead too, when few are empty.
    fn take_ripe(
        &mut self,
        len: u64,
        align: u64,
        now: u64,
        ripe: Ripe,
        mut make: impl FnMut() -> Option<B>,
    ) -> Option<(Piece, B, bool)> {
        let found = self.cut(len, align, now, ripe)?;
        let (i, start) = match found {
            Some(found) => found,
            None => {
                let memory = self.grow(now, &mut make)?;
                let i = self.add(memory, ripe.started);
                (i, self.blocks[i].as_mut()?.free.take(len, align)?)
            }
        };
        self.unavailable += len;
        if ripe.ahead > 0 {
            if !ripe.is(self.blocks[i].as_ref()?) {
                let n = UNRIPE.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_power_of_two() {
                    tracing::info!(
                        "textures cut from blocks made while lists ran that still run: {n}"
                    );
                }
            }
            let empty = self
                .blocks
                .iter()
                .flatten()
                .filter(|b| b.free.whole(BLOCK))
                .count();
            if empty < ripe.ahead
                && let Some(memory) = self.grow(now, &mut make)
            {
                self.add(memory, ripe.started);
            }
        }
        let block = self.blocks[i].as_mut()?;
        let again = start < block.used_to;
        block.used_to = block.used_to.max(start + len);
        Some((
            Piece {
                block: i,
                start,
                len,
            },
            block.memory.clone(),
            again,
        ))
    }

    /// Where a piece of `len` bytes was cut from a block there is: `None`
    /// if it is never pooled, `Some(None)` if no block has room.
    fn cut(&mut self, len: u64, align: u64, now: u64, ripe: Ripe) -> Option<Option<(usize, u64)>> {
        // With blocks made ahead, what would be an allocation of its own (and
        // new when the card first reads it) lies in one of those too.
        if len == 0 || len > if ripe.ahead > 0 { BLOCK } else { BLOCK / 2 } {
            return None;
        }
        self.rested(now);
        // Blocks being emptied ([`Pool::drain`]) are passed over while
        // another has room: a piece cut from one would keep it. They are
        // still taken before a new block is made.
        // A ripe block comes before any that is not, marked or not.
        // Of those, the fullest that has room (the least free bytes, the
        // lowest on a tie): the first by index was taken before, so new
        // pieces went into whichever block came first and the emptier ones
        // seldom emptied, while blocks go back to the card only when empty
        // (1.4 to 2.8 GB free in part-full blocks in the runs of 2026-12-03
        // 16:35 and 17:05). (From TuxBox 106120c's tile pool, brcly, which
        // takes the fullest first.)
        let mut found = None;
        'ripe: for draining in [false, true] {
            let mut fits: Vec<(u64, usize)> = self
                .blocks
                .iter()
                .enumerate()
                .filter_map(|(i, b)| {
                    let b = b.as_ref()?;
                    (b.draining == draining && ripe.is(b) && b.free.bytes() >= len)
                        .then_some((b.free.bytes(), i))
                })
                .collect();
            fits.sort_unstable();
            for (_, i) in fits {
                if let Some(start) = self.blocks[i]
                    .as_mut()
                    .and_then(|b| b.free.take(len, align))
                {
                    found = Some((i, start));
                    break 'ripe;
                }
            }
        }
        if found.is_none() && ripe.ahead > 0 {
            // The one that has been there the longest, of those not being
            // emptied first.
            let mut unripe: Vec<(bool, u64, usize)> = self
                .blocks
                .iter()
                .enumerate()
                .filter_map(|(i, b)| b.as_ref().map(|b| (b.draining, b.made, i)))
                .collect();
            unripe.sort_unstable();
            found = unripe
                .into_iter()
                .find_map(|(.., i)| Some((i, self.blocks[i].as_mut()?.free.take(len, align)?)));
        }
        Some(found)
    }

    /// For [`take_from`]: whether a block may be asked for now (none was
    /// refused in the last 500 ms, as [`Pool::grow`]).
    fn may_grow(&self, now: u64) -> bool {
        now >= self.retry_growth_at
    }

    /// For [`take_from`]: a block was refused (as [`Pool::grow`]).
    fn failed_growth(&mut self, now: u64) {
        self.retry_growth_at = now.saturating_add(500);
    }

    /// For [`take_from`]: adds a block just made and cuts the piece from it.
    fn add_and_cut(&mut self, memory: B, made: u64, len: u64, align: u64) -> Option<(usize, u64)> {
        let i = self.add(memory, made);
        Some((i, self.blocks[i].as_mut()?.free.take(len, align)?))
    }

    /// For [`take_from`]: whether a block is to be made ahead: fewer are
    /// empty (or being made) than are wanted.
    fn short_ahead(&self, now: u64, ripe: Ripe) -> bool {
        ripe.ahead > 0
            && self.may_grow(now)
            && self
                .blocks
                .iter()
                .flatten()
                .filter(|b| b.free.whole(BLOCK))
                .count()
                + self.making_ahead
                < ripe.ahead
    }

    /// For [`take_from`]: the piece cut at `start` of block `i`, its memory,
    /// and whether it was used before.
    fn taken(&mut self, i: usize, start: u64, len: u64, ripe: Ripe) -> Option<(Piece, B, bool)> {
        self.unavailable += len;
        let block = self.blocks[i].as_mut()?;
        if ripe.ahead > 0 && !ripe.is(block) {
            let n = UNRIPE.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_power_of_two() {
                tracing::info!("textures cut from blocks made while lists ran that still run: {n}");
            }
        }
        let again = start < block.used_to;
        block.used_to = block.used_to.max(start + len);
        Some((
            Piece {
                block: i,
                start,
                len,
            },
            block.memory.clone(),
            again,
        ))
    }

    /// A new block from `make`, unless one was refused less than 500 ms ago
    /// (codec-d/cool_fox 08e4574d: a refused 64 MiB block is not asked for
    /// again for each small texture; the blocks there are still used).
    fn grow(&mut self, now: u64, make: &mut impl FnMut() -> Option<B>) -> Option<B> {
        if now < self.retry_growth_at {
            return None;
        }
        let block = make();
        if block.is_none() {
            self.retry_growth_at = now.saturating_add(500);
        }
        block
    }

    fn add(&mut self, memory: B, made: u64) -> usize {
        let i = match self.blocks.iter().position(Option::is_none) {
            Some(i) => i,
            None => {
                self.blocks.push(None);
                self.blocks.len() - 1
            }
        };
        self.blocks[i] = Some(Block {
            memory,
            free: Ranges::new(BLOCK),
            used_to: 0,
            made,
            since: crate::host::now_ms(),
            draining: false,
            marked_at: 0,
            passed_until: 0,
        });
        i
    }

    fn give(&mut self, piece: Piece, now: u64) {
        self.resting.push_back((now + REST, piece));
    }

    /// Makes the pieces that rested long enough free, and lets go of empty
    /// blocks past [`SPARE`].
    fn rested(&mut self, now: u64) {
        self.reclaim(now, SPARES.load(Ordering::Relaxed), false);
    }

    /// [`Pool::rested`] with at most `limit` empty blocks kept; `sweep`: the
    /// empty blocks are looked at even if no piece came back.
    fn reclaim(&mut self, now: u64, limit: usize, sweep: bool) {
        let mut any = false;
        while let Some(&(ready, piece)) = self.resting.front()
            && ready <= now
        {
            self.resting.pop_front();
            if let Some(block) = self.blocks[piece.block].as_mut() {
                block.free.give(piece.start, piece.len);
                self.unavailable -= piece.len;
                any |= block.free.whole(BLOCK);
            }
        }
        // (Without a piece given back too, once there is less room.)
        let most = limit.min(self.most);
        if sweep || any || most < self.spare {
            self.spare = most;
            let mut spare = 0;
            for block in &mut self.blocks {
                if block.as_ref().is_some_and(|b| b.free.whole(BLOCK)) {
                    spare += 1;
                    if spare > most {
                        *block = None;
                    }
                }
            }
        }
    }

    /// Marks blocks to be emptied, so that they can be given back whole:
    /// the emptiest of those at most half full, until the marked ones are
    /// `need` bytes of blocks (0: none, and every mark goes), and no more
    /// than the unmarked blocks have free for what the marked ones hold. A
    /// mark stays
    /// while its block holds something and something is needed: picked anew
    /// each time, the marks would wander with every piece given back. But
    /// not for ever: what a marked block has free is kept from new pieces,
    /// and a block whose last pieces the caller cannot let go would keep it
    /// from them for good, while the pool grew by new blocks beside it. A
    /// mark [`MARKED_MS`] old goes, and its block is passed over for
    /// [`PASSED_MS`], so that others get their turn. The marks by block,
    /// and the bytes the marked ones still hold (pieces that rest among
    /// them).
    ///
    /// Emptying is the caller's: the pool only keeps new pieces out of the
    /// marked blocks ([`Pool::cut`]); a block that has come empty goes as
    /// any spare one does ([`Pool::reclaim`]).
    fn drain(&mut self, need: u64, now: u64) -> (Vec<bool>, u64) {
        fn held<B>(block: &Block<B>) -> u64 {
            BLOCK - block.free.bytes()
        }
        let mut marked = 0u64;
        for block in self.blocks.iter_mut().flatten() {
            if block.draining && now >= block.marked_at + MARKED_MS {
                block.draining = false;
                block.passed_until = now + PASSED_MS;
            }
            block.draining &= need > 0 && !block.free.whole(BLOCK);
            marked += u64::from(block.draining);
        }
        if marked * BLOCK < need {
            // What the marked blocks hold has to fit the others, or it comes
            // back into a marked one (or a new block): no more are marked
            // than the unmarked blocks that hold something have free for.
            let (mut moving, mut room) = (0u64, 0u64);
            for block in self.blocks.iter().flatten() {
                if block.draining {
                    moving += held(block);
                } else if !block.free.whole(BLOCK) {
                    room += BLOCK - held(block);
                }
            }
            let mut sparse: Vec<(u64, usize)> = self
                .blocks
                .iter()
                .enumerate()
                .filter_map(|(i, b)| {
                    let b = b
                        .as_ref()
                        .filter(|b| !b.draining && now >= b.passed_until && !b.free.whole(BLOCK))?;
                    Some((held(b), i)).filter(|&(held, _)| held <= BLOCK / 2)
                })
                .collect();
            sparse.sort_unstable();
            for (held, i) in sparse {
                // (Its own free bytes are no room for the others any more.)
                if marked * BLOCK >= need || room.saturating_sub(BLOCK - held) < moving + held {
                    break;
                }
                if let Some(block) = self.blocks[i].as_mut() {
                    block.draining = true;
                    block.marked_at = now;
                    marked += 1;
                    moving += held;
                    room -= BLOCK - held;
                }
            }
        }
        let marks = self
            .blocks
            .iter()
            .map(|b| b.as_ref().is_some_and(|b| b.draining))
            .collect();
        let bytes = self
            .blocks
            .iter()
            .flatten()
            .filter(|b| b.draining)
            .map(held)
            .sum();
        (marks, bytes)
    }

    fn blocks(&self) -> usize {
        self.blocks.iter().flatten().count()
    }

    fn reusable_bytes(&mut self, now: u64) -> u64 {
        // Admission can stop new allocations. Expire resting pieces here
        // too, so it can resume without needing a successful take first.
        self.rested(now);
        (self.blocks() as u64 * BLOCK).saturating_sub(self.unavailable)
    }

    /// What the blocks hold now, for [`stats`].
    fn census(&self) -> Census {
        let mut c = Census::default();
        for block in self.blocks.iter().flatten() {
            c.blocks += 1;
            c.empty += u64::from(block.free.whole(BLOCK));
            let mut free = 0;
            for &len in block.free.0.values() {
                free += len;
                c.ranges += 1;
                c.largest = c.largest.max(len);
                if len >= 1 << 20 {
                    c.wide += len;
                }
            }
            c.free += free;
            // (Pieces that rest count as taken: they are not free yet.)
            c.full[((BLOCK - free) * 4 / BLOCK).min(3) as usize] += 1;
        }
        c.resting = self.resting.iter().map(|(_, piece)| piece.len).sum();
        c
    }
}

/// A pool's blocks at one moment: how many there are and how many of them
/// are empty; the bytes free in them now, in how many ranges, the largest of
/// those, and the bytes in ranges of 1 MiB and more; the bytes of pieces
/// given back that rest; and the blocks by how full they are, in quarters.
#[derive(Default)]
struct Census {
    blocks: u64,
    empty: u64,
    free: u64,
    ranges: u64,
    largest: u64,
    wide: u64,
    resting: u64,
    full: [u64; 4],
}

/// A mapped upload buffer's memory.
#[derive(Clone)]
struct Upload(ID3D12Resource, *mut u8);
// SAFETY: the mapping is written by the owners of its pieces, each its own.
unsafe impl Send for Upload {}

static TEXTURES: Mutex<Pool<ID3D12Heap>> = Mutex::new(Pool::new(SPARE_KEPT));
static STAGING: Mutex<Pool<Upload>> = Mutex::new(Pool::new(STAGING_KEPT));

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether new blocks of the pools are made with the pool's lock let go
/// ([`take_from`]): `VICTORY_POOL_GROW_UNLOCKED=1`; off by default, where
/// they are made under it, as before.
fn grow_unlocked() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_POOL_GROW_UNLOCKED"))
}

/// [`Pool::take_ripe`] of a pool behind a lock, with blocks made while the
/// lock is let go (`VICTORY_POOL_GROW_UNLOCKED=1`, [`grow_unlocked`]).
/// Making one is a 64 MiB heap or upload buffer, made resident and waited
/// for until it is mapped (`crate::host::resident`, `crate::host::mapped`):
/// a tenth of a millisecond to some, but over a second near the card's
/// budget (`MakeResident` waits for the system to evict first; there the
/// longest such wait in a play log was 1,128 ms, with 13.3 of 14.0 GB in
/// use). Under the lock every thread that took a texture piece, or gave
/// one back, waited for that, and for the blocks made ahead too. Not
/// measured on this PC.
///
/// `ripe` is asked again once a block is made: a block is ripe once the
/// submissions begun before it was made have finished, so its mark is
/// taken after the making (a mark taken before would be too low).
///
/// Two threads that both find no room may each make a block; the second
/// is a block made ahead, or a spare that [`Pool::reclaim`] lets go.
/// (From VIctory-NVIDIA 7392f582, 0xkn0wh3r3, where it is the only way.)
fn take_from<B: Clone + 'static>(
    pool: &'static Mutex<Pool<B>>,
    len: u64,
    align: u64,
    ripe: impl Fn() -> Ripe,
    mut make: impl FnMut() -> Option<B>,
) -> Option<(Piece, B, bool)> {
    let first = ripe();
    let mut p = lock(pool);
    let (i, start) = match p.cut(len, align, now(), first)? {
        Some(found) => found,
        None => {
            if !p.may_grow(now()) {
                return None;
            }
            drop(p);
            let made = make();
            let mark = ripe().started;
            p = lock(pool);
            let Some(memory) = made else {
                p.failed_growth(now());
                return None;
            };
            p.add_and_cut(memory, mark, len, align)?
        }
    };
    let ahead = p.short_ahead(now(), first);
    if ahead {
        p.making_ahead += 1;
    }
    let taken = p.taken(i, start, len, first);
    drop(p);
    if ahead {
        /// Counts the block as made (or not) even if `make` unwinds.
        struct Making<B: Clone + 'static>(&'static Mutex<Pool<B>>);
        impl<B: Clone + 'static> Drop for Making<B> {
            fn drop(&mut self) {
                let mut p = lock(self.0);
                p.making_ahead = p.making_ahead.saturating_sub(1);
            }
        }
        let making = Making(pool);
        let made = make();
        let mark = ripe().started;
        let mut p = lock(pool);
        // Counted off under the same lock the block is added under.
        std::mem::forget(making);
        p.making_ahead = p.making_ahead.saturating_sub(1);
        match made {
            Some(memory) => {
                p.add(memory, mark);
            }
            None => p.failed_growth(now()),
        }
    }
    taken
}

/// Free bytes in existing texture blocks, excluding reservations and pieces
/// still resting after release. Aggregate space, not a guarantee that one
/// contiguous allocation of that size fits.
pub(crate) fn texture_room() -> u64 {
    lock(&TEXTURES).reusable_bytes(now())
}

/// Marks sparse blocks of textures to be emptied until `need` bytes of
/// blocks are marked ([`Pool::drain`]; 0: none are). Which blocks are
/// marked, by their number ([`block_of`]), the bytes the marked ones still
/// hold, and how many blocks there are.
///
/// The textures of a play leave their blocks one here, one there, and a
/// block goes back whole or not at all: after a peak of 5.2 GB of them
/// 1.9 GB were left, in 93 blocks (5,952 MB) of which 56 were under a
/// quarter full and 2 empty, and the card went past its budget with the
/// render targets made next (run of 2026-12-02 21:11, with
/// `VICTORY_SLOT_EVICT=1`; the run of 20:55 without it ended with 1.8 GB
/// free in its blocks and the card at 10,779 MB of 10,826).
pub(crate) fn drain(need: u64) -> (Vec<bool>, u64, usize) {
    let mut pool = lock(&TEXTURES);
    let (marks, held) = pool.drain(need, now());
    (marks, held, pool.blocks())
}

/// The key of the object a texture cut from a block holds
/// ([`give_back_with`]).
const KEY: GUID = GUID::from_u128(0x6f0e2f0c_5a59_4b1e_9a3f_7f4d2c9be713);

/// The number of the block `texture` was cut from; `None`: from none.
pub(crate) fn block_of(texture: &ID3D12Resource) -> Option<usize> {
    let mut object: *mut c_void = std::ptr::null_mut();
    let mut size = std::mem::size_of::<*mut c_void>() as u32;
    // SAFETY: a live texture and room for one pointer: the object
    // [`give_back_with`] set under this key, with a reference of ours, or
    // an error and nothing written.
    unsafe { texture.GetPrivateData(&KEY, &mut size, Some((&raw mut object).cast())) }.ok()?;
    if object.is_null() {
        return None;
    }
    // SAFETY: one of ours (nothing else is set under the key), alive by the
    // reference just taken, which is given back; the texture holds its own,
    // so this is never the last one.
    unsafe {
        let block = (*object.cast::<Reclaim>()).piece.block;
        release(object);
        Some(block)
    }
}

/// Whether the texture blocks are counted in the log every five seconds
/// (`VICTORY_POOL_STATS=1`; off by default): how full the blocks are, how
/// their free bytes lie, the textures by the size of their pieces, and what
/// the small ones would hold at multiples of 4 KiB ([`small_placement`]),
/// which costs one more question of the host for each texture made.
/// (From VIctory-NVIDIA ecfa1a6, 1mosce.)
///
/// What it showed on an RTX 4070 Laptop (8 GiB), Series S profile,
/// 2026-11-27, five minutes into a run with `VICTORY_POOL_SMALL=0`: 57
/// blocks (3,648 MB) for 2,387 MB of textures, 1,260 MB of them free in 1,655
/// ranges, 25 blocks less than half full and none empty; 13,363 of 15,836
/// textures in pieces of 64 KiB, and 13,748 that would hold 222 MB at
/// multiples of 4 KiB where they held 907 MB.
fn stats_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_POOL_STATS").is_some_and(|v| v == "1"))
}

/// The live textures by their piece's bytes (64 KiB and less, to 256 KiB, to
/// 1 MiB, to 4 MiB, more): how many, and the bytes.
static LIVE: [[AtomicU64; 2]; 5] = [const { [const { AtomicU64::new(0) }; 2] }; 5];
/// The live textures that could lie at multiples of 4 KiB and do not: how
/// many, the bytes their pieces hold, and the bytes they would hold there.
static SMALLER: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn class(len: u64) -> usize {
    match len {
        0..=0x1_0000 => 0,
        0x1_0001..=0x4_0000 => 1,
        0x4_0001..=0x10_0000 => 2,
        0x10_0001..=0x40_0000 => 3,
        _ => 4,
    }
}

/// A texture took `piece` (`made`) or gave it back; `small`: the bytes it
/// would hold at multiples of 4 KiB, 0 if it could not lie there or was not
/// asked ([`stats_on`]).
fn counted(piece: Piece, small: u64, made: bool) {
    let step = |counter: &AtomicU64, by: u64| {
        if made {
            counter.fetch_add(by, Ordering::Relaxed);
        } else {
            counter.fetch_sub(by, Ordering::Relaxed);
        }
    };
    let live = &LIVE[class(piece.len)];
    step(&live[0], 1);
    step(&live[1], piece.len);
    if small != 0 {
        step(&SMALLER[0], 1);
        step(&SMALLER[1], piece.len);
        step(&SMALLER[2], small);
    }
}

/// The log's line of [`stats_on`].
fn stats() {
    let c = lock(&TEXTURES).census();
    let live: [[u64; 2]; 5] =
        std::array::from_fn(|i| std::array::from_fn(|j| LIVE[i][j].load(Ordering::Relaxed)));
    let smaller: [u64; 3] = std::array::from_fn(|i| SMALLER[i].load(Ordering::Relaxed));
    let mb = |bytes: u64| bytes >> 20;
    tracing::info!(
        "texture blocks (VICTORY_POOL_STATS=1): {} of them ({} MB), {} MB held by {} textures, {} MB free now in {} ranges (the largest \
         {} KB; {} MB of it in ranges of 1 MiB and more), {} MB resting, {} blocks empty; blocks by how full: {} under a quarter, {} \
         under a half, {} under three quarters, {} above; textures by their piece: {} of 64 KiB ({} MB), {} to 256 KiB ({} MB), {} to \
         1 MiB ({} MB), {} to 4 MiB ({} MB), {} larger ({} MB); {} of them could lie at multiples of 4 KiB and would hold {} MB where \
         they hold {} MB",
        c.blocks,
        mb(c.blocks * BLOCK),
        mb(live.iter().map(|l| l[1]).sum::<u64>()),
        live.iter().map(|l| l[0]).sum::<u64>(),
        mb(c.free),
        c.ranges,
        c.largest >> 10,
        mb(c.wide),
        mb(c.resting),
        c.empty,
        c.full[0],
        c.full[1],
        c.full[2],
        c.full[3],
        live[0][0],
        mb(live[0][1]),
        live[1][0],
        mb(live[1][1]),
        live[2][0],
        mb(live[2][1]),
        live[3][0],
        mb(live[3][1]),
        live[4][0],
        mb(live[4][1]),
        smaller[0],
        mb(smaller[2]),
        mb(smaller[1]),
    );
}

/// For the memory line: blocks of textures and of staging buffers, in MiB.
#[cfg(feature = "diagnostics")]
pub(crate) fn memory() -> [u64; 2] {
    [
        lock(&TEXTURES).blocks() as u64 * (BLOCK >> 20),
        lock(&STAGING).blocks() as u64 * (BLOCK >> 20),
    ]
}

/// Part of a block of mapped upload memory, back in the pool when dropped.
pub(crate) struct StagingPiece(Piece);

impl Drop for StagingPiece {
    fn drop(&mut self) {
        lock(&STAGING).give(self.0, now());
    }
}

/// `bytes` of upload memory, all zeros: the buffer it lies in, where in
/// that buffer, and its mapping. `None`: not pooled.
pub(crate) fn staging(
    host: &crate::host::Host,
    bytes: u64,
) -> Option<(StagingPiece, ID3D12Resource, u64, *mut u8)> {
    if !on() {
        return None;
    }
    // Copies from a buffer begin at multiples of 512.
    let bytes = bytes.next_multiple_of(512);
    let make = || {
        // (`VICTORY_RESIDENCY=1`: no new block for a texture picked by index
        // while commit is short; those a draw samples now still get one.)
        let speculative = crate::texture::PICKING.get().is_some() && !crate::texture::BAKING.get();
        if speculative && !crate::residency::allow_staging_growth(false) {
            return None;
        }
        let (buffer, data) = host.upload_buffer(BLOCK)?;
        crate::host::name(&buffer, || "staging of textures (a block)".into());
        Some(Upload(buffer, data))
    };
    // (`VICTORY_POOL_GROW_UNLOCKED=1`: blocks are made with the lock let go.)
    let taken = if grow_unlocked() {
        take_from(&STAGING, bytes, 512, || Ripe::ALL, make)
    } else {
        lock(&STAGING).take(bytes, 512, now(), make)
    };
    let (piece, memory, again) = taken?;
    let owned = StagingPiece(piece);
    // SAFETY: the piece lies in the block's mapping.
    let data = unsafe { memory.1.add(piece.start as usize) };
    if again {
        // What is not detiled into it (an unmapped texture) uploads zeros,
        // as from a buffer of its own.
        // SAFETY: the piece is ours alone.
        unsafe { std::ptr::write_bytes(data, 0, bytes as usize) };
    }
    Some((owned, memory.0, piece.start, data))
}

/// An object the host texture holds and releases when it goes: its piece
/// is free then.
#[repr(C)]
struct Reclaim {
    methods: &'static [*const (); 3],
    references: AtomicU32,
    piece: Piece,
    /// What [`counted`] was told of it.
    small: u64,
}

struct Methods([*const (); 3]);
// SAFETY: function addresses only.
unsafe impl Sync for Methods {}

static RECLAIM: Methods = Methods([
    query as *const (),
    add_ref as *const (),
    release as *const (),
]);

unsafe extern "system" fn query(
    this: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    const E_NOINTERFACE: HRESULT = HRESULT(0x8000_4002_u32 as i32);
    // SAFETY: COM's arguments.
    unsafe {
        if out.is_null() {
            return HRESULT(0x8000_4003_u32 as i32);
        }
        if iid.as_ref().is_some_and(|iid| *iid == IUnknown::IID) {
            add_ref(this);
            *out = this;
            return HRESULT(0);
        }
        *out = std::ptr::null_mut();
    }
    E_NOINTERFACE
}

unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
    // SAFETY: one of ours, alive while a reference to it is.
    unsafe {
        (*this.cast::<Reclaim>())
            .references
            .fetch_add(1, Ordering::Relaxed)
            + 1
    }
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    // SAFETY: as above; the last reference frees the box it was made as.
    unsafe {
        let left = (*this.cast::<Reclaim>())
            .references
            .fetch_sub(1, Ordering::AcqRel)
            - 1;
        if left == 0 {
            let gone = Box::from_raw(this.cast::<Reclaim>());
            counted(gone.piece, gone.small, false);
            lock(&TEXTURES).give(gone.piece, now());
        }
        left
    }
}

/// Whether textures of 64 KiB and less are placed at multiples of 4 KiB in
/// their block, where the host allows it (`VICTORY_POOL_SMALL=1`; otherwise
/// at multiples of 64 KiB, as every other texture).
///
/// The two device losses of the night of 2026-11-25 with the pool in the
/// report (runs steps-ab2 and start-3) faulted in the same kind of texture:
/// 256x256, block-compressed, 7 levels, placed at a 4 KiB multiple that is no
/// 64 KiB one (offsets 0x406000 and 0x3fe6000 of their blocks), never used
/// before, read by the card the moment its slot was made; the descriptor's
/// base of both lies 0xa000 into the piece, on a 64 KiB multiple, and its
/// first level of 32 KiB from there ends 0x2000 past the piece. Why the card
/// faulted there is not proven; textures at 64 KiB multiples have none of
/// that, for some memory (at most 60 KiB a small texture).
fn small_placement() -> bool {
    // `VICTORY_HOT_AB` file: new placements only (each piece keeps the alignment it was made with).
    if let Some(v) = crate::hot::over("VICTORY_POOL_SMALL") {
        return v != "0";
    }
    #[cfg(any(feature = "diagnostics", feature = "ab"))]
    if let Some(on) = crate::ab::pick("VICTORY_POOL_SMALL") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_POOL_SMALL").is_some_and(|v| v != "0"))
}

/// Diagnostics: whether the card reads a pooled texture inside the piece it
/// was placed in. A block's address is taken as the lowest of its textures'
/// descriptor bases less their pieces' starts (a texture's first level may
/// lie past its piece's start, never before it); a texture whose first level
/// the card would read from past its piece's end is said loudly.
#[cfg(feature = "diagnostics")]
fn where_the_card_reads(heap: &ID3D12Heap, texture: &ID3D12Resource, piece: Piece) {
    static BLOCKS: Mutex<Vec<(usize, u64)>> = Mutex::new(Vec::new());
    static SAID: AtomicU64 = AtomicU64::new(0);
    let Some(base) = crate::book::address(texture) else {
        return;
    };
    let Some(seen) = base.checked_sub(piece.start) else {
        return;
    };
    let raw = heap.as_raw() as usize;
    let block = {
        let mut blocks = BLOCKS.lock().unwrap_or_else(|e| e.into_inner());
        match blocks.iter_mut().find(|b| b.0 == raw) {
            Some(b) => {
                b.1 = b.1.min(seen);
                b.1
            }
            None => {
                if blocks.len() >= 4096 {
                    blocks.remove(0);
                }
                blocks.push((raw, seen));
                seen
            }
        }
    };
    let into = base - block - piece.start;
    // SAFETY: a live texture.
    let desc = unsafe { texture.GetDesc() };
    // The first level's bytes, as a copy would have them.
    let mut level = 0u64;
    if let Some(host) = crate::host::made_host() {
        // SAFETY: plain query of a valid description.
        unsafe {
            host.device.GetCopyableFootprints(
                &desc,
                0,
                1,
                0,
                None,
                None,
                None,
                Some(&raw mut level),
            )
        };
    }
    if into + level > piece.len {
        let n = SAID.fetch_add(1, Ordering::Relaxed) + 1;
        if n <= 50 || n.is_power_of_two() {
            // (Debug only: it assumes a texture's address is its block's
            // start and its piece's offset, which this driver does not
            // keep: 56 false alarms in run pool-1.)
            tracing::debug!(
                times = n,
                base = format_args!("{base:#x}"),
                piece_start = format_args!("{:#x}", piece.start),
                piece_len = format_args!("{:#x}", piece.len),
                into = format_args!("{into:#x}"),
                first_level_bytes = format_args!("{level:#x}"),
                width = desc.Width,
                height = desc.Height,
                levels = desc.MipLevels,
                format = desc.Format.0,
                "POOL: the card reads a pooled texture's first level past the end of the piece it was placed in"
            );
        }
    }
    // Every placement offset and where the first level lies, a few of them.
    static SHOWN: AtomicU64 = AtomicU64::new(0);
    if into > 0 && SHOWN.fetch_add(1, Ordering::Relaxed) < 40 {
        tracing::info!(
            into = format_args!("{into:#x}"),
            piece_start = format_args!("{:#x}", piece.start),
            piece_len = format_args!("{:#x}", piece.len),
            width = desc.Width,
            height = desc.Height,
            levels = desc.MipLevels,
            format = desc.Format.0,
            alignment = desc.Alignment,
            "pool: a texture's first level lies past its piece's start"
        );
    }
}

/// Textures made in the last second ([`fresh`]), and when.
static RECENT: Mutex<VecDeque<(usize, u64)>> = Mutex::new(VecDeque::new());

/// Whether `texture` was made in a block in the last second.
pub(crate) fn fresh(texture: &ID3D12Resource) -> bool {
    let raw = texture.as_raw() as usize;
    let since = now().saturating_sub(1000);
    RECENT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .rev()
        .take_while(|r| r.1 >= since)
        .any(|r| r.0 == raw)
}

fn made_now(texture: &ID3D12Resource) {
    let now = now();
    let raw = texture.as_raw() as usize;
    {
        let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        while recent.front().is_some_and(|r| r.1 + 1000 < now) {
            recent.pop_front();
        }
        recent.push_back((raw, now));
    }
    let begun = crate::host::submissions().0;
    NEWEST_BEGUN.fetch_max(begun, Ordering::Relaxed);
    let mut unseen = UNSEEN.lock().unwrap_or_else(|e| e.into_inner());
    let finished = crate::host::submissions().1;
    // Those every submission begun before them has left behind are no
    // one's concern any more (and a raw pointer may come again).
    unseen.retain(|_, b| *b > finished);
    unseen.insert(raw, begun);
}

/// Pooled textures made while submissions begun before them may still run:
/// the submissions begun when each was made.
static UNSEEN: std::sync::LazyLock<Mutex<std::collections::HashMap<usize, u64>>> =
    std::sync::LazyLock::new(Default::default);
/// The newest of those numbers (nothing to look up once it has finished).
static NEWEST_BEGUN: AtomicU64 = AtomicU64::new(0);

/// Whether a texture was made in a block while a submission begun before
/// it may still run ([`begun_before`]).
pub(crate) fn any_unseen() -> bool {
    NEWEST_BEGUN.load(Ordering::Relaxed) > crate::host::submissions().1
}

/// The submissions begun when `texture` was made in a block, if one of
/// those may still be on the card: lists already sent then must not find it
/// in a slot they read by index ([`crate::descriptor::host::show_new_later`]).
/// Every device loss with the pool in the report (runs n08, n11, n15,
/// steps-ab2, start-3 and the user's play-1125-2107) was a page fault at the
/// first byte of a texture made that very millisecond, its title slot
/// changed "at once" while lists sent before it read that slot by index.
pub(crate) fn begun_before(texture: &ID3D12Resource) -> Option<u64> {
    if !any_unseen() {
        return None;
    }
    let finished = crate::host::submissions().1;
    let raw = texture.as_raw() as usize;
    let unseen = UNSEEN.lock().unwrap_or_else(|e| e.into_inner());
    unseen.get(&raw).copied().filter(|&begun| begun > finished)
}

/// Makes `texture` give `piece` back when the last reference to it goes: the texture, or
/// `None` where it cannot take that callback. Such a texture is let go before it is published,
/// and its piece returns to the pool; before, the piece stayed taken for good. (From foxhound
/// 78f5ba6, hatefulpineapple, foxhound PR 382.)
fn give_back_with(texture: ID3D12Resource, piece: Piece, small: u64) -> Option<ID3D12Resource> {
    let made = Box::into_raw(Box::new(Reclaim {
        methods: &RECLAIM.0,
        references: AtomicU32::new(1),
        piece,
        small,
    }));
    // SAFETY: a COM object of ours with one reference, which this takes.
    let object = unsafe { IUnknown::from_raw(made.cast()) };
    // SAFETY: both objects are live; on success the texture takes a reference.
    if let Err(error) = unsafe { texture.SetPrivateDataInterface(&KEY, &object) } {
        static WARNED: std::sync::Once = std::sync::Once::new();
        WARNED.call_once(|| {
            tracing::warn!(%error, "a texture in a block could not take its give-back; let go, its piece back in the pool")
        });
        // Not published or used yet: gone before the callback, whose last reference gives the
        // piece back.
        drop(texture);
        return None;
    }
    Some(texture)
}

/// A texture of `desc` (no target, depth or unordered access) in a block;
/// `None`: not pooled, or the host refused.
///
/// # Safety
/// `desc` is a valid description.
pub(crate) unsafe fn texture(
    device: &ID3D12Device,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<ID3D12Resource> {
    if !on() {
        return None;
    }
    // Small textures lie at multiples of 4 KiB where the host allows it
    // (the top mip is 64 KiB at most) and [`small_placement`] says so: 64 KiB
    // each otherwise.
    // SAFETY: the caller's description.
    let mut d = unsafe { *desc };
    d.Alignment = if small_placement() {
        u64::from(D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT)
    } else {
        0
    };
    // SAFETY: plain queries.
    let mut info = unsafe { device.GetResourceAllocationInfo(0, &[d]) };
    if info.SizeInBytes == u64::MAX || info.Alignment != d.Alignment {
        d.Alignment = 0;
        info = unsafe { device.GetResourceAllocationInfo(0, &[d]) };
    }
    if info.SizeInBytes == u64::MAX {
        return None;
    }
    // For the census ([`stats_on`]): what its piece would be at multiples of
    // 4 KiB, if it does not lie at those and the host would have it there.
    let small =
        if stats_on() && info.Alignment > u64::from(D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT) {
            // SAFETY: the caller's description.
            let mut at = unsafe { *desc };
            at.Alignment = u64::from(D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT);
            // SAFETY: a plain query.
            let there = unsafe { device.GetResourceAllocationInfo(0, &[at]) };
            if there.SizeInBytes != u64::MAX && there.Alignment == at.Alignment {
                there.SizeInBytes
            } else {
                0
            }
        } else {
            0
        };
    let make = || {
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: BLOCK,
            Properties: D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            },
            Alignment: 0,
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES | crate::host::not_resident(),
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain creation.
        if let Err(e) = unsafe { device.CreateHeap(&desc, &mut heap) } {
            crate::residency::allocation_error(&e);
            tracing::warn!(error = %e, "no block of texture memory");
        }
        if let Some(h) = &heap
            && let Err(e) =
                crate::host::resident(device, h).and_then(|()| crate::host::mapped(device))
        {
            tracing::warn!(error = %e, "a block of texture memory is not resident");
            return None;
        }
        heap
    };
    // (`VICTORY_POOL_GROW_UNLOCKED=1`: blocks are made with the lock let go.)
    let taken = if grow_unlocked() {
        take_from(
            &TEXTURES,
            info.SizeInBytes,
            info.Alignment.max(1),
            Ripe::now,
            make,
        )
    } else {
        lock(&TEXTURES).take_ripe(
            info.SizeInBytes,
            info.Alignment.max(1),
            now(),
            Ripe::now(),
            make,
        )
    };
    #[cfg_attr(not(feature = "diagnostics"), allow(unused_variables))]
    let (piece, heap, again) = taken?;
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: the piece is no one else's; the heap lives while a piece of
    // it is taken.
    let result =
        unsafe { device.CreatePlacedResource(&heap, piece.start, &d, state, None, &mut made) };
    match (result, made) {
        (Ok(()), Some(made)) => {
            counted(piece, small, true);
            let made = give_back_with(made, piece, small)?;
            made_now(&made);
            #[cfg(feature = "diagnostics")]
            {
                crate::book::made(&made, || "a texture in a block".into());
                where_the_card_reads(&heap, &made, piece);
                crate::book::block(&heap, &made, piece.start, BLOCK);
                crate::book::note(made.as_raw() as usize, || {
                    let block = lock(&TEXTURES)
                        .blocks
                        .get(piece.block)
                        .and_then(Option::as_ref)
                        .map(|b| (b.made, b.since));
                    let (submission, since) = block.unwrap_or_default();
                    format!(
                        "; piece {:#x}+{:#x} of block {} {:#x} made {:.1} s before it at submission {submission}, used before: {again}, made at submissions {:?}",
                        piece.start,
                        piece.len,
                        piece.block,
                        heap.as_raw() as usize,
                        now().saturating_sub(since) as f64 / 1e3,
                        crate::host::submissions()
                    )
                });
            }
            Some(made)
        }
        _ => {
            lock(&TEXTURES).give(piece, now());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_census_counts_what_is_free_resting_and_how_full_blocks_are() {
        let mut pool: Pool<u32> = Pool::new(2);
        let (kept, ..) = pool.take(BLOCK / 2, 64 << 10, 0, || Some(1)).unwrap();
        let (given, ..) = pool.take(1 << 20, 64 << 10, 0, || Some(1)).unwrap();
        assert_eq!((kept.start, given.start), (0, BLOCK / 2));
        let c = pool.census();
        assert_eq!((c.blocks, c.empty, c.ranges, c.resting), (1, 0, 1, 0));
        assert_eq!(c.free, BLOCK / 2 - (1 << 20));
        assert_eq!(c.full, [0, 0, 1, 0]);
        // A piece given back rests: neither held nor free.
        pool.give(given, 0);
        let c = pool.census();
        assert_eq!(
            (c.resting, c.free, c.full),
            (1 << 20, BLOCK / 2 - (1 << 20), [0, 0, 1, 0])
        );
        pool.reclaim(REST, 2, false);
        let c = pool.census();
        assert_eq!(
            (c.resting, c.free, c.ranges, c.largest, c.wide),
            (0, BLOCK / 2, 1, BLOCK / 2, BLOCK / 2)
        );
        assert_eq!(c.full, [0, 0, 1, 0]);
    }

    #[test]
    fn reusable_bytes_exclude_reserved_and_resting_pieces() {
        let mut pool = Pool::new(SPARE);
        let (piece, _, _) = pool.take(BLOCK / 2, 1, 0, || Some(1)).unwrap();
        // A piece is reserved before CreatePlacedResource can succeed.
        assert_eq!(pool.reusable_bytes(0), BLOCK / 2);
        pool.give(piece, 0);
        assert_eq!(pool.reusable_bytes(REST - 1), BLOCK / 2);
        // A budget query alone makes the rested piece available again.
        assert_eq!(pool.reusable_bytes(REST), BLOCK);
        pool.reclaim(REST, 0, true);
        assert_eq!(pool.reusable_bytes(REST), 0);
    }

    #[test]
    fn reusable_bytes_track_alignment_and_block_slot_reuse() {
        let mut pool = Pool::new(SPARE);
        let (first, _, _) = pool.take(100, 64, 0, || Some(1)).unwrap();
        let (second, _, _) = pool.take(100, 64, 0, || Some(1)).unwrap();
        assert_eq!((first.start, second.start), (0, 128));
        assert_eq!(pool.reusable_bytes(0), BLOCK - 200);
        // Alignment padding remains available to smaller allocations.
        let (padding, _, _) = pool.take(28, 4, 0, || None).unwrap();
        assert_eq!(padding.start, 100);
        assert_eq!(pool.reusable_bytes(0), BLOCK - 228);
        for piece in [first, second, padding] {
            pool.give(piece, 0);
        }
        pool.reclaim(REST, 0, true);
        assert_eq!(pool.reusable_bytes(REST), 0);
        let (next, _, _) = pool.take(512, 512, REST, || Some(2)).unwrap();
        assert_eq!(next.block, first.block);
        assert_eq!(pool.reusable_bytes(REST), BLOCK - 512);
    }

    #[test]
    fn reusable_bytes_match_free_ranges_through_allocation_and_reclaim() {
        let mut pool = Pool::new(SPARE);
        let mut held = VecDeque::new();
        for tick in 0..400 {
            let now = tick * 100;
            let size = (tick % 7 + 1) * 65536;
            let ripe = Ripe {
                started: tick,
                finished: tick.saturating_sub(2),
                ahead: 2,
            };
            let (piece, _, _) = pool.take_ripe(size, 65536, now, ripe, || Some(1)).unwrap();
            held.push_back(piece);
            if held.len() > 7 {
                pool.give(held.pop_front().unwrap(), now);
            }
            let reusable = pool.reusable_bytes(now);
            let free: u64 = pool
                .blocks
                .iter()
                .flatten()
                .flat_map(|b| b.free.0.values())
                .sum();
            assert_eq!(reusable, free, "tick {tick}");
        }
        for piece in held {
            pool.give(piece, 40000);
        }
        pool.reclaim(40000 + REST, 0, true);
        assert_eq!(pool.reusable_bytes(40000 + REST), 0);
        assert_eq!(pool.unavailable, 0);
    }

    #[test]
    fn a_failed_block_is_not_retried_for_each_small_upload() {
        let mut pool: Pool<u32> = Pool::new(2);
        let calls = std::cell::Cell::new(0);
        let refuse = || {
            calls.set(calls.get() + 1);
            None
        };
        for size in [704008, 179720, 179720, 24080, 48648, 524288, 89616, 351760] {
            assert!(pool.take(size, 512, 12, refuse).is_none());
        }
        assert_eq!(calls.get(), 1);
        assert!(pool.take(24080, 512, 1012, || Some(1)).is_some());
    }

    #[test]
    fn budget_tick_reclaims_idle_blocks_without_reusing_live_or_resting_pieces() {
        let mut pool = Pool::new(STAGING_KEPT);
        let (held, _, _) = pool.take(BLOCK / 2, 1, 0, || Some(1)).unwrap();
        let (resting, _, _) = pool.take(BLOCK / 2, 1, 0, || Some(2)).unwrap();
        pool.give(resting, 0);
        for i in 0..12 {
            pool.add(i, 0);
        }
        pool.reclaim(0, SPARE_KEPT, true);
        assert_eq!(pool.blocks(), STAGING_KEPT + 1);
        pool.reclaim(REST - 1, SPARE, true);
        assert_eq!(pool.blocks(), SPARE + 1);
        assert_eq!(pool.resting.len(), 1);
        pool.reclaim(REST, 0, true);
        assert_eq!(pool.blocks(), 1);
        assert!(pool.resting.is_empty());
        pool.give(held, REST);
        pool.reclaim(2 * REST, 0, true);
        assert_eq!(pool.blocks(), 0);
    }

    /// Blocks to be emptied: the emptiest at most half full, as many as are
    /// needed and as the others have room for; a mark stays until its block is empty or nothing is needed,
    /// and no piece is cut from a marked block while another has room.
    #[test]
    fn sparse_blocks_are_marked_and_kept_out_of_new_pieces() {
        let mut pool = Pool::new(SPARE_KEPT);
        // Block 0 half full, 1 a quarter, 2 an eighth, 3 empty.
        pool.take(BLOCK / 2, 1, 0, || Some(0)).unwrap();
        for i in 1..4 {
            pool.add(i, 0);
        }
        let mut cut = |block: usize, len: u64| {
            let start = pool.blocks[block]
                .as_mut()
                .unwrap()
                .free
                .take(len, 1)
                .unwrap();
            pool.unavailable += len;
            Piece { block, start, len }
        };
        let quarter = cut(1, BLOCK / 4);
        let eighth = cut(2, BLOCK / 8);
        // Nothing needed: nothing marked.
        assert_eq!(pool.drain(0, 0), (vec![false; 4], 0));
        // One block's worth: the emptiest that holds something.
        assert_eq!(
            pool.drain(BLOCK, 0),
            (vec![false, false, true, false], BLOCK / 8)
        );
        // The same need again: the same block, no other.
        assert_eq!(
            pool.drain(BLOCK, 0),
            (vec![false, false, true, false], BLOCK / 8)
        );
        // More than the sparse ones are: both of them, and not the third,
        // whose half would not fit what the unmarked ones have free.
        assert_eq!(
            pool.drain(8 * BLOCK, 0),
            (vec![false, true, true, false], BLOCK / 4 + BLOCK / 8)
        );
        // A new piece that fits the dense block goes there, not in a
        // marked one.
        let (piece, ..) = pool.take(BLOCK / 8, 1, 0, || None).unwrap();
        assert_eq!(piece.block, 0);
        // Those that do not fit it take the empty one.
        for _ in 0..2 {
            let (piece, ..) = pool.take(BLOCK / 2, 1, 0, || None).unwrap();
            assert_eq!(piece.block, 3);
        }
        // And with no other room, a marked one before a new block.
        let (piece, ..) = pool
            .take(BLOCK / 2, 1, 0, || panic!("a block was made"))
            .unwrap();
        assert_eq!(piece.block, 1);
        pool.give(piece, 0);
        // A marked block that came empty loses its mark and goes as a spare.
        pool.give(eighth, 0);
        pool.reclaim(REST, 0, true);
        assert!(pool.blocks[2].is_none());
        assert_eq!(
            pool.drain(BLOCK, REST),
            (vec![false, true, false, false], BLOCK / 4)
        );
        // A mark that did not empty its block goes after a while, and the
        // block is passed over for a while more (the others are too full
        // to be marked: more than half, or all of it); then it is marked
        // again.
        assert_eq!(
            pool.drain(BLOCK, MARKED_MS - 1),
            (vec![false, true, false, false], BLOCK / 4)
        );
        assert_eq!(pool.drain(BLOCK, MARKED_MS), (vec![false; 4], 0));
        assert_eq!(
            pool.drain(BLOCK, MARKED_MS + PASSED_MS - 1),
            (vec![false; 4], 0)
        );
        assert_eq!(
            pool.drain(BLOCK, MARKED_MS + PASSED_MS),
            (vec![false, true, false, false], BLOCK / 4)
        );
        // Nothing needed any more: the mark goes, the block stays.
        assert_eq!(pool.drain(0, MARKED_MS + PASSED_MS), (vec![false; 4], 0));
        assert_eq!(pool.blocks(), 3);
        pool.give(quarter, REST);
    }

    /// A piece goes in the fullest block that has room for it, not the first
    /// by index, so that the emptier blocks can empty and go back; a block
    /// too full for it is passed over, and equal ones go by index.
    #[test]
    fn a_piece_goes_in_the_fullest_block_with_room() {
        let mut pool: Pool<u32> = Pool::new(SPARE_KEPT);
        for i in 0..3 {
            pool.add(i, 0);
        }
        let mut cut = |block: usize, len: u64| {
            pool.blocks[block]
                .as_mut()
                .unwrap()
                .free
                .take(len, 1)
                .unwrap();
            pool.unavailable += len;
        };
        // Block 0 an eighth full, 1 three quarters, 2 seven eighths.
        cut(0, BLOCK / 8);
        cut(1, 3 * BLOCK / 4);
        cut(2, 7 * BLOCK / 8);
        let take = |pool: &mut Pool<u32>, len| {
            pool.take(len, 1, 0, || panic!("a block was made"))
                .unwrap()
                .0
                .block
        };
        assert_eq!(take(&mut pool, BLOCK / 16), 2);
        // Block 2 has an eighth less a sixteenth: a quarter goes in 1.
        assert_eq!(take(&mut pool, BLOCK / 4), 1);
        // 1 is full now; 2 still has a sixteenth.
        assert_eq!(take(&mut pool, BLOCK / 16), 2);
        assert_eq!(take(&mut pool, BLOCK / 2), 0);
        // The free bytes kept with the ranges are those of the ranges.
        for b in pool.blocks.iter().flatten() {
            assert_eq!(b.free.bytes(), b.free.0.values().sum::<u64>());
        }
    }

    #[test]
    fn ranges_are_cut_aligned_and_join_again() {
        let mut r = Ranges::new(1024);
        assert_eq!(r.take(100, 64), Some(0));
        assert_eq!(r.take(100, 64), Some(128));
        assert_eq!(r.take(28, 4), Some(100));
        assert_eq!(r.take(2000, 4), None);
        r.give(128, 100);
        r.give(0, 100);
        assert!(!r.whole(1024));
        r.give(100, 28);
        assert!(r.whole(1024));
    }

    /// A small piece takes the tightest hole, not the lowest range that fits:
    /// the big ranges stay whole for big pieces, and the holes can join into
    /// a whole block to give back. (From foxhound b90bb90, hatefulpineapple.)
    #[test]
    fn a_small_piece_takes_the_tightest_hole() {
        let mut r = Ranges::new(4096);
        assert_eq!(r.take(2048, 1), Some(0));
        assert_eq!(r.take(256, 1), Some(2048));
        assert_eq!(r.take(1536, 1), Some(2304));
        r.give(0, 2048);
        // Free: the big [0, 2048) and the exact hole [3840, 4096).
        // The lowest place is 0; the tightest is the hole.
        assert_eq!(r.take(256, 1), Some(3840));
        // The big range is untouched.
        assert_eq!(r.take(2048, 1), Some(0));
        // A tie goes to the lowest: equal holes, the first taken.
        let mut t = Ranges::new(1024);
        for _ in 0..3 {
            t.take(256, 1);
        }
        t.give(0, 256);
        t.give(512, 256);
        assert_eq!(t.take(128, 1), Some(0));
    }

    /// At most half of what is left below 85 % of the budget, in blocks,
    /// the ends kept as they are (#94).
    #[test]
    fn spares_follow_the_cards_headroom() {
        const GIB: u64 = 1 << 30;
        let budget_of = |gib: u64| gib * GIB;
        // A 24 GB card 10 GB in keeps all 64 blocks.
        assert_eq!(
            spares(Some([budget_of(24), budget_of(10), 0, 0]), true),
            SPARE_KEPT
        );
        // A 16 GB card 12 GB in: half of the ~1.6 GB left below 85 %, in
        // 64 MiB blocks, is 12 blocks, not 4 GiB of them.
        assert_eq!(spares(Some([budget_of(16), budget_of(12), 0, 0]), true), 12);
        // Past 85 %, or told not to keep, or nothing reported: the fewest.
        assert_eq!(
            spares(Some([budget_of(16), budget_of(15), 0, 0]), true),
            SPARE
        );
        assert_eq!(
            spares(Some([budget_of(16), budget_of(12), 0, 0]), false),
            SPARE
        );
        assert_eq!(spares(None, true), SPARE);
    }

    #[test]
    fn pieces_never_overlap_and_rest_before_they_are_used_again() {
        let mut pool: Pool<u32> = Pool::new(SPARE);
        let made = std::cell::Cell::new(0);
        let make = || {
            made.set(made.get() + 1);
            Some(made.get())
        };
        let mut taken: Vec<Piece> = Vec::new();
        for i in 0..500u64 {
            let (p, _, again) = pool.take(65536 * (1 + i % 7), 65536, 0, make).unwrap();
            assert!(!again);
            assert!(taken.iter().all(|q| q.block != p.block
                || p.start + p.len <= q.start
                || q.start + q.len <= p.start));
            taken.push(p);
        }
        let blocks = pool.blocks();
        assert!(blocks >= 2);
        // Given back at 10: not used again before 10 + REST.
        let first = taken[0];
        pool.give(first, 10);
        let (p, _, _) = pool.take(first.len, 65536, 10 + REST - 1, make).unwrap();
        assert_ne!((p.block, p.start), (first.block, first.start));
        let (q, _, again) = pool.take(first.len, 65536, 10 + REST, make).unwrap();
        assert_eq!((q.block, q.start, again), (first.block, first.start, true));
        // Everything back: the empty blocks past the spare ones go.
        for p in taken.drain(1..).chain([p, q]) {
            pool.give(p, 20);
        }
        pool.rested(20 + REST);
        assert_eq!(pool.blocks(), blocks.min(SPARE));
        // Too big for a block, and a block that cannot be made.
        assert!(pool.take(BLOCK, 65536, 30, make).is_none());
        let mut none: Pool<u32> = Pool::new(SPARE);
        assert!(none.take(65536, 65536, 0, || None).is_none());
    }

    /// `VICTORY_POOL_GROW_UNLOCKED=1` ([`take_from`]): a block is made with
    /// the pool's lock let go (making one waits for residency, up to a
    /// second near the card's budget), it is marked with the submissions
    /// begun after its making, a block made ahead is counted off again
    /// whether it was made or not, and the bytes taken are counted once.
    #[test]
    fn blocks_are_made_with_the_pool_let_go() {
        static POOL: Mutex<Pool<u64>> = Mutex::new(Pool::new(SPARE_KEPT));
        let made = std::cell::Cell::new(0u64);
        let make = || {
            assert!(
                POOL.try_lock().is_ok(),
                "a block was made with the pool's lock held"
            );
            made.set(made.get() + 1);
            Some(made.get())
        };
        // Ten more submissions begun for every block made: a mark taken
        // before a making would be ten lower.
        let ripe = || Ripe {
            started: made.get() * 10,
            finished: 0,
            ahead: 2,
        };
        let (piece, memory, again) = take_from(&POOL, BLOCK / 2, 65536, ripe, make).unwrap();
        assert_eq!((piece.start, memory, again), (0, 1, false));
        assert_eq!(made.get(), 2, "one more made ahead");
        {
            let p = lock(&POOL);
            let marks: Vec<u64> = p.blocks.iter().flatten().map(|b| b.made).collect();
            assert_eq!(marks, [10, 20]);
            assert_eq!(p.making_ahead, 0);
            assert_eq!(p.unavailable, BLOCK / 2);
        }
        // Block 2 is empty, so one more is made ahead; then that one fails.
        assert_eq!(take_from(&POOL, BLOCK / 2, 65536, ripe, make).unwrap().1, 1);
        assert_eq!(made.get(), 3);
        let refuse = || {
            assert!(
                POOL.try_lock().is_ok(),
                "a block was made with the pool's lock held"
            );
            None
        };
        let full = || Ripe {
            started: 100,
            finished: 100,
            ahead: 4,
        };
        assert!(
            take_from(&POOL, BLOCK / 2, 65536, full, refuse).is_some(),
            "cut from a block there is"
        );
        let mut p = lock(&POOL);
        assert_eq!(p.making_ahead, 0, "a block not made is counted off");
        assert!(
            !p.may_grow(now()),
            "and blocks are not asked for again at once"
        );
        assert_eq!(p.reusable_bytes(now()), 3 * BLOCK - 3 * (BLOCK / 2));
    }

    /// Threads that place textures at once, some of them making new blocks
    /// (outside the pool's lock with `VICTORY_POOL_GROW_UNLOCKED=1`,
    /// [`take_from`]; under it otherwise), get every texture, each in a
    /// piece of its own. (From VIctory-NVIDIA feb15383, 0xkn0wh3r3.)
    #[test]
    #[ignore = "takes about 768 MiB of the card's memory; run alone"]
    fn threads_that_place_textures_at_once_make_blocks_and_keep_their_pieces_apart() {
        let Some(host) = crate::host::host() else {
            return;
        };
        // 4 MiB each: 16 to a block, so 8 threads of 24 need new blocks
        // while others place theirs.
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 1024,
            Height: 1024,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        let made: Vec<ID3D12Resource> = std::thread::scope(|s| {
            let threads: Vec<_> = (0..8)
                .map(|_| {
                    s.spawn(|| {
                        (0..24)
                            // SAFETY: a valid description.
                            .filter_map(|_| unsafe {
                                texture(&host.device, &desc, D3D12_RESOURCE_STATE_COMMON)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            threads
                .into_iter()
                .flat_map(|t| t.join().unwrap())
                .collect()
        });
        assert_eq!(made.len(), 8 * 24, "every texture was placed");
        // Each texture's piece is its own: what is taken of the blocks
        // covers them all.
        let pool = lock(&TEXTURES);
        let mut held = 0;
        for block in pool.blocks.iter().flatten() {
            let free: u64 = block.free.0.values().sum();
            held += BLOCK - free;
        }
        drop(pool);
        assert!(
            held >= 8 * 24 * (4 << 20),
            "the pieces held cover every texture"
        );
        drop(made);
        // SAFETY: plain query.
        assert!(unsafe { host.device.GetDeviceRemovedReason() }.is_ok());
        assert_eq!(host.log_messages(), None, "the debug layer found an error");
    }

    /// Threads that stage at once, some making new staging blocks (outside
    /// the pool's lock with `VICTORY_POOL_GROW_UNLOCKED=1`), each get pieces
    /// of their own that begin as zeros.
    /// (From VIctory-NVIDIA feb15383, 0xkn0wh3r3.)
    #[test]
    #[ignore = "takes about 512 MiB of upload memory; run alone"]
    fn threads_that_stage_at_once_get_zeroed_pieces_of_their_own() {
        let Some(host) = crate::host::host() else {
            return;
        };
        const BYTES: usize = 8 << 20;
        // Bytes looked at: upload memory is write-combined, and the CPU
        // reads it slowly. One in every 4 KiB, and the last.
        // SAFETY (of the read): `data` is a piece's mapping of `BYTES` bytes.
        let looked = |data: *mut u8| {
            (0..BYTES)
                .step_by(4096)
                .chain([BYTES - 1])
                .map(move |i| unsafe { *data.add(i) })
        };
        std::thread::scope(|s| {
            for t in 0..8u8 {
                s.spawn(move || {
                    // 8 of 8 MiB a thread: 64 MiB each, so new blocks are made.
                    let pieces: Vec<_> =
                        (0..8).filter_map(|_| staging(host, BYTES as u64)).collect();
                    assert_eq!(pieces.len(), 8);
                    for (_, _, _, data) in &pieces {
                        // SAFETY: the piece's mapping, ours alone.
                        unsafe {
                            assert!(looked(*data).all(|b| b == 0), "a piece is not zeros");
                            std::ptr::write_bytes(*data, t + 1, BYTES);
                        }
                    }
                    for (_, _, _, data) in &pieces {
                        assert!(
                            looked(*data).all(|b| b == t + 1),
                            "another thread wrote this piece"
                        );
                    }
                });
            }
        });
    }

    #[test]
    fn pieces_come_from_blocks_older_than_the_lists_that_run() {
        let mut pool: Pool<u64> = Pool::new(SPARE_KEPT);
        let made = std::cell::Cell::new(0);
        let make = || {
            made.set(made.get() + 1);
            Some(made.get())
        };
        let at = |started, finished| Ripe {
            started,
            finished,
            ahead: 2,
        };
        let take =
            |pool: &mut Pool<u64>, ripe| pool.take_ripe(BLOCK / 2, 65536, 0, ripe, make).unwrap().1;
        // Nothing runs: at once, and two are made ahead, one a time.
        assert_eq!(take(&mut pool, at(0, 0)), 1);
        assert_eq!(made.get(), 2);
        assert_eq!(take(&mut pool, at(0, 0)), 1);
        assert_eq!(made.get(), 3);
        // 4 is made while submission 5 runs.
        assert_eq!(take(&mut pool, at(5, 4)), 2);
        assert_eq!(made.get(), 4);
        assert_eq!(take(&mut pool, at(5, 4)), 2);
        assert_eq!(take(&mut pool, at(6, 4)), 3);
        assert_eq!(take(&mut pool, at(6, 4)), 3);
        // None is ripe: the oldest; it is ripe once 5 has finished.
        assert_eq!(take(&mut pool, at(7, 4)), 4);
        assert_eq!(take(&mut pool, at(7, 5)), 4);
        // A whole block's worth too.
        assert_eq!(
            pool.take_ripe(BLOCK, 65536, 0, at(8, 7), make).unwrap().1,
            5
        );
        // Off: the first with room, whatever its age, none ahead.
        let n = made.get();
        assert_eq!(pool.take(BLOCK / 2, 65536, 0, make).unwrap().1, 6);
        assert_eq!(made.get(), n);
        assert!(pool.take(BLOCK, 65536, 0, make).is_none());
    }

    /// A texture placed in a heap holds no reference to it that its count
    /// shows (this host, 2026-11-25: 1 before placing, 1 with the texture):
    /// the pool must not count on one, and does not (a block goes only with
    /// every piece back and rested, [`Pool::rested`]). Said here, and the
    /// count is the same again once the texture went.
    #[test]
    fn a_placed_texture_holds_its_heap() {
        let Some(host) = crate::host::host() else {
            return;
        };
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: 1 << 20,
            Properties: D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            },
            Alignment: 0,
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES,
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain creation.
        unsafe { host.device.CreateHeap(&desc, &mut heap) }.unwrap();
        let heap = heap.unwrap();
        let before = crate::host::references(&heap);
        let texture_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 256,
            Height: 256,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: a live heap, a valid description.
        unsafe {
            host.device.CreatePlacedResource(
                &heap,
                0,
                &texture_desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut made,
            )
        }
        .unwrap();
        let made = made.unwrap();
        let held = crate::host::references(&heap);
        println!("heap references: {before} before placing, {held} with a texture in it");
        assert!(held >= before);
        drop(made);
        assert_eq!(crate::host::references(&heap), before);
    }

    /// A pooled texture's piece comes back when its last reference goes, not
    /// before; its staging piece begins as zeros.
    #[test]
    fn a_texture_gives_its_piece_back_when_it_goes() {
        let Some(host) = crate::host::host() else {
            return;
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 256,
            Height: 256,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        // SAFETY: a valid description.
        let Some(t) = (unsafe { texture(&host.device, &desc, D3D12_RESOURCE_STATE_COMMON) }) else {
            return;
        };
        assert_eq!(
            crate::host::references(&t),
            1,
            "what the texture holds is no reference to it"
        );
        let resting = || lock(&TEXTURES).resting.len();
        let before = resting();
        let other = t.clone();
        drop(t);
        assert_eq!(resting(), before);
        drop(other);
        assert_eq!(resting(), before + 1);
        // SAFETY: the piece's mapping, 4096 bytes of it ours.
        unsafe {
            let (piece, _, at, data) = staging(host, 4096).unwrap();
            assert!(at.is_multiple_of(512));
            std::ptr::write_bytes(data, 0xAB, 4096);
            drop(piece);
            lock(&STAGING).rested(u64::MAX);
            let (_piece, _, _, data) = staging(host, 4096).unwrap();
            assert!((0..4096).all(|i| *data.add(i) == 0));
            // SAFETY: plain query.
            assert!(host.device.GetDeviceRemovedReason().is_ok());
        }
    }

    #[test]
    fn sweep_reclaims_empty_spares_without_new_allocations() {
        let mut pool: Pool<u32> = Pool::new(SPARE_KEPT);
        let mut pieces = Vec::new();
        for n in 1u32..=5 {
            let (piece, _, _) = pool.take(BLOCK / 2, 512, 0, || Some(n)).unwrap();
            pieces.push(piece);
            // Force a fresh block each time so 5 blocks exist.
            let (other, _, _) = pool.take(BLOCK / 2, 512, 0, || unreachable!()).unwrap();
            pool.give(other, 0);
        }
        pool.rested(REST + 1);
        assert_eq!(pool.blocks(), 5);

        // Return all pieces while `take` is no longer called (as when room is tight).
        for piece in pieces {
            pool.give(piece, 0);
        }
        // Dropping the limit below `SPARE_KEPT` and sweeping releases empty blocks down to `SPARE`.
        pool.reclaim(REST + 1, SPARE, true);
        assert_eq!(pool.blocks(), SPARE);
    }
}
