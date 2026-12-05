//! A file of the textures that were shown late or not at all, one line
//! each, for looking at after a run (diagnostics builds;
//! `VICTORY_TEXTURE_MISS=<ms>`: lines for what took that long or longer, 0
//! for every one; unset: no file).
//!
//! The log's lines of this (`crate::texlate`, the queue's line, "slots
//! shown after their texture's upload") are sums since the start: 596,440
//! textures had waited for their memory in 25 minutes, 10 s in the mean
//! (run of 2026-12-02 21:11), and nothing said which. Here every line names
//! the slot, where the texture's memory is, and what it is (size, format,
//! levels), so that the ones that wait can be told apart: big or small,
//! which formats, the same ones again and again or new ones.
//!
//! The file is `textures-<date>-<time>Z.csv` in the folder `logs` beside
//! the F1 menu's settings file (the data folder), with these columns:
//!
//! - `utc`, `ms`, `frame`: the time of day, the milliseconds since the
//!   layer's first clock reading (`crate::host::now_ms`) and the title's
//!   frame.
//! - `event`:
//!   - `up_to_date`: the pass over textures picked by index brought the
//!     slot up to date (its upload is recorded, or the host copy held its
//!     bytes): `waited_ms` since the slot was written or its memory
//!     changed, `noticed_ms` since a look last found its memory away.
//!   - `shown_new`, `shown_sharper`: the slot was made from its view once
//!     the upload had run, showing a texture new to it or a sharper level:
//!     `waited_ms` since the upload was recorded, `frames` since the slot
//!     was asked to show it (a new one shows the neutral texture or what
//!     it showed before meanwhile). Written also when that is two frames
//!     or more, however short the wait.
//!   - `not_shown`: the upload had run, but the slot was written again or
//!     its memory had gone, and it was not made from that view.
//!   - `made_null`: the slot showed a texture whose memory stayed away: it
//!     shows nothing from now on.
//!   - `waiting`: every few seconds, a slot still in the queue that has
//!     waited `waited_ms` so far (the oldest of them, [`WAITING_MOST`] at
//!     most), with `looks` looks that found nothing to upload and
//!     `mapped` bytes of it there at its last upload in part.
//!   - `waiting_all`: with those, how many slots the queue holds (`looks`),
//!     and how many of them wait (`frames`).
//! - `slot`: the title's slot in its view heap.
//! - `why`: what held the slot up since its last `up_to_date` line, any
//!   of `away` (its memory was not mapped at a look), `no_more` (in part,
//!   and no more of it had come), `no_room` (the card had no room for a
//!   new texture), `neutral` (it was given the neutral texture meanwhile),
//!   each with the number of times; and `turn` with the frames the slot
//!   was due before the pass took it, if two or more (it waited for its
//!   turn: the pass has a time for each frame). A slot held up by one of
//!   the first three or by its turn gets its `up_to_date` line however
//!   short the wait; the neutral texture alone does not make a line.
//! - `kind`: `placed` for a texture the title placed in memory, `object`
//!   for a texture object, `-` where the slot's view is not known any more.
//! - `address`, `width`, `height`, `depth`, `levels`, `format`, `layout`,
//!   `flags`: where the texture's memory is and its description, as the
//!   title gave them; `first`: the first level its view shows;
//!   `view_format`: the view's format.
//! - `bytes`, `mapped`: the bytes of its memory from that level on, and
//!   how many of them were mapped at the look (empty: not asked).
//! - `room`: whether the card had room for new textures at the pass.
//!
//! The lines hold addresses and descriptions of the title's data, so the
//! file may not lie in a source tree (`victory_core::ensure_outside_repo`).

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use crate::descriptor::View;

/// What held a slot up ([`why`]).
#[derive(Clone, Copy)]
pub(crate) enum Why {
    Away = 0,
    NoMore = 1,
    NoRoom = 2,
    Neutral = 3,
}

const WHYS: [&str; 4] = ["away", "no_more", "no_room", "neutral"];

/// The most `waiting` lines of one look at the queue.
pub(crate) const WAITING_MOST: usize = 512;
/// Milliseconds between two such looks.
const WAITING_EVERY_MS: u64 = 5000;

/// The shortest wait a line is written for, in ms (`VICTORY_TEXTURE_MISS`);
/// `None`: nothing is written.
fn least() -> Option<u64> {
    static LEAST: OnceLock<Option<u64>> = OnceLock::new();
    *LEAST.get_or_init(|| {
        // (Read here, by its whole name: `VICTORY_TEXTURE_MISS`. This file
        // is compiled in only with the `diagnostics` feature; other builds
        // have `texmiss_off.rs` in its place.)
        let set = std::env::var("VICTORY_TEXTURE_MISS").ok()?;
        set.trim().parse::<u64>().ok()
    })
}

/// Where the file goes: set by the F1 menu's settings file once the
/// program knows the data folder (`crate::host::menu`).
static FOLDER: OnceLock<std::path::PathBuf> = OnceLock::new();

/// The data folder is `folder`.
pub(crate) fn set_folder(folder: std::path::PathBuf) {
    let _ = FOLDER.set(folder);
}

/// The data folder, once known (also for `crate::drawstats`).
pub(crate) fn folder() -> Option<&'static std::path::PathBuf> {
    FOLDER.get()
}

struct File {
    out: std::io::BufWriter<std::fs::File>,
    /// What held each slot up since its last `up_to_date` line: how many
    /// times each of [`WHYS`].
    held: HashMap<u32, [u32; 4]>,
    /// Lines since the last flush.
    unflushed: u32,
}

static FILE: Mutex<Option<File>> = Mutex::new(None);
/// Whether the file is open (asked without the lock).
static OPEN: AtomicBool = AtomicBool::new(false);
static TRIED: AtomicBool = AtomicBool::new(false);

/// Days since 1970-01-01 as year, month and day (the civil calendar).
fn civil(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(month <= 2), month, day)
}

/// The time now: the date as `yyyymmdd`, and hours, minutes, seconds and
/// milliseconds of the day (UTC, as the log's lines).
pub(crate) fn clock() -> (String, [u64; 4]) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let (secs, ms) = (now.as_secs(), u64::from(now.subsec_millis()));
    let (y, m, d) = civil(secs / 86_400);
    let day = secs % 86_400;
    (
        format!("{y:04}{m:02}{d:02}"),
        [day / 3600, day / 60 % 60, day % 60, ms],
    )
}

/// Whether lines are written: the switch is set and the file could be made.
pub(crate) fn on() -> bool {
    if OPEN.load(Relaxed) {
        return true;
    }
    if least().is_none() || TRIED.load(Relaxed) {
        return false;
    }
    // (Not before the folder is known: asked again then.)
    let Some(folder) = FOLDER.get() else {
        return false;
    };
    let mut file = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if TRIED.swap(true, Relaxed) {
        return file.is_some();
    }
    let (date, [h, m, s, _]) = clock();
    let path = folder
        .join("logs")
        .join(format!("textures-{date}-{h:02}{m:02}{s:02}Z.csv"));
    let made = victory_core::ensure_outside_repo(&path)
        .map_err(|e| e.to_string())
        .and_then(|()| std::fs::create_dir_all(folder.join("logs")).map_err(|e| e.to_string()))
        .and_then(|()| std::fs::File::create(&path).map_err(|e| e.to_string()));
    match made {
        Ok(made) => {
            let mut out = std::io::BufWriter::with_capacity(1 << 16, made);
            let _ = writeln!(
                out,
                "utc,ms,frame,event,slot,waited_ms,noticed_ms,frames,looks,why,kind,address,width,height,depth,levels,format,layout,flags,\
                 first,view_format,bytes,mapped,room"
            );
            *file = Some(File {
                out,
                held: HashMap::new(),
                unflushed: 0,
            });
            OPEN.store(true, Relaxed);
            tracing::info!(
                file = %path.display(),
                least_ms = least().unwrap_or(0),
                "textures shown late or not at all are written to a file, a line each (VICTORY_TEXTURE_MISS)"
            );
            true
        }
        Err(error) => {
            tracing::warn!(%error, file = %path.display(), "VICTORY_TEXTURE_MISS: no file, nothing is written");
            false
        }
    }
}

/// Slot `slot` was held up by `why` (counted until its next `up_to_date`
/// line, which says so).
pub(crate) fn why(slot: u32, why: Why) {
    if !on() {
        return;
    }
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let held = file.held.entry(slot).or_default();
        held[why as usize] = held[why as usize].saturating_add(1);
    }
}

/// What a line says beside its event and slot; `None`: not known, left
/// empty.
#[derive(Default)]
pub(crate) struct Line {
    pub(crate) waited_ms: Option<u64>,
    pub(crate) noticed_ms: Option<u64>,
    pub(crate) frames: Option<u64>,
    pub(crate) looks: Option<u64>,
    /// Frames the slot was due before the pass took it.
    pub(crate) turn: Option<u64>,
    pub(crate) mapped: Option<u64>,
    pub(crate) room: Option<bool>,
}

/// The columns of `view` from `kind` to `bytes`.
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
            let [width, height, format, levels] =
                crate::resource::shape_of(*object as crate::object::This).unwrap_or_default();
            let (first, view_format) = desc.map_or((String::new(), String::new()), |d| {
                (crate::resource::first_mip(&d).to_string(), d[0].to_string())
            });
            format!(
                "object,{object:#x},{width},{height},,{levels},{format},,,{first},{view_format},"
            )
        }
        _ => "-,,,,,,,,,,,".into(),
    }
}

/// A line of `event` for slot `slot`, whose view is `view`. An event that
/// took less than the switch's milliseconds and was held up by nothing is
/// not written (`always`: whatever it took).
pub(crate) fn line(event: &str, slot: u32, view: Option<&View>, line: Line, always: bool) {
    if !on() {
        return;
    }
    let ends = event == "up_to_date" || event == "made_null";
    let mut file = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(file) = file.as_mut() else {
        return;
    };
    // (Taken out at the line that ends the wait, written or not; the
    // neutral texture's count at the line of the slot being shown or not,
    // which ends that.)
    let held = if ends {
        file.held.remove(&slot)
    } else {
        let held = file.held.get(&slot).copied();
        if matches!(event, "shown_new" | "shown_sharper" | "not_shown")
            && let Some(counts) = file.held.get_mut(&slot)
        {
            counts[Why::Neutral as usize] = 0;
            if *counts == [0; 4] {
                file.held.remove(&slot);
            }
        }
        held
    };
    // Long, or shown frames after it was asked for, or held up by something.
    // (Not by the neutral texture alone: every slot new to a texture has
    // that for a moment, and one 32x32 texture that 81,303 slots showed
    // made 42 % of a file's lines so, 55 MB in five minutes.)
    let long = line.waited_ms.is_some_and(|ms| ms >= least().unwrap_or(0))
        || line.frames.is_some_and(|frames| frames >= 2);
    // Due for two frames or more before the pass took it: it waited for its
    // turn (the pass has a time for each frame, and takes slots it looks at
    // again in turns with those never looked at).
    let turn = line.turn.filter(|&frames| frames >= 2);
    let held_up = turn.is_some()
        || held.is_some_and(|counts| counts[..Why::Neutral as usize].iter().any(|&n| n > 0));
    if !(always || long || (ends && held_up)) {
        return;
    }
    let why = {
        let mut parts: Vec<String> = held.map_or(Vec::new(), |held| {
            WHYS.iter()
                .zip(held)
                .filter(|&(_, n)| n > 0)
                .map(|(name, n)| format!("{name}:{n}"))
                .collect()
        });
        parts.extend(turn.map(|frames| format!("turn:{frames}")));
        parts.join(" ")
    };
    let (_, [h, m, s, ms]) = clock();
    let number = |n: Option<u64>| n.map_or(String::new(), |n| n.to_string());
    let _ = writeln!(
        file.out,
        "{h:02}:{m:02}:{s:02}.{ms:03},{},{},{event},{slot},{},{},{},{},{why},{},{},{}",
        crate::host::now_ms(),
        crate::frame::current(),
        number(line.waited_ms),
        number(line.noticed_ms),
        number(line.frames),
        number(line.looks),
        described(view),
        number(line.mapped),
        line.room.map_or("", |room| if room { "1" } else { "0" }),
    );
    file.unflushed += 1;
    if file.unflushed >= 256 {
        file.unflushed = 0;
        let _ = file.out.flush();
    }
}

/// Whether the slots still waiting are to be written now: every
/// [`WAITING_EVERY_MS`].
pub(crate) fn waiting_due() -> bool {
    static LAST: AtomicU64 = AtomicU64::new(0);
    if !on() {
        return false;
    }
    let now = crate::host::now_ms();
    let last = LAST.load(Relaxed);
    now >= last + WAITING_EVERY_MS && LAST.compare_exchange(last, now, Relaxed, Relaxed).is_ok()
}

/// The slots still waiting, after their lines: `slots` in the queue,
/// `waiting` of them looked at and not uploaded, or uploaded in part. The
/// file is brought up to date on the disk.
pub(crate) fn waiting_all(slots: u64, waiting: u64) {
    line(
        "waiting_all",
        0,
        None,
        Line {
            looks: Some(slots),
            frames: Some(waiting),
            ..Line::default()
        },
        true,
    );
    if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        file.unflushed = 0;
        let _ = file.out.flush();
        // (Slots written again as other textures leave their counts here:
        // not kept without bound.)
        if file.held.len() > 1 << 18 {
            file.held.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(59), (1970, 3, 1));
        // 2000-02-29 and the day after.
        assert_eq!(civil(11_016), (2000, 2, 29));
        assert_eq!(civil(11_017), (2000, 3, 1));
        // 2026-12-02.
        assert_eq!(civil(20_789), (2026, 12, 2));
    }

    /// A texture the title placed is described by its own words: where it
    /// is, its size, depth, levels and format, and the view's first level.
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
    }
}
