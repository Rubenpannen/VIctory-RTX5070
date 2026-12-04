//! Buffers of 64 KiB made ahead of the title's need for them.
//!
//! Every title buffer gets a copy of the host's, rounded up to 64 KiB, and with
//! `VICTORY_CARD_BUFFERS` a second one in the card's memory. Making one pair takes about
//! 0.8 ms (two committed resources, each waited for until its memory is there), and the title
//! asks for thousands in the frame a scene starts in: the first frame with a 3D scene of a new
//! game made 3,450 of them and stood for 2.8 s of its 4 s over them alone (run full1,
//! 2026-11-27, RTX 4070 SUPER + Ryzen 7 7800X3D; VIctory-NVIDIA's measurement, not this
//! fork's), and while a scene streams in about a thousand a second are made by the threads a
//! frame waits for.
//!
//! With `VICTORY_BUFFERS_AHEAD=<n>` a thread of low priority makes them while the title shows
//! its logos and keeps some in store afterwards: that many at first (at most 16384), at most
//! 1024 kept afterwards; 4096 when unset ([`DEFAULT`]). `0`: none is made, the thread is never
//! started and every buffer is made when it is asked for, as before.
//!
//! A buffer taken from here is what [`crate::host::Host::shared_buffer`] or
//! [`crate::host::Host::uav_buffer`] would have made then: new, zeroed, its memory there. It
//! was made by the same code (`shared_buffer_now`, `uav_buffer_now`) and nothing has used it.
//! It is counted as a made one when it is made (`crate::host::MADE`, the book of diagnostics
//! builds), and a card buffer by the place that asked for it when it is taken; the store's
//! card buffers are not among the bytes of title buffers' card copies until they are taken.
//!
//! (From VIctory-NVIDIA 64d4931, trustno1-coder.)

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

/// The size of the buffers made ahead: what a title buffer of up to 64 KiB is rounded to.
pub(crate) const SIZE: u64 = 1 << 16;

/// Kept in store once the first lot is made.
const KEPT: usize = 1024;

/// A buffer the CPU maps, and where.
struct Shared(ID3D12Resource, usize);

// SAFETY: D3D12 objects are free-threaded; the address is of the buffer's own mapping, which
// lives as long as it does.
unsafe impl Send for Shared {}

struct Card(ID3D12Resource);

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Card {}

static SHARED: Mutex<Vec<Shared>> = Mutex::new(Vec::new());
static CARD: Mutex<Vec<Card>> = Mutex::new(Vec::new());
/// Whether the title's buffers get a side in the card's memory (seen by `crate::shadow`).
static CARD_WANTED: AtomicBool = AtomicBool::new(false);
/// Taken from the store: buffers the CPU maps, buffers on the card.
static TAKEN: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

/// How many are made at first (`VICTORY_BUFFERS_AHEAD=<n>`, at most 16384; unset, empty or
/// not a number: [`DEFAULT`]; 0: none, nothing here does anything).
fn first() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| asked(std::env::var("VICTORY_BUFFERS_AHEAD").ok().as_deref()))
}

/// Made at first when nothing else is asked for. With 4096 the longest frame of a scene's load
/// was 2.1 and 2.0 s against 5.0 s without (runs of 2026-12-03 19:29, 19:32 and 19:26): 3,230
/// of the title's small buffers came from the store there, 213 were made on the spot. Play's
/// frame rate and the streaming after the load were the same. (0 until 2026-12-03, as before
/// the port; VIctory-NVIDIA's default.)
const DEFAULT: usize = 4096;

/// [`first`] of the switch's value.
fn asked(value: Option<&str>) -> usize {
    value
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(DEFAULT)
        .min(16384)
}

/// Starts the thread that makes the buffers, once. Called when the first title buffer of any
/// size gets a copy in the card's memory ([`want_card`]), which is in a run's first second:
/// the store is full long before the first frame with a scene (started at the first buffer of
/// [`SIZE`], as until VIctory-NVIDIA's run v1q of 2026-11-27, it was 46 s into the run and 2 s
/// before that frame: 1,806 of its 3,674 buffers were still made when asked for).
///
/// Not at the first buffer of ours of any kind: the tools make such buffers too, and `victory
/// warm` starts a process for every 40 pipelines. With 4,096 buffers made in each of them it
/// compiled 18 pipelines a second in place of 350 (VIctory-NVIDIA, 2026-11-27, 88,604
/// pipelines).
pub(crate) fn start() {
    if first() == 0 {
        return;
    }
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        if std::thread::Builder::new()
            .name("victory-ahead".into())
            .spawn(fill)
            .is_err()
        {
            tracing::warn!(
                "no thread for the buffers made ahead: each is made when it is asked for"
            );
        }
    });
}

/// Says that the title's buffers get a side in the card's memory, so such buffers are made
/// ahead from now on.
pub(crate) fn want_card() {
    if first() == 0 {
        return;
    }
    CARD_WANTED.store(true, Ordering::Relaxed);
    start();
}

/// A buffer of [`SIZE`] the CPU maps, if one is in store.
pub(crate) fn shared() -> Option<(ID3D12Resource, *mut u8)> {
    if first() == 0 {
        return None;
    }
    let made = SHARED.lock().unwrap_or_else(|e| e.into_inner()).pop()?;
    TAKEN[0].fetch_add(1, Ordering::Relaxed);
    Some((made.0, made.1 as *mut u8))
}

/// A buffer of [`SIZE`] in the card's memory, if one is in store. Asking says that the
/// title's buffers get such a side, so they are made ahead from now on. One that is taken is
/// counted for the place that asked, as [`crate::host::Host::uav_buffer`] counts one it makes.
#[track_caller]
pub(crate) fn card() -> Option<ID3D12Resource> {
    if first() == 0 {
        return None;
    }
    CARD_WANTED.store(true, Ordering::Relaxed);
    let made = CARD.lock().unwrap_or_else(|e| e.into_inner()).pop()?;
    TAKEN[1].fetch_add(1, Ordering::Relaxed);
    crate::host::card_asked(std::panic::Location::caller(), SIZE);
    Some(made.0)
}

/// Buffers the CPU maps kept in store with commit close to running out.
const SHARED_PRESSURE_FLOOR: usize = 64;

/// Whether the store of buffers the CPU maps is cut and not filled again with
/// commit close to running out (`VICTORY_AHEAD_PRESSURE=0`: not). That is only
/// ever said with `VICTORY_RESIDENCY=1` (`crate::residency::commit_close`).
/// (From foxhound 1f04254, readmet3xt-lab, after MiniVI 4c9282361, Androtim.)
fn ahead_pressure() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_AHEAD_PRESSURE").is_none_or(|v| v != "0"))
}

fn should_refill_shared(shared: usize, want: usize, pressured: bool, critical: bool) -> bool {
    !pressured && !critical && shared < want
}

fn shared_trim_len(len: usize, pressured: bool, critical: bool) -> usize {
    if critical {
        0
    } else if pressured {
        len.min(SHARED_PRESSURE_FLOOR)
    } else {
        len
    }
}

fn fill() {
    {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
        };
        // SAFETY: this thread's own priority.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    }
    // (The first buffer may be asked for while the host is still being set up.)
    let mut waited = 0;
    let host = loop {
        if let Some(host) = crate::host::host() {
            break host;
        }
        waited += 1;
        if waited > 1200 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let began = std::time::Instant::now();
    let mut want = first();
    let mut said = false;
    loop {
        // With commit close to running out the store of buffers the CPU maps
        // is not filled again and is cut to [`SHARED_PRESSURE_FLOOR`], with
        // commit critically short to none ([`ahead_pressure`]).
        let (pressured, critical) = if ahead_pressure() {
            (
                crate::residency::commit_close(),
                crate::residency::critical_commit(),
            )
        } else {
            (false, false)
        };
        let (shared, dropped) = {
            let mut pool = SHARED.lock().unwrap_or_else(|e| e.into_inner());
            let target = shared_trim_len(pool.len(), pressured, critical);
            let dropped: Vec<_> = if target < pool.len() {
                pool.drain(target..).collect()
            } else {
                Vec::new()
            };
            (pool.len(), dropped)
        };
        if !dropped.is_empty() {
            // (Said at the first and at powers of two; from foxhound c06ef76.)
            static LET_GO: AtomicUsize = AtomicUsize::new(0);
            let n = LET_GO.fetch_add(dropped.len(), Ordering::Relaxed) + dropped.len();
            if (n - dropped.len()).checked_ilog2() != n.checked_ilog2() {
                tracing::info!(
                    now = dropped.len(),
                    so_far = n,
                    kept = shared,
                    critical,
                    "buffers made ahead let go: commit is close to running out (VICTORY_AHEAD_PRESSURE=0: not)"
                );
            }
            drop(dropped);
        }
        let card = CARD.lock().unwrap_or_else(|e| e.into_inner()).len();
        let card_wanted = CARD_WANTED.load(Ordering::Relaxed);
        // On the card only while it has room to spare: a store there must not take what
        // textures need (seven tenths of the budget; the title's own copies stop at eight).
        let card_room = card_wanted
            && host
                .video_memory()
                .is_none_or(|[budget, used, ..]| used + SIZE <= budget / 100 * 70);
        let (more_shared, more_card) = (
            should_refill_shared(shared, want, pressured, critical),
            card < want && card_room,
        );
        if !more_shared && !more_card {
            if !said && shared >= want && (card >= want || !card_room) && card_wanted {
                said = true;
                tracing::info!(
                    "buffers of 64 KiB made ahead (VICTORY_BUFFERS_AHEAD={}): {} the CPU maps, {} on the card, in store {:.1} s after \
                     the first title buffer got its copy on the card; taken meanwhile {} and {}; from now on {} are kept",
                    first(),
                    shared,
                    card,
                    began.elapsed().as_secs_f64(),
                    TAKEN[0].load(Ordering::Relaxed),
                    TAKEN[1].load(Ordering::Relaxed),
                    first().min(KEPT)
                );
                want = first().min(KEPT);
            }
            std::thread::sleep(std::time::Duration::from_millis(if said { 20 } else { 50 }));
            continue;
        }
        let mut made = false;
        if more_shared && let Some((buffer, data)) = host.shared_buffer_now(SIZE) {
            let made_ahead = Shared(buffer, data as usize);
            SHARED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(made_ahead);
            made = true;
        }
        if more_card && let Some(buffer) = host.uav_buffer_now(SIZE) {
            CARD.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(Card(buffer));
            made = true;
        }
        if !made {
            // (None could be made, and each failure is said in the log: not in a tight loop.)
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unset, empty or not a number: the default; 0 turns it off; at most 16384.
    #[test]
    fn buffers_ahead_default_to_4096() {
        assert_eq!(asked(None), 4096);
        assert_eq!(asked(Some("")), 4096);
        assert_eq!(asked(Some("x")), 4096);
        assert_eq!(asked(Some("0")), 0);
        assert_eq!(asked(Some(" 512 ")), 512);
        assert_eq!(asked(Some("99999")), 16384);
    }

    /// The store of buffers the CPU maps is not filled with commit close to
    /// running out, and cut to its floor (none when commit is critical).
    /// (From foxhound 1f04254, readmet3xt-lab: MiniVI 4c9282361's test.)
    #[test]
    fn shared_refill_pauses_and_trims_under_host_pressure() {
        assert!(should_refill_shared(10, 64, false, false));
        assert!(!should_refill_shared(64, 64, false, false));
        assert!(!should_refill_shared(10, 64, true, false));
        assert!(!should_refill_shared(10, 64, false, true));
        assert_eq!(shared_trim_len(1024, false, false), 1024);
        assert_eq!(shared_trim_len(1024, true, false), SHARED_PRESSURE_FLOOR);
        assert_eq!(shared_trim_len(32, true, false), 32);
        assert_eq!(shared_trim_len(1024, false, true), 0);
    }
}
