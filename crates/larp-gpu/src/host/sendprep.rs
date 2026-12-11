//! Send as prepared, report mode only (`LARP_SEND_AS_PREPARED=report`, this
//! fork's switch, off unless set; from skuza-oss/vodka,
//! github.com/skuza-oss/vodka, `crates/larp-gpu/src/host/sendprep.rs` at
//! `8c65543`, where it defaults to sending live).
//!
//! The idea: a large submission of the title's sent ahead ([`super::late`])
//! is cut at title-list boundaries into two or three groups, each closed
//! against what comes after it, so that the card could run one group while
//! the CPU prepares the next. A cut must keep unknown title writes and setup
//! syncs in the first group, and later preparation must neither change what
//! an earlier list reads nor read what an earlier group's flight writes.
//!
//! Here the cuts are only planned and timed: the submission is sent whole,
//! as without the switch. Every 5 s a log line says how many calls would be
//! split, into how many groups, the time between each planned group's last
//! list being prepared and the whole submission being sent (an upper bound
//! of what sending early could gain), and why cuts could not be made.
//!
//! Unlike vodka, planning is done without the submission lock (vodka holds
//! it from planning to the last group's send, which only its live mode
//! needs): the flights' writes the plan checks against are a snapshot taken
//! a little earlier than the submission's own.
//!
//! `LARP_SEND_AS_PREPARED_PARTS` (2 or 3) is the most groups a call is cut
//! into, `LARP_SEND_AS_PREPARED_MIN_WEIGHT` the weight below which a call is
//! not cut; both default as vodka's do by the CPU's thread count.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::object::This;

/// A call below this weight (host lists, steps and 64 KiB units of the
/// bytes they copy) is not cut: 512 on CPUs of at most 12 threads, else 256
/// (`LARP_SEND_AS_PREPARED_MIN_WEIGHT`).
fn min_weight() -> u64 {
    static MIN: OnceLock<u64> = OnceLock::new();
    *MIN.get_or_init(|| {
        std::env::var("LARP_SEND_AS_PREPARED_MIN_WEIGHT")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or_else(|| {
                let logical = std::thread::available_parallelism().map_or(8, |n| n.get());
                if logical <= 12 { 512 } else { 256 }
            })
    })
}

/// Boundaries looked at and found not closed, at most, in one call.
const MAX_TRIES: usize = 4;

/// Whether `LARP_SEND_AS_PREPARED=report`, read once. Any other value but
/// none, `0` and `off` is refused with a warning: vodka's live mode is not
/// in this tree.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("LARP_SEND_AS_PREPARED")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        match asked.as_str() {
            "" | "0" | "off" => false,
            "report" => {
                FIRST_FRAME.store(crate::frame::current(), Relaxed);
                tracing::info!(
                    parts = parts(),
                    min_weight = min_weight(),
                    "send as prepared (LARP_SEND_AS_PREPARED=report): groups planned and timed, behaviour unchanged"
                );
                true
            }
            _ => {
                tracing::warn!(
                    asked = asked.as_str(),
                    "LARP_SEND_AS_PREPARED: only report is in this tree (no live sending): off"
                );
                false
            }
        }
    })
}

/// `LARP_SEND_AS_PREPARED_PARTS`: the most groups a call is cut into, 2 or
/// 3; 2 on CPUs of at most 12 threads, else 3.
fn parts() -> usize {
    static PARTS: OnceLock<usize> = OnceLock::new();
    *PARTS.get_or_init(|| {
        let default = if std::thread::available_parallelism().map_or(8, |n| n.get()) <= 12 {
            2usize
        } else {
            3usize
        };
        std::env::var("LARP_SEND_AS_PREPARED_PARTS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(default)
            .clamp(2, 3)
    })
}

// The counters, since the start.
const CALLS: usize = 0;
const SMALL: usize = 1;
const SPLIT: usize = 2;
const GROUPS: usize = 3;
const EARLY: usize = 4;
const ADVANCE_US: usize = 5;
const SUBMITS: usize = 6;
const OUTSIDE_US: usize = 7;
const PLAN_US: usize = 8;
// Cut-offs: a boundary where a cut was due and could not be made, by the
// first reason found (in this order).
const CUT_TWICE: usize = 9;
const CUT_RUN: usize = 10;
const CUT_TITLE_WRITE: usize = 11;
const CUT_READ_REFRESH: usize = 12;
const CUT_READ_FILL: usize = 13;
const CUT_READ_HOST: usize = 14;
const CUT_READ_COPY: usize = 15;
const MISSED: usize = 16;
/// A planned call whose submission did not run its host lists as planned.
const UNMATCHED: usize = 17;
const N: usize = 18;

static TOTAL: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static FIRST_FRAME: AtomicU64 = AtomicU64::new(0);

fn add(i: usize, n: u64) {
    TOTAL[i].fetch_add(n, Relaxed);
}

// Read kinds of a list's steps.
const K_REFRESH: u8 = 0;
const K_FILL: u8 = 1;
const K_HOST: u8 = 2;
const K_COPY: u8 = 3;

/// What a title list's host lists do at submission, as the checks need it.
#[derive(Default)]
struct Summary {
    weight: u64,
    /// A step that may write title memory anywhere, or a setup sync.
    run: bool,
    /// What its steps read: (copy for a refresh, else 0; from; to; kind).
    reads: Vec<(usize, usize, usize, u8)>,
    /// What it writes for later preparation to see: shaders' declared
    /// writes, bottom-of-pipe writes, texture read-backs, title buffer
    /// copies (owner, from, to; owner 0 matches every copy). The same
    /// sources the line of flights takes from a submission
    /// ([`super::Host::execute_late`]).
    writes: Vec<(usize, usize, usize)>,
    /// Title memory its buffer copies write (from, to).
    title_writes: Vec<(usize, usize)>,
}

/// The summary of `hosts` (one title list's host lists). With `line` (the
/// flights' writes in the air, joined, and by copy), what preparation may
/// take to the card is counted among the writes: copies that meet the
/// flights' writes, and the bytes other copies' flights write under a
/// refresh.
fn summary(
    hosts: &[&super::HostList],
    line: Option<(&[(usize, usize)], &[(usize, usize, usize)])>,
) -> Summary {
    use super::Step;
    let mut s = Summary::default();
    for h in hosts {
        let d = h.deferred();
        s.weight += 1;
        for step in &d.copies {
            s.weight += 1;
            match step {
                &Step::Copy(dst, src, len, _) => {
                    s.weight += (len >> 16) as u64;
                    s.reads.push((0, src, src + len, K_COPY));
                    s.reads.push((0, dst, dst + len, K_COPY));
                    s.title_writes.push((dst, dst + len));
                    // A copy may move to the card when it meets a flight.
                    s.writes.push((0, dst, dst + len));
                }
                &Step::Fill(_, src, len, _) => {
                    s.weight += (len >> 16) as u64;
                    s.reads.push((0, src, src + len, K_FILL));
                }
                &Step::HostRead(src, len, _) => s.reads.push((0, src, src + len, K_HOST)),
                Step::Refresh(copy, address, len, _) | Step::Exact(copy, address, len, _) => {
                    let (from, to) = (*address, *address + *len);
                    let mine = std::sync::Arc::as_ptr(copy) as usize;
                    s.reads.push((mine, from, to, K_REFRESH));
                    if matches!(step, Step::Refresh(..))
                        && let Some((w, by)) = line
                        && super::touches_other(w, by, mine, from, to)
                    {
                        // This may update a card-visible copy during
                        // preparation, ahead of every list in the group.
                        s.title_writes.push((from, to));
                        for &(o, a, b) in by
                            .iter()
                            .filter(|&&(o, a, b)| o != mine && a < to && from < b)
                        {
                            s.writes.push((o, a.max(from), b.min(to)));
                        }
                    }
                }
                Step::GpuWrite(copy, address, len) => {
                    s.writes.push((
                        std::sync::Arc::as_ptr(copy) as usize,
                        *address,
                        *address + *len,
                    ));
                }
                Step::Run(_) => s.run = true,
                Step::Host(_) => {}
            }
        }
        s.writes.extend(
            d.writes
                .iter()
                .map(|&(at, _, len)| (0, at, at.saturating_add(len))),
        );
        for &(_, at, [row, rows, pitch]) in &d.backs {
            if row > 0 && rows > 0 {
                let span = rows
                    .saturating_sub(1)
                    .saturating_mul(pitch)
                    .saturating_add(row);
                s.writes.push((0, at, at.saturating_add(span)));
            }
        }
    }
    s
}

/// The prefix's writes and reads, joined, for the checks of what follows.
#[derive(Default)]
struct Prefix {
    written: Vec<(usize, usize)>,
    by_copy: Vec<(usize, usize, usize)>,
    read: Vec<(usize, usize)>,
}

impl Prefix {
    fn take(&mut self, summaries: &[Summary]) {
        let writes = || summaries.iter().flat_map(|s| s.writes.iter().copied());
        super::join_ranges(&mut self.written, writes().map(|(_, a, b)| (a, b)));
        super::join_copy_ranges(&mut self.by_copy, writes());
        super::join_ranges(
            &mut self.read,
            summaries
                .iter()
                .flat_map(|s| s.reads.iter().map(|&(_, a, b, _)| (a, b))),
        );
    }
}

/// Why `rest` is not closed against the prefix `p`, if it is not. A
/// refresh meets only another copy's writes (owner 0, a read-back or a
/// copy of unknown copy, is another to every copy: no copy is at address
/// 0).
fn rest_reason(p: &Prefix, rest: &[Summary]) -> Option<usize> {
    if rest.iter().any(|s| s.run) {
        return Some(CUT_RUN);
    }
    if rest
        .iter()
        .flat_map(|s| s.title_writes.iter())
        .any(|&(a, b)| super::touches(&p.read, a, b))
    {
        return Some(CUT_TITLE_WRITE);
    }
    if p.written.is_empty() {
        return None;
    }
    for s in rest {
        for &(copy, a, b, kind) in &s.reads {
            let hit = match kind {
                K_REFRESH => super::touches_other(&p.written, &p.by_copy, copy, a, b),
                _ => super::touches(&p.written, a, b),
            };
            if hit {
                return Some(match kind {
                    K_REFRESH => CUT_READ_REFRESH,
                    K_FILL => CUT_READ_FILL,
                    K_HOST => CUT_READ_HOST,
                    _ => CUT_READ_COPY,
                });
            }
        }
    }
    None
}

/// The groups of a call: title-list boundaries `[0, .., n]`, and per title
/// list its host lists' count.
struct Plan {
    bounds: Vec<usize>,
    hosts: Vec<usize>,
}

/// A lower bound of the weight of `lists` (the same sum as [`summary`]'s,
/// stopped at `threshold`) without the summaries' allocations, for the
/// many small calls.
fn quick_weight(lists: &[This], threshold: u64) -> u64 {
    use super::Step;
    let mut total = 0u64;
    for &l in lists {
        for h in crate::list::host_lists_of(l) {
            let d = h.deferred();
            total += 1 + d.copies.len() as u64;
            if total >= threshold {
                return total;
            }
            for step in &d.copies {
                if let &Step::Copy(_, _, len, _) | &Step::Fill(_, _, len, _) = step {
                    total += (len >> 16) as u64;
                    if total >= threshold {
                        return total;
                    }
                }
            }
        }
    }
    total
}

/// Plans the cuts of `lists` (the call's lists that run at once).
#[cfg(test)]
fn plan(lists: &[This]) -> Plan {
    plan_with(lists, min_weight())
}

fn plan_with(lists: &[This], threshold: u64) -> Plan {
    let n = lists.len();
    let mut seen = super::FastSet::<This>::default();
    if lists
        .iter()
        .copied()
        .filter(|list| !list.is_null())
        .any(|list| !seen.insert(list))
    {
        add(CUT_TWICE, 1);
        return Plan {
            bounds: vec![0, n],
            hosts: Vec::new(),
        };
    }
    let hosts: Vec<Vec<&super::HostList>> = lists
        .iter()
        .map(|&l| crate::list::host_lists_of(l))
        .collect();
    let counts: Vec<usize> = hosts.iter().map(Vec::len).collect();
    let (written, by_copy) = {
        let line = super::line();
        (line.written.clone(), line.by_copy.clone())
    };
    let sums: Vec<Summary> = lists
        .iter()
        .zip(&hosts)
        .map(|(&list, hosts)| {
            let mut summary = summary(hosts, Some((&written, &by_copy)));
            // Setup syncs stay in the first group: they order the whole
            // submission behind earlier work on the other queue.
            summary.run |= crate::list::has_setup_sync(list);
            summary
        })
        .collect();
    let bounds = cut_bounds_with(&sums, parts(), threshold);
    Plan {
        bounds,
        hosts: counts,
    }
}

#[cfg(test)]
fn cut_bounds(sums: &[Summary], groups: usize) -> Vec<usize> {
    cut_bounds_with(sums, groups, 256)
}

/// The boundaries of `sums` cut into at most `groups` groups aiming at a
/// quarter, a quarter and a half of the weight (three) or two halves (two).
fn cut_bounds_with(sums: &[Summary], groups: usize, threshold: u64) -> Vec<usize> {
    let n = sums.len();
    let total: u64 = sums.iter().map(|s| s.weight).sum();
    if total < threshold {
        add(SMALL, 1);
        return vec![0, n];
    }
    let targets: Vec<u64> = (1..groups).map(|k| total >> (groups - k)).collect();
    let mut bounds = vec![0];
    let mut t = 0;
    let mut weight = 0u64;
    let mut prefix = Prefix::default();
    let mut covered = 0;
    let mut tries = 0;
    for j in 1..n {
        weight += sums[j - 1].weight;
        if t >= targets.len() {
            break;
        }
        if weight < targets[t] {
            continue;
        }
        prefix.take(&sums[covered..j]);
        covered = j;
        match rest_reason(&prefix, &sums[j..]) {
            None => {
                bounds.push(j);
                while t < targets.len() && weight >= targets[t] {
                    t += 1;
                }
            }
            Some(why) => {
                add(why, 1);
                // Each look scans what follows: a few, then the rest goes
                // as one group.
                tries += 1;
                if tries >= MAX_TRIES {
                    break;
                }
            }
        }
    }
    add(MISSED, (targets.len() - t) as u64);
    bounds.push(n);
    bounds
}

/// The call this thread is sending, for the hooks in `Host::submit`.
struct Call {
    /// Where each planned group's host lists end among the submission's
    /// runs.
    run_ends: Vec<usize>,
    /// The submission under way: its start, and each run's preparation's
    /// end.
    begun: Option<Instant>,
    prepared: Vec<Instant>,
}

thread_local! {
    static CALL: RefCell<Option<Call>> = const { RefCell::new(None) };
}

/// Clears this thread's call when the submission is over, however it
/// ends.
pub(crate) struct Clear;

impl Drop for Clear {
    fn drop(&mut self) {
        CALL.with(|c| *c.borrow_mut() = None);
    }
}

/// From `crate::queue`'s `submit_cut`, for the title's lists of a call
/// that run at once, sent ahead ([`super::late`]): takes their host sides
/// as [`crate::list::detach`] does. With the switch on, a call heavy enough
/// is planned first (the host lists are summarised before they are taken)
/// and its groups are timed in the submission that follows on this thread
/// until the returned guard is dropped.
pub(crate) fn detach(lists: &[This]) -> (Vec<crate::list::Detached>, Vec<usize>, Option<Clear>) {
    let Some(plan) = planned(lists) else {
        let (taken, order) = crate::list::detach(lists);
        return (taken, order, None);
    };
    let (taken, order) = crate::list::detach(lists);
    let groups = plan.bounds.len() - 1;
    let mut run_ends = Vec::with_capacity(groups);
    let mut at = 0;
    for g in 0..groups {
        at += plan.hosts[plan.bounds[g]..plan.bounds[g + 1]]
            .iter()
            .sum::<usize>();
        run_ends.push(at);
    }
    if at != order.len() || order.iter().enumerate().any(|(i, &o)| i != o) {
        add(UNMATCHED, 1);
        return (taken, order, None);
    }
    CALL.with(|c| {
        *c.borrow_mut() = Some(Call {
            run_ends,
            begun: None,
            prepared: Vec::new(),
        });
    });
    (taken, order, Some(Clear))
}

/// The plan of `lists` if the switch is on and it cuts them in two or
/// more groups.
fn planned(lists: &[This]) -> Option<Plan> {
    if !on() {
        return None;
    }
    line_due();
    add(CALLS, 1);
    if lists.len() < 2 {
        add(SMALL, 1);
        return None;
    }
    let threshold = min_weight();
    if quick_weight(lists, threshold) < threshold {
        add(SMALL, 1);
        return None;
    }
    let planning = Instant::now();
    let plan = plan_with(lists, threshold);
    add(PLAN_US, planning.elapsed().as_micros() as u64);
    (plan.bounds.len() > 2).then_some(plan)
}

/// `Host::submit`, on entry.
pub(super) fn begin() {
    if !on() {
        return;
    }
    CALL.with(|c| {
        if let Some(call) = c.borrow_mut().as_mut() {
            call.begun = Some(Instant::now());
            call.prepared.clear();
        }
    });
}

/// `Host::submit`: a run's steps have run.
pub(super) fn prepared() {
    if !on() {
        return;
    }
    CALL.with(|c| {
        if let Some(call) = c.borrow_mut().as_mut() {
            call.prepared.push(Instant::now());
        }
    });
}

/// `Host::submit`: the submission of `runs` host lists was sent with its
/// fence signalled behind it.
pub(super) fn sent(runs: usize) {
    if !on() {
        return;
    }
    CALL.with(|c| {
        let mut c = c.borrow_mut();
        let Some(call) = c.as_mut() else { return };
        let now = Instant::now();
        if let Some(begun) = call.begun.take() {
            let outside = match (call.prepared.first(), call.prepared.last()) {
                (Some(&first), Some(&last)) => {
                    first.duration_since(begun) + now.duration_since(last)
                }
                _ => now.duration_since(begun),
            };
            add(SUBMITS, 1);
            add(OUTSIDE_US, outside.as_micros() as u64);
        }
        let groups = call.run_ends.len();
        add(GROUPS, groups as u64);
        if groups > 1 {
            add(SPLIT, 1);
            add(EARLY, (groups - 1) as u64);
        }
        if call.prepared.len() != runs || call.run_ends.last() != Some(&runs) {
            add(UNMATCHED, 1);
            return;
        }
        let advance: u64 = call.run_ends[..groups - 1]
            .iter()
            .filter(|&&end| end > 0)
            .map(|&end| now.duration_since(call.prepared[end - 1]).as_micros() as u64)
            .sum();
        add(ADVANCE_US, advance);
    });
}

/// The interval's line every 5 s; looked at with each call.
fn line_due() {
    static LINE_MS: AtomicU64 = AtomicU64::new(0);
    static SHOWN: Mutex<([u64; N], u64, u64)> = Mutex::new(([0; N], 0, 0));
    let now = super::now_ms();
    let last = LINE_MS.load(Relaxed);
    if now < last + 5_000
        || LINE_MS
            .compare_exchange(last, now, Relaxed, Relaxed)
            .is_err()
    {
        return;
    }
    let total: [u64; N] = std::array::from_fn(|i| TOTAL[i].load(Relaxed));
    let frame = crate::frame::current();
    let (d, frames, secs) = {
        let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        let d: [u64; N] = std::array::from_fn(|i| total[i].saturating_sub(shown.0[i]));
        let since = if shown.2 == 0 {
            FIRST_FRAME.load(Relaxed)
        } else {
            shown.1
        };
        let secs = (if shown.2 == 0 {
            0
        } else {
            now.saturating_sub(shown.2)
        }) as f64
            / 1e3;
        *shown = (total, frame, now.max(1));
        (d, frame.saturating_sub(since).max(1) as f64, secs)
    };
    say(&d, frames, &format!("last {secs:.0} s"));
}

fn say(d: &[u64; N], frames: f64, when: &str) {
    let per = |n: u64| n as f64 / frames;
    let ms = |us: u64| us as f64 / 1e3 / frames;
    let outside = if d[SUBMITS] == 0 {
        0.0
    } else {
        d[OUTSIDE_US] as f64 / 1e3 / d[SUBMITS] as f64
    };
    tracing::info!(
        "send as prepared (LARP_SEND_AS_PREPARED=report) {when}: frames={frames:.0} calls={} split_calls={} \
         small_calls={} groups_per_frame={:.2} sent_early_per_frame={:.2} ms_gained_per_frame={:.2} (upper bound: \
         planned groups' last list prepared to the send) outside_steps_ms_per_submission={outside:.3} \
         submissions={} plan_ms_per_frame={:.3} unmatched={}; cut-offs: named_twice={} run={} title_write={} \
         read_refresh={} read_fill={} read_host={} read_copy={} targets_missed={}",
        d[CALLS],
        d[SPLIT],
        d[SMALL],
        per(d[GROUPS]),
        per(d[EARLY]),
        ms(d[ADVANCE_US]),
        d[SUBMITS],
        ms(d[PLAN_US]),
        d[UNMATCHED],
        d[CUT_TWICE],
        d[CUT_RUN],
        d[CUT_TITLE_WRITE],
        d[CUT_READ_REFRESH],
        d[CUT_READ_FILL],
        d[CUT_READ_HOST],
        d[CUT_READ_COPY],
        d[MISSED],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_as_prepared_cuts_only_heavy_calls_at_title_list_boundaries() {
        let mut lists = [63, 64, 128].map(|weight| Summary {
            weight,
            ..Summary::default()
        });
        assert_eq!(cut_bounds(&lists, 3), [0, 3]);
        lists[0].weight += 1;
        assert_eq!(cut_bounds(&lists, 3), [0, 1, 2, 3]);
        assert_eq!(cut_bounds(&lists, 2), [0, 2, 3]);
    }

    #[test]
    fn send_as_prepared_keeps_a_call_naming_a_list_twice_whole() {
        // The guard returns before the title lists are looked at.
        let list: This = std::ptr::dangling();
        assert_eq!(plan(&[list, list]).bounds, [0, 2]);
    }

    #[test]
    fn send_as_prepared_refuses_a_cut_with_a_dependency_either_way() {
        let mut prefix = Prefix::default();
        prefix.take(&[Summary {
            reads: vec![(1, 10, 20, K_REFRESH)],
            writes: vec![(1, 30, 40)],
            ..Summary::default()
        }]);
        assert_eq!(
            rest_reason(
                &prefix,
                &[Summary {
                    run: true,
                    ..Summary::default()
                }]
            ),
            Some(CUT_RUN)
        );
        let write = Summary {
            title_writes: vec![(19, 22)],
            ..Summary::default()
        };
        assert_eq!(rest_reason(&prefix, &[write]), Some(CUT_TITLE_WRITE));
        for (kind, reason) in [
            (K_REFRESH, CUT_READ_REFRESH),
            (K_FILL, CUT_READ_FILL),
            (K_HOST, CUT_READ_HOST),
            (K_COPY, CUT_READ_COPY),
        ] {
            let read = Summary {
                reads: vec![(2, 35, 45, kind)],
                ..Summary::default()
            };
            assert_eq!(rest_reason(&prefix, &[read]), Some(reason));
        }
        // A refresh of the same copy that wrote, and a read past the
        // writes, are closed.
        let read = Summary {
            reads: vec![(1, 35, 45, K_REFRESH), (0, 40, 50, K_HOST)],
            ..Summary::default()
        };
        assert_eq!(rest_reason(&prefix, &[read]), None);
    }
}
