//! Textures the GPU writes that the title's own code then reads on the CPU.
//! On the console the CPU and the GPU share memory, so what a compute pass or
//! a draw stores into a texture is in title memory for the CPU to read. Here
//! it stays in the texture's host copy. The title's ocean is one: its wave
//! passes write a 256x256 height map (R32_FLOAT) and a displacement map
//! (R32G32_FLOAT), and its CPU code samples both, which is what boats float
//! on; it read memory nothing had written, and boats sank. The phone camera's
//! photo is another: it is drawn into a 960x536 linear RGBA8 target, and the
//! title's CPU encodes the gallery's JPEG from that texture's title memory;
//! it read zeros and saved black photos (from lobomfz/VIctory-xmem cca86c9,
//! Spel0).
//!
//! For textures of the kinds in `VICTORY_TEXTURE_BACK` (comma-separated
//! `<width>x<height>f<format>`; unset or `1`: the four water formats found by
//! the upstream trace and the photo target; `0`: none), a list in which
//! shaders write one, or which draws, clears, copies or resolves into the
//! photo target ([`render_target_wanted`]; of the photo's kind no other
//! texture), copies it into a read-back buffer of ours when
//! it closes, and once the list has run the texels are tiled into the
//! texture's title memory in the console's layout, as the console's GPU would
//! have left them.
//!
//! shortcut: by kind, not by texture: textures of those kinds the title never
//! reads are copied back too (about a megabyte per such list). The copy shows
//! what the list's last write left; a title read in between sees the frame
//! before, as it would before the console's GPU has run.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use windows::Win32::Graphics::Direct3D12::*;

use crate::object::This;

/// The kinds copied back: (width, height, format).
fn kinds() -> &'static [(u64, u32, u32)] {
    static KINDS: OnceLock<Vec<(u64, u32, u32)>> = OnceLock::new();
    KINDS.get_or_init(|| {
        // The water's four compute-written kinds, and the phone camera's
        // photo target.
        const DEFAULT: &str = "256x256f41,256x256f16,64x64f16,128x128f36,960x536f28";
        let list = match std::env::var("VICTORY_TEXTURE_BACK").as_deref() {
            Ok("1") | Err(_) => DEFAULT.to_owned(),
            Ok(spec) => spec.to_owned(),
        };
        let kinds: Vec<(u64, u32, u32)> = list
            .split(',')
            .filter_map(|k| {
                let (size, format) = k.trim().split_once('f')?;
                let (w, h) = size.split_once('x')?;
                Some((w.parse().ok()?, h.parse().ok()?, format.parse().ok()?))
            })
            .collect();
        if !kinds.is_empty() {
            tracing::info!(
                ?kinds,
                "textures of these kinds are copied back into title memory (VICTORY_TEXTURE_BACK)"
            );
        }
        kinds
    })
}

/// The kind of the phone camera's photo target (960x536 RGBA8).
const PHOTO: (u64, u32, u32) = (960, 536, 28);

/// Whether title texture `resource`, which a shader writes through unordered
/// access, is of a kind copied back. Of the photo's kind only the photo
/// target itself ([`render_target_wanted`]): any other 960x536 RGBA8 texture
/// a compute pass writes would be read back with every list that writes it.
pub(crate) fn wanted(resource: This) -> bool {
    let kinds = kinds();
    !kinds.is_empty()
        && crate::resource::texture_kind(resource)
            .is_some_and(|k| kinds.contains(&k) && (k != PHOTO || render_target_wanted(resource)))
}

/// Whether title texture `resource` is the phone camera's photo target: a
/// single-sample, one-level, linear RGBA8 texture of 960x536, which the
/// title draws the photo into before its CPU encodes it from title memory.
/// Only that one: copying every drawn target of a listed kind back would cost
/// a read-back for each list that draws into one.
pub(crate) fn render_target_wanted(resource: This) -> bool {
    kinds().contains(&PHOTO) && crate::resource::linear_render_target_kind(resource) == Some(PHOTO)
}

/// An outstanding write to a specific allocation. Mapping and resource
/// changes invalidate only the writes that could touch the replaced memory.
struct Ticket {
    owner: usize,
    at: usize,
    end: usize,
    valid: AtomicBool,
}

static TICKETS: Mutex<Vec<Weak<Ticket>>> = Mutex::new(Vec::new());
static TRACKING: AtomicBool = AtomicBool::new(false);

fn track(owner: usize, at: usize, end: usize) -> Arc<Ticket> {
    let ticket = Arc::new(Ticket {
        owner,
        at,
        end,
        valid: AtomicBool::new(true),
    });
    let mut tickets = TICKETS.lock().unwrap_or_else(|e| e.into_inner());
    tickets.retain(|weak| weak.strong_count() != 0);
    tickets.push(Arc::downgrade(&ticket));
    TRACKING.store(true, Ordering::Relaxed);
    ticket
}

fn invalidate(matches: impl Fn(&Ticket) -> bool) {
    if !TRACKING.load(Ordering::Relaxed) {
        return;
    }
    TICKETS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|weak| {
            let Some(ticket) = weak.upgrade() else {
                return false;
            };
            if matches(&ticket) {
                ticket.valid.store(false, Ordering::Release);
            }
            true
        });
}

pub(crate) fn released(owner: usize) {
    invalidate(|ticket| ticket.owner == owner);
}

pub(crate) fn replaced(at: usize) {
    invalidate(|ticket| ticket.at == at);
}

/// Whether any read-back was ever given a ticket (so [`remapped`] may find one).
pub(crate) fn tracking() -> bool {
    TRACKING.load(Ordering::Relaxed)
}

pub(crate) fn remapped(at: usize, len: usize) {
    let end = at.saturating_add(len);
    invalidate(|ticket| at < ticket.end && ticket.at < end);
}

pub(crate) struct Target {
    pub(crate) copy: Arc<crate::resource::HostTexture>,
    layout: victory_formats::texture::Layout,
    ticket: Arc<Ticket>,
}

impl Target {
    pub(crate) fn new(resource: This) -> Option<Self> {
        // Keep the host copy independently of the title's resource lifetime.
        let copy = crate::resource::host_copy(resource)?;
        let _mapping = crate::watch::title_memory_reading();
        let (layout, at, size) = crate::resource::title_texture(resource)?;
        let end = at.checked_add(size).filter(|&end| at != 0 && end > at)?;
        let ticket = track(resource as usize, at, end);
        Some(Self {
            copy,
            layout,
            ticket,
        })
    }

    pub(crate) fn owner(&self) -> usize {
        self.ticket.owner
    }

    /// Whether the ticket is still valid: the texture's memory has not been
    /// reused or remapped since it was registered.
    pub(crate) fn fresh(&self) -> bool {
        self.ticket.valid.load(Ordering::Acquire)
    }
}

/// A list wants `resource` copied back when it closes: added to `wanted`
/// once, and made again if its target there went stale (the title reused or
/// remapped the memory it tiles into), or the read-back would be dropped as
/// one of memory the texture no longer holds (the ocean's height map was read
/// back as nothing). (From fxceless/victory-fork 86d446b7.)
pub(crate) fn want(wanted: &mut Vec<Target>, resource: This) {
    match wanted
        .iter_mut()
        .find(|target| target.owner() == resource as usize)
    {
        Some(entry) if !entry.fresh() => {
            if let Some(target) = Target::new(resource) {
                *entry = target;
            }
        }
        Some(_) => {}
        None => wanted.extend(Target::new(resource)),
    }
}

/// The readback resources and the allocation the pixels belong to.
pub(crate) struct Back {
    buffer: ID3D12Resource,
    /// Its bytes, the size it goes back to the pool by ([`read_back_pool`]).
    size: u64,
    footprints: Vec<D3D12_PLACED_SUBRESOURCE_FOOTPRINT>,
    rows: Vec<u32>,
    mips: u32,
    layout: victory_formats::texture::Layout,
    ticket: Arc<Ticket>,
}

/// Whether read-back buffers of textures copied back are kept for the next
/// copy of the same size (`VICTORY_READBACK_POOL`, on by default; `0`: one
/// made for each copy and let go, as before).
///
/// Making one (`CreateCommittedResource`, a kernel allocation) at each list's
/// close was some 3 % of the list threads' busy time in the world, ~10 copies
/// a frame of the same few sizes (RTX 4070, Ryzen 5 5600X, Series S,
/// 2026-11-30). A buffer goes back when its `Back` is let go: with the list's
/// deferred steps at its reset, after the list has run and [`land`] has read
/// it. Kept (25 neighbouring 20 s windows by turns): the list threads'
/// translating 12.5 ms a frame less in all (24 of 25), the frame median
/// 0.85 ms less (23 of 25). Not kept while the PC's memory is short, and let
/// go then ([`trim_pool`]). (From foxhound 662cffc, Grein, PR #116, and
/// 235a59c, readmet3xt-lab.)
fn read_back_pool() -> bool {
    crate::toggled!("VICTORY_READBACK_POOL")
}

/// A read-back buffer let go, kept by size ([`read_back_pool`]).
struct Kept(ID3D12Resource);

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Kept {}

static POOL: Mutex<Vec<(u64, Kept)>> = Mutex::new(Vec::new());

/// The bytes of the buffers in [`POOL`] now (changed under its lock): memory
/// of the PC that no list holds, for the lines that say where the PC's
/// memory is.
static POOL_BYTES: AtomicU64 = AtomicU64::new(0);

/// The most buffers kept.
const POOL_MOST: usize = 64;

/// The bytes of read-back buffers kept for the next copy ([`read_back_pool`]).
pub(crate) fn pool_bytes() -> u64 {
    POOL_BYTES.load(Ordering::Relaxed)
}

/// Lets go of every read-back buffer kept: the host's sweep calls it while
/// the PC's memory is short, beside the spare scratch chunks. The next copies
/// make their buffers anew, as before the pool.
pub(crate) fn trim_pool() {
    let gone = {
        let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        if pool.is_empty() {
            return;
        }
        POOL_BYTES.store(0, Ordering::Relaxed);
        std::mem::take(&mut *pool)
    };
    // Released outside the lock.
    drop(gone);
}

/// A read-back buffer of `size` bytes: one kept, else a new one.
fn read_back_buffer(host: &crate::host::Host, size: u64) -> Option<ID3D12Resource> {
    if read_back_pool() {
        let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = pool.iter().position(|(s, _)| *s == size) {
            POOL_BYTES.fetch_sub(size, Ordering::Relaxed);
            return Some(pool.swap_remove(i).1.0);
        }
    }
    host.read_back_buffer(size)
}

impl Drop for Back {
    fn drop(&mut self) {
        // (Not kept while the PC's memory is short: `trim_pool` lets the
        // others go then.)
        if !read_back_pool() || crate::residency::pressured() {
            return;
        }
        let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        if pool.len() < POOL_MOST {
            pool.push((self.size, Kept(self.buffer.clone())));
            POOL_BYTES.fetch_add(self.size, Ordering::Relaxed);
        }
    }
}

impl Back {
    pub(crate) fn range(&self) -> (usize, usize) {
        (self.ticket.at, self.ticket.end)
    }
}

/// Records a host copy from a texture already in COPY_SOURCE.
pub(crate) fn record(list: &ID3D12GraphicsCommandList, target: Target) -> Option<Back> {
    if !target.ticket.valid.load(Ordering::Acquire) {
        return None;
    }
    let host = crate::host::host()?;
    let texture = &target.copy.texture;
    // SAFETY: a live texture kept through the command list's state tracking.
    let desc = unsafe { texture.GetDesc() };
    let mips = u32::from(desc.MipLevels.max(1));
    let subresources = mips * u32::from(desc.DepthOrArraySize.max(1));
    let n = subresources as usize;
    let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); n];
    let mut rows = vec![0u32; n];
    let mut total = 0u64;
    // SAFETY: out arrays of `n` entries.
    unsafe {
        host.device.GetCopyableFootprints(
            &desc,
            0,
            subresources,
            0,
            Some(footprints.as_mut_ptr()),
            Some(rows.as_mut_ptr()),
            None,
            Some(&mut total),
        )
    };
    // The last footprint's advertised extent can omit row-end padding.
    // The tiler reads a pitched slice, so the mapped buffer must include it.
    for (footprint, &rows) in footprints.iter().zip(&rows) {
        let format = footprint.Footprint;
        let pitched = u64::from(format.RowPitch)
            .checked_mul(u64::from(rows))?
            .checked_mul(u64::from(format.Depth))?;
        total = total.max(footprint.Offset.checked_add(pitched)?);
    }
    let buffer = read_back_buffer(host, total)?;
    for (i, footprint) in footprints.iter().enumerate() {
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(&buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: *footprint,
            },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: i as u32,
            },
        };
        // SAFETY: an open list; the texture is in the copy-source state.
        unsafe { list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
    }
    Some(Back {
        buffer,
        size: total,
        footprints,
        rows,
        mips,
        layout: target.layout,
        ticket: target.ticket,
    })
}

/// Whether texture read-backs are written into title memory by a thread of
/// their own (`VICTORY_TEXBACK_ASYNC`; on unless `0`).
///
/// Writing one takes the lock against mapping changes
/// ([`crate::watch::title_memory_reading`]), and while the title streams the
/// world it changes mappings all the time: on the thread that lands
/// submissions the wait for that lock stood 100-400 ms in some frames
/// (run 5 of the 16 GB machine, RTX 3060: "textures shaders wrote" in the
/// read-backs line, two to ten 350 KB water maps a frame), and with it the
/// landing of everything else. Here the landing thread only copies the
/// texels out of the read-back buffer; the waiting, tiling and writing go to
/// [`writer`]. Of several copies of one texture waiting there only the newest
/// is written: the title reads the frame before at most, which it may on the
/// console too. shortcut: the title is told the card is done (its fence)
/// once the texels are copied out, not once they are in title memory, and
/// the range leaves the flights' written ranges then too, so a read of it
/// right after may find the older texels. (From VIctory-NVIDIA 2d1dc38,
/// Indy2l.)
fn asynchronous() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_TEXBACK_ASYNC").is_none_or(|v| v != "0"))
}

/// A read-back's texels taken out of its buffer, to be tiled into title memory.
struct Landing {
    footprints: Vec<D3D12_PLACED_SUBRESOURCE_FOOTPRINT>,
    rows: Vec<u32>,
    mips: u32,
    layout: victory_formats::texture::Layout,
    ticket: Arc<Ticket>,
    /// The read-back buffer's bytes, from 0 to the end of its last subresource.
    data: Vec<u8>,
}

/// Once the list has run, tile its texels back into the same title allocation
/// (on [`writer`]'s thread when [`asynchronous`]).
pub(crate) fn land(back: &Back) {
    if !back.ticket.valid.load(Ordering::Acquire) {
        stale();
        return;
    }
    let len = back
        .footprints
        .iter()
        .zip(&back.rows)
        .map(|(f, &rows)| {
            f.Offset as usize
                + f.Footprint.RowPitch as usize * rows as usize * f.Footprint.Depth as usize
        })
        .max()
        .unwrap_or(0);
    let mut mapped = std::ptr::null_mut();
    // SAFETY: our read-back buffer, written by the list that has run; `len`
    // ends with its last subresource, which it holds.
    let data = unsafe {
        if back.buffer.Map(0, None, Some(&mut mapped)).is_err() || mapped.is_null() {
            return;
        }
        let data = std::slice::from_raw_parts(mapped.cast::<u8>().cast_const(), len).to_vec();
        back.buffer.Unmap(0, None);
        data
    };
    let landing = Landing {
        footprints: back.footprints.clone(),
        rows: back.rows.clone(),
        mips: back.mips,
        layout: back.layout.clone(),
        ticket: back.ticket.clone(),
        data,
    };
    match asynchronous().then(writer).flatten() {
        Some(writer) => writer.send(landing),
        None => write(&landing),
    }
}

fn stale() {
    static STALE: AtomicU64 = AtomicU64::new(0);
    let skipped = STALE.fetch_add(1, Ordering::Relaxed) + 1;
    if skipped.is_power_of_two() {
        tracing::info!(
            skipped,
            "skipping texture readbacks whose title allocation changed"
        );
    }
}

/// Tiles a read-back's texels into its title allocation.
fn write(landing: &Landing) {
    use crate::land::{count, spent, stat};
    static COPIED: AtomicU64 = AtomicU64::new(0);
    let asked = std::time::Instant::now();
    let _mapping = crate::watch::title_memory_reading();
    let _ticket_guard = TICKETS.lock().unwrap_or_else(|e| e.into_inner());
    let working = spent(stat::TB_WAIT, asked);
    if !landing.ticket.valid.load(Ordering::Acquire) {
        stale();
        return;
    }
    let (at, end) = (landing.ticket.at, landing.ticket.end);
    let size = end - at;
    let mut tiled = vec![0u8; size];
    // Keep title bytes the subresources do not cover.
    if !crate::host::read_into(at as *const u8, &mut tiled) {
        return;
    }
    // (`VICTORY_TEXBACK_SAME=1`: what title memory holds now, to put only
    // what differs from it.)
    let title = same().then(|| tiled.clone());
    for (i, (footprint, &rows)) in landing.footprints.iter().zip(&landing.rows).enumerate() {
        let (mip, slice) = (i as u32 % landing.mips, i as u32 / landing.mips);
        let f = footprint.Footprint;
        let pitch = f.RowPitch as usize;
        let from = footprint.Offset as usize;
        let linear = &landing.data[from..from + pitch * rows as usize * f.Depth as usize];
        if let Err(e) =
            landing
                .layout
                .tile(&mut tiled, mip, slice, linear, pitch, pitch * rows as usize)
        {
            // Counted, not said once: a texture that never lands is one the
            // title's CPU keeps reading stale, after every list that writes
            // it. (From foxhound c040802, readmet3xt-lab, after VIctory-xmem
            // 9f573f8e, lobomfz.)
            static UNTILED: AtomicU64 = AtomicU64::new(0);
            let failed = UNTILED.fetch_add(1, Ordering::Relaxed) + 1;
            if failed.is_power_of_two() {
                let d = &landing.layout.desc;
                tracing::warn!(
                    ?e,
                    failed,
                    mip,
                    slice,
                    swizzle = d.swizzle.0,
                    width = d.width,
                    height = d.height,
                    element_bytes = d.element_bytes,
                    "a texture copied back could not be tiled; title memory keeps what it had"
                );
            }
            return;
        }
    }
    let (from, to) = title
        .as_deref()
        .map_or((0, size), |title| changed_span(&tiled, title));
    if to > from {
        crate::host::copy_mapped(
            (at + from) as *mut u8,
            tiled[from..].as_ptr(),
            to - from,
            true,
        );
    }
    PUT.fetch_add((to - from) as u64, Ordering::Relaxed);
    if to == from {
        SAME.fetch_add(1, Ordering::Relaxed);
    }
    spent(stat::TB_WORK, working);
    count(stat::TB_WRITTEN, 1);
    let copied = COPIED.fetch_add(1, Ordering::Relaxed) + 1;
    if copied == 1 || copied.is_multiple_of(128) {
        if same() {
            let (put, unchanged) = (PUT.load(Ordering::Relaxed), SAME.load(Ordering::Relaxed));
            tracing::info!(
                copied,
                bytes = size,
                unchanged,
                put_mb = put as f64 / 1e6,
                "texture readback landed (VICTORY_TEXBACK_SAME=1)"
            );
        } else {
            tracing::info!(copied, bytes = size, "texture readback landed");
        }
    }
}

/// Bytes put into title memory, and landings that put none
/// (`VICTORY_TEXBACK_SAME=1`).
static PUT: AtomicU64 = AtomicU64::new(0);
static SAME: AtomicU64 = AtomicU64::new(0);

/// Whether a landing puts only the bytes from the first to the last that
/// differs from title memory, and nothing when none does
/// (`VICTORY_TEXBACK_SAME=1`; off by default: all of it, as before). A
/// landing writes title memory, which the write watch then finds written,
/// and every host copy over it is brought up to date again. Not measured on
/// this fork apart from the rest of sixmoon's memory set (there: 37 to 29.7
/// GB committed, 20.3 to 15.7 GB on the card, RTX 5090).
/// (From sixmoon 8e9de74 / 7688f3f, srmoon, a VIctory-NVIDIA fork.)
fn same() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_TEXBACK_SAME"))
}

/// From the first to past the last byte where `tiled` differs from `title`
/// (of the same length); `(0, 0)` where none does.
fn changed_span(tiled: &[u8], title: &[u8]) -> (usize, usize) {
    match tiled.iter().zip(title).position(|(a, b)| a != b) {
        Some(first) => (
            first,
            tiled.len()
                - tiled
                    .iter()
                    .zip(title)
                    .rev()
                    .position(|(a, b)| a != b)
                    .unwrap_or(0),
        ),
        None => (0, 0),
    }
}

/// The thread that writes read-backs into title memory, and what waits for it.
struct Writer {
    /// By title address: the newest landing for that allocation.
    waiting: Mutex<std::collections::HashMap<usize, Landing>>,
    more: std::sync::Condvar,
}

impl Writer {
    fn send(&self, landing: Landing) {
        let mut waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        if waiting.insert(landing.ticket.at, landing).is_some() {
            crate::land::count(crate::land::stat::TB_REPLACED, 1);
        }
        drop(waiting);
        self.more.notify_one();
    }
}

/// The writer, if its thread could be started (if not, landings are written
/// where they are made, as before).
fn writer() -> Option<&'static Writer> {
    static WRITER: OnceLock<Option<&'static Writer>> = OnceLock::new();
    *WRITER.get_or_init(|| {
        let writer: &'static Writer =
            Box::leak(Box::new(Writer { waiting: Mutex::new(std::collections::HashMap::new()), more: std::sync::Condvar::new() }));
        let started = std::thread::Builder::new().name("texture read-backs".into()).spawn(move || loop {
            let batch: Vec<Landing> = {
                let mut waiting = writer.waiting.lock().unwrap_or_else(|e| e.into_inner());
                while waiting.is_empty() {
                    waiting = writer.more.wait(waiting).unwrap_or_else(|e| e.into_inner());
                }
                waiting.drain().map(|(_, landing)| landing).collect()
            };
            for landing in &batch {
                write(landing);
            }
        });
        match started {
            Ok(_) => Some(writer),
            Err(e) => {
                tracing::warn!(error = %e, "no thread for texture read-backs: they are written where they land");
                None
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `VICTORY_TEXBACK_SAME=1` puts from the first to the last byte that
    /// differs, nothing where none does.
    #[test]
    fn a_landing_puts_only_what_differs() {
        assert_eq!(changed_span(&[1, 2, 3, 4], &[1, 2, 3, 4]), (0, 0));
        assert_eq!(changed_span(&[1, 9, 3, 9], &[1, 2, 3, 4]), (1, 4));
        assert_eq!(changed_span(&[9, 2, 3, 4], &[1, 2, 3, 4]), (0, 1));
        assert_eq!(changed_span(&[], &[]), (0, 0));
    }

    #[test]
    fn the_phone_photo_target_is_copied_back() {
        if std::env::var_os("VICTORY_TEXTURE_BACK").is_none() {
            assert!(kinds().contains(&(960, 536, 28)));
        }
    }

    #[test]
    fn only_readbacks_for_changed_allocations_are_invalidated() {
        let first = track(91, 0x1000, 0x2000);
        let next = track(92, 0x2000, 0x3000);
        let far = track(93, 0x4000, 0x5000);

        remapped(0x0f00, 0x200);
        assert!(!first.valid.load(Ordering::Acquire));
        assert!(next.valid.load(Ordering::Acquire));
        replaced(0x2000);
        assert!(!next.valid.load(Ordering::Acquire));
        assert!(far.valid.load(Ordering::Acquire));

        released(93);
        assert!(!far.valid.load(Ordering::Acquire));
        assert!(track(94, 0x2000, 0x3000).valid.load(Ordering::Acquire));
    }
}
