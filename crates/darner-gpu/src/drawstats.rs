//! Diagnostics: what chosen indirect draws did on the card, draw by draw and
//! frame by frame (`DARNER_DRAW_STATS=<text>[,<text>..]`: the indirect
//! draws, mesh or not, of pipelines whose name has one of the texts in it,
//! such as a shader's hash). Each one is bracketed by a pipeline-statistics
//! query (with mesh-shader counts where the card has them,
//! `MeshShaderPipelineStatsSupported`), resolved into a read-back buffer
//! right behind it in the same list. The results go to
//! `<data_dir>\logs\draws-<date>-<time>Z.csv`, a line a draw:
//!
//! `utc,frame,pipeline,kind,records,arguments,batch_at,user,ms_threads,ms_primitives,c_primitives,ps_invocations,result`
//!
//! `frame` is the frame the draw was recorded in (lists are recorded a frame
//! or two before the frame they are presented in), `arguments` the title's
//! address of its argument record, `batch_at` its place in our clamped batch
//! (the order of the draws within a list), `user` the title's user data
//! words. None of these is known to name the same batch of the title in
//! every frame: the user data hold per-frame offsets and a running number
//! (captures of 2026-12-04/05), and the argument buffer is rewritten many
//! times a frame. `ms_threads` and `ms_primitives` are empty where the card
//! does not count mesh shaders. `result` is `ok`, or `lost` where the result
//! did not come back before its query was needed again (a list never
//! submitted). Results are written once the card resolved them, in the
//! order the draws were recorded, so the file lags the frames. The queries
//! are a ring of 8,192: texts that match more draws than that in a few
//! frames have results given up on before their lists ran, and a late one
//! then lands in another draw's row as `ok`; the log warns once when that
//! happens, and a narrower text is the cure.
//!
//! Made for the flickering trees: the vegetation's draws are one pipeline
//! (`[mesh adc5c689b0552cc2, pixel 64ea0f3428db6a24]`); a batch that comes
//! and goes shows in the draws of a frame and their sums.
//!
//! `crate::cardmeter` (`DARNER_CARD_METER_PIXELS`) counts the same statistics
//! per pipeline, summed over a frame's lists; this is one line per draw, of
//! the pipelines picked by name. A draw held back to be joined with the next
//! ones (`indirect::merge`) is not bracketed: only one executed at its call.
//!
//! This fork's addition (from the old tree's `drawstats.rs` at the tag
//! `before-darner`).

use std::collections::VecDeque;
use std::io::Write as _;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

/// Queries in the ring: at some 75 draws a frame, about 100 frames.
const RING: u64 = 8192;
/// A draw given up on fewer frames than this after it was recorded was not
/// lost with its list: the ring is too small for the texts asked for (lists
/// are recorded a frame or two before they run).
const YOUNG: u64 = 8;
/// What a result is before the card writes it (`IAVertices` is 0 for a mesh
/// draw, and below this for any other).
const SENTINEL: u64 = u64::MAX;

/// The data folder (the file goes into its `logs`); `None` where there is none.
/// (Also for `crate::texmiss`.)
pub(crate) fn folder() -> Option<&'static std::path::PathBuf> {
    static FOLDER: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| Some(darner_core::Config::load().ok()?.data_dir))
        .as_ref()
}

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
/// milliseconds of the day (UTC, as the log's lines). (Also for
/// `crate::texmiss`.)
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

/// The texts of `DARNER_DRAW_STATS` (empty: off).
fn texts() -> &'static [String] {
    static TEXTS: OnceLock<Vec<String>> = OnceLock::new();
    TEXTS.get_or_init(|| {
        std::env::var("DARNER_DRAW_STATS")
            .map(|v| {
                v.split(',')
                    .map(|t| t.trim().to_owned())
                    .filter(|t| !t.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// A draw waiting for its result.
struct Pending {
    seq: u64,
    frame: u64,
    utc: String,
    line: String,
}

struct Stats {
    heap: ID3D12QueryHeap,
    back: ID3D12Resource,
    /// The mapped read-back buffer, [`RING`] results of `words` u64 each.
    data: usize,
    kind: D3D12_QUERY_TYPE,
    words: usize,
    next: u64,
    pending: VecDeque<Pending>,
    out: std::io::BufWriter<std::fs::File>,
}

// SAFETY: free-threaded objects, and a mapping only touched behind the lock.
unsafe impl Send for Stats {}

/// `None` inside: tried and not made (logged once).
static STATS: Mutex<Option<Option<Stats>>> = Mutex::new(None);

fn make() -> Result<Stats, String> {
    let host = crate::host::host().ok_or("no device yet")?;
    let device = &host.device;
    let folder = folder().ok_or("no data folder")?;
    // SAFETY: plain queries and object creation; the mapping is kept with
    // the buffer.
    unsafe {
        let mut nine = D3D12_FEATURE_DATA_D3D12_OPTIONS9::default();
        let mesh = device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS9,
                std::ptr::from_mut(&mut nine).cast(),
                size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS9>() as u32,
            )
            .is_ok()
            && nine.MeshShaderPipelineStatsSupported.as_bool();
        let (heap_type, kind, bytes) = if mesh {
            (
                D3D12_QUERY_HEAP_TYPE_PIPELINE_STATISTICS1,
                D3D12_QUERY_TYPE_PIPELINE_STATISTICS1,
                size_of::<D3D12_QUERY_DATA_PIPELINE_STATISTICS1>(),
            )
        } else {
            (
                D3D12_QUERY_HEAP_TYPE_PIPELINE_STATISTICS,
                D3D12_QUERY_TYPE_PIPELINE_STATISTICS,
                size_of::<D3D12_QUERY_DATA_PIPELINE_STATISTICS>(),
            )
        };
        let mut heap: Option<ID3D12QueryHeap> = None;
        device
            .CreateQueryHeap(
                &D3D12_QUERY_HEAP_DESC {
                    Type: heap_type,
                    Count: RING as u32,
                    NodeMask: 0,
                },
                &mut heap,
            )
            .map_err(|e| e.to_string())?;
        let heap = heap.ok_or("no query heap")?;
        let mut back: Option<ID3D12Resource> = None;
        device
            .CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_READBACK,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: RING * bytes as u64,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut back,
            )
            .map_err(|e| e.to_string())?;
        let back = back.ok_or("no read-back buffer")?;
        let mut data = std::ptr::null_mut();
        back.Map(0, None, Some(&mut data))
            .map_err(|e| e.to_string())?;
        let (date, [h, m, s, _]) = clock();
        let path = folder
            .join("logs")
            .join(format!("draws-{date}-{h:02}{m:02}{s:02}Z.csv"));
        darner_core::ensure_outside_repo(&path).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(folder.join("logs")).map_err(|e| e.to_string())?;
        let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        let mut out = std::io::BufWriter::with_capacity(1 << 16, file);
        writeln!(
            out,
            "utc,frame,pipeline,kind,records,arguments,batch_at,user,ms_threads,ms_primitives,c_primitives,ps_invocations,result"
        )
        .map_err(|e| e.to_string())?;
        tracing::info!(
            path = %path.display(),
            mesh_counts = mesh,
            texts = ?texts(),
            "draw stats (DARNER_DRAW_STATS): a line a draw"
        );
        Ok(Stats {
            heap,
            back,
            data: data as usize,
            kind,
            words: bytes / 8,
            next: 0,
            pending: VecDeque::new(),
            out,
        })
    }
}

impl Stats {
    /// The result of query `slot`, if the card wrote it: mesh threads and
    /// primitives (`None` where the card does not count them), primitives
    /// rasterised and pixel-shader invocations.
    fn result(&self, slot: u64) -> Option<(Option<(u64, u64)>, u64, u64)> {
        // SAFETY: inside the mapping; the card's resolve writes whole u64s.
        let at = unsafe { (self.data as *const u64).add(slot as usize * self.words) };
        // SAFETY: as above, `i` below `words`.
        let word = |i: usize| unsafe { at.add(i).read_volatile() };
        if word(0) == SENTINEL {
            return None;
        }
        // CPrimitives, PSInvocations; MSInvocations, MSPrimitives where there.
        let mesh = (self.words >= 14).then(|| (word(12), word(13)));
        Some((mesh, word(6), word(7)))
    }

    /// Writes the draws whose results came back, in order, and gives up on
    /// those whose query is about to be used again.
    fn drain(&mut self) {
        while let Some(p) = self.pending.front() {
            let got = self.result(p.seq % RING);
            let lost = got.is_none() && p.seq + RING - 64 <= self.next;
            if got.is_none() && !lost {
                break;
            }
            // Given up on while its list may still be to run: the ring went
            // round within a few frames, and the card's late result then
            // lands on the slot's next draw, whose row says `ok` with these
            // numbers. Said once.
            if lost && p.frame + YOUNG > crate::frame::current() {
                static SAID: std::sync::Once = std::sync::Once::new();
                SAID.call_once(|| {
                    tracing::warn!(
                        "DARNER_DRAW_STATS: more matching draws than its {RING} queries hold for {YOUNG} frames: results are given up on before their lists ran, and rows may carry another draw's numbers; use a narrower text"
                    );
                });
            }
            let Some(p) = self.pending.pop_front() else {
                break;
            };
            let _ = match got {
                Some((mesh, c, ps)) => {
                    let (ms, prims) = mesh.map_or((String::new(), String::new()), |(a, b)| {
                        (a.to_string(), b.to_string())
                    });
                    writeln!(
                        self.out,
                        "{},{},{},{ms},{prims},{c},{ps},ok",
                        p.utc, p.frame, p.line
                    )
                }
                None => writeln!(self.out, "{},{},{},,,,,lost", p.utc, p.frame, p.line),
            };
        }
        // Once a frame or so is enough on disk.
        if self.next.is_multiple_of(64) {
            let _ = self.out.flush();
        }
    }
}

/// Begins the statistics of an indirect draw about to be recorded in
/// `list`, if its pipeline is one asked for: the query's slot, for [`end`].
pub(crate) fn begin(
    list: &ID3D12GraphicsCommandList,
    name: &str,
    kind: u32,
    records: u32,
    arguments: u64,
    batch_at: u64,
    user: &[u32],
) -> Option<u32> {
    let texts = texts();
    if texts.is_empty() || !texts.iter().any(|t| name.contains(t.as_str())) {
        return None;
    }
    let mut made = STATS.lock().unwrap_or_else(|e| e.into_inner());
    if made.is_none() {
        // (Not before the device and the data folder are known.)
        if crate::host::host().is_none() || folder().is_none() {
            return None;
        }
        *made = Some(
            make()
                .inspect_err(|e| tracing::warn!(error = %e, "no draw stats (DARNER_DRAW_STATS)"))
                .ok(),
        );
    }
    let stats = made.as_mut()?.as_mut()?;
    stats.drain();
    let seq = stats.next;
    stats.next += 1;
    let slot = (seq % RING) as u32;
    // SAFETY: inside the mapping; the card no longer writes this slot (its
    // last use was written or given up on by `drain`).
    unsafe {
        (stats.data as *mut u64)
            .add(slot as usize * stats.words)
            .write_volatile(SENTINEL);
        list.BeginQuery(&stats.heap, stats.kind, slot);
    }
    let (_, [h, m, s, ms]) = clock();
    let words: Vec<String> = user.iter().map(|w| format!("{w:x}")).collect();
    stats.pending.push_back(Pending {
        seq,
        frame: crate::frame::current(),
        utc: format!("{h:02}:{m:02}:{s:02}.{ms:03}"),
        line: format!(
            "\"{name}\",{kind},{records},{arguments:#x},{batch_at:#x},{}",
            words.join(" ")
        ),
    });
    Some(slot)
}

/// Ends the statistics [`begin`] began in `list`, and resolves them behind
/// the draw.
pub(crate) fn end(list: &ID3D12GraphicsCommandList, slot: u32) {
    let made = STATS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(Some(stats)) = made.as_ref() else {
        return;
    };
    // SAFETY: the query `begin` began in this list; the read-back buffer
    // stays in its copy-destination state.
    unsafe {
        list.EndQuery(&stats.heap, stats.kind, slot);
        list.ResolveQueryData(
            &stats.heap,
            stats.kind,
            slot,
            1,
            &stats.back,
            u64::from(slot) * (stats.words as u64 * 8),
        );
    }
}
