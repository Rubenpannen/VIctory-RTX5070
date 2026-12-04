//! `VICTORY_LOOP_CUTS=1` (diagnostics builds; `victory_shader::emit::loop_cuts`): the lanes
//! translated shaders let go at their loops' iteration limit, counted on the card and named
//! in the run's log by shader, so that the loops cut short can be found and fixed.
//!
//! The translation cuts a loop that is still running after a number of iterations (128 a
//! pixel, 256 a vertex or mesh lane, 4,096 a compute thread; `lower.rs`
//! `count_iteration`): a lane in a loop closed by a plain jump leaves the program there, and
//! a pixel is discarded, a hole in what is drawn. A shader translated with the switch counts
//! those lanes in a buffer of ours (`victory_shader::emit::SLOT_LOOP_CUTS`, one cell per
//! shader by its hash), which this module makes, binds and reads with the periodic lines of
//! the log ([`report`]).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use victory_shader::emit::LOOP_CUT_CELLS;
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

/// The buffer of cells: four dwords each (the shader's hash low and high, the lanes cut, its
/// stage).
struct Cuts {
    _buffer: ID3D12Resource,
    data: *mut u32,
    gpu: u64,
}

// SAFETY: the mapping lives as long as the buffer, which lives as long as the process;
// it is only read here, dword by dword, volatile.
unsafe impl Send for Cuts {}
// SAFETY: as above.
unsafe impl Sync for Cuts {}

/// Set once the buffer is made; a try that failed is tried again at the next ask (not kept
/// as a `None` for good: a shader bound without the buffer would write through nothing).
static CUTS: OnceLock<Cuts> = OnceLock::new();

/// Held while the buffer is made, so that two threads do not make one each.
static MAKING: Mutex<()> = Mutex::new(());

/// The lanes counted at the last [`report`], by shader hash.
static SEEN: Mutex<Option<HashMap<u64, u32>>> = Mutex::new(None);

/// The most shaders one [`report`] names.
const LINES: usize = 20;

fn cuts() -> Option<&'static Cuts> {
    if let Some(cuts) = CUTS.get() {
        return Some(cuts);
    }
    let _making = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(cuts) = CUTS.get() {
        return Some(cuts);
    }
    let made = make()?;
    Some(CUTS.get_or_init(|| made))
}

/// The buffer of cells, zeroed; `None` without a host device or when it could not be made.
fn make() -> Option<Cuts> {
    let host = crate::host::host()?;
    let bytes = u64::from(LOOP_CUT_CELLS) * 16;
    let (buffer, data) = host.shared_buffer_now(bytes)?;
    crate::host::name(&buffer, || "loop cuts (VICTORY_LOOP_CUTS)".into());
    // SAFETY: a fresh mapping of that many bytes.
    unsafe { std::ptr::write_bytes(data, 0, bytes as usize) };
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() };
    tracing::info!(
        "VICTORY_LOOP_CUTS: lanes that leave a shader at a loop's iteration limit are counted and named here"
    );
    Some(Cuts {
        _buffer: buffer,
        data: data.cast::<u32>(),
        gpu,
    })
}

/// The address of the buffer a shader's `SLOT_LOOP_CUTS` root view is bound to (made on the
/// first ask; `None` without a host device or when it could not be made, and the draw is
/// then dropped: `crate::draw`).
pub(crate) fn gpu() -> Option<u64> {
    cuts().map(|c| c.gpu)
}

/// Names in the log every shader whose lanes were cut at a loop's limit since the last call
/// (at most [`LINES`], those with the most first), with the count since then and since the
/// start. Nothing before a shader has asked for the buffer.
pub(crate) fn report() {
    let Some(cuts) = CUTS.get() else {
        return;
    };
    let mut now: Vec<(u64, u32, u32)> = Vec::new();
    for cell in 0..LOOP_CUT_CELLS as usize {
        // SAFETY: inside the mapping; the card may be writing, and a count read short now is
        // read whole at the next report.
        let word = |i: usize| unsafe { cuts.data.add(cell * 4 + i).read_volatile() };
        let lanes = word(2);
        if lanes != 0 {
            let hash = u64::from(word(0)) | u64::from(word(1)) << 32;
            let stage = word(3);
            // A cell the card is filling for the first time may show its count before its
            // hash and stage (nothing orders the card's stores for this read): left for the
            // next report, or its lanes went under hash 0 and were counted again under their
            // own. (A shader translated without its hash, `with_program` not told, writes 0
            // too and is not named; every run's translation is told it.)
            if hash == 0 || stage > 4 {
                continue;
            }
            now.push((hash, lanes, stage));
        }
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_with(HashMap::new);
    let mut new: Vec<(u64, u32, u32, u32)> = now
        .into_iter()
        .filter_map(|(hash, lanes, stage)| {
            let before = seen.insert(hash, lanes).unwrap_or(0);
            let more = lanes.wrapping_sub(before);
            (more != 0).then_some((hash, more, lanes, stage))
        })
        .collect();
    if new.is_empty() {
        return;
    }
    new.sort_unstable_by_key(|&(_, more, ..)| std::cmp::Reverse(more));
    let shaders = new.len();
    for &(hash, more, total, stage) in new.iter().take(LINES) {
        let (stage, what) = match stage {
            0 => ("vertex", "vertices left unfinished"),
            1 => ("pixel", "pixels discarded"),
            2 => ("compute", "threads ended"),
            3 => ("mesh", "threads ended"),
            // (4: no other is kept, above)
            _ => ("geometry", "threads ended"),
        };
        tracing::warn!(
            hash = format_args!("{hash:016x}"),
            stage,
            since_last = more,
            since_start = total,
            "lanes left a shader at a loop's iteration limit ({what})"
        );
    }
    if shaders > LINES {
        tracing::warn!(
            "lanes left {} more shaders at a loop's iteration limit",
            shaders - LINES
        );
    }
}
