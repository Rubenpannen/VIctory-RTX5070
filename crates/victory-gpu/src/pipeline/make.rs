//! Host pipelines are made by workers, not by the title thread that first
//! records a draw with them. Translating a shader and the host driver's
//! compile take from milliseconds to seconds each (structurisation of the
//! biggest compute programs ~0.4 s, some driver compiles 3.4 s), and
//! the title's first world frame wants over 1,200 new pipelines: made
//! on its recording threads, that frame took more than 30 s and the
//! title's GPU watchdog ended the run (decision 0007, "Pipelines made off
//! the title's threads").
//!
//! A first use queues the pipeline and waits for it within a budget per
//! frame, so the cheap ones (menus, one-off passes such as a colour-grading
//! bake) are there at once as before; past the budget a draw or dispatch
//! whose pipeline is not ready is dropped, as an untranslated one is.
//!
//! The default budget is half a second per title frame. A pass the title
//! runs only once and whose pipeline takes longer is lost. Passes over the
//! screen (no vertex input, no depth) have workers and a longer budget of
//! their own ([`screen_budget`]): the title fills its lighting tables with
//! such draws once, at the world's first frame, and behind a world's worth of
//! pipelines they were dropped; that run had no lamps and no diffuse light to
//! its end (run textures-d2, the first after a new translation; Belobug
//! 18e57db8 found the same).

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::Shader;
use super::host::{GraphicsState, HostPipeline, TargetFormats};

/// What a host pipeline is made from, and the host pipeline once made.
pub(crate) struct Pending {
    shaders: Vec<Arc<Shader>>,
    pub(crate) graphics: Option<Box<GraphicsState>>,
    queue_state: AtomicU8,
    /// Taken by a worker from [`Queue::slow`].
    was_slow: AtomicBool,
    made: OnceLock<Option<HostPipeline>>,
    /// Wakes those waiting for this pipeline alone ([`Completion`]).
    completion: Completion,
    /// Moved to the front of its list once already ([`hurry`]).
    hurried: AtomicBool,
    /// Held by a build ([`Pending::make_with`]).
    building: Mutex<()>,
    /// When a pipeline the driver refused for want of memory may be tried
    /// again ([`crate::host::now_ms`]; 0: not put off), and how many times it
    /// was put off ([`SHORT_TRIES`]).
    retry_at: AtomicU64,
    short_tries: AtomicU32,
    /// What identifies it across runs (shader containers and state), and
    /// whether a draw or dispatch has requested it yet.
    key: String,
    used: AtomicBool,
    /// A pass over the screen ([`GraphicsState::screen_pass`]).
    screen: bool,
    /// A compute pipeline, asked for by dispatches ([`Queue::dispatches`]).
    dispatch: bool,
    /// The formats its state declares for what a draw draws into (zeros
    /// without a graphics state).
    pub(crate) formats: TargetFormats,
    /// The same shaders and state for other formats, bound at a draw
    /// ([`for_formats`]): a chain from the title's pipeline, one link per
    /// set of formats met, never shortened.
    variant: OnceLock<Arc<Pending>>,
    /// Why it is left out on purpose ([`left_out`]): never queued nor made,
    /// and its draws and dispatches are dropped.
    left_out: Option<&'static str>,
    /// How long draws and dispatches have waited for it so far, in
    /// microseconds ([`wait_once`]).
    waited_us: AtomicU64,
    /// The last title frame a draw or dispatch asked for it and found it not
    /// made ([`newest`], `VICTORY_PIPELINE_NOW_FIRST=1`).
    asked_frame: AtomicU64,
}

/// Whether one of `shaders` is a compute program whose container names
/// `name` (its entry point, in the container's debug name).
fn named(shaders: &[Arc<Shader>], name: &[u8]) -> bool {
    shaders
        .iter()
        .any(|s| s.stage == "compute" && s.container.windows(name.len()).any(|w| w == name))
}

/// Whether the ray-tracing passes are left out ([`left_out`]): only while the
/// structure builder is off (`VICTORY_BVH_BUILDER` not `1`). On by default;
/// `VICTORY_RT_LEAVE_OUT=0` makes them as before.
fn rays_left_out() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let builder = std::env::var_os("VICTORY_BVH_BUILDER").is_some_and(|v| v == "1");
        !builder && std::env::var_os("VICTORY_RT_LEAVE_OUT").is_none_or(|v| v != "0")
    })
}

/// Why a pipeline of `shaders` is left out on purpose, if it is: never
/// queued, never made, and every draw or dispatch with it dropped (counted
/// as such, [`take_left_out`], not as "being made").
///
/// - shortcut: without the structure builder, the ray-tracing passes:
///   `CS_RaytracingResolve` (some 1,000 programs, one indirect dispatch per
///   material, about 630 a frame in gameplay) and
///   `CS_ScreenProbes_ActivateRays`. With no structures to walk they shade
///   no hits, while at the intro's first frame they crowd the cold queue
///   and each of their dispatches took from the dispatches' wait budget
///   (from VIctory-NVIDIA 3bcc96f, codec_d; 672442b and f149e26,
///   readmet3xt-lab). `VICTORY_RT_LEAVE_OUT=0` makes them as before.
fn left_out(shaders: &[Arc<Shader>]) -> Option<&'static str> {
    if rays_left_out() {
        if named(shaders, b"CS_RaytracingResolve") {
            return Some(
                "a ray-tracing resolve without the structure builder (VICTORY_RT_LEAVE_OUT=0 makes it)",
            );
        }
        if named(shaders, b"CS_ScreenProbes_ActivateRays") {
            return Some(
                "ray activation without the structure builder (VICTORY_RT_LEAVE_OUT=0 makes it)",
            );
        }
    }
    None
}

// SAFETY: D3D12 objects are free-threaded; the graphics state (whose input
// elements point into its own names) is only read after creation.
unsafe impl Send for Pending {}
// SAFETY: as above.
unsafe impl Sync for Pending {}

impl Pending {
    pub(crate) fn new(shaders: Vec<Arc<Shader>>, graphics: Option<Box<GraphicsState>>) -> Pending {
        let mut key = blake3::Hasher::new();
        for s in &shaders {
            key.update(s.stage.as_bytes());
            key.update(s.hash.as_bytes());
        }
        key.update(
            graphics
                .as_ref()
                .map(|g| g.describe())
                .unwrap_or_default()
                .as_bytes(),
        );
        let key = key.finalize().to_hex()[..32].to_owned();
        // (Named in warm-bad.txt: from foxhound 59ce361, after pull request 412 by kwaadrat.)
        let left_out = left_out(&shaders)
            .or_else(|| super::library::bad(&key).then_some("named in warm-bad.txt, left out"));
        Pending {
            formats: graphics.as_ref().map_or([0; 9], |g| g.formats()),
            variant: OnceLock::new(),
            screen: graphics.as_ref().is_some_and(|g| g.screen_pass()),
            dispatch: graphics.is_none() && !shaders.is_empty(),
            left_out,
            waited_us: AtomicU64::new(0),
            asked_frame: AtomicU64::new(0),
            shaders,
            graphics,
            queue_state: AtomicU8::new(NOT_QUEUED),
            was_slow: AtomicBool::new(false),
            made: OnceLock::new(),
            completion: Completion::default(),
            hurried: AtomicBool::new(false),
            building: Mutex::new(()),
            retry_at: AtomicU64::new(0),
            short_tries: AtomicU32::new(0),
            key,
            used: AtomicBool::new(false),
        }
    }

    pub(super) fn key(&self) -> &str {
        &self.key
    }

    fn make(&self) {
        self.make_with(|| {
            let _building = crate::timeline::span("pipeline: build a host pipeline");
            let began = Instant::now();
            let made = HostPipeline::new(&self.shaders, self.graphics.as_deref());
            super::library::note_time(&self.key, began.elapsed().as_millis() as u64);
            made
        });
    }

    /// Makes it with `build` if it is not made yet, and wakes those waiting.
    /// A build that panics (a translation that fails on something it does
    /// not expect) leaves it refused: its entry is still finished, so the
    /// worker goes on with the queue and nobody waits for it forever, and
    /// the draws with it are dropped as an untranslated one's are.
    ///
    /// One the driver refused for want of memory (`E_OUTOFMEMORY`) is not
    /// recorded as refused: it is put off and made again by the next ask a
    /// second later ([`Pending::put_off`]), up to [`SHORT_TRIES`] times. Its
    /// waiters are woken all the same: nothing makes it before its pause is
    /// over, and they stopped waiting only when their budget ran out (5 s for
    /// a dispatch).
    fn make_with(&self, build: impl FnOnce() -> Option<HostPipeline>) {
        // A result published, or the pipeline put off: either ends the waits.
        let woken = {
            let _one = self.building.lock().unwrap_or_else(|e| e.into_inner());
            if self.made.get().is_some() {
                false
            } else {
                super::library::take_short();
                let (built, short) = match catch_unwind(AssertUnwindSafe(build)) {
                    Ok(made) => (made, super::library::take_short()),
                    Err(_) => {
                        tracing::warn!(shaders = ?self.shaders, "host pipeline build panicked: refused");
                        super::library::take_short();
                        (None, false)
                    }
                };
                if built.is_none() && short && self.put_off() {
                    true
                } else {
                    self.made.set(built).is_ok()
                }
            }
        };
        if woken {
            self.completion.notify();
        }
    }

    /// Whether a pipeline put off for want of memory waits for its time to be
    /// tried again ([`Pending::put_off`]).
    fn retry_waits(&self) -> bool {
        let at = self.retry_at.load(Ordering::Relaxed);
        at != 0 && crate::host::now_ms() < at
    }

    /// The driver refused the pipeline for want of memory: put off, to be
    /// queued again by the next ask [`RETRY_AFTER_MS`] later, unless it was
    /// put off [`SHORT_TRIES`] times already (then false: refused for the run).
    ///
    /// Two hours into a run, with 41 GB of the PC's memory committed, the
    /// driver refused one compute pipeline so (0x8007000e) and it was refused
    /// for good: the keypad of a locked door showed no digits for the rest of
    /// the run, though a run started afresh made it at once. (From sixmoon
    /// 7688f3f, srmoon.)
    fn put_off(&self) -> bool {
        let n = self.short_tries.fetch_add(1, Ordering::Relaxed) + 1;
        if n > SHORT_TRIES {
            tracing::warn!(
                shaders = ?self.shaders,
                "host pipeline refused for want of memory {SHORT_TRIES} times: refused for the run"
            );
            return false;
        }
        static SAID: AtomicU64 = AtomicU64::new(0);
        let said = SAID.fetch_add(1, Ordering::Relaxed) + 1;
        if said.is_power_of_two() {
            tracing::warn!(
                shaders = ?self.shaders,
                so_far = said,
                "host pipeline refused by the driver for want of memory: tried again \
                 {RETRY_AFTER_MS} ms later, its draws are dropped until then"
            );
        }
        self.retry_at
            .store(crate::host::now_ms() + RETRY_AFTER_MS, Ordering::Relaxed);
        self.hurried.store(false, Ordering::Relaxed);
        self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
        true
    }
}

/// Why a pipeline has no host pipeline (diagnostics): left out on purpose
/// ([`left_out`]), its shaders that do not translate, else "refused" or
/// "being made"; `None` if it has one.
#[cfg(feature = "diagnostics")]
pub(crate) fn missing(p: &Pending) -> Option<String> {
    if let Some(why) = p.left_out {
        return Some(format!("left out on purpose: {why}"));
    }
    match p.made.get() {
        Some(Some(_)) => None,
        None => Some("being made".into()),
        Some(None) => {
            let failed: Vec<String> = p
                .shaders
                .iter()
                .filter(|s| matches!(s.translated.get(), Some(None)))
                .map(|s| format!("{} {}", s.stage, s.hash))
                .collect();
            Some(if failed.is_empty() {
                format!("refused {:?}", p.shaders)
            } else {
                failed.join(" + ")
            })
        }
    }
}

/// The hashes of the shaders `p` is made of.
pub(crate) fn hashes(p: &Pending) -> String {
    let hashes: Vec<&str> = p.shaders.iter().map(|s| s.hash.as_str()).collect();
    hashes.join("+")
}

/// How long a pipeline the driver refused for want of memory waits before it
/// is tried again ([`Pending::put_off`]).
const RETRY_AFTER_MS: u64 = 1000;

/// How many times one pipeline the driver refused for want of memory is put
/// off and made again before it is refused for the run.
const SHORT_TRIES: u32 = 120;

/// Wakes only the waiters of the pipeline that published a result (a host
/// pipeline or a refusal, which lives in `made`), where one condition for all
/// pipelines woke every waiting thread at each pipeline made. (From foxhound
/// 968d2f6, JokerAttack.)
#[derive(Default)]
struct Completion {
    lock: Mutex<()>,
    done: Condvar,
    #[cfg(test)]
    notifications: AtomicU64,
}

impl Completion {
    /// Called after publication, or after the pipeline was put off
    /// ([`Pending::put_off`]). Serialised with the check a waiter makes
    /// just before it releases this lock and sleeps.
    fn notify(&self) {
        let _held = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(test)]
        self.notifications.fetch_add(1, Ordering::Relaxed);
        self.done.notify_all();
    }

    /// Waits until `made` holds or `budget` from `started` has passed.
    fn wait(&self, started: Instant, budget: Duration, mut made: impl FnMut() -> bool) {
        let mut held = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        while !made() {
            let rest = budget.saturating_sub(started.elapsed());
            if rest.is_zero() {
                break;
            }
            held = self
                .done
                .wait_timeout(held, rest)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

/// Waiting allowed per title frame, over all threads.
fn wait_budget() -> Duration {
    static BUDGET: OnceLock<Duration> = OnceLock::new();
    *BUDGET.get_or_init(|| {
        let millis = std::env::var("VICTORY_PIPELINE_WAIT_MS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(500);
        tracing::info!(millis, "host pipeline wait budget per frame");
        Duration::from_millis(millis)
    })
}

/// As [`wait_budget`], for passes over the screen (`VICTORY_SCREEN_WAIT_MS`,
/// 10 s; 0: like the others). Below the title's 30 s watchdog.
fn screen_budget() -> Duration {
    static BUDGET: OnceLock<Duration> = OnceLock::new();
    *BUDGET.get_or_init(|| {
        let millis = std::env::var("VICTORY_SCREEN_WAIT_MS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(10_000);
        Duration::from_millis(millis)
    })
}

/// Whether passes over the screen go before the others.
fn screens_first() -> bool {
    !screen_budget().is_zero()
}

/// Pipelines queued and not made yet.
static WAITING: AtomicU64 = AtomicU64::new(0);

/// Pipelines queued and not made yet (for the frame line).
pub(crate) fn waiting() -> u64 {
    WAITING.load(Ordering::Relaxed)
}

/// Draws and dispatches (direct and indirect) asked of a pipeline left out
/// on purpose ([`left_out`]), and those dropped on purpose before a host
/// pipeline is asked for ([`note_left_out`]), since the last
/// [`take_left_out`].
static LEFT_OUT: AtomicU64 = AtomicU64::new(0);

/// Counts a draw or dispatch dropped on purpose where [`ready`] is not
/// reached: a stage of the ray-tracing structure builder while it is off,
/// and in diagnostics builds one of a shader named in
/// They were in the frame line's drops but not in its "on purpose".
pub(crate) fn note_left_out() {
    LEFT_OUT.fetch_add(1, Ordering::Relaxed);
}

/// See [`LEFT_OUT`] (for the frame line).
pub(crate) fn take_left_out() -> u64 {
    LEFT_OUT.swap(0, Ordering::Relaxed)
}

/// The host pipeline if it is made (or is made within the frame's budget);
/// queues it on first use. `None` at once for one left out on purpose.
pub(crate) fn ready(p: &Arc<Pending>) -> Option<&HostPipeline> {
    if p.left_out.is_some() {
        LEFT_OUT.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    // A still-pending pipeline was requested by the title too. Prewarm it
    // on the next launch, even if this run never got to use it.
    if !p.used.load(Ordering::Relaxed) && !p.used.swap(true, Ordering::Relaxed) {
        super::library::note_used(&p.key);
    }
    if p.made.get().is_none() {
        let frame = crate::frame::current();
        p.asked_frame.store(frame, Ordering::Relaxed);
        start(p, REQUESTED);
        // (One put off for want of memory is not waited for: nothing makes
        // it until its pause is over.)
        if !p.retry_waits() {
            wait(p, frame);
        }
    }
    p.made.get()?.as_ref()
}

/// Whether a dispatch waits for its compute pipeline with a budget of its
/// own ([`compute_budget`]) instead of the frame's ([`wait_budget`]); a draw
/// still waits within the frame's budget and is dropped while its pipeline
/// is not there.
///
/// A dropped draw is drawn again in the next frame. A dropped dispatch may
/// not be: the title runs some compute passes once, when a scene changes
/// (a buffer reset or cleared), and what they leave is read for as long as
/// the scene lasts. A compute program met for the first time took 4.4 s to
/// make; its one dispatch was dropped past the budget, and the windows of
/// the room before stayed blended over the whole picture for minutes
/// (fxceless's run 195). A wait of seconds once (the pipeline library has
/// it on the next run) against a picture wrong until the scene ends.
/// On by default; `VICTORY_PIPELINE_COMPUTE_WAIT=0`: within the frame's
/// budget, as before.
fn compute_waits() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PIPELINE_COMPUTE_WAIT").is_none_or(|v| v != "0"))
}

/// Waiting allowed per title frame for compute pipelines, over all threads
/// (`VICTORY_PIPELINE_COMPUTE_WAIT_MS`, 5 s). Without a bound, each dispatch
/// made its pipeline on the recording thread: at the intro's first frame,
/// with hundreds of pipelines behind and each compute pipeline taking about
/// 1.2 s to make, no frame went out for 34 s and the title's GPU watchdog
/// ended the run ("GPU Loc Sig", an unsignalled cross-queue barrier; RTX 5070,
/// 2026-11-27). With the screen passes' 10 s and the frame's half second, a
/// frame waits at most 15.5 s, below the watchdog's 30 s.
fn compute_budget() -> Duration {
    static BUDGET: OnceLock<Duration> = OnceLock::new();
    *BUDGET.get_or_init(|| {
        let millis = std::env::var("VICTORY_PIPELINE_COMPUTE_WAIT_MS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(5_000);
        Duration::from_millis(millis)
    })
}

/// Pipelines made again for the formats bound at a draw, since the start.
static VARIANTS: AtomicU64 = AtomicU64::new(0);

/// Whether a draw into views of other formats than its pipeline declares
/// gets a host pipeline for those formats ([`for_formats`]). On by
/// default; `VICTORY_TARGET_VARIANTS=0` sends such a draw to the host with
/// the title's pipeline, as before (an invalid call there: the debug layer
/// names it, and the driver may draw anything).
fn variants_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_TARGET_VARIANTS").is_none_or(|v| v != "0"))
}

/// The host pipeline for a draw with `p` into views of the formats
/// `bound`, which `p` does not declare (`host::formats_differ`): that of
/// the same shaders and state for those formats. It is a pipeline like the
/// title's own: queued at its first draw, made by a worker, waited for
/// within the frame's budget, and the draw is dropped while it is not
/// there ([`ready`]).
#[cold]
pub(crate) fn for_formats<'a>(
    p: &'a Arc<Pending>,
    bound: &TargetFormats,
) -> Option<&'a HostPipeline> {
    match p.graphics.as_deref() {
        Some(g) if variants_on() => {
            ready(variant(p, g, &super::host::formats_for(&p.formats, bound)))
        }
        _ => ready(p),
    }
}

/// The pipeline of `p`'s shaders and its state `g` for the formats
/// `bound`: found in the chain that starts at `p`, or added to it (logged
/// then: once per pipeline and set of formats).
fn variant<'a>(p: &'a Arc<Pending>, g: &GraphicsState, bound: &TargetFormats) -> &'a Arc<Pending> {
    let mut at = p;
    // (`bound` is what `host::formats_for` gives, and a state made for it
    // declares exactly it, so the walk ends at the link made for it; the
    // count is a bound all the same: past it the title's own pipeline.)
    for _ in 0..64 {
        let next = at.variant.get_or_init(|| {
            let so_far = VARIANTS.fetch_add(1, Ordering::Relaxed) + 1;
            tracing::info!(
                pipeline = ?p.shaders,
                declared = ?p.formats,
                bound = ?bound,
                so_far,
                "a pipeline is made again for the render target formats bound at its draw (eight render targets, then depth; VICTORY_TARGET_VARIANTS=0: the draw goes out with the title's pipeline)"
            );
            Arc::new(Pending::new(p.shaders.clone(), Some(Box::new(g.with_formats(bound)))))
        });
        // (A state made for `bound` declares exactly `bound`.)
        if next.formats == *bound {
            return next;
        }
        at = next;
    }
    p
}

/// Makes `p` on this thread if it is not made yet (waiting for a worker
/// that is making it); whether it has a host pipeline.
pub(crate) fn now(p: &Arc<Pending>) -> bool {
    if p.left_out.is_some() {
        return false;
    }
    p.make();
    p.made.get().is_some_and(|made| made.is_some())
}

/// At the title's creation of a pipeline: starts it at once if an earlier
/// run drew with it (during loading, so the world's first frames find it).
pub(crate) fn early(p: &Arc<Pending>) {
    if p.left_out.is_none() && !p.shaders.is_empty() && super::library::wanted_early(&p.key) {
        super::library::EARLY.fetch_add(1, Ordering::Relaxed);
        start(p, EARLY);
    }
}

/// Whether the frame's budget is one for all threads together: a thread
/// that waits takes what is left of it and gives back what it did not
/// use. Counted only when a wait had ended, the budget was one per thread:
/// each of the title's five recording threads began its first wait of a
/// frame with nothing counted yet and waited the whole half second, 2.5 s
/// of waiting in every frame in which pipelines were being made (runs
/// 34-49: "2504 ms waiting for pipelines" in each such frame).
/// On by default; `VICTORY_PIPELINE_WAIT_SHARED=0` counts as before.
fn shared_budget() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PIPELINE_WAIT_SHARED").is_none_or(|v| v != "0"))
}

/// Whether one pipeline is waited for at most one budget (of the three in
/// [`wait`]) over the whole run, not one budget in every frame. A pipeline
/// whose make takes longer than its budget (a driver compile of tens of
/// seconds, or one that never ends) otherwise cost the whole budget in every
/// frame in which a draw asked for it: with `VICTORY_PIPELINE_WAIT_MS=10000`
/// the picture stood still while the thing drawn with it was in view, and
/// moved again when the camera turned away (the problem of fxceless issue
/// 1181). After its budget its draws and dispatches are dropped until it is
/// made, as with any pipeline past the frame's budget. (From VIctory-NVIDIA
/// 77e13a9, trustno1-coder.) On by default; `VICTORY_PIPELINE_WAIT_ONCE=0`
/// waits as before.
fn wait_once() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PIPELINE_WAIT_ONCE").is_none_or(|v| v != "0"))
}

/// Waits for `p` while frame `frame` has budget left.
fn wait(p: &Pending, frame: u64) {
    let screen = p.screen && screens_first();
    let compute = p.dispatch && compute_waits();
    // Which budget: the frame's, the passes over the screen's, the dispatches'.
    let (kind, budget) = if screen {
        (1, screen_budget())
    } else if compute {
        (2, compute_budget())
    } else {
        (0, wait_budget())
    };
    if budget.is_zero() {
        return;
    }
    // What is left of this pipeline's own budget ([`wait_once`]).
    let own = if wait_once() {
        let own = budget.saturating_sub(Duration::from_micros(p.waited_us.load(Ordering::Relaxed)));
        if own.is_zero() {
            return;
        }
        own
    } else {
        Duration::MAX
    };
    // The frame the budget belongs to, and what was waited of it (or is
    // taken by a thread waiting now); for each budget.
    static SPENT: [Mutex<(u64, Duration)>; 3] =
        [const { Mutex::new((u64::MAX, Duration::ZERO)) }; 3];
    let spent_of = &SPENT[kind];
    let shared = shared_budget();
    let left = {
        let mut spent = spent_of.lock().unwrap_or_else(|e| e.into_inner());
        if spent.0 != frame {
            *spent = (frame, Duration::ZERO);
        }
        let left = budget.saturating_sub(spent.1).min(own);
        if shared {
            spent.1 += left;
        }
        left
    };
    if left.is_zero() {
        return;
    }
    hurry(p);
    let waiting = crate::timeline::span("pipeline: first use waits for a host pipeline");
    let started = Instant::now();
    // (One put off for want of memory meanwhile is not made within this wait.)
    p.completion
        .wait(started, left, || p.made.get().is_some() || p.retry_waits());
    let waited = started.elapsed().min(left);
    waiting.end();
    if wait_once() && p.made.get().is_none() {
        let before = p
            .waited_us
            .fetch_add(waited.as_micros() as u64, Ordering::Relaxed);
        if Duration::from_micros(before) < budget
            && Duration::from_micros(before) + waited >= budget
        {
            tracing::info!(
                shaders = ?p.shaders,
                ms = budget.as_millis() as u64,
                "a pipeline not made within its wait: its draws and dispatches are dropped until it is (VICTORY_PIPELINE_WAIT_ONCE=0: waited for in every frame)"
            );
        }
    }
    if screen && waited > Duration::from_millis(500) {
        tracing::info!(
            ms = waited.as_millis() as u64,
            made = p.made.get().is_some(),
            shaders = ?p.shaders,
            "a pass over the screen was waited for (VICTORY_SCREEN_WAIT_MS=0: dropped past half a second a frame)"
        );
    }
    {
        let mut spent = spent_of.lock().unwrap_or_else(|e| e.into_inner());
        // A frame that began meanwhile has its own budget.
        if spent.0 == frame {
            if shared {
                spent.1 = spent.1.saturating_sub(left - waited);
            } else {
                spent.1 += waited;
            }
        }
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(
        crate::copystat::C::PipelineWaitUs,
        started.elapsed().as_micros() as u64,
    );
}

const NOT_QUEUED: u8 = 0;
const EARLY: u8 = 1;
const REQUESTED: u8 = 2;
const MAKING: u8 = 3;

/// How many workers may make pipelines at once that are known to take long
/// and that no draw has asked for: a quarter of them. On a fresh cache (a
/// change of the translator or the driver) the early list begins with
/// programs that take tens of seconds each: all 16 workers were in them
/// through the whole of the title's loading, 97 pipelines made in 20 s, and
/// the first minute and a half of the world ran at 0.5 to 1.6 s a frame,
/// dropping up to 2,900 draws a frame (run shaders-1).
/// `VICTORY_PIPELINE_SLOW=0`: in the order the title creates them, as before.
fn slow_limit() -> usize {
    static LIMIT: OnceLock<usize> = OnceLock::new();
    *LIMIT.get_or_init(|| {
        if std::env::var_os("VICTORY_PIPELINE_SLOW").is_some_and(|v| v == "0") {
            usize::MAX
        } else {
            (worker_count(
                None,
                std::thread::available_parallelism().map_or(2, |n| n.get()),
            ) / 4)
                .max(1)
        }
    })
}

struct Queue {
    /// Requested passes over the screen: before all others, and the only ones
    /// [`SCREEN_WORKERS`] take.
    screen: VecDeque<Arc<Pending>>,
    early: VecDeque<Arc<Pending>>,
    /// Those of the early ones known to take long, and how many of them are
    /// being made ([`slow_limit`]).
    slow: VecDeque<Arc<Pending>>,
    slow_now: usize,
    /// Requested compute pipelines: after the passes over the screen and
    /// before the other requested ones (while dispatches wait for their
    /// pipeline, [`compute_waits`]).
    ///
    /// A dropped draw is drawn again in the next frame, a dropped dispatch
    /// may not be ([`compute_waits`]), and a dispatch waits at most 5 s for
    /// its pipeline over the whole run ([`wait_once`]). In the order asked,
    /// on a fresh shader cache (run of 2026-12-03 13:18, after the cache key
    /// changed with `VICTORY_LOOPS_WAVE`), eight compute pipelines of about
    /// 1 KB of program each were made 22 to 33 s after their first dispatch,
    /// behind some 1,800 others; their dispatches were dropped all that time.
    /// People's faces in that run lacked their skin to the end (eyes and
    /// mouth floating), which a one-off compute pass dropped so would explain
    /// (not confirmed; the cached run before had neither). Workers of the
    /// screen's passes alone do not take them.
    dispatches: VecDeque<Arc<Pending>>,
    requested: VecDeque<Arc<Pending>>,
}

impl Queue {
    const fn new() -> Self {
        Self {
            screen: VecDeque::new(),
            early: VecDeque::new(),
            slow: VecDeque::new(),
            slow_now: 0,
            dispatches: VecDeque::new(),
            requested: VecDeque::new(),
        }
    }

    /// Queues an unrequested pipeline or promotes one queued at creation.
    /// Returns whether it is new to the queue, or `None` if nothing changed.
    fn push(&mut self, p: &Arc<Pending>, priority: u8) -> Option<bool> {
        self.push_as(
            p,
            priority,
            slow_limit() != usize::MAX && super::library::slow(&p.key),
        )
    }

    fn push_as(&mut self, p: &Arc<Pending>, priority: u8, slow: bool) -> Option<bool> {
        let prev = p.queue_state.load(Ordering::Relaxed);
        if prev >= priority {
            return None;
        }
        p.queue_state.store(priority, Ordering::Relaxed);
        if priority == REQUESTED && p.screen && screens_first() {
            self.screen.push_back(p.clone());
        } else if priority == REQUESTED && p.dispatch && compute_waits() {
            self.dispatches.push_back(p.clone());
        } else if priority == REQUESTED {
            self.requested.push_back(p.clone());
        } else if slow {
            self.slow.push_back(p.clone());
        } else {
            self.early.push_back(p.clone());
        }
        Some(prev == NOT_QUEUED)
    }

    /// Moves `p` to the front of the list of requested ones it waits in;
    /// whether it moved ([`hurry`]).
    fn hurry(&mut self, p: &Pending) -> bool {
        for list in [&mut self.screen, &mut self.dispatches, &mut self.requested] {
            if let Some(at) = list.iter().position(|q| std::ptr::eq(Arc::as_ptr(q), p)) {
                if at == 0 {
                    return false;
                }
                if let Some(q) = list.remove(at) {
                    list.push_front(q);
                    return true;
                }
            }
        }
        false
    }

    fn pop(&mut self, screens_only: bool, slow_limit: usize) -> Option<Arc<Pending>> {
        // An early entry can have been promoted and claimed already.
        let unclaimed = |list: &mut VecDeque<Arc<Pending>>| {
            std::iter::from_fn(|| list.pop_front())
                .find(|p| p.queue_state.load(Ordering::Relaxed) == EARLY)
        };
        let mut p = self.screen.pop_front();
        if p.is_none() && !screens_only {
            p = newest(&mut self.dispatches)
                .or_else(|| newest(&mut self.requested))
                .or_else(|| unclaimed(&mut self.early));
            if p.is_none() && self.slow_now < slow_limit {
                p = unclaimed(&mut self.slow);
                if let Some(p) = &p {
                    p.was_slow.store(true, Ordering::Relaxed);
                    self.slow_now += 1;
                }
            }
        }
        let p = p?;
        p.queue_state.store(MAKING, Ordering::Relaxed);
        Some(p)
    }
}

/// `VICTORY_PIPELINE_NOW_FIRST=1` (off by default here: in the order asked,
/// as before): of the requested pipelines, the first one a draw or dispatch
/// of this frame or the one before asked for, else the oldest. In the order
/// asked alone, a cold library had the world's requests waiting 10 to 175 s
/// behind requests of scenes the title had already left, and the frame on
/// screen got none of its own until those were made. (From VIctory-NVIDIA
/// 1389a41f, 101Leafy; not measured here.)
fn now_first() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PIPELINE_NOW_FIRST").is_some_and(|v| v == "1"))
}

/// The next of the requested pipelines `list` ([`now_first`]).
fn newest(list: &mut VecDeque<Arc<Pending>>) -> Option<Arc<Pending>> {
    if !now_first() {
        return list.pop_front();
    }
    let since = crate::frame::current().saturating_sub(1);
    let at = list
        .iter()
        .position(|p| p.asked_frame.load(Ordering::Relaxed) >= since);
    match at {
        Some(at) => list.remove(at),
        None => list.pop_front(),
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());
static AVAILABLE: Condvar = Condvar::new();

/// Start or promote work for a draw without waiting behind the entire early
/// list. Queue changes and worker claims happen under the same lock.
fn start(p: &Arc<Pending>, priority: u8) {
    if p.queue_state.load(Ordering::Relaxed) >= priority || p.retry_waits() {
        return;
    }
    if !workers() {
        if p.queue_state.swap(MAKING, Ordering::Relaxed) == NOT_QUEUED {
            p.make();
        }
        return;
    }
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(new) = queue.push(p, priority) {
        if new {
            PEAK.fetch_max(
                WAITING.fetch_add(1, Ordering::Relaxed) + 1,
                Ordering::Relaxed,
            );
        }
        // (One woken could be a worker that takes passes over the screen
        // alone: it would leave the pipeline to nobody.)
        AVAILABLE.notify_all();
    }
}

/// Whether a pipeline a draw or dispatch waits for moves to the front of the
/// list it is queued in, once ([`hurry`]): a draw waits for it now, while
/// those queued before it may be asked for by nobody any more. In the order
/// asked, compute pipelines on a fresh shader cache were made 22 to 33 s after
/// their first dispatch, behind some 1,800 others ([`Queue::dispatches`]).
/// (From foxhound ef0b06b, readmet3xt-lab.) On by default;
/// `VICTORY_PIPELINE_HURRY=0` leaves the order as asked, as before.
fn hurry_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PIPELINE_HURRY").is_none_or(|v| v != "0"))
}

/// Pipelines moved to the front by [`hurry`] since the start.
static HURRIED: AtomicU64 = AtomicU64::new(0);

/// Moves `p` to the front of its list, once ([`hurry_on`]).
fn hurry(p: &Pending) {
    if !hurry_on()
        || p.queue_state.load(Ordering::Relaxed) != REQUESTED
        || p.hurried.swap(true, Ordering::Relaxed)
    {
        return;
    }
    if QUEUE.lock().unwrap_or_else(|e| e.into_inner()).hurry(p) {
        let n = HURRIED.fetch_add(1, Ordering::Relaxed) + 1;
        if n.is_power_of_two() && n >= 64 {
            tracing::info!(
                n,
                "pipelines a draw waited for moved to the front of the queue so far"
            );
        }
    }
}

/// Workers that make passes over the screen alone, besides the others.
const SCREEN_WORKERS: usize = 2;

fn next(screens_only: bool) -> Arc<Pending> {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(p) = queue.pop(screens_only, slow_limit()) {
            return p;
        }
        queue = AVAILABLE.wait(queue).unwrap_or_else(|e| e.into_inner());
    }
}

/// How many workers make pipelines: `asked` (`VICTORY_PIPELINE_WORKERS`, 1 to
/// 64), else two thirds of the logical processors, 2 to 16. They run below the
/// title's own threads, and a cold cache queues hundreds at once.
fn worker_count(asked: Option<usize>, processors: usize) -> usize {
    match asked {
        Some(n) => n.clamp(1, 64),
        None => (processors * 2 / 3).clamp(2, 16),
    }
}

/// Starts the workers ([`worker_count`]) on first use.
fn workers() -> bool {
    static RUNNING: OnceLock<bool> = OnceLock::new();
    *RUNNING.get_or_init(|| {
        let mut running = false;
        let workers = worker_count(
            std::env::var("VICTORY_PIPELINE_WORKERS")
                .ok()
                .and_then(|v| v.trim().parse().ok()),
            std::thread::available_parallelism().map_or(2, |n| n.get()),
        );
        tracing::info!(workers, "pipeline workers");
        let screens = if screens_first() { SCREEN_WORKERS } else { 0 };
        for i in 0..workers + screens {
            let screens_only = i >= workers;
            let spawned = std::thread::Builder::new()
                .name(format!("victory-pipelines-{i}"))
                .spawn(move || {
                    // Below the title's own threads (loading, recording),
                    // and the streaming one, which is below normal itself
                    // (`VICTORY_PIPELINE_LOWEST=0`: level with it, as before).
                    let lowest = !screens_only
                        && std::env::var_os("VICTORY_PIPELINE_LOWEST").is_none_or(|v| v != "0");
                    // SAFETY: a plain call on our own thread.
                    unsafe {
                        use windows::Win32::System::Threading::*;
                        let priority = if lowest {
                            THREAD_PRIORITY_LOWEST
                        } else {
                            THREAD_PRIORITY_BELOW_NORMAL
                        };
                        let _ = SetThreadPriority(GetCurrentThread(), priority);
                    }
                    loop {
                        let p = next(screens_only);
                        p.make();
                        if p.was_slow.load(Ordering::Relaxed) {
                            let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
                            queue.slow_now -= 1;
                            AVAILABLE.notify_all();
                        }
                        if WAITING.fetch_sub(1, Ordering::Relaxed) == 1 {
                            drained();
                        } else {
                            super::library::save_while_busy();
                        }
                    }
                });
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "no pipeline worker");
            } else {
                running = true;
            }
        }
        running
    })
}

/// The most pipelines waiting at once since the workers last ran out.
static PEAK: AtomicU64 = AtomicU64::new(0);

/// The workers ran out of work: logged after a batch of 10 or more, and
/// the cache saved (at most every 20 s).
fn drained() {
    use super::library::{EARLY, LOADED, MADE};
    if PEAK.swap(0, Ordering::Relaxed) >= 10 {
        tracing::info!(
            made = MADE.load(Ordering::Relaxed),
            loaded = LOADED.load(Ordering::Relaxed),
            started_early = EARLY.load(Ordering::Relaxed),
            "host pipelines all made"
        );
    }
    super::library::burst_over();
    super::library::save(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pipeline the driver refused for want of memory is not recorded as
    /// refused: it is put off, a second, up to `SHORT_TRIES` times.
    #[test]
    fn a_pipeline_refused_for_want_of_memory_is_put_off_not_refused() {
        let p = Pending::new(Vec::new(), None);
        p.queue_state.store(MAKING, Ordering::Relaxed);
        p.make_with(|| {
            super::super::library::note_short();
            None
        });
        assert!(p.made.get().is_none());
        assert!(p.retry_waits());
        assert_eq!(p.queue_state.load(Ordering::Relaxed), NOT_QUEUED);
        // Its waiters are woken, and a wait begun now ends at once.
        assert_eq!(p.completion.notifications.load(Ordering::Relaxed), 1);
        let began = Instant::now();
        p.completion.wait(began, Duration::from_secs(5), || {
            p.made.get().is_some() || p.retry_waits()
        });
        assert!(began.elapsed() < Duration::from_secs(1));
        // A refusal for another reason is recorded.
        p.retry_at.store(0, Ordering::Relaxed);
        p.make_with(|| None);
        assert!(matches!(p.made.get(), Some(None)));
        // Past the tries, refused for the run.
        let q = Pending::new(Vec::new(), None);
        q.short_tries.store(SHORT_TRIES, Ordering::Relaxed);
        q.make_with(|| {
            super::super::library::note_short();
            None
        });
        assert!(matches!(q.made.get(), Some(None)));
        // The flag does not outlive the build.
        assert!(!super::super::library::take_short());
    }

    /// A pipeline a draw waits for goes to the front of its list.
    #[test]
    fn a_waited_pipeline_goes_to_the_front() {
        let new = || Arc::new(Pending::new(Vec::new(), None));
        let (a, b, c) = (new(), new(), new());
        let mut queue = Queue::new();
        for p in [&a, &b, &c] {
            assert_eq!(queue.push(p, REQUESTED), Some(true));
        }
        assert!(queue.hurry(&c));
        assert!(!queue.hurry(&c));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &c));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &a));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &b));
    }

    #[test]
    fn completing_another_pipeline_does_not_notify_this_waiter() {
        let wanted = Pending::new(Vec::new(), None);
        let other = Pending::new(Vec::new(), None);
        let (entered, waiting) = std::sync::mpsc::channel();
        let (finished, results) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            let wanted = &wanted;
            s.spawn(move || {
                let mut entered = Some(entered);
                wanted
                    .completion
                    .wait(Instant::now(), Duration::from_secs(5), || {
                        if let Some(entered) = entered.take() {
                            entered.send(()).unwrap();
                        }
                        wanted.made.get().is_some()
                    });
                finished.send(wanted.made.get().is_some()).unwrap();
            });
            waiting.recv_timeout(Duration::from_secs(2)).unwrap();
            // The waiter has released the lock at least once.
            drop(wanted.completion.lock.lock().unwrap());
            other.make_with(|| None);
            other.make_with(|| None);
            assert_eq!(other.completion.notifications.load(Ordering::Relaxed), 1);
            assert_eq!(wanted.completion.notifications.load(Ordering::Relaxed), 0);
            wanted.make_with(|| None);
            assert!(results.recv_timeout(Duration::from_secs(2)).unwrap());
            assert_eq!(wanted.completion.notifications.load(Ordering::Relaxed), 1);
        });
    }

    #[test]
    fn pipeline_completion_observes_a_result_made_before_and_keeps_its_timeout() {
        let p = Pending::new(Vec::new(), None);
        let began = Instant::now();
        let budget = Duration::from_millis(10);
        p.completion.wait(began, budget, || p.made.get().is_some());
        assert!(p.made.get().is_none() && began.elapsed() >= budget);
        p.make_with(|| None);
        let mut calls = 0;
        p.completion.wait(Instant::now(), budget, || {
            calls += 1;
            p.made.get().is_some()
        });
        assert_eq!(calls, 1);
        assert!(matches!(p.made.get(), Some(None)));
    }

    #[test]
    fn worker_count_follows_the_processors_and_the_switch() {
        assert_eq!(worker_count(None, 1), 2);
        assert_eq!(worker_count(None, 24), 16);
        assert_eq!(worker_count(None, 64), 16);
        assert_eq!(worker_count(Some(0), 24), 1);
        assert_eq!(worker_count(Some(20), 24), 20);
    }

    #[test]
    fn a_panicking_pipeline_is_refused_and_the_worker_continues() {
        let bad = Arc::new(Pending::new(Vec::new(), None));
        let good = Arc::new(Pending::new(Vec::new(), None));
        let failed = bad.clone();
        let next = good.clone();
        let worker = std::thread::spawn(move || {
            failed.make_with(|| panic!("synthetic pipeline build panic"));
            next.make_with(|| None);
        });

        worker.join().expect("the pipeline worker should survive");
        assert!(matches!(bad.made.get(), Some(None)));
        assert!(matches!(good.made.get(), Some(None)));

        bad.make_with(|| panic!("the refused pipeline should stay complete"));
    }

    /// A first use queues the pipeline and, within the budget, gets the
    /// worker's answer (here: no host pipeline for no shaders).
    #[test]
    fn first_use_is_made_by_a_worker() {
        let p = Arc::new(Pending::new(Vec::new(), None));
        assert!(ready(&p).is_none());
        assert_ne!(p.queue_state.load(Ordering::Relaxed), NOT_QUEUED);
        let started = Instant::now();
        while p.made.get().is_none() && started.elapsed() < Duration::from_secs(10) {
            std::thread::yield_now();
        }
        assert!(matches!(p.made.get(), Some(None)));
    }

    /// A pipeline left out on purpose is never queued, so never made: it is
    /// counted as left out, and named so, not as "being made" (some 630
    /// indirect ray-tracing resolves a frame were). (VIctory-NVIDIA f149e26.)
    #[test]
    fn pipelines_left_out_are_counted_and_never_queued() {
        let mut p = Pending::new(Vec::new(), None);
        p.left_out = Some("a test's");
        let p = Arc::new(p);
        let before = LEFT_OUT.load(Ordering::Relaxed);
        assert!(ready(&p).is_none());
        assert!(ready(&p).is_none());
        assert!(!now(&p));
        early(&p);
        assert_eq!(p.queue_state.load(Ordering::Relaxed), NOT_QUEUED);
        assert!(p.made.get().is_none());
        assert!(LEFT_OUT.load(Ordering::Relaxed) >= before + 2);
        #[cfg(feature = "diagnostics")]
        assert_eq!(
            missing(&p).as_deref(),
            Some("left out on purpose: a test's")
        );
    }

    #[test]
    fn pending_pipeline_is_recorded_for_the_next_launch() {
        let mut p = Pending::new(Vec::new(), None);
        p.key = "pending-pipeline-test".to_owned();
        // Simulate a worker that has taken the job but cannot finish it yet.
        p.queue_state.store(MAKING, Ordering::Relaxed);
        let p = Arc::new(p);

        assert!(!super::super::library::wanted_early(&p.key));
        assert!(ready(&p).is_none());
        assert!(p.made.get().is_none());
        assert!(super::super::library::wanted_early(&p.key));
    }

    #[test]
    fn draws_promote_early_pipelines_without_claiming_them_twice() {
        let earlier = Arc::new(Pending::new(Vec::new(), None));
        let promoted = Arc::new(Pending::new(Vec::new(), None));
        let requested = Arc::new(Pending::new(Vec::new(), None));
        let mut queue = Queue::new();

        assert_eq!(queue.push(&earlier, EARLY), Some(true));
        assert_eq!(queue.push(&promoted, EARLY), Some(true));
        assert_eq!(queue.push(&requested, REQUESTED), Some(true));
        assert_eq!(queue.push(&promoted, REQUESTED), Some(false));
        assert_eq!(queue.push(&promoted, REQUESTED), None);

        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &requested));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &promoted));
        assert_eq!(queue.push(&promoted, REQUESTED), None);
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &earlier));
        assert!(queue.pop(false, 1).is_none());
    }

    #[test]
    fn pipelines_known_to_take_long_leave_workers_for_the_others() {
        let new = || Arc::new(Pending::new(Vec::new(), None));
        let (long, longer, asked, quick) = (new(), new(), new(), new());
        let mut queue = Queue::new();
        for p in [&long, &longer, &asked] {
            assert_eq!(queue.push_as(p, EARLY, true), Some(true));
        }
        assert_eq!(queue.push_as(&quick, EARLY, false), Some(true));
        // The quick one first, then one long one at a time; one a draw asks
        // for waits for nobody.
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &quick));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &long));
        assert!(queue.pop(false, 1).is_none());
        assert_eq!(queue.push_as(&asked, REQUESTED, true), Some(false));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &asked));
        assert!(!asked.was_slow.load(Ordering::Relaxed));
        assert!(queue.pop(false, 1).is_none());
        queue.slow_now -= 1;
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &longer));
        assert!(queue.pop(false, 1).is_none());
    }

    /// Passes over the screen go before all others, and workers of their own
    /// take nothing else.
    #[test]
    fn passes_over_the_screen_go_first() {
        let of = |screen| {
            let mut p = Pending::new(Vec::new(), None);
            p.screen = screen;
            Arc::new(p)
        };
        let (world, screen) = (of(false), of(true));
        let mut queue = Queue::new();
        assert_eq!(queue.push(&world, REQUESTED), Some(true));
        assert_eq!(queue.push(&screen, REQUESTED), Some(true));
        assert!(Arc::ptr_eq(&queue.pop(true, 1).unwrap(), &screen));
        assert!(queue.pop(true, 1).is_none());
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &world));
    }

    /// Requested compute pipelines go before the other requested ones (a
    /// dropped dispatch may not come again), after the passes over the
    /// screen, and not to the screen's own workers.
    #[test]
    fn pipelines_dispatches_wait_for_go_before_draws() {
        let of = |screen, dispatch| {
            let mut p = Pending::new(Vec::new(), None);
            p.screen = screen;
            p.dispatch = dispatch;
            Arc::new(p)
        };
        let (draw, compute, screen) = (of(false, false), of(false, true), of(true, false));
        let mut queue = Queue::new();
        assert_eq!(queue.push(&draw, REQUESTED), Some(true));
        assert_eq!(queue.push(&compute, REQUESTED), Some(true));
        assert!(queue.pop(true, 1).is_none());
        assert_eq!(queue.push(&screen, REQUESTED), Some(true));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &screen));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &compute));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &draw));
    }
}
