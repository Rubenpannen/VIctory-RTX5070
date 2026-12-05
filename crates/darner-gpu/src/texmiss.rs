//! Diagnostics: a file of the textures that were shown late or not at all,
//! one line each, for looking at after a run (`DARNER_TEXTURE_MISS=<ms>`:
//! lines for what took that long or longer, 0 for every one; unset: no
//! file).
//!
//! Darner's own counts of this are sums since the start or over five
//! seconds: the slots the pass served and the frames they had waited
//! (`descriptor::host::SERVED`), what came of the slots it took
//! (`draw::HEAP_TEXTURE_SLOTS`), the slots shown after their texture's
//! upload (`descriptor::host::LATE`, `FLIPPED`), the slots held back,
//! parked or made small. Nothing says which slot. Here every line names the
//! slot, where the texture's memory is, and what it is (size, format,
//! levels), so that the ones that wait can be told apart: big or small,
//! which formats, the same ones again and again or new ones. Each line is
//! written where Darner counts the event; this module counts nothing a
//! second time.
//!
//! The file is `<data_dir>\logs\textures-<date>-<time>Z.csv`, with these
//! columns:
//!
//! - `utc`, `ms`, `frame`: the time of day, the milliseconds since the
//!   layer's first clock reading (`crate::host::now_ms`) and the title's
//!   frame.
//! - `event`:
//!   - `up_to_date`: the pass over textures picked by index brought the
//!     slot up to date (its upload is recorded, the host copy held its
//!     bytes, or the draws that read it through a table keep it so) and the
//!     queue took that: `waited_ms` and `frames` since the slot was written
//!     or its memory changed, `noticed_ms` since a look last found its
//!     memory away. The queue keeps frames, not times
//!     (`TextureQueue`'s entries), so `waited_ms` is to a frame: from the
//!     first pass of the frame the slot was written in. Empty where that
//!     frame is not known (written before the file was opened, or more than
//!     16,384 frames ago), and for a slot uploaded again because a look
//!     found its memory changed after its upload. The queue counts a slot
//!     whose memory comes as written anew then, so for a slot that was held
//!     up (`why`) `waited_ms` is since the first look that found it so, if
//!     that is longer; `frames` stays the queue's.
//!   - `shown_new`, `shown_sharper`, `shown_moved`: the slot was made from
//!     its view once the upload had run, showing a texture new to it, a
//!     sharper level, or the copy its texture was moved to
//!     (`DARNER_TEX_PARK=2`): `waited_ms` since that was last asked, and for a
//!     new one `frames` since then (it shows the neutral texture, a
//!     stand-in or what it showed before meanwhile). Written also when that
//!     is two frames or more, however short the wait.
//!   - `not_shown`: the upload had run, but the slot was written again or
//!     its memory had gone, and it was not made from that view.
//!   - `made_null`, `made_neutral`: the slot showed a texture whose memory
//!     stayed away (`HostHeap::texture_slot_gone`): it shows nothing from
//!     now on, or, with `DARNER_GONE_NEUTRAL` (Darner's default), the
//!     neutral texture. `waited_ms` since the first look that found it away.
//!   - `made_again`: slot eviction (`DARNER_SLOT_EVICT`) had made the slot
//!     null, letting its texture's host copy go for room on the card, and
//!     the texture was made again as something asked for it: `waited_ms`
//!     since the slot was made null. A short one is a texture let go while
//!     it was in use (Darner's own line counts those made again within two
//!     seconds, `resource::slot_evict_line`, by texture; here by slot).
//!     Always written. A slot the title wrote again meanwhile has no line.
//!   - `waiting`: every few seconds, a slot still in the queue that waits
//!     for its memory (the longest written of them, [`WAITING_MOST`] at
//!     most), with `waited_ms` and `frames` so far (as of `up_to_date`),
//!     `looks` looks that found nothing to upload and `mapped` bytes of it
//!     there at its last upload in part.
//!   - `waiting_all`: with those, how many slots the queue holds (`looks`),
//!     and how many of them wait (`frames`).
//! - `slot`: the title's slot in its view heap.
//! - `why`: what happened to the slot since its last line that ended a
//!   wait, each with the number of times. What held it up: `away` (its
//!   memory was not mapped at a look), `no_more` (in part, and no more of
//!   it had come), `no_room` (the card had no room for a new texture and
//!   the slot was held back), `park_pass` (with `DARNER_TEX_PARK`: the
//!   pass had let its bytes of whole copies be made, the slot waited for
//!   the next), `small` (no room: the texture was made from its small
//!   levels, `DARNER_SMALL_WHEN_FULL`, and shows blurred until it grows),
//!   and `turn` with the frames the slot was due before the pass took it,
//!   if two or more. A slot with one of these gets its `up_to_date` line
//!   however short the wait. What is only noted, and makes no line by
//!   itself: `over_line` (no room, but its first copy was let in just over
//!   the line), `parked` (no room: its whole copy was made in a card hole
//!   or the PC's memory), `tiny` (no room: made as the tiny copy of
//!   texture residency), `neutral` (it was given the neutral texture
//!   meanwhile) and `stand_in` (one of `DARNER_NO_NEUTRAL`'s stand-ins).
//! - `kind`: `placed` for a texture the title placed in memory, `object`
//!   for a texture object, `-` where the slot's view is not known any more.
//! - `address`, `width`, `height`, `depth`, `levels`, `format`, `layout`,
//!   `flags`: where the texture's memory is and its description, as the
//!   title gave them (of an object: the object, and its width, height and
//!   format); `first`: the first level its view shows; `view_format`: the
//!   view's format.
//! - `bytes`, `mapped`: the bytes of its memory from that level on, and
//!   how many of them were mapped at the look (empty: not asked).
//! - `room`: whether the card had room for new textures at the pass.
//!
//! The lines hold addresses and descriptions of the title's data, so the
//! file may not lie in a source tree (`darner_core::ensure_outside_repo`).
//!
//! Not in the file: a slot made null by slot eviction whose texture is not
//! asked for again (Darner let the copy of a texture not used for long go
//! on purpose, and nothing missed it).
//!
//! This fork's addition (from the old tree's `texmiss.rs` at the tag
//! `before-darner`: 489b474b2, 1e61fb564). The old tree's `texlate.rs`, the
//! log's sums of the same waits, is not carried: Darner has those sums, in
//! frames.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};

use crate::descriptor::View;
use crate::descriptor::host::HostHeap;

/// What happened to a slot ([`why`]); the names are [`WHYS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    Away = 0,
    NoMore = 1,
    NoRoom = 2,
    ParkPass = 3,
    Small = 4,
    OverLine = 5,
    Parked = 6,
    Tiny = 7,
    Neutral = 8,
    StandIn = 9,
}

const WHYS: [&str; 10] = [
    "away",
    "no_more",
    "no_room",
    "park_pass",
    "small",
    "over_line",
    "parked",
    "tiny",
    "neutral",
    "stand_in",
];
/// The first so many of [`WHYS`] held the slot up: its `up_to_date` line is
/// written however short the wait. The others are noted only.
const HOLD_UPS: usize = 5;
/// From here on, [`WHYS`] say what the slot showed until its new view was
/// shown: they belong to that line, not to the `up_to_date` one before it.
const STOOD: usize = 8;

/// The most `waiting` lines of one look at the queue.
const WAITING_MOST: usize = 512;
/// Milliseconds between two such looks.
const WAITING_EVERY_MS: u64 = 5000;
/// Frames whose time is kept ([`Frames`]): nine minutes at 30 a second.
const FRAMES_KEPT: usize = 1 << 14;
/// A flip asked longer ago than this and never heard of again is forgotten.
const ASKED_KEPT_MS: u64 = 120_000;
/// A slot made null by slot eviction longer ago than this is forgotten: its
/// texture was not missed.
const EVICTED_KEPT_MS: u64 = 600_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Event {
    UpToDate,
    ShownNew,
    ShownSharper,
    ShownMoved,
    NotShown,
    MadeNull,
    MadeNeutral,
    MadeAgain,
    Waiting,
    WaitingAll,
}

impl Event {
    fn name(self) -> &'static str {
        match self {
            Event::UpToDate => "up_to_date",
            Event::ShownNew => "shown_new",
            Event::ShownSharper => "shown_sharper",
            Event::ShownMoved => "shown_moved",
            Event::NotShown => "not_shown",
            Event::MadeNull => "made_null",
            Event::MadeNeutral => "made_neutral",
            Event::MadeAgain => "made_again",
            Event::Waiting => "waiting",
            Event::WaitingAll => "waiting_all",
        }
    }
}

/// What happened to one slot since its last line that ended a wait: how
/// many times each of [`WHYS`], when a look last found its memory away, and
/// when it was first found held up (`crate::host::now_ms`; 0: never).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    counts: [u32; WHYS.len()],
    away: u64,
    since: u64,
}

impl Held {
    /// How long a slot has waited at `now`: `waited` by the queue's frames,
    /// or since it was first found held up, if that is longer. (The queue
    /// counts a slot whose memory came, or was written, as written anew
    /// then, `TextureQueue::changed`: a slot whose memory was away for a
    /// minute is served a frame after its "write", and Darner's own count
    /// of slots served after their memory was found not there stayed 0 in
    /// a run with 36,119 such lines.)
    fn waited(held: Option<&Held>, waited: Option<u64>, now: u64) -> Option<u64> {
        let held_up = held
            .filter(|held| held.since != 0)
            .map(|held| now.saturating_sub(held.since));
        match (waited, held_up) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        }
    }
}

#[derive(Default)]
struct Slots {
    held: HashMap<u32, Held>,
}

impl Slots {
    fn note(&mut self, slot: u32, why: Why, now: u64) {
        let held = self.held.entry(slot).or_default();
        held.counts[why as usize] = held.counts[why as usize].saturating_add(1);
        if why == Why::Away {
            held.away = now;
        }
        if (why as usize) < HOLD_UPS && held.since == 0 {
            held.since = now;
        }
    }

    /// What `event`'s line of `slot` says of it, taken out as far as the
    /// event ends it: a slot made null or neutral starts anew; one up to
    /// date keeps only what it shows meanwhile ([`STOOD`]), which the line
    /// of its being shown, or not, takes; a slot still waiting keeps all.
    fn take(&mut self, event: Event, slot: u32) -> Option<Held> {
        let none = [0; WHYS.len()];
        match event {
            Event::MadeNull | Event::MadeNeutral => self.held.remove(&slot),
            Event::UpToDate => {
                let held = self.held.get_mut(&slot)?;
                let mut taken = *held;
                taken.counts[STOOD..].fill(0);
                held.counts[..STOOD].fill(0);
                (held.away, held.since) = (0, 0);
                if held.counts == none {
                    self.held.remove(&slot);
                }
                Some(taken)
            }
            Event::ShownNew | Event::ShownSharper | Event::ShownMoved | Event::NotShown => {
                let held = self.held.get_mut(&slot)?;
                let taken = *held;
                held.counts[STOOD..].fill(0);
                if held.counts == none {
                    self.held.remove(&slot);
                }
                Some(taken)
            }
            Event::MadeAgain | Event::Waiting => self.held.get(&slot).copied(),
            Event::WaitingAll => None,
        }
    }
}

/// The time of the first pass of each of the last [`FRAMES_KEPT`] frames:
/// the queue of textures picked by index keeps the frame a slot was written
/// in (`TextureQueue`'s entries are packed, and hold no times), and this
/// says when that was.
struct Frames {
    /// By frame modulo the length: the frame and its time.
    ring: Vec<(u64, u64)>,
    /// The last frame noted (0: none yet).
    last: u64,
}

impl Frames {
    fn new(kept: usize) -> Self {
        Frames {
            ring: vec![(0, 0); kept],
            last: 0,
        }
    }

    /// A pass of `frame` runs at `now`. A frame no pass ran in gets the
    /// time of the next one that had one.
    fn tick(&mut self, frame: u64, now: u64) {
        if frame == 0 || frame <= self.last {
            return;
        }
        let kept = self.ring.len() as u64;
        let from = if self.last == 0 {
            frame
        } else {
            (self.last + 1).max(frame.saturating_sub(kept - 1))
        };
        for f in from..=frame {
            self.ring[(f % kept) as usize] = (f, now);
        }
        self.last = frame;
    }

    /// When `frame` was, if it is kept.
    fn at(&self, frame: u64) -> Option<u64> {
        let (f, ms) = self.ring[(frame % self.ring.len() as u64) as usize];
        (frame != 0 && f == frame).then_some(ms)
    }
}

struct File {
    out: std::io::BufWriter<std::fs::File>,
    /// The shortest wait a line is written for, in ms.
    least: u64,
    slots: Slots,
    /// When each flip not yet heard of was asked, by heap, slot and record.
    asked: HashMap<(usize, u32, u64), u64>,
    /// When slot eviction made each slot null, by slot and title texture,
    /// until the texture is made again.
    evicted: HashMap<(u32, usize), u64>,
    frames: Frames,
    /// Lines since the last flush.
    unflushed: u32,
}

static FILE: Mutex<Option<File>> = Mutex::new(None);
/// Whether lines are written: not asked yet, [`OFF`] or [`ON`]. Only the
/// pass asks ([`pass`]): the other notes are made where a lock of Darner's
/// may be held (the texture queue's, a slot's), and reading the settings
/// and making a file is nothing to do there.
static STATE: AtomicU8 = AtomicU8::new(0);
const OFF: u8 = 1;
const ON: u8 = 2;

/// Whether lines are written: the switch is set and the file was made.
fn on() -> bool {
    STATE.load(Relaxed) == ON
}

/// Makes the file if `DARNER_TEXTURE_MISS` asks for it; whether it is there.
fn open() -> bool {
    let mut file = FILE.lock().unwrap_or_else(|e| e.into_inner());
    match STATE.load(Relaxed) {
        ON => return true,
        OFF => return false,
        _ => {}
    }
    // (Read here, by its whole name: `DARNER_TEXTURE_MISS`. This file is
    // compiled in only with the `diagnostics` feature.)
    let Ok(set) = std::env::var("DARNER_TEXTURE_MISS") else {
        STATE.store(OFF, Relaxed);
        return false;
    };
    let made = set
        .trim()
        .parse::<u64>()
        .map_err(|_| "expected milliseconds".to_owned())
        .and_then(|least| {
            let folder = crate::drawstats::folder().ok_or("no data folder")?;
            let (date, [h, m, s, _]) = crate::drawstats::clock();
            let path = folder
                .join("logs")
                .join(format!("textures-{date}-{h:02}{m:02}{s:02}Z.csv"));
            darner_core::ensure_outside_repo(&path).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(folder.join("logs")).map_err(|e| e.to_string())?;
            let made = std::fs::File::create(&path).map_err(|e| e.to_string())?;
            Ok((least, path, made))
        });
    match made {
        Ok((least, path, made)) => {
            let mut out = std::io::BufWriter::with_capacity(1 << 16, made);
            let _ = writeln!(
                out,
                "utc,ms,frame,event,slot,waited_ms,noticed_ms,frames,looks,why,kind,address,width,height,depth,levels,format,layout,flags,\
                 first,view_format,bytes,mapped,room"
            );
            *file = Some(File {
                out,
                least,
                slots: Slots::default(),
                asked: HashMap::new(),
                evicted: HashMap::new(),
                frames: Frames::new(FRAMES_KEPT),
                unflushed: 0,
            });
            STATE.store(ON, Relaxed);
            tracing::info!(
                file = %path.display(),
                least_ms = least,
                "textures shown late or not at all are written to a file, a line each (DARNER_TEXTURE_MISS)"
            );
            true
        }
        Err(error) => {
            STATE.store(OFF, Relaxed);
            tracing::warn!(%error, value = %set, "DARNER_TEXTURE_MISS: no file, nothing is written");
            false
        }
    }
}

/// What a line says beside its event and slot; `None`: not known, left
/// empty.
#[derive(Clone, Copy, Default)]
struct Line {
    waited_ms: Option<u64>,
    frames: Option<u64>,
    looks: Option<u64>,
    /// Frames the slot was due before the pass took it.
    turn: Option<u64>,
    mapped: Option<u64>,
    room: Option<bool>,
}

/// The columns of `view` from `kind` to `bytes`. (Takes no lock: it is
/// called with this module's held, under a slot's.)
fn described(view: Option<&View>) -> String {
    match view {
        Some(View::Placed(_, resource, desc)) => {
            let address = u64::from(desc[10]) | u64::from(desc[11]) << 32;
            let width = u64::from(resource[4]) | u64::from(resource[5]) << 32;
            let first = crate::resource::first_mip(desc);
            let bytes = crate::resource::placed_bytes_from(resource, first)
                .map_or(String::new(), |b| b.to_string());
            format!(
                "placed,{address:#x},{width},{},{},{},{},{},{:#x},{first},{},{bytes}",
                resource[6],
                resource[7] & 0xffff,
                resource[7] >> 16,
                resource[8],
                resource[11],
                resource[12],
                desc[0]
            )
        }
        Some(View::Shader(object, desc)) => {
            let shape = crate::resource::texture_kind(*object as crate::object::This)
                .map_or(",,,,".to_owned(), |(width, height, format)| {
                    format!("{width},{height},,,{format}")
                });
            let (first, view_format) = desc.map_or((String::new(), String::new()), |d| {
                (crate::resource::first_mip(&d).to_string(), d[0].to_string())
            });
            format!("object,{object:#x},{shape},,,{first},{view_format},")
        }
        _ => "-,,,,,,,,,,,".into(),
    }
}

/// Whether `event`'s line is written, and its `why` then: an event that
/// took less than `least` milliseconds and was held up by nothing is not
/// (`always`: whatever it took).
fn wanted(
    event: Event,
    line: &Line,
    held: Option<&Held>,
    least: u64,
    always: bool,
) -> Option<String> {
    let ends = matches!(
        event,
        Event::UpToDate | Event::MadeNull | Event::MadeNeutral
    );
    let shown = matches!(
        event,
        Event::ShownNew | Event::ShownSharper | Event::ShownMoved
    );
    // Long, or shown frames after it was asked for, or held up by something.
    // (Not by the neutral texture alone: every slot new to a texture has
    // that for a moment, and one 32x32 texture that 81,303 slots showed
    // made 42 % of a file's lines so, 55 MB in five minutes; old tree.)
    let long = line.waited_ms.is_some_and(|ms| ms >= least)
        || shown && line.frames.is_some_and(|frames| frames >= 2);
    // Due for two frames or more before the pass took it: it waited for its
    // turn (the pass has a time for each frame).
    let turn = line.turn.filter(|&frames| frames >= 2);
    let held_up =
        turn.is_some() || held.is_some_and(|held| held.counts[..HOLD_UPS].iter().any(|&n| n > 0));
    if !(always || long || ends && held_up) {
        return None;
    }
    let mut parts: Vec<String> = held.map_or(Vec::new(), |held| {
        WHYS.iter()
            .zip(held.counts)
            .filter(|&(_, n)| n > 0)
            .map(|(name, n)| format!("{name}:{n}"))
            .collect()
    });
    parts.extend(turn.map(|frames| format!("turn:{frames}")));
    Some(parts.join(" "))
}

impl File {
    /// A line of `event` for slot `slot`, whose view is `view`, if it is
    /// wanted ([`wanted`]); `held`: what [`Slots::take`] gave for it.
    fn put(
        &mut self,
        event: Event,
        slot: u32,
        view: Option<&View>,
        line: &Line,
        held: Option<Held>,
        always: bool,
    ) {
        let now = crate::host::now_ms();
        // (The lines of a wait for the texture's memory or for room; those
        // of a slot shown, or not, say how long since that was asked.)
        let mut line = *line;
        if matches!(
            event,
            Event::UpToDate | Event::MadeNull | Event::MadeNeutral | Event::Waiting
        ) {
            line.waited_ms = Held::waited(held.as_ref(), line.waited_ms, now);
        }
        let Some(why) = wanted(event, &line, held.as_ref(), self.least, always) else {
            return;
        };
        let noticed = held
            .filter(|held| held.away != 0)
            .map(|held| now.saturating_sub(held.away));
        let (_, [h, m, s, ms]) = crate::drawstats::clock();
        let number = |n: Option<u64>| n.map_or(String::new(), |n| n.to_string());
        let _ = writeln!(
            self.out,
            "{h:02}:{m:02}:{s:02}.{ms:03},{now},{},{},{slot},{},{},{},{},{why},{},{},{}",
            crate::frame::current(),
            event.name(),
            number(line.waited_ms),
            number(noticed),
            number(line.frames),
            number(line.looks),
            described(view),
            number(line.mapped),
            line.room.map_or("", |room| if room { "1" } else { "0" }),
        );
        self.unflushed += 1;
        if self.unflushed >= 256 {
            self.unflushed = 0;
            let _ = self.out.flush();
        }
    }
}

/// A line of `event` for slot `slot` with what happened to the slot so far.
fn emit(event: Event, slot: u32, view: Option<&View>, line: &Line, always: bool) {
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let held = file.slots.take(event, slot);
        file.put(event, slot, view, line, held, always);
    }
}

/// `why` happened to slot `slot` (counted until the line that says so).
pub(crate) fn why(slot: u32, why: Why) {
    if !on() {
        return;
    }
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        file.slots.note(slot, why, crate::host::now_ms());
    }
}

/// What became of a slot whose host texture the card had no room for, by
/// what the pass (`draw.rs` `heap_textures`) decided: made from its small
/// levels, left for the next pass, let in over the line, made as its tiny
/// copy, parked; none of these: held back.
fn fared([small, pass_full, first_upload, tiny, parked]: [bool; 5]) -> Why {
    if small {
        Why::Small
    } else if pass_full {
        Why::ParkPass
    } else if first_upload {
        Why::OverLine
    } else if tiny {
        Why::Tiny
    } else if parked {
        Why::Parked
    } else {
        Why::NoRoom
    }
}

/// The pass found no room on the card for the host texture slot `slot`
/// needs; `how`: see [`fared`].
pub(crate) fn no_room(slot: u32, how: [bool; 5]) {
    if on() {
        why(slot, fared(how));
    }
}

/// Slot `slot` shows the neutral texture (`neutral`) or another stand-in
/// (`stand_in`) until its texture's upload has run.
pub(crate) fn stood(slot: u32, neutral: bool, stand_in: bool) {
    if !on() {
        return;
    }
    if neutral {
        why(slot, Why::Neutral);
    } else if stand_in {
        why(slot, Why::StandIn);
    }
}

/// A slot the pass brought up to date, until the queue has been told
/// ([`up_to_date`], [`served`], [`told`]).
struct Served {
    slot: u32,
    write: u64,
    view: Option<View>,
    there: Option<u64>,
    room: bool,
    held: Option<Held>,
    /// What the queue held of it when it was told: the frames it was
    /// written in and due from, the looks that found nothing to upload,
    /// whether it was a look again after an upload, and the frame told in.
    queue: Option<[u64; 5]>,
}

thread_local! {
    /// The pass's slots brought up to date and not yet told to the queue
    /// (a pass tells on its own thread, `draw.rs` `Tells`).
    static SERVED: RefCell<Vec<Served>> = const { RefCell::new(Vec::new()) };
}

/// The pass brought slot `slot`, which the queue handed out as `write`, up
/// to date: `view` is what it holds, `there` the bytes of its memory found
/// mapped, `room` whether the card had room. Its line is written once the
/// queue has been told and took it ([`told`]).
pub(crate) fn up_to_date(
    slot: u32,
    write: u64,
    view: Option<&View>,
    there: Option<u64>,
    room: bool,
) {
    if !on() {
        return;
    }
    // What held it up until now: what follows (the neutral texture until
    // its upload has run) is of its next line.
    let held = FILE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .and_then(|file| file.slots.take(Event::UpToDate, slot));
    SERVED.with_borrow_mut(|served| {
        served.push(Served {
            slot,
            write,
            view: view.cloned(),
            there,
            room,
            held,
            queue: None,
        });
    });
}

/// The queue is told that the pass served slot `slot` as `write`, and holds
/// `queue` of it ([`Served::queue`]). Called under the queue's lock
/// (`TextureQueue::note_served`): nothing but a note in this thread's list.
pub(crate) fn served(slot: u32, write: u64, queue: [u64; 5]) {
    if !on() {
        return;
    }
    SERVED.with_borrow_mut(|served| {
        if let Some(one) = served
            .iter_mut()
            .rev()
            .find(|one| one.slot == slot && one.write == write)
        {
            one.queue = Some(queue);
        }
    });
}

/// The queue has been told of the pass's slots so far (its lock is let go):
/// the `up_to_date` lines of those it took. One it did not take was written
/// again meanwhile, and waits anew.
pub(crate) fn told() {
    if !on() {
        return;
    }
    let mut served = SERVED.with_borrow_mut(std::mem::take);
    if served.is_empty() {
        return;
    }
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let now = crate::host::now_ms();
        for one in &served {
            let Some([written, due, looks, again, frame]) = one.queue else {
                continue;
            };
            // (A look again after an upload waited for nothing; a frame
            // of 0 is none.)
            let known = again == 0 && written != 0;
            let line = Line {
                waited_ms: file
                    .frames
                    .at(written)
                    .filter(|_| known)
                    .map(|then| now.saturating_sub(then)),
                frames: known.then(|| frame.saturating_sub(written)),
                turn: (known && looks == 0).then(|| frame.saturating_sub(due.max(written))),
                mapped: one.there,
                room: Some(one.room),
                ..Line::default()
            };
            file.put(
                Event::UpToDate,
                one.slot,
                one.view.as_ref(),
                &line,
                one.held,
                false,
            );
        }
    }
    // (The list's room is kept for the next ones.)
    served.clear();
    SERVED.with_borrow_mut(|kept| {
        if kept.is_empty() {
            *kept = served;
        }
    });
}

/// Slot `index` of heap `heap` is to be made from the record `key` once an
/// upload has run (a flip is asked): since when, for its line.
pub(crate) fn asked(heap: usize, index: u32, key: u64) {
    if !on() {
        return;
    }
    // (The last time it was asked: a flip may never be heard of again, its
    // slot made from the record another way, and the same record be asked
    // for the slot once more much later. Kept from the first time, 3,932
    // `shown_new` lines of a run said seconds for slots shown within four
    // frames.)
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        file.asked.insert((heap, index, key), crate::host::now_ms());
    }
}

/// The milliseconds since the flip of `at` was asked, which is over.
fn since_asked(file: &mut File, at: (usize, u32, u64)) -> Option<u64> {
    let asked = file.asked.remove(&at)?;
    Some(crate::host::now_ms().saturating_sub(asked))
}

/// Slot `index` of heap `heap` was made from `view`, the record `key`, its
/// upload run: asked in frame `late` if it showed nothing of the texture
/// until now, `moved` if it showed the texture's old copy.
pub(crate) fn shown(
    heap: usize,
    index: u32,
    key: u64,
    view: &View,
    late: Option<u64>,
    moved: bool,
) {
    if !on() {
        return;
    }
    let event = if moved {
        Event::ShownMoved
    } else if late.is_some() {
        Event::ShownNew
    } else {
        Event::ShownSharper
    };
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let line = Line {
            waited_ms: since_asked(file, (heap, index, key)),
            frames: late.map(|since| crate::frame::current().saturating_sub(since)),
            ..Line::default()
        };
        let held = file.slots.take(event, index);
        file.put(event, index, Some(view), &line, held, false);
    }
}

/// Slot `index` of heap `heap` was not made from the record `key` though
/// its upload had run: written again or made null (no `view`), or the
/// memory of `view` had gone.
pub(crate) fn not_shown(heap: usize, index: u32, key: u64, view: Option<&View>) {
    if !on() {
        return;
    }
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let line = Line {
            waited_ms: since_asked(file, (heap, index, key)),
            mapped: view.map(|_| 0),
            ..Line::default()
        };
        let held = file.slots.take(Event::NotShown, index);
        file.put(Event::NotShown, index, view, &line, held, false);
    }
}

/// Slot `slot` showed a texture whose memory stayed away: it shows nothing
/// from now on, or the neutral texture (`neutral`). `view`: what it showed.
pub(crate) fn gone(slot: u32, view: impl FnOnce() -> Option<View>, neutral: bool) {
    if !on() {
        return;
    }
    let event = if neutral {
        Event::MadeNeutral
    } else {
        Event::MadeNull
    };
    let line = Line {
        mapped: Some(0),
        ..Line::default()
    };
    emit(event, slot, view().as_ref(), &line, true);
}

/// Slot eviction made slot `index` null, to let the host copy of title
/// texture `resource` go: since when, for the line of its being made again.
pub(crate) fn evicted(index: u32, resource: usize) {
    if !on() {
        return;
    }
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        file.evicted
            .insert((index, resource), crate::host::now_ms());
    }
}

/// Title texture `resource` has a host copy again and slot `index`, which
/// waited for it and holds `view`, is made from it: its `made_again` line,
/// if slot eviction had made it null.
pub(crate) fn made_again(index: u32, resource: usize, view: impl FnOnce() -> Option<View>) {
    if !on() {
        return;
    }
    let since = FILE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .and_then(|file| file.evicted.remove(&(index, resource)));
    let Some(since) = since else {
        return;
    };
    let line = Line {
        waited_ms: Some(crate::host::now_ms().saturating_sub(since)),
        ..Line::default()
    };
    emit(Event::MadeAgain, index, view().as_ref(), &line, true);
}

/// Whether the slots still waiting are to be written now: every
/// [`WAITING_EVERY_MS`].
fn waiting_due(now: u64) -> bool {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let last = LAST.load(Relaxed);
    now >= last + WAITING_EVERY_MS && LAST.compare_exchange(last, now, Relaxed, Relaxed).is_ok()
}

/// A pass over the textures picked by index of `heap` (`host` its host
/// heap) begins in `frame`, with `room` on the card or not and the queue's
/// counts `census` (`TextureQueue::census`). The first one makes the file,
/// if it is asked for; each notes the frame's time; and every few seconds
/// the slots that still wait for their memory get a line each.
pub(crate) fn pass(
    heap: &crate::descriptor::Heap,
    host: &HostHeap,
    frame: u64,
    room: bool,
    census: &[u64],
) {
    match STATE.load(Relaxed) {
        ON => {}
        OFF => return,
        _ => {
            if !open() {
                return;
            }
        }
    }
    let now = crate::host::now_ms();
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        file.frames.tick(frame, now);
    }
    if !waiting_due(now) {
        return;
    }
    // The longest written first.
    let mut waiting = host.texture_slots_still_waiting();
    waiting.sort_unstable_by_key(|&(index, written, ..)| (written, index));
    waiting.truncate(WAITING_MOST);
    for (index, written, looks, mapped) in waiting {
        let view = heap.handle(index).and_then(crate::descriptor::view);
        let then = FILE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|file| file.frames.at(written));
        let line = Line {
            waited_ms: then.map(|then| now.saturating_sub(then)),
            frames: (written != 0).then(|| frame.saturating_sub(written)),
            looks: Some(u64::from(looks)),
            mapped: Some(mapped),
            room: Some(room),
            ..Line::default()
        };
        emit(Event::Waiting, index, view.as_ref(), &line, true);
    }
    let count = |place: usize| census.get(place).copied().unwrap_or(0);
    let line = Line {
        looks: Some(count(0)),
        frames: Some(count(2) + count(3)),
        ..Line::default()
    };
    emit(Event::WaitingAll, 0, None, &line, true);
    // The file is brought up to date on the disk, and what was noted of
    // slots and flips never heard of again is not kept without bound.
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        file.unflushed = 0;
        let _ = file.out.flush();
        if file.slots.held.len() > 1 << 18 {
            file.slots.held.clear();
        }
        file.asked
            .retain(|_, asked| now.saturating_sub(*asked) < ASKED_KEPT_MS);
        file.evicted
            .retain(|_, since| now.saturating_sub(*since) < EVICTED_KEPT_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame's time is that of its first pass; a frame no pass ran in has
    /// the next one's; frame 0 and frames no longer kept have none.
    #[test]
    fn frames_have_the_time_of_their_first_pass() {
        let mut frames = Frames::new(8);
        assert_eq!(frames.at(5), None);
        frames.tick(5, 100);
        frames.tick(5, 110);
        assert_eq!(frames.at(5), Some(100));
        frames.tick(8, 200);
        assert_eq!(
            (frames.at(6), frames.at(7), frames.at(8)),
            (Some(200), Some(200), Some(200))
        );
        assert_eq!(
            (frames.at(0), frames.at(4), frames.at(9)),
            (None, None, None)
        );
        // Eight are kept: frame 5 has made way for frame 13.
        frames.tick(13, 300);
        assert_eq!(
            (frames.at(5), frames.at(6), frames.at(13)),
            (None, Some(200), Some(300))
        );
        // A long gap fills the whole ring and no more.
        frames.tick(1000, 400);
        assert_eq!(
            (frames.at(992), frames.at(993), frames.at(1000)),
            (None, Some(400), Some(400))
        );
        // Not backwards.
        frames.tick(999, 500);
        assert_eq!(frames.at(999), Some(400));
    }

    /// A line is written for a long wait, for a slot shown two frames or
    /// more after it was asked, and for one that was held up however short
    /// the wait; not for a short one, nor for the neutral texture or a
    /// parked copy alone.
    #[test]
    fn a_line_is_written_when_long_or_held_up() {
        let waited = |ms| Line {
            waited_ms: Some(ms),
            ..Line::default()
        };
        assert_eq!(
            wanted(Event::UpToDate, &waited(999), None, 1000, false),
            None
        );
        assert_eq!(
            wanted(Event::UpToDate, &waited(1000), None, 1000, false),
            Some(String::new())
        );
        assert_eq!(
            wanted(Event::UpToDate, &Line::default(), None, 0, false),
            None
        );
        assert_eq!(
            wanted(Event::Waiting, &Line::default(), None, 1000, true),
            Some(String::new())
        );

        let mut slots = Slots::default();
        slots.note(7, Why::Neutral, 10);
        slots.note(7, Why::Parked, 10);
        let held = slots.held[&7];
        assert_eq!(
            wanted(Event::UpToDate, &waited(5), Some(&held), 1000, false),
            None
        );
        slots.note(7, Why::Away, 20);
        slots.note(7, Why::Away, 30);
        let held = slots.held[&7];
        assert_eq!(held.away, 30);
        assert_eq!(
            wanted(Event::UpToDate, &waited(5), Some(&held), 1000, false).as_deref(),
            Some("away:2 parked:1 neutral:1")
        );
        // Held up, but the event does not end the wait.
        assert_eq!(
            wanted(Event::ShownNew, &waited(5), Some(&held), 1000, false),
            None
        );

        let turn = |frames| Line {
            turn: Some(frames),
            ..Line::default()
        };
        assert_eq!(wanted(Event::UpToDate, &turn(1), None, 1000, false), None);
        assert_eq!(
            wanted(Event::UpToDate, &turn(3), None, 1000, false).as_deref(),
            Some("turn:3")
        );

        let frames = |frames| Line {
            frames: Some(frames),
            ..Line::default()
        };
        assert_eq!(wanted(Event::ShownNew, &frames(1), None, 1000, false), None);
        assert_eq!(
            wanted(Event::ShownNew, &frames(2), None, 1000, false),
            Some(String::new())
        );
        // (The frames of an `up_to_date` line are those since the write.)
        assert_eq!(
            wanted(Event::UpToDate, &frames(50), None, 1000, false),
            None
        );
    }

    /// What a line takes of a slot's notes: the line of a slot up to date
    /// leaves what it shows meanwhile to the line of its being shown; a
    /// slot made null starts anew; one still waiting keeps all.
    #[test]
    fn a_line_takes_what_it_ends() {
        let mut slots = Slots::default();
        slots.note(3, Why::Away, 40);
        slots.note(3, Why::Neutral, 50);
        assert_eq!(slots.take(Event::Waiting, 3), Some(slots.held[&3]));
        assert_eq!(slots.take(Event::MadeAgain, 3), Some(slots.held[&3]));
        assert_eq!(slots.held[&3].since, 40);
        let taken = slots.take(Event::UpToDate, 3).unwrap();
        assert_eq!(taken.since, 40);
        assert_eq!(slots.held[&3].since, 0);
        assert_eq!(
            (
                taken.counts[Why::Away as usize],
                taken.counts[Why::Neutral as usize],
                taken.away
            ),
            (1, 0, 40)
        );
        let left = slots.held[&3];
        assert_eq!(
            (
                left.counts[Why::Away as usize],
                left.counts[Why::Neutral as usize],
                left.away
            ),
            (0, 1, 0)
        );
        let taken = slots.take(Event::ShownNew, 3).unwrap();
        assert_eq!(taken.counts[Why::Neutral as usize], 1);
        assert!(slots.held.is_empty());
        assert_eq!(slots.take(Event::UpToDate, 3), None);

        slots.note(4, Why::NoMore, 60);
        slots.note(4, Why::StandIn, 60);
        assert!(slots.take(Event::MadeNeutral, 4).is_some());
        assert!(slots.held.is_empty());
        assert_eq!(slots.take(Event::WaitingAll, 0), None);
    }

    /// A slot that was held up has waited since it was first found so, if
    /// that is longer than the queue's frames say; the neutral texture or a
    /// parked copy is no hold-up.
    #[test]
    fn a_held_up_slot_has_waited_since_it_was_first_found_so() {
        let mut slots = Slots::default();
        slots.note(9, Why::Parked, 100);
        slots.note(9, Why::Neutral, 100);
        let held = slots.held[&9];
        assert_eq!(Held::waited(Some(&held), None, 5000), None);
        assert_eq!(Held::waited(Some(&held), Some(33), 5000), Some(33));
        slots.note(9, Why::Away, 1000);
        slots.note(9, Why::NoMore, 3000);
        let held = slots.held[&9];
        assert_eq!((held.since, held.away), (1000, 1000));
        assert_eq!(Held::waited(Some(&held), Some(33), 5000), Some(4000));
        assert_eq!(Held::waited(Some(&held), None, 5000), Some(4000));
        assert_eq!(Held::waited(Some(&held), Some(9000), 5000), Some(9000));
        assert_eq!(Held::waited(None, Some(7), 5000), Some(7));
    }

    /// The pass's decision for a slot with no room, in the order `draw.rs`
    /// takes it.
    #[test]
    fn no_room_says_what_the_pass_did() {
        assert_eq!(fared([true, false, false, false, false]), Why::Small);
        assert_eq!(fared([false, true, false, false, false]), Why::ParkPass);
        assert_eq!(fared([false, false, true, false, false]), Why::OverLine);
        assert_eq!(fared([false, false, false, true, false]), Why::Tiny);
        assert_eq!(fared([false, false, false, false, true]), Why::Parked);
        assert_eq!(fared([false; 5]), Why::NoRoom);
        assert_eq!(WHYS[Why::StandIn as usize], "stand_in");
        assert_eq!(WHYS[HOLD_UPS - 1], "small");
        assert_eq!(WHYS[STOOD], "neutral");
    }

    /// A texture the title placed is described by its own words: where it
    /// is, its size, depth, levels and format, and the view's first level.
    /// Every kind of view fills the same twelve columns.
    #[test]
    fn a_placed_view_is_described() {
        let resource = [
            3,
            0,
            0,
            0,
            512,
            0,
            256,
            (8 << 16) | 1,
            98,
            1,
            0,
            261,
            0x30_0000,
            0,
        ];
        let mut desc = [0u32; 16];
        desc[0] = 99;
        desc[10] = 0x4000_0000;
        desc[11] = 0xb;
        let text = described(Some(&View::Placed(false, resource, desc)));
        assert!(
            text.starts_with("placed,0xb40000000,512,256,1,8,98,261,0x300000,"),
            "{text}"
        );
        assert_eq!(text.split(',').count(), 12);
        assert_eq!(described(None).split(',').count(), 12);
        assert_eq!(
            described(Some(&View::Constant(0, 0))).split(',').count(),
            12
        );
    }
}
