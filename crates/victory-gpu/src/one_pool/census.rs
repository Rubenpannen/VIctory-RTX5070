//! What the title's buffer uses would ask of the one pool (`crate::one_pool`),
//! counted while the title runs as it does today: nothing here changes what
//! a draw reads.
//!
//! `VICTORY_ONE_POOL_CENSUS=1`, diagnostics builds only; off otherwise. With
//! the frame line it says:
//!
//! - how much of the title's address space buffer uses name: the 64 KiB
//!   pages named since the line before, and since the start. That is the
//!   card memory the one pool needs (today's copies overlap, so their sizes do
//!   not say it), and what its resident cap must hold;
//! - in how many of the one pool's GiB buffers those pages lie, and how many
//!   asks cross a GiB line: such a view cannot lie in one reserved buffer
//!   and would keep a copy of its own;
//! - the asks without a length (root views). Such an ask names the page of
//!   its address only, so the pages named are a floor; a second figure
//!   gives each of them [`REACH`] bytes, as a window outside buffers has
//!   today, and is nearer a ceiling;
//! - where the constant buffers of fresh tables lie: on 256 bytes (a plain
//!   host constant view on the one pool), on 16 (a raw view), on 4 (a raw
//!   view and an offset handed to the shader), or on none of them. Today
//!   each is copied into list memory at every submission, but for those a
//!   copy at its place wrote, which are counted with the rest. The same for
//!   root constant buffers, of which those off 256 bytes are copied today;
//! - the buffer views that are off their copy's elements
//!   (`shadow::exact`), by the same lines of their address (what decides
//!   for a view is its address in its element's size: the lines say how
//!   many a raw view or a dword offset could serve, not how many fit);
//! - the pages shaders are declared to write at draws and dispatches
//!   (`Shadow::gpu_writes`; copies at their place and steps done on the
//!   card declare theirs elsewhere and are not in it), and how many of the
//!   pages named lie under such a declaration: those need the CPU's bytes
//!   kept beside the one pool, to send only the dwords the title changed.
//!
//! Not counted yet: the bytes that would go up per submission (the changed
//! parts of resident pages, and of the pages a list names), and the pages
//! shaders wrote that the title's CPU reads afterwards. The second needs
//! guards on those pages, which is the last phase's own machinery.
//!
//! What it costs: four bitmaps of 2 MiB (a bit a page of the 2^40 bytes of
//! title address space), and a few atomic stores per ask.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::{ARENA, PAGE, SPACE};

/// Words of a bitmap with a bit per page of the title's address space.
const WORDS: usize = (SPACE / PAGE / 64) as usize;
/// Words of a bitmap that are one arena's.
const ARENA_WORDS: usize = (ARENA / PAGE / 64) as usize;

/// `VICTORY_ONE_POOL_CENSUS=1` (diagnostics builds): the census is taken.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cfg!(feature = "diagnostics") && std::env::var_os("VICTORY_ONE_POOL_CENSUS").is_some_and(|v| v == "1"))
}

/// What an ask without a length is counted as reaching, for the second
/// figure of the pages named: a window outside buffers (`shadow::WINDOW`).
const REACH: u64 = 4 << 20;

/// The pages buffer uses named since the start (and those with [`REACH`]
/// for the asks without a length) and since the last line, and the pages
/// shaders were declared to write since the last line.
struct Maps {
    ever: Box<[AtomicU64]>,
    reach: Box<[AtomicU64]>,
    lately: Box<[AtomicU64]>,
    written: Box<[AtomicU64]>,
}

fn maps() -> &'static Maps {
    static MAPS: OnceLock<Maps> = OnceLock::new();
    let map = || (0..WORDS).map(|_| AtomicU64::new(0)).collect::<Box<[AtomicU64]>>();
    MAPS.get_or_init(|| Maps { ever: map(), reach: map(), lately: map(), written: map() })
}

const ASKS: usize = 0;
const ASKS_UNSIZED: usize = 1;
const ASKS_OUTSIDE: usize = 2;
const ASKS_ACROSS: usize = 3;
const ASKS_BYTES: usize = 4;
/// Four counters each, by [`line_of`]: constants of tables, views off
/// their copy's elements.
const CONSTANTS: usize = 5;
const EXACT: usize = 9;
const CONSTANT_BYTES: usize = 13;
const WRITES: usize = 14;
const WRITE_BYTES: usize = 15;
/// Four more by [`line_of`]: root constant buffers.
const ROOTS: usize = 16;
const COUNTERS: usize = 20;

/// Since the last line.
static STATS: [AtomicU64; COUNTERS] = [const { AtomicU64::new(0) }; COUNTERS];

/// The widest of the lines host views begin on that `address` lies on:
/// 0 on 256 bytes (a constant view), 1 on 16 (a raw view), 2 on 4 (a
/// dword), 3 on none.
fn line_of(address: u64) -> usize {
    if address.is_multiple_of(256) {
        0
    } else if address.is_multiple_of(16) {
        1
    } else if address.is_multiple_of(4) {
        2
    } else {
        3
    }
}

/// The first and last page of `[address, address + len)`, or `None` for a
/// range that does not lie in the title's address space.
fn pages(address: u64, len: u64) -> Option<(u64, u64)> {
    let end = address.checked_add(len.max(1))?;
    (end <= SPACE).then_some((address / PAGE, (end - 1) / PAGE))
}

/// Whether a range of those pages crosses a line between two arenas.
fn across(first: u64, last: u64) -> bool {
    first / (ARENA / PAGE) != last / (ARENA / PAGE)
}

/// Sets the bits `first..=last` of `map` (a bit a page).
fn mark(map: &[AtomicU64], first: u64, last: u64) {
    let (first_word, last_word) = ((first / 64) as usize, (last / 64) as usize);
    for word in first_word..=last_word.min(map.len().saturating_sub(1)) {
        let low = if word == first_word { first % 64 } else { 0 };
        let high = if word == last_word { last % 64 } else { 63 };
        let bits = (u64::MAX >> (63 - (high - low))) << low;
        // (Read first: nearly every ask names pages that are marked.)
        if map[word].load(Relaxed) & bits != bits {
            map[word].fetch_or(bits, Relaxed);
        }
    }
}

/// A buffer use asks for the copy of `[address, address + len)`
/// (`shadow::lookup`); a `len` of 0 or 1 is an ask without a length.
#[inline]
pub(crate) fn asked(address: u64, len: u64) {
    if on() {
        count_ask(address, len);
    }
}

fn count_ask(address: u64, len: u64) {
    STATS[ASKS].fetch_add(1, Relaxed);
    if len <= 1 {
        STATS[ASKS_UNSIZED].fetch_add(1, Relaxed);
    } else {
        STATS[ASKS_BYTES].fetch_add(len, Relaxed);
    }
    let Some((first, last)) = pages(address, len) else {
        STATS[ASKS_OUTSIDE].fetch_add(1, Relaxed);
        return;
    };
    if across(first, last) {
        STATS[ASKS_ACROSS].fetch_add(1, Relaxed);
    }
    let maps = maps();
    mark(&maps.ever, first, last);
    mark(&maps.lately, first, last);
    mark(&maps.reach, first, if len <= 1 { reached(address) } else { last });
}

/// The last page an ask without a length at `address` (which lies in the
/// title's address space) is counted as reaching.
fn reached(address: u64) -> u64 {
    (address.saturating_add(REACH).min(SPACE) - 1) / PAGE
}

/// A root constant buffer at `address` (`draw.rs` `root_view`): bound in
/// its copy if it lies on 256 bytes there, copied into list memory if not.
#[inline]
pub(crate) fn root_constant(address: u64) {
    if on() {
        STATS[ROOTS + line_of(address)].fetch_add(1, Relaxed);
    }
}

/// A fresh table's entry is a constant buffer of `size` bytes at `address`
/// (`draw.rs`): copied into list memory, or filled on the card behind the
/// copy at its place that wrote it.
#[inline]
pub(crate) fn constant(address: u64, size: u32) {
    if on() {
        STATS[CONSTANTS + line_of(address)].fetch_add(1, Relaxed);
        STATS[CONSTANT_BYTES].fetch_add(u64::from(size), Relaxed);
    }
}

/// A buffer view asks for a copy of its own bytes (`shadow::exact`).
#[inline]
pub(crate) fn exact(address: u64) {
    if on() {
        STATS[EXACT + line_of(address)].fetch_add(1, Relaxed);
    }
}

/// Shaders are declared to write `[address, address + len)`
/// (`Shadow::gpu_writes`).
#[inline]
pub(crate) fn written(address: u64, len: u64) {
    if on() {
        STATS[WRITES].fetch_add(1, Relaxed);
        STATS[WRITE_BYTES].fetch_add(len, Relaxed);
        if let Some((first, last)) = pages(address, len) {
            mark(&maps().written, first, last);
        }
    }
}

/// What the bitmaps hold: pages named since the start, the same with a
/// reach for the asks without a length, since the last line, declared
/// written since the last line, of those the ones named since the last
/// line too; the arenas with a page named since the start, and the most
/// pages named in one of them.
#[derive(Debug, Default, PartialEq)]
struct Tally {
    ever: u64,
    reach: u64,
    lately: u64,
    written: u64,
    written_named: u64,
    arenas: u64,
    fullest: u64,
}

/// Counts the bitmaps and empties the two that are per line.
fn tally(ever: &[AtomicU64], reach: &[AtomicU64], lately: &[AtomicU64], written: &[AtomicU64]) -> Tally {
    let mut t = Tally { reach: reach.iter().map(|w| u64::from(w.load(Relaxed).count_ones())).sum(), ..Default::default() };
    for (arena, words) in ever.chunks(ARENA_WORDS).enumerate() {
        let mut held = 0;
        for (i, word) in words.iter().enumerate() {
            let at = arena * ARENA_WORDS + i;
            let (e, l, w) = (word.load(Relaxed), lately[at].load(Relaxed), written[at].load(Relaxed));
            if e | l | w == 0 {
                continue;
            }
            // (What is marked between the load and the store is lost to
            // this line and the next: a census, not a ledger.)
            if l != 0 {
                lately[at].store(0, Relaxed);
            }
            if w != 0 {
                written[at].store(0, Relaxed);
            }
            held += u64::from(e.count_ones());
            t.lately += u64::from(l.count_ones());
            t.written += u64::from(w.count_ones());
            t.written_named += u64::from((w & l).count_ones());
        }
        if held > 0 {
            t.ever += held;
            t.arenas += 1;
            t.fullest = t.fullest.max(held);
        }
    }
    t
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    let s: Vec<u64> = STATS.iter().map(|s| s.swap(0, Relaxed)).collect();
    let maps = maps();
    let t = tally(&maps.ever, &maps.reach, &maps.lately, &maps.written);
    let mb = |pages: u64| (pages * PAGE) >> 20;
    let per = |n: u64| n as f64 / frames;
    tracing::info!(
        "the one pool's census (VICTORY_ONE_POOL_CENSUS=1): buffer uses named {} MB in 64 KiB pages since the last line and {} MB since the start \
         ({} MB if each ask without a length reaches 4 MiB), in {} of the one pool's GiB buffers (the fullest {} MB); \
         {:.0} asks a frame for {:.1} MB, of them {:.1} without a length, \
         {:.2} across a GiB line and {:.2} outside the title's address space",
        mb(t.lately),
        mb(t.ever),
        mb(t.reach),
        t.arenas,
        mb(t.fullest),
        per(s[ASKS]),
        s[ASKS_BYTES] as f64 / 1e6 / frames,
        per(s[ASKS_UNSIZED]),
        per(s[ASKS_ACROSS]),
        per(s[ASKS_OUTSIDE]),
    );
    tracing::info!(
        "the one pool's census: constant buffers of fresh tables per frame, by the line their address lies on: {:.0} on 256 bytes, \
         {:.0} on 16, {:.0} on 4, {:.0} on none of them ({:.2} MB); root constant buffers: {:.0} on 256 bytes, {:.0} on 16, {:.0} on 4, \
         {:.0} on none (those off 256 are copied); views off their copy's elements per frame: {:.1} on 256 bytes, {:.1} on 16, {:.1} on 4, \
         {:.1} on none; draws and dispatches declared {:.0} ranges a frame that shaders write ({:.1} MB as declared), \
         {} MB of pages since the last line, {} MB of them named by buffer uses in that time",
        per(s[CONSTANTS]),
        per(s[CONSTANTS + 1]),
        per(s[CONSTANTS + 2]),
        per(s[CONSTANTS + 3]),
        s[CONSTANT_BYTES] as f64 / 1e6 / frames,
        per(s[ROOTS]),
        per(s[ROOTS + 1]),
        per(s[ROOTS + 2]),
        per(s[ROOTS + 3]),
        per(s[EXACT]),
        per(s[EXACT + 1]),
        per(s[EXACT + 2]),
        per(s[EXACT + 3]),
        per(s[WRITES]),
        s[WRITE_BYTES] as f64 / 1e6 / frames,
        mb(t.written),
        mb(t.written_named),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(words: usize) -> Vec<AtomicU64> {
        (0..words).map(|_| AtomicU64::new(0)).collect()
    }

    fn bits(map: &[AtomicU64]) -> Vec<u64> {
        map.iter().map(|w| w.load(Relaxed)).collect()
    }

    /// A range of pages sets its own bits and no others, in one word, over
    /// two and over a whole one between.
    #[test]
    fn a_range_marks_its_pages() {
        let m = map(4);
        let (third, top) = (1u64 << 3, 3u64 << 62);
        mark(&m, 3, 3);
        assert_eq!(bits(&m), [third, 0, 0, 0]);
        mark(&m, 62, 65);
        assert_eq!(bits(&m), [third | top, 3, 0, 0]);
        mark(&m, 64, 64 * 3 + 1);
        assert_eq!(bits(&m), [third | top, u64::MAX, u64::MAX, 3]);
        // Another page, and one marked already.
        mark(&m, 0, 0);
        mark(&m, 3, 3);
        assert_eq!(bits(&m)[0], 1 | third | top);
        // Past the map's end: what lies in it.
        mark(&m, 64 * 3 + 60, 64 * 9);
        assert_eq!(bits(&m)[3], 3 | (0xf_u64 << 60));
    }

    /// A range's pages are those its first and last byte lie in; one
    /// without a length is the page of its address, and one that leaves
    /// the title's address space has none.
    #[test]
    fn the_pages_of_a_range() {
        assert_eq!(pages(0, 0), Some((0, 0)));
        assert_eq!(pages(PAGE - 1, 2), Some((0, 1)));
        assert_eq!(pages(3 * PAGE, PAGE), Some((3, 3)));
        assert_eq!(pages(SPACE - PAGE, PAGE), Some((SPACE / PAGE - 1, SPACE / PAGE - 1)));
        assert_eq!(pages(SPACE - PAGE, PAGE + 1), None);
        assert_eq!(pages(u64::MAX, 2), None);
    }

    /// Only a range with pages on both sides of a GiB line crosses it.
    #[test]
    fn a_range_across_a_line_between_arenas() {
        let per = ARENA / PAGE;
        assert!(!across(0, per - 1));
        assert!(across(per - 1, per));
        assert!(!across(per, 2 * per - 1));
        assert!(across(0, 3 * per));
    }

    #[test]
    fn the_line_an_address_lies_on() {
        assert_eq!([0, 256, 512].map(line_of), [0; 3]);
        assert_eq!([16, 240, 272].map(line_of), [1; 3]);
        assert_eq!([4, 12, 260].map(line_of), [2; 3]);
        assert_eq!([1, 2, 3, 257].map(line_of), [3; 4]);
    }

    /// The tally counts pages by bitmap and arena, and leaves only the
    /// pages named since the start.
    #[test]
    fn a_tally_counts_and_empties_what_is_per_line() {
        let [ever, reach, lately, written] = [(); 4].map(|()| map(2 * ARENA_WORDS));
        mark(&reach, 0, 40);
        let second = ARENA / PAGE;
        // Ten pages in the first arena, three of them named lately; two in
        // the second.
        mark(&ever, 0, 9);
        mark(&lately, 2, 4);
        mark(&ever, second + 70, second + 71);
        mark(&lately, second + 70, second + 70);
        // Written: two of the pages named lately, one that was not.
        mark(&written, 3, 5);
        let t = tally(&ever, &reach, &lately, &written);
        assert_eq!(t, Tally { ever: 12, reach: 41, lately: 4, written: 3, written_named: 2, arenas: 2, fullest: 10 });
        let again = tally(&ever, &reach, &lately, &written);
        assert_eq!(again, Tally { ever: 12, reach: 41, lately: 0, written: 0, written_named: 0, arenas: 2, fullest: 10 });
    }

    /// An ask without a length reaches 4 MiB from its address, and not
    /// past the end of the title's address space.
    #[test]
    fn the_reach_of_an_ask_without_a_length() {
        assert_eq!(reached(0), REACH / PAGE - 1);
        assert_eq!(reached(PAGE + 1), REACH / PAGE + 1);
        assert_eq!(reached(SPACE - PAGE), SPACE / PAGE - 1);
    }
}
