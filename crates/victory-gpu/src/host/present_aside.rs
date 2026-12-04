//! The swap chain's Present call on a thread of its own
//! (`VICTORY_PRESENT_ASIDE=1`; off unless asked for, and only with
//! `VICTORY_SUBMIT_SPLIT` working: [`super::split_send`]).
//!
//! A profile (foxhound, 2026-12-01, 1440p, DLSS Balanced, frame generation
//! 4x, a 57 ms frame) had the line's thread inside Present for 8 to 17 ms of
//! each frame: frame generation's pacing waits there. The line's thread
//! prepares the title's submissions too, and the next frame's waited behind
//! it. Not measured here.
//!
//! Here the line's thread records and sends the present's copy and sets frame
//! generation's markers, constants and tags as before
//! ([`crate::streamline::present_begins`]), then hands the Present call to
//! [`presenter`] and goes on preparing.
//!
//! Order on the card stays the title's: frame generation's work goes to the
//! queue in the Present call, and reads the tagged textures (valid until the
//! present). So no submission of ours goes to the drawing queue while a
//! present is out: the sender waits before each published submission, and
//! every other submission waits in [`super::split::wait_sent`] under the
//! submission lock. The next present waits for this one first too (the back
//! buffer's index is the swap chain's after the call). At most one is out.
//!
//! What the call answered reaches the frame meter at the next present
//! ([`take_shown`]): the meter's frame count, its intervals and the panel's
//! and menu's frame are one present late.
//!
//! Locks: the presenting thread takes Streamline's call lock (`present_ends`)
//! and [`SHOWN`], no other of ours; it waits in the call.
//!
//! (From foxhound a46a66e, Aaron, with c725ef3 and 5be6567, readmet3xt-lab.)

use std::sync::atomic::AtomicBool;

use super::*;

/// Whether the switch is on (and the split sender, which it needs, works).
pub(crate) fn on() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| crate::switch::on("VICTORY_PRESENT_ASIDE")) && super::split_send()
}

/// A present handed to [`presenter`].
pub(crate) struct Job {
    pub(crate) swap_chain: IDXGISwapChain3,
    pub(crate) tearing: bool,
    pub(crate) presenting: Option<crate::streamline::Presenting>,
    /// The planes shown, held until the call has returned.
    pub(crate) keep: (ID3D12Resource, Option<ID3D12Resource>),
}

// SAFETY: DXGI and D3D12 objects are free-threaded; Streamline's frame token
// is a handle it gives out for any thread. The line's thread hands the job
// over and touches it no more.
unsafe impl Send for Job {}

/// What a Present call answered: what it returned in the end, what the first
/// call returned, and whether it was made again without tearing.
#[derive(Clone, Copy)]
pub(crate) struct Shown {
    pub(crate) status: windows::core::HRESULT,
    pub(crate) first: windows::core::HRESULT,
    pub(crate) retried: bool,
}

/// Presents handed over and done.
static COUNT: Mutex<(u64, u64)> = Mutex::new((0, 0));
static MOVED: std::sync::Condvar = std::sync::Condvar::new();
static JOBS: Mutex<Option<std::sync::mpsc::Sender<Job>>> = Mutex::new(None);
/// A present shown at once was refused on the presenting thread.
static TEARING_REFUSED: AtomicBool = AtomicBool::new(false);
/// What the presents done on [`presenter`] answered, oldest first, for the
/// frame meter ([`take_shown`]).
static SHOWN: Mutex<Vec<Shown>> = Mutex::new(Vec::new());

/// Whether a present shown at once was refused (frames wait for the refresh
/// from here on).
pub(crate) fn refused_tearing() -> bool {
    TEARING_REFUSED.load(Ordering::Relaxed)
}

/// What the presents done on [`presenter`] since the last call answered.
pub(crate) fn take_shown() -> Vec<Shown> {
    std::mem::take(&mut *SHOWN.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Waits until no present is out. Cheap when none is.
pub(crate) fn wait() {
    let mut count = COUNT.lock().unwrap_or_else(|e| e.into_inner());
    if count.0 == count.1 {
        return;
    }
    let _waiting = crate::timeline::span("waiting for the present on its own thread");
    while count.0 != count.1 {
        count = MOVED.wait(count).unwrap_or_else(|e| e.into_inner());
    }
}

/// Hands `job` to [`presenter`] (the one before it is done: [`wait`] came first).
pub(crate) fn hand(job: Job) {
    wait();
    let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    if jobs.is_none() {
        let (sender, receiver) = std::sync::mpsc::channel::<Job>();
        if let Err(e) = std::thread::Builder::new()
            .name("victory-present".into())
            .spawn(move || presenter(receiver))
        {
            // No thread: this present (and the next, which try again) on this thread, and no
            // job counted, so `wait` does not wait for one that never ends.
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                tracing::error!("no thread to present on (VICTORY_PRESENT_ASIDE): {e}; presented on the line's thread (said once)");
            });
            drop(jobs);
            done(job);
            return;
        }
        tracing::info!(
            "the swap chain's Present is called by a thread of its own (VICTORY_PRESENT_ASIDE)"
        );
        *jobs = Some(sender);
    }
    COUNT.lock().unwrap_or_else(|e| e.into_inner()).0 += 1;
    if jobs.as_ref().is_some_and(|s| s.send(job).is_err()) {
        fail(format_args!(
            "the presenting thread is gone (VICTORY_PRESENT_ASIDE)"
        ));
    }
}

/// Presents `job` and notes what it answered ([`SHOWN`], [`TEARING_REFUSED`]).
fn done(job: Job) {
    let Job {
        swap_chain,
        mut tearing,
        presenting,
        keep,
    } = job;
    let was = tearing;
    let shown = present(&swap_chain, &mut tearing, presenting);
    if was && !tearing {
        TEARING_REFUSED.store(true, Ordering::Relaxed);
    }
    drop(keep);
    let mut kept = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    // (Bounded: the line's thread takes them at every present.)
    if kept.len() < 64 {
        kept.push(shown);
    }
}

fn presenter(jobs: std::sync::mpsc::Receiver<Job>) {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
    };
    // SAFETY: this thread's own priority.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
    crate::cores::keep_on_fast_cores("victory-present");
    crate::queue::no_drain_here();
    for job in jobs {
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| done(job)));
        if ended.is_err() {
            fail(format_args!(
                "the presenting thread panicked (VICTORY_PRESENT_ASIDE)"
            ));
        }
        COUNT.lock().unwrap_or_else(|e| e.into_inner()).1 += 1;
        MOVED.notify_all();
    }
}

/// The Present call with frame generation's timing and closing markers; a
/// present that may tear and is refused is made again at the next refresh, and
/// `tearing` is false from then on.
pub(crate) fn present(
    swap_chain: &IDXGISwapChain3,
    tearing: &mut bool,
    presenting: Option<crate::streamline::Presenting>,
) -> Shown {
    let called = crate::streamline::present_called(&presenting);
    let asked = if *tearing {
        DXGI_PRESENT_ALLOW_TEARING
    } else {
        DXGI_PRESENT(0)
    };
    // SAFETY: our swap chain; its back buffer's copy is on the queue.
    let mut status = unsafe { swap_chain.Present(0, asked) };
    let (first, mut retried) = (status, false);
    if status.is_err() && *tearing {
        // A white window on an RTX 5070 at 1440p (VIctory-NVIDIA, 2026-11-28): presents
        // that may tear were not shown. The rest of the run presents at the next refresh.
        tracing::warn!(code = ?status, "a present shown at once was refused; presenting at the next refresh for the rest of the run");
        *tearing = false;
        // SAFETY: as above.
        status = unsafe { swap_chain.Present(0, DXGI_PRESENT(0)) };
        retried = true;
    }
    crate::streamline::present_returned(called);
    crate::streamline::present_ends(presenting);
    Shown {
        status,
        first,
        retried,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wait_returns_when_every_present_handed_is_done() {
        *COUNT.lock().unwrap() = (3, 2);
        let waiter = std::thread::spawn(wait);
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(!waiter.is_finished(), "one present is still out");
        COUNT.lock().unwrap().1 += 1;
        MOVED.notify_all();
        waiter.join().unwrap();
        assert_eq!(*COUNT.lock().unwrap(), (3, 3));
    }
}
