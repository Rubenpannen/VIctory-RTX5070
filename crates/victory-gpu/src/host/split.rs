//! A submission's preparing and its sending done by two threads in a row
//! (`VICTORY_SUBMIT_SPLIT=1`, off by default; unset or anything else: one
//! thread does both, exactly as before): the line's thread prepares the next
//! submission while [`sender`] sends this one. A file of its own: `host.rs`
//! nears the asset policy's 640 KiB a file.
//!
//! Only with the relay (`relay`: not with `VICTORY_KEEP_SNAPSHOTS=1`,
//! `VICTORY_LATE_WAIT=0` or `VICTORY_GPU_TIMING`) and the sends taken at
//! preparing (`send::own`, which is so unless `VICTORY_SEND_OWN=0`); without
//! either the switch does nothing. The copy queue
//! must really be there ([`Host::relay_copying`]): if the card gave none, the
//! fetches go to the drawing queue, and one of those takes every flight in
//! the line as given to the queue already (`line().target`, `QUEUE_ORDER`),
//! which a published one is not until it is sent. Not with the upload queue
//! (`VICTORY_UP_QUEUE=1`) either: it reads the PC's bytes when the list that
//! sends them is recorded, which the sender does after the next submission
//! may have written them.
//!
//! Where it was measured (VIctory-NVIDIA's source, i9-12900K and RTX 4090,
//! Series S): one thread did both, 45 of a 47 ms frame, some 7 ms of it after
//! the submission was prepared: the lists that send to copies in the card's
//! memory and the compare, the wait for the heaps' records, the slots that
//! wait for textures, the lists' sending. Nothing of the next submission's
//! preparing needs those. Frame 53.1 -> 50.5 ms there. Not measured or played
//! on this PC.
//!
//! The line's thread prepares as before, takes what goes up to copies in the
//! card's memory (`Host::card_take`, numbered in the queue's order) and puts
//! the placed copies' bytes into their references. Then it *publishes* the
//! submission under the submission lock: its fence value, and its flight,
//! bottom-of-pipe writes and declared ranges in the line; the rest goes to
//! [`SENDS`]. The sender takes them in that order, records what was taken
//! (`Host::card_record`), gives the flight its compare plan, waits for the
//! heaps' records, sends the lists and signals the fence value.
//!
//! What the next submission's preparing may assume of a published one:
//! - It is in the air. Whatever asks what flights write (the line's ranges,
//!   the copies done on the card, bottom-of-pipe writes) sees it, so the next
//!   one waits for it to land where it would have, or has the card read
//!   behind it. Such a wait ends: the relay lands it once the card reached
//!   its fence, and the sender needs nothing the waiter holds (below).
//! - Its CPU work is done: title memory its steps wrote, its declared ranges
//!   and snapshots, its bytes for copies in the card's memory (taken, so the
//!   next one's refreshes of those CPU sides do not reach it), its placed
//!   copies' references.
//! - Not done: nothing of it is on the queue, its compare plan is not made
//!   (only `Host::relay_land` reads it, once the card ran it), its slots that
//!   wait for textures are not made.
//!
//! Order: no submission of ours goes to the queue ahead of a published one.
//! Every other one (waited for, the present's copy) first waits, under the
//! submission lock, until every one published was sent ([`wait_sent`]), and
//! gets a higher fence value. The relay's fetches go to the copy queue and
//! know their order from their plans' numbers, not from the drawing queue.
//!
//! Locks: the sender never takes the submission lock nor waits for the
//! line's thread, only for landings of flights it sent (`card_results_low`)
//! and for the heaps' records' thread. So a holder of the submission lock
//! may wait for published flights to land (a title's thread at a blocking
//! fence wait, a submission that is waited for, the line's thread).
//!
//! A published submission is sent or the host fails: the sender alone takes
//! from [`SENDS`] and does every one; a failed send or signal, a lost card or
//! a panic on it is [`fail`], as on the one thread before.
//!
//! (From foxhound 662ed95, readmet3xt-lab, a port of VIctory-NVIDIA
//! ebcb7ce6, e4a9e1c6, 290ce3d3, b3b35639 and 608332a3: Biskwit's "perf(host):
//! prepare a submission while one is sent", Biskwit/VIctory-reloaded d5bd9d8,
//! with yeedgrthfgv's port and review fixes. Fitted to this tree: the
//! compare goes to the queue in a call of its own, as `Host::submit` sends
//! it; the switch is read once and is not one of `VICTORY_AB`'s; the
//! sender's parts of the preparing have no line of their own in the log.)

use super::*;

/// Whether submissions are published ([`self`]).
pub(super) fn split_send() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    // The copy queue is asked for last: only a run with the switch on makes
    // it here, before the first submission is published, and the answer
    // stays (the thread that lands flights takes the same one).
    *ASKED.get_or_init(|| crate::switch::on("VICTORY_SUBMIT_SPLIT"))
        && relay()
        && send::own()
        && !upq::on()
        && HOST
            .get()
            .and_then(|host| host.as_ref())
            .is_some_and(|host| host.relay_copying().is_some())
}

/// What [`Host::submit`] took for copies in the card's memory, for
/// `Host::card_record`.
pub(super) struct CardTake {
    pub(super) declared: Vec<Declared>,
    pub(super) looked: Vec<crate::picked::Range>,
    pub(super) sent_as: u64,
    pub(super) dirty: Vec<(std::sync::Arc<crate::shadow::Shadow>, Vec<(usize, usize)>)>,
    pub(super) whole: Vec<std::sync::Arc<crate::shadow::Shadow>>,
    pub(super) own: Option<send::Own>,
}

/// A published submission, for [`sender`].
pub(super) struct Handoff {
    /// Its number among the submissions started, and its fence value.
    pub(super) number: u64,
    pub(super) fence: u64,
    pub(super) lists: Vec<Option<ID3D12CommandList>>,
    /// Preludes being recorded, and their places in `lists`
    /// (`VICTORY_PRELUDE_AWAY`).
    pub(super) preludes: Vec<(usize, Recording)>,
    /// Where each run's lists begin in `lists`, and the runs at which
    /// another part begins.
    pub(super) firsts: Vec<usize>,
    pub(super) parts: Vec<usize>,
    pub(super) take: Option<CardTake>,
    pub(super) flown: bool,
    /// The round of the heaps' records it waits for before its lists go.
    pub(super) heaps: Option<crate::descriptor::SyncedHeaps>,
}

// SAFETY: D3D12 objects are free-threaded; a handoff is touched by the
// thread that publishes it and then by the sender alone.
unsafe impl Send for Handoff {}

/// The submissions published and not taken by [`sender`] yet, oldest first;
/// how many were published, and how many sent.
static SENDS: Mutex<(std::collections::VecDeque<Box<Handoff>>, u64, u64)> =
    Mutex::new((std::collections::VecDeque::new(), 0, 0));
static SENDS_MOVED: std::sync::Condvar = std::sync::Condvar::new();

/// Since the last frame-rate line, of [`sender`]: submissions sent,
/// microseconds it worked, of them waiting for landings; microseconds other
/// submissions waited for it ([`wait_sent`]).
pub(super) static SEND_STATS: [std::sync::atomic::AtomicU64; 4] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// A submission is published: the sender sends it.
pub(super) fn publish(handoff: Box<Handoff>) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        if let Err(e) = std::thread::Builder::new().name("victory-send".into()).spawn(sender) {
            fail(format_args!("no thread to send prepared submissions (VICTORY_SUBMIT_SPLIT): {e}"));
        }
        tracing::info!("submissions are sent by a thread of their own, the next one prepared meanwhile (VICTORY_SUBMIT_SPLIT)");
    });
    EVER_PUBLISHED.store(true, Ordering::Relaxed);
    let mut sends = SENDS.lock().unwrap_or_else(|e| e.into_inner());
    sends.0.push_back(handoff);
    sends.1 += 1;
    drop(sends);
    SENDS_MOVED.notify_all();
}

/// Whether anything was ever published ([`publish`]); until then
/// [`wait_sent`] has nothing to wait for and does not take [`SENDS`], so a run
/// without `VICTORY_SUBMIT_SPLIT` never touches it.
static EVER_PUBLISHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Waits until [`sender`] has sent every submission published so far.
pub(super) fn wait_sent() {
    // A present out on its own thread goes first (`VICTORY_PRESENT_ASIDE`).
    super::present_aside::wait();
    // (Set by the thread that publishes, under the submission lock, which
    // every caller of this holds: never missed by one that must wait.)
    if !EVER_PUBLISHED.load(Ordering::Relaxed) {
        return;
    }
    let mut sends = SENDS.lock().unwrap_or_else(|e| e.into_inner());
    if sends.1 == sends.2 {
        return;
    }
    let waiting = std::time::Instant::now();
    let _waiting = crate::timeline::span("waiting for published submissions to be sent");
    while sends.1 != sends.2 {
        sends = SENDS_MOVED.wait(sends).unwrap_or_else(|e| e.into_inner());
    }
    SEND_STATS[3].fetch_add(waiting.elapsed().as_micros() as u64, Ordering::Relaxed);
}

/// The thread that sends published submissions, in order.
fn sender() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
    };
    // SAFETY: this thread's own priority.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
    crate::cores::keep_on_fast_cores("victory-send");
    // It does work the line of the title's submissions waits for.
    crate::queue::no_drain_here();
    let Some(host) = host() else {
        return;
    };
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        loop {
            let handoff = {
                let mut sends = SENDS.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if let Some(handoff) = sends.0.pop_front() {
                        break handoff;
                    }
                    sends = SENDS_MOVED.wait(sends).unwrap_or_else(|e| e.into_inner());
                }
            };
            // Behind a present out on its own thread (`VICTORY_PRESENT_ASIDE`).
            super::present_aside::wait();
            host.send_published(*handoff);
            SENDS.lock().unwrap_or_else(|e| e.into_inner()).2 += 1;
            SENDS_MOVED.notify_all();
        }
    }));
    if ended.is_err() {
        // Nothing published would ever be sent, nor land.
        fail(format_args!(
            "the thread that sends prepared submissions panicked (VICTORY_SUBMIT_SPLIT)"
        ));
    }
}

/// As `relay_wait`, for [`sender`], which does not hold the submission lock:
/// the wait alone. None of that thread's counts are touched, which are the
/// lock holder's and may be moving on its thread at this moment: whether it
/// works or stands, the settles and their waits by reason, the frame line's
/// wait for the card, and what the lock holder last named as the memory it
/// waits for. The sender's wait has its own count ([`SEND_STATS`]).
fn sender_wait(done: impl Fn(&Line) -> bool) {
    let mut line = line();
    if done(&line) {
        return;
    }
    let _waiting = crate::timeline::span("waiting for landings: lists in the air");
    while !done(&line) {
        line = LINE_LANDED.wait(line).unwrap_or_else(|e| e.into_inner());
    }
}

/// [`SEND_STATS`], for the frame-rate line.
pub(super) fn line_of_sends(frames: f64) {
    let sends: Vec<f64> = SEND_STATS
        .iter()
        .map(|s| s.swap(0, Ordering::Relaxed) as f64 / frames)
        .collect();
    if sends[0] > 0.0 || split_send() {
        tracing::info!(
            "the thread that sends prepared submissions, per frame (VICTORY_SUBMIT_SPLIT): {:.1} sent, it worked {:.1} ms, \
             {:.1} of them waiting for landings; other submissions waited {:.1} ms for it",
            sends[0],
            sends[1] / 1000.0,
            sends[2] / 1000.0,
            sends[3] / 1000.0
        );
    }
}

impl Host {
    /// [`sender`]: the rest of [`Host::submit`] for a published submission,
    /// without the submission lock.
    fn send_published(&self, mut h: Handoff) {
        let began = std::time::Instant::now();
        let mut stage = crate::timeline::span("sending: copies in the card's memory");
        // The compare's results start from the beginning only when no plan
        // is out: until every flight ahead of this one has landed (those
        // published behind it have no plan yet, and only this thread sends
        // them). Ahead of it is every flight with a lower fence value, and
        // each has been sent by now, so the wait ends: the values are given
        // under the submission lock in the order of publishing, this thread
        // sends the published ones in that order, and one sent under the
        // lock (the present's copy, a submission from before anything was
        // published) was on the queue before the lock was let go, which is
        // before this one was published. Those hold plans too: left out,
        // their plans stayed out and the results never started again.
        if h.flown && self.card_results_low() {
            let waiting = std::time::Instant::now();
            sender_wait(|line| {
                !line.settling
                    && !line
                        .line
                        .iter()
                        .any(|l| matches!(l, Late::Run(f) if f.fence < h.fence))
            });
            SEND_STATS[2].fetch_add(waiting.elapsed().as_micros() as u64, Ordering::Relaxed);
        }
        let card = h
            .take
            .take()
            .and_then(|take| self.card_record(take, None, h.flown));
        // The compare goes in an `ExecuteCommandLists` call of its own
        // (`execute_apart`), as `Host::submit` sends it.
        let compare = card.as_ref().and_then(|c| c.check.clone());
        if let Some(check) = compare.clone() {
            h.lists.push(Some(check));
        }
        // The plan goes with its flight before the card can reach it.
        if let Some(card) = card {
            let mut line = line();
            match line.line.iter_mut().find_map(|l| match l {
                Late::Run(f) if f.number == h.number => Some(f),
                _ => None,
            }) {
                Some(flight) => flight.card = Some(card),
                None => fail(format_args!(
                    "a published submission is not in the line (VICTORY_SUBMIT_SPLIT)"
                )),
            }
        }
        stage.next("sending: waiting for the heaps' records");
        drop(h.heaps.take());
        // The slots that waited for a texture's host copy, before the
        // lists that may read them run.
        crate::descriptor::make_waiting();
        place_preludes(&mut h.lists, std::mem::take(&mut h.preludes));
        stage.next("sending: the lists");
        // When it runs on the card, for the timeline.
        #[cfg(feature = "diagnostics")]
        let stamp = stamps::take();
        #[cfg(feature = "diagnostics")]
        if let Some((ahead, behind)) = stamp.and_then(stamps::lists) {
            h.lists.insert(0, Some(ahead));
            h.lists.push(Some(behind));
            h.firsts.iter_mut().for_each(|first| *first += 1);
        }
        #[cfg(feature = "diagnostics")]
        let sending = crate::timeline::ticks();
        #[cfg(feature = "diagnostics")]
        if let Some([front, behind]) = self.span_lists(h.fence) {
            h.lists.insert(0, Some(front));
            h.lists.push(Some(behind));
            h.firsts.iter_mut().for_each(|first| *first += 1);
        }
        let cuts: Vec<usize> = h
            .parts
            .iter()
            .filter_map(|&n| h.firsts.get(n).copied())
            .collect();
        // SAFETY: closed lists; the fence is ours, and its value was given
        // under the submission lock, in the order of this thread's sends.
        let signalled = unsafe {
            let mut from = 0;
            for to in cuts.into_iter().chain([h.lists.len()]) {
                execute_apart(&self.queue, &h.lists[from..to], compare.as_ref());
                from = to;
            }
            self.queue.Signal(&self.fence, h.fence)
        };
        awake::sent(&self.device);
        #[cfg(feature = "diagnostics")]
        crate::timeline::sent(sending, h.fence, stamp);
        self.card_sent();
        if let Err(e) = signalled {
            fail(format_args!(
                "a published submission could not be followed by a signal ({e})"
            ));
        }
        SEND_STATS[0].fetch_add(1, Ordering::Relaxed);
        SEND_STATS[1].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
    }
}
