//! Landing by need: what shaders wrote comes back to title memory only where
//! the title's CPU touches it (`VICTORY_ONE_POOL_LAND_BY_NEED=1`; off by
//! default, and only for the pool's own copies, `VICTORY_ONE_POOL=1`, with the
//! relay).
//!
//! Every piece of 64 KiB a submission's shaders changed is fetched from the
//! card and merged into title memory, whether or not the title ever looks at
//! it there. `VICTORY_WC_NO_BACK` leaves out the pieces of memory the title
//! asked for write-combined, on the guess that it never reads such memory.
//! Here it is a rule, piece by piece:
//!
//! - **A piece cools.** After each landing of a piece its first 4 KiB page is
//!   taken out of the working set, and before the next landing Windows is
//!   asked whether it is back (as `one_pool::reads` counts). After
//!   [`QUIET`] landings in a row that found it untouched, the piece is
//!   **cold**: its title memory is made no-access, and from then on what
//!   shaders write of it is not fetched; the piece is **owed**.
//! - **A touch brings it back.** The first read or write of a cold piece
//!   faults into our handler (`watch`'s). The piece is opened and is **hot**
//!   for the rest of the run: it is landed at every flight again, as before.
//!   If it was owed, it goes with the relay's next fetch, which merges the
//!   card's bytes into title memory as any landing does; a thread of the
//!   title's waits for that, [`WAIT_MS`] at most.
//! - Only private, committed, read-write title memory cools (`inplace::
//!   private_whole`): views of the page pool have their own guards, which
//!   change their protection.
//! - Before the kernel writes title memory for the title (a file read), and
//!   when the title frees memory, what is cold there is opened
//!   (`watch::writing`, `kernel_writing`, `title_memory_freed`): the kernel
//!   does not fault into our handler.
//!
//! shortcut: a read of cold title memory by the kernel for the title (a file
//! write out of it) fails; nothing opens it first.
//! shortcut: a thread that is not waited for (a safe copy of ours, or one
//! that gave up after [`WAIT_MS`]) goes on with the title's bytes of before
//! the shaders' writes until the relay's next fetch has landed.
//! shortcut: a refresh of memory that is not write-watched takes its whole
//! range through our safe copy; where that meets a cold piece the piece is
//! opened by the fault and the copy goes on.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use crate::shadow::Shadow;

/// A piece: what is fetched and landed at a time, and the console's page.
const PIECE: usize = 64 << 10;
/// Landings in a row that found a piece untouched before it cools.
const QUIET: u8 = 8;
/// The longest a thread of the title's waits for an owed piece.
const WAIT_MS: u64 = 50;
/// For so long after a piece is opened a fault in it is one of the threads
/// that met it closed: they go on.
const OPENED_MS: u64 = 200;

/// `VICTORY_ONE_POOL_LAND_BY_NEED=1`: pieces cool and come back by need.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_ONE_POOL_LAND_BY_NEED").is_some_and(|v| v == "1") && crate::shadow::relay())
}

/// What is known of a piece of title memory.
#[derive(Default)]
struct Piece {
    /// The pool's copy it lies in.
    copy: Weak<Shadow>,
    /// Landings in a row that found it untouched.
    quiet: u8,
    /// Its title memory is no-access, and what shaders write of it stays on
    /// the card.
    cold: bool,
    /// It was touched while cold: landed always from then on. When.
    hot: Option<Instant>,
    /// Shaders wrote it while it was cold: the card's bytes are to come.
    owed: bool,
}

/// The pieces met, by title address / [`PIECE`].
static PIECES: Mutex<Option<HashMap<usize, Piece>>> = Mutex::new(None);
/// Told when owed pieces have landed.
static BACK: Condvar = Condvar::new();
/// Pieces opened while owed, for the relay's next fetch.
static WANTED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

const COOLED: usize = 0;
const SKIPPED: usize = 1;
const FAULTS: usize = 2;
const WAITS: usize = 3;
const WAIT_US: usize = 4;
const BROUGHT: usize = 5;
/// Since the last line.
static STATS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// Pieces cold now.
static COLD: AtomicU64 = AtomicU64::new(0);

/// Makes the piece at `title` no-access; whether it could be.
fn close(title: usize) -> bool {
    use windows_sys::Win32::System::Memory::{PAGE_NOACCESS, VirtualProtect};
    if !crate::inplace::private_whole(title, PIECE) {
        return false;
    }
    let mut old = 0;
    // SAFETY: a piece of private, committed title memory (just asked); the
    // call changes how it may be reached, not what it holds.
    unsafe { VirtualProtect(title as *const std::ffi::c_void, PIECE, PAGE_NOACCESS, &mut old) != 0 }
}

/// Makes the piece at `title` read-write again.
fn reopen(title: usize) {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let mut old = 0;
    // SAFETY: as [`close`]; a piece that is gone meanwhile makes the call
    // fail, and nothing else.
    unsafe { VirtualProtect(title as *const std::ffi::c_void, PIECE, PAGE_READWRITE, &mut old) };
}

/// A piece of the pool's copy is about to be landed in title memory
/// `[title, title + len)`: whether it was touched since its last landing
/// (`None`: not a whole piece, or not known).
pub(crate) fn before(title: usize, len: usize) -> Option<bool> {
    if !on() || len != PIECE || !title.is_multiple_of(PIECE) {
        return None;
    }
    super::reads::present(title)
}

/// The piece was landed (`touched`: what [`before`] said). It cools after
/// [`QUIET`] landings that found it untouched.
pub(crate) fn after(copy: impl FnOnce() -> Weak<Shadow>, title: usize, len: usize, touched: Option<bool>) {
    if !on() || len != PIECE || !title.is_multiple_of(PIECE) {
        return;
    }
    let mut pieces = PIECES.lock().unwrap_or_else(|e| e.into_inner());
    let piece = pieces.get_or_insert_with(HashMap::new).entry(title / PIECE).or_default();
    if piece.hot.is_some() || piece.cold {
        return;
    }
    if piece.copy.strong_count() == 0 {
        piece.copy = copy();
    }
    piece.quiet = if touched == Some(false) { piece.quiet.saturating_add(1) } else { 0 };
    if piece.quiet >= QUIET && close(title) {
        piece.cold = true;
        COLD.fetch_add(1, Relaxed);
        STATS[COOLED].fetch_add(1, Relaxed);
        return;
    }
    // For the next look: out of the working set until something touches it.
    // SAFETY: a page of title memory the landing just wrote; the call takes
    // a page that is not locked out of the working set and fails otherwise.
    unsafe { windows_sys::Win32::System::Memory::VirtualUnlock(title as *const std::ffi::c_void, 4096) };
}

/// Whether the relay leaves the piece `[lo, hi)` of `copy` (offsets) on the
/// card: it is cold. It is owed from then on.
pub(crate) fn skips(copy: &Arc<Shadow>, lo: usize, hi: usize) -> bool {
    if COLD.load(Relaxed) == 0 || hi - lo != PIECE {
        return false;
    }
    let title = copy.span().0 as usize + lo;
    let mut pieces = PIECES.lock().unwrap_or_else(|e| e.into_inner());
    match pieces.as_mut().and_then(|pieces| pieces.get_mut(&(title / PIECE))) {
        Some(piece) if piece.cold => {
            piece.owed = true;
            STATS[SKIPPED].fetch_add(1, Relaxed);
            true
        }
        _ => false,
    }
}

/// The pieces opened while owed, for the relay to fetch with what it
/// fetches now: their copy and offsets in it. They stay owed until
/// [`brought_back`].
pub(crate) fn wanted() -> Vec<(Arc<Shadow>, usize, usize)> {
    let titles = std::mem::take(&mut *WANTED.lock().unwrap_or_else(|e| e.into_inner()));
    if titles.is_empty() {
        return Vec::new();
    }
    let pieces = PIECES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(pieces) = pieces.as_ref() else {
        return Vec::new();
    };
    titles
        .into_iter()
        .filter_map(|title| {
            let copy = pieces.get(&(title / PIECE)).filter(|piece| piece.owed)?.copy.upgrade()?;
            let lo = title.checked_sub(copy.span().0 as usize)?;
            Some((copy, lo, lo + PIECE))
        })
        .collect()
}

/// The relay has landed these pieces of [`wanted`]: they are owed no more,
/// and who waits for them goes on.
pub(crate) fn brought_back(landed: &[(Arc<Shadow>, usize, usize)]) {
    if landed.is_empty() {
        return;
    }
    let mut pieces = PIECES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(pieces) = pieces.as_mut() {
        for (copy, lo, _) in landed {
            if let Some(piece) = pieces.get_mut(&((copy.span().0 as usize + lo) / PIECE)) {
                piece.owed = false;
            }
        }
    }
    STATS[BROUGHT].fetch_add(landed.len() as u64, Relaxed);
    BACK.notify_all();
}

/// Opens the piece at `title` if it is cold, under the pieces' lock: hot
/// from now on, and for the relay's next fetch if it is owed. Whether it is
/// owed.
fn open_one(pieces: &mut HashMap<usize, Piece>, title: usize) -> bool {
    let Some(piece) = pieces.get_mut(&(title / PIECE)) else {
        return false;
    };
    if !piece.cold {
        return false;
    }
    piece.cold = false;
    piece.hot = Some(Instant::now());
    COLD.fetch_sub(1, Relaxed);
    reopen(title);
    if piece.owed {
        WANTED.lock().unwrap_or_else(|e| e.into_inner()).push(title);
    }
    piece.owed
}

/// An access violation at title address `at`: whether it was a touch of a
/// cold piece, which is open now (the instruction is to be run again).
/// With `wait` the thread waits for an owed piece's bytes, [`WAIT_MS`] at
/// most.
pub(crate) fn fault(at: usize, wait: bool) -> bool {
    if !on() {
        return false;
    }
    let title = at / PIECE * PIECE;
    let mut pieces = PIECES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(map) = pieces.as_mut() else {
        return false;
    };
    let Some(piece) = map.get(&(title / PIECE)) else {
        return false;
    };
    if !piece.cold {
        // Another thread opened it while this one was on its way here.
        return piece.hot.is_some_and(|opened| opened.elapsed() < Duration::from_millis(OPENED_MS));
    }
    STATS[FAULTS].fetch_add(1, Relaxed);
    if !open_one(map, title) || !wait {
        return true;
    }
    let began = Instant::now();
    let limit = Duration::from_millis(WAIT_MS);
    loop {
        let owed = pieces.as_ref().and_then(|map| map.get(&(title / PIECE))).is_some_and(|piece| piece.owed);
        let waited = began.elapsed();
        if !owed || waited >= limit {
            break;
        }
        pieces = BACK.wait_timeout(pieces, limit - waited).unwrap_or_else(|e| e.into_inner()).0;
    }
    STATS[WAITS].fetch_add(1, Relaxed);
    STATS[WAIT_US].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
    true
}

/// Title memory `[at, at + len)` is about to be written by the kernel, or
/// freed: what is cold there is opened first.
pub(crate) fn open(at: usize, len: usize) {
    if !on() || COLD.load(Relaxed) == 0 || len == 0 {
        return;
    }
    let mut pieces = PIECES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(map) = pieces.as_mut() else {
        return;
    };
    let last = at.saturating_add(len - 1) / PIECE;
    // (A range of gigabytes, a whole allocation freed: by the pieces known.)
    if last - at / PIECE > 4096 {
        let cold: Vec<usize> = map.iter().filter(|(page, piece)| piece.cold && (at / PIECE..=last).contains(page)).map(|(page, _)| *page).collect();
        for page in cold {
            open_one(map, page * PIECE);
        }
        return;
    }
    for page in at / PIECE..=last {
        open_one(map, page * PIECE);
    }
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    let s: Vec<u64> = STATS.iter().map(|s| s.swap(0, Relaxed)).collect();
    tracing::info!(
        "landing by need (VICTORY_ONE_POOL_LAND_BY_NEED=1): {} pieces of 64 KiB cold now ({} cooled since the last line); per frame \
         {:.1} pieces shaders wrote were left on the card ({:.2} MB), {:.2} touches of a cold piece, {:.2} of them waited for its \
         bytes ({:.2} ms), {:.2} pieces brought back",
        COLD.load(Relaxed),
        s[COOLED],
        s[SKIPPED] as f64 / frames,
        (s[SKIPPED] * PIECE as u64) as f64 / 1e6 / frames,
        s[FAULTS] as f64 / frames,
        s[WAITS] as f64 / frames,
        s[WAIT_US] as f64 / 1e3 / frames,
        s[BROUGHT] as f64 / frames,
    );
}
