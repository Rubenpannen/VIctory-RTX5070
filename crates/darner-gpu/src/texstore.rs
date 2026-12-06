//! This fork's addition: a store of the larger levels of the textures the
//! title streams (`DARNER_TEXTURE_STORE=1` for the `textures` folder of the
//! configured cache, or `=<folder>`, outside the source tree; unset, empty
//! or `0`: off). From the old tree (9386b8285 and 7e82cf510, the folder
//! check from Belobug/VIctory-Belobug-AMD#555 by hajduzsolt by way of
//! fb076ed65), on Darner's texture path.
//!
//! The title streams a texture's levels smallest first and views it from
//! the first level it holds, and Darner makes its host copy from that level
//! on (`crate::resource::held_only`): a new texture is blurred until its
//! larger levels have been read and shown, seconds later, and again each
//! time it is streamed out and back in (Darner's own count: thousands of
//! host copies a run replaced by one with more levels).
//!
//! Here, once a texture has been read whole from title memory (a staging
//! buffer of all its levels from level 0, every page there), its levels as
//! the host lays them out are kept, in memory and in the folder, under keys
//! made of its shape and of the bytes of its smaller levels: for each level
//! `k` from which on its levels fill at least [`MIN_PREFIX`] bytes, the
//! digest of the memory those levels take (the title lays a texture's
//! smaller levels out first, so that is the start of its memory). When a
//! host copy of a texture of that shape is later made from level `k` for
//! its views, with those very bytes there, in this run or a later one, it is
//! made whole instead: levels from `k` on come from title memory as always,
//! the larger ones from the store, copied in by the list of its first upload
//! ([`prefill`]); its slots show them all once that list has run
//! ([`show_prefilled`]).
//!
//! What is not taken for a texture read whole: a staging buffer of a copy
//! that begins past level 0 (made small for want of room, cut for
//! `DARNER_TEXTURE_QUALITY`, or of the levels viewed), levels on demand,
//! a texture a slot shaders pick by index views past level 0, and reads that
//! stand zeros in for pages that are not there (the write-watched and the
//! partly mapped ways, `crate::texture`). What is not made whole from it: a
//! copy made small or cut for the quality setting, one made level by level,
//! one parked in the PC's memory, and any while the card has no room (the
//! texture pass weighed the copy from the level its views show). A copy made
//! whole is made as any whole copy is, so the pool, the park and the card's
//! books count all its bytes.
//!
//! What it assumes: two textures of one shape whose smaller levels hold the
//! same bytes (at least `MIN_PREFIX` of them) have the same larger levels.
//! A texture shown wrong would be one of two such. Files are never trimmed.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

use darner_formats::texture::Layout;
use windows::Win32::Graphics::Direct3D12::*;

use crate::host::HostList;
use crate::object::This;
use crate::resource::HostTexture;

/// Least bytes of the smaller levels a key is made of.
const MIN_PREFIX: u64 = 32 << 10;
/// Bytes of levels kept in memory at most (the rest is read from the folder
/// when asked).
const KEPT: u64 = 4 << 30;
/// Bytes of title memory waiting for the store's thread at most: a texture
/// read whole while that much waits is not kept (it is offered again the
/// next time it is read whole with other bytes, or in a later run). Not in
/// the old tree, whose queue had no bound.
const QUEUED_MOST: u64 = 512 << 20;
/// A host copy made whole whose first upload has not come within this long
/// (it was let go first) loses its larger levels.
const PENDING_MS: u64 = 30_000;

/// A texture's shape, from its console layout: width, height, levels,
/// element bytes and block, swizzle mode. The same from both sides
/// ([`keep`] and [`find`]), which see the same layout.
type Shape = [u32; 5];

fn shape(layout: &Layout) -> Shape {
    let d = &layout.desc;
    [
        d.width,
        d.height,
        d.mips,
        d.element_bytes << 8 | d.block,
        d.swizzle.0,
    ]
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Key {
    shape: Shape,
    level: u32,
    digest: u128,
}

/// Levels `0..levels` of a texture as the host lays them out, by the
/// digest of the whole texture they came from.
#[derive(Clone, Copy)]
struct Entry {
    blob: u128,
    levels: u32,
}

struct Store {
    folder: PathBuf,
    index: Mutex<HashMap<Key, Entry>>,
    kept: Mutex<HashMap<u128, Arc<Vec<u8>>>>,
    kept_bytes: AtomicU64,
    queued_bytes: AtomicU64,
    jobs: Mutex<mpsc::Sender<Job>>,
    /// Contents given to it this run (digests of whole textures).
    seen: Mutex<HashSet<u128>>,
}

/// Since the start: entries found at startup, textures kept, keys asked,
/// found, blobs read from the folder, bytes written, microseconds in
/// [`find`], textures not kept for the queue's bound, host copies made
/// whole from it (their larger levels' copies recorded), made whole but let
/// go before their first upload, views made from level 0 for it.
static STATS: [AtomicU64; 11] = [const { AtomicU64::new(0) }; 11];

fn line_of(key: &Key, entry: &Entry) -> String {
    format!(
        "{} {} {} {} {} {} {:032x} {:032x} {}",
        key.shape[0],
        key.shape[1],
        key.shape[2],
        key.shape[3],
        key.shape[4],
        key.level,
        key.digest,
        entry.blob,
        entry.levels
    )
}

fn parse_line(line: &str) -> Option<(Key, Entry)> {
    let mut p = line.split_whitespace();
    let mut n = || p.next();
    let shape = [
        n()?.parse().ok()?,
        n()?.parse().ok()?,
        n()?.parse().ok()?,
        n()?.parse().ok()?,
        n()?.parse().ok()?,
    ];
    let level = n()?.parse().ok()?;
    let digest = u128::from_str_radix(n()?, 16).ok()?;
    let blob = u128::from_str_radix(n()?, 16).ok()?;
    let levels = n()?.parse().ok()?;
    if n().is_some() {
        return None;
    }
    Some((
        Key {
            shape,
            level,
            digest,
        },
        Entry { blob, levels },
    ))
}

/// The store's folder for the setting `DARNER_TEXTURE_STORE`: `1`, the
/// `textures` folder of the cache (`cache_dir`); else the folder it names.
/// Made if it is outside every source tree, refused before it is made if
/// not (it holds the title's data).
fn prepare_folder(
    setting: &OsStr,
    cache_dir: impl FnOnce() -> anyhow::Result<PathBuf>,
) -> anyhow::Result<PathBuf> {
    let folder = if setting == "1" {
        cache_dir()?.join("textures")
    } else {
        PathBuf::from(setting)
    };
    darner_core::ensure_outside_repo(&folder)?;
    darner_core::ensure_outside_repo(&folder.join("index.txt"))?;
    std::fs::create_dir_all(&folder)?;
    Ok(std::fs::canonicalize(folder)?)
}

fn store() -> Option<&'static Store> {
    static STORE: OnceLock<Option<Store>> = OnceLock::new();
    STORE
        .get_or_init(|| {
            let setting =
                std::env::var_os("DARNER_TEXTURE_STORE").filter(|v| !v.is_empty() && v != "0")?;
            let folder = match prepare_folder(&setting, || {
                Ok(darner_core::Config::load()?.cache_dir)
            }) {
                Ok(folder) => folder,
                Err(error) => {
                    tracing::warn!(?setting, %error, "texture store off (DARNER_TEXTURE_STORE)");
                    return None;
                }
            };
            let mut index = HashMap::new();
            if let Ok(text) = std::fs::read_to_string(folder.join("index.txt")) {
                for (key, entry) in text.lines().filter_map(parse_line) {
                    // (A blob whose file is gone is no entry: `find` fails.)
                    index.insert(key, entry);
                }
            }
            STATS[0].store(index.len() as u64, Relaxed);
            tracing::info!(
                folder = %folder.display(),
                keys = index.len(),
                "texture store: larger levels kept from earlier runs (DARNER_TEXTURE_STORE)"
            );
            let (send, receive) = mpsc::channel::<Job>();
            let to = folder.clone();
            std::thread::Builder::new()
                .name("texture store".into())
                .spawn(move || write_jobs(&to, receive))
                .ok()?;
            Some(Store {
                folder,
                index: Mutex::new(index),
                kept: Mutex::new(HashMap::new()),
                kept_bytes: AtomicU64::new(0),
                queued_bytes: AtomicU64::new(0),
                jobs: Mutex::new(send),
                seen: Mutex::new(HashSet::new()),
            })
        })
        .as_ref()
}

/// The store's thread: each texture given to it detiled, its keys made, its
/// levels written to the folder and its keys to the index.
fn write_jobs(to: &std::path::Path, receive: mpsc::Receiver<Job>) {
    let Ok(mut index) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(to.join("index.txt"))
    else {
        tracing::warn!(folder = %to.display(), "texture store: its index cannot be opened");
        return;
    };
    for job in receive {
        // (The store is made before this thread's first job.)
        let Some(store) = store() else {
            continue;
        };
        let queued = job.tiled.len() as u64;
        let done = kept(store, job);
        store.queued_bytes.fetch_sub(queued, Relaxed);
        let Some((blob, bytes, keys)) = done else {
            continue;
        };
        let path = to.join(format!("{blob:032x}.lv"));
        if !path.exists() {
            let part = to.join(format!("{blob:032x}.part"));
            if std::fs::write(&part, &bytes[..]).is_err() || std::fs::rename(&part, &path).is_err()
            {
                continue;
            }
            STATS[5].fetch_add(bytes.len() as u64, Relaxed);
        }
        let text: String = keys.iter().map(|(k, e)| line_of(k, e) + "\n").collect();
        let _ = index.write_all(text.as_bytes());
        let _ = index.flush();
    }
}

/// Whether the store is on.
pub(crate) fn on() -> bool {
    store().is_some()
}

/// The levels a key can be made from: those from which on the levels fill
/// at least [`MIN_PREFIX`] bytes and are the start of the memory, with
/// those bytes (`level`, bytes). Not level 0: that is the whole texture.
fn key_levels(layout: &Layout) -> Vec<(u32, u64)> {
    if layout.slices != 1 {
        return Vec::new();
    }
    (1..layout.desc.mips)
        .filter(|&k| crate::resource::read_from(layout, k) == k)
        .map(|k| (k, layout.bytes_from(k)))
        .filter(|&(_, bytes)| bytes >= MIN_PREFIX && bytes < layout.size)
        .collect()
}

/// The bytes of title memory [`find`] wants for a texture of layout
/// `layout` first viewed from level `level` (its levels from there on), if
/// a key can be made from that level.
pub(crate) fn key_len(layout: &Layout, level: u32) -> Option<usize> {
    key_levels(layout)
        .into_iter()
        .find(|&(k, _)| k == level)
        .map(|(_, bytes)| bytes as usize)
}

/// A texture of layout `layout` was read whole: `tiled` is its memory (all
/// levels), `blob` its digest (`crate::texture::digest`), `parts` where the
/// host lays out each of its levels (offset, row pitch, rows). Detiled and
/// kept on the store's thread, unless that content is known.
pub(crate) fn keep(layout: &Layout, tiled: &[u8], parts: Vec<(u64, u32, u32)>, blob: u128) {
    let Some(store) = store() else {
        return;
    };
    if key_levels(layout).is_empty() {
        return;
    }
    if !store
        .seen
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(blob)
    {
        return;
    }
    let bytes = tiled.len() as u64;
    if store.queued_bytes.fetch_add(bytes, Relaxed) + bytes > QUEUED_MOST {
        store.queued_bytes.fetch_sub(bytes, Relaxed);
        // Offered again if it is read whole again.
        store
            .seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&blob);
        STATS[7].fetch_add(1, Relaxed);
        return;
    }
    let job = Job {
        layout: layout.clone(),
        tiled: tiled.to_vec(),
        parts,
        blob,
    };
    let sent = store
        .jobs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .send(job);
    if sent.is_err() {
        store.queued_bytes.fetch_sub(bytes, Relaxed);
    }
}

/// A texture to keep ([`keep`]).
struct Job {
    layout: Layout,
    tiled: Vec<u8>,
    parts: Vec<(u64, u32, u32)>,
    blob: u128,
}

/// [`keep`]'s work, on the store's thread: the levels detiled as the host
/// lays them out, the keys, memory, and what goes to the folder.
fn kept(store: &Store, job: Job) -> Option<(u128, Arc<Vec<u8>>, Vec<(Key, Entry)>)> {
    let Job {
        layout,
        tiled,
        parts,
        blob,
    } = job;
    let shape = shape(&layout);
    let keys = key_levels(&layout);
    let &(top, _) = keys.iter().max_by_key(|(k, _)| *k)?;
    let end = parts.get(top as usize)?.0 as usize;
    let made: Vec<Key> = keys
        .iter()
        .filter(|&&(_, bytes)| bytes as usize <= tiled.len())
        .map(|&(level, bytes)| Key {
            shape,
            level,
            digest: crate::texture::digest_u128(&tiled[..bytes as usize]),
        })
        .collect();
    {
        let index = store.index.lock().unwrap_or_else(|e| e.into_inner());
        if made.iter().all(|k| index.contains_key(k)) {
            return None;
        }
    }
    // Levels `0..top`, the ones a key can stand for.
    let mut levels = vec![0u8; end];
    for (i, &(at, pitch, rows)) in parts.iter().take(top as usize).enumerate() {
        let (at, pitch, rows) = (at as usize, pitch as usize, rows as usize);
        let len = (pitch * rows).min(end.saturating_sub(at));
        layout
            .detile(&tiled, i as u32, 0, &mut levels[at..at + len], pitch, len)
            .ok()?;
    }
    let bytes = Arc::new(levels);
    let entries: Vec<(Key, Entry)> = made
        .into_iter()
        .map(|k| {
            (
                k,
                Entry {
                    blob,
                    levels: k.level,
                },
            )
        })
        .collect();
    {
        let mut index = store.index.lock().unwrap_or_else(|e| e.into_inner());
        for (k, e) in &entries {
            index.insert(*k, *e);
        }
    }
    hold(store, blob, &bytes);
    STATS[1].fetch_add(1, Relaxed);
    Some((blob, bytes, entries))
}

/// Holds `bytes` in memory if the store holds less than [`KEPT`].
fn hold(store: &Store, blob: u128, bytes: &Arc<Vec<u8>>) {
    let len = bytes.len() as u64;
    if store.kept_bytes.load(Relaxed) + len <= KEPT {
        store.kept_bytes.fetch_add(len, Relaxed);
        store
            .kept
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(blob, bytes.clone());
    }
}

/// The larger levels of a texture of layout `layout` first viewed from
/// `level`, whose memory from that level on holds `smaller` ([`key_len`]
/// bytes): levels `0..level` in the host's layout, if the store has them.
pub(crate) fn find(layout: &Layout, level: u32, smaller: &[u8]) -> Option<Arc<Vec<u8>>> {
    let store = store()?;
    let started = std::time::Instant::now();
    STATS[2].fetch_add(1, Relaxed);
    let found = find_in(store, layout, level, smaller);
    STATS[6].fetch_add(started.elapsed().as_micros() as u64, Relaxed);
    if found.is_some() {
        STATS[3].fetch_add(1, Relaxed);
    }
    found
}

fn find_in(store: &Store, layout: &Layout, level: u32, smaller: &[u8]) -> Option<Arc<Vec<u8>>> {
    let key = Key {
        shape: shape(layout),
        level,
        digest: crate::texture::digest_u128(smaller),
    };
    let entry = *store
        .index
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)?;
    if entry.levels != level {
        return None;
    }
    let kept = store
        .kept
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&entry.blob)
        .cloned();
    if let Some(bytes) = kept {
        return Some(bytes);
    }
    let bytes = Arc::new(std::fs::read(store.folder.join(format!("{:032x}.lv", entry.blob))).ok()?);
    STATS[4].fetch_add(1, Relaxed);
    hold(store, entry.blob, &bytes);
    Some(bytes)
}

/// Host copies made whole from the store whose larger levels are still to
/// be copied in, by [`HostTexture`]'s serial: when, the levels, their bytes.
static PENDING: Mutex<Option<HashMap<u64, (u64, u32, Arc<Vec<u8>>)>>> = Mutex::new(None);

/// Host copies whose larger levels a submitted list copied in, by serial:
/// the levels.
static PREFILLED: Mutex<Option<HashMap<u64, u32>>> = Mutex::new(None);

/// The host copy `serial` was made whole for levels `0..levels` that
/// [`find`] gave (`bytes`): copied in by its first upload ([`prefill`]).
pub(crate) fn pending(serial: u64, levels: u32, bytes: Arc<Vec<u8>>) {
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let pending = pending.get_or_insert_with(HashMap::new);
    let before = pending.len();
    pending.retain(|_, (when, _, _)| !crate::host::long_ago(*when, PENDING_MS, 0));
    STATS[9].fetch_add((before - pending.len()) as u64, Relaxed);
    pending.insert(serial, (crate::host::moment(), levels, bytes));
}

/// A list records an upload of the host copy `copy` of title texture
/// `resource`, whose memory starts at `start`: if it was made whole from the
/// store, the copies of its larger levels are recorded too (the copy in the
/// copy destination state), and its slots are made again to show them once
/// the list's submission has run.
pub(crate) fn prefill(list: &HostList, resource: This, copy: &HostTexture, start: u64) {
    if !on() {
        return;
    }
    let taken = {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        pending.as_mut().and_then(|p| p.remove(&copy.serial))
    };
    let Some((_, levels, bytes)) = taken else {
        return;
    };
    crate::list::ensure_state(list, resource, 0x400);
    if !record(list, &copy.texture, levels, &bytes) {
        return;
    }
    STATS[8].fetch_add(1, Relaxed);
    let serial = copy.serial;
    list.defer_host(move || {
        PREFILLED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(serial, levels);
        crate::descriptor::host::levels_changed_after(start);
    });
}

/// Records copies of levels `0..levels` of `texture` (in the copy
/// destination state) from `bytes`, laid out as the host lays out those
/// subresources.
fn record(list: &HostList, texture: &ID3D12Resource, levels: u32, bytes: &[u8]) -> bool {
    let Some(host) = crate::host::host() else {
        return false;
    };
    // SAFETY: a live resource.
    let d = unsafe { texture.GetDesc() };
    if levels == 0 || levels > u32::from(d.MipLevels) || d.DepthOrArraySize != 1 {
        return false;
    }
    let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); levels as usize];
    let mut total = 0;
    // SAFETY: outputs for `levels` subresources.
    unsafe {
        host.device.GetCopyableFootprints(
            &d,
            0,
            levels,
            0,
            Some(footprints.as_mut_ptr()),
            None,
            None,
            Some(&mut total),
        );
    }
    if total as usize > bytes.len() {
        return false;
    }
    let Some((buffer, data)) = host.upload_buffer(total) else {
        return false;
    };
    // SAFETY: the mapping holds `total` bytes.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, total as usize) };
    list.keep(&buffer);
    for (i, footprint) in footprints.iter().enumerate() {
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: i as u32,
            },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(&buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: *footprint,
            },
        };
        // SAFETY: an open list; both locations name live resources.
        unsafe { list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
    }
    true
}

/// The view `desc` of the host copy `serial`: if the store filled its
/// levels below the one the view starts at, from level 0 (of a 2D view or a
/// 2D array view).
pub(crate) fn show_prefilled(serial: u64, desc: &mut D3D12_SHADER_RESOURCE_VIEW_DESC) {
    if !on() {
        return;
    }
    let levels = {
        let prefilled = PREFILLED.lock().unwrap_or_else(|e| e.into_inner());
        match prefilled.as_ref().and_then(|p| p.get(&serial)) {
            Some(&levels) => levels,
            None => return,
        }
    };
    from_zero(desc, levels);
}

/// The view `desc` of a texture whose levels below `levels` were filled:
/// from level 0, if it started at one of the levels `1..=levels`.
fn from_zero(desc: &mut D3D12_SHADER_RESOURCE_VIEW_DESC, levels: u32) {
    let from_zero = |most: &mut u32, mips: &mut u32, min_lod: &mut f32| {
        if *most == 0 || *most > levels {
            return;
        }
        if *mips != u32::MAX {
            *mips += *most;
        }
        *most = 0;
        *min_lod = 0.0;
        STATS[10].fetch_add(1, Relaxed);
    };
    match desc.ViewDimension {
        D3D12_SRV_DIMENSION_TEXTURE2D => {
            // SAFETY: the member its dimension says.
            let t = unsafe { &mut desc.Anonymous.Texture2D };
            from_zero(
                &mut t.MostDetailedMip,
                &mut t.MipLevels,
                &mut t.ResourceMinLODClamp,
            );
        }
        D3D12_SRV_DIMENSION_TEXTURE2DARRAY => {
            // SAFETY: the member its dimension says.
            let t = unsafe { &mut desc.Anonymous.Texture2DArray };
            from_zero(
                &mut t.MostDetailedMip,
                &mut t.MipLevels,
                &mut t.ResourceMinLODClamp,
            );
        }
        _ => {}
    }
}

/// The store's line for the periodic texture lines.
pub(crate) fn line() -> Option<String> {
    let store = store()?;
    let [
        at_start,
        kept,
        asked,
        found,
        read,
        written,
        find_us,
        full,
        whole,
        lost,
        views,
    ] = std::array::from_fn(|i| STATS[i].load(Relaxed));
    Some(format!(
        "texture store (DARNER_TEXTURE_STORE), since the start: {at_start} keys from earlier runs, {kept} textures kept \
         ({} MB written, {} MB held in memory, {full} not kept as {} MB waited for its thread), {asked} host copies from a \
         smaller level asked, {found} found ({read} read from the folder; {:.1} ms in all, {:.2} ms each), {whole} host \
         copies made whole from it ({lost} let go before their first upload), {views} views made to show the levels it filled",
        written >> 20,
        store.kept_bytes.load(Relaxed) >> 20,
        QUEUED_MOST >> 20,
        find_us as f64 / 1e3,
        find_us as f64 / 1e3 / asked.max(1) as f64,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_store_uses_the_configured_cache_or_an_explicit_folder() {
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("cache");
        let actual = prepare_folder(OsStr::new("1"), || Ok(cache.clone())).unwrap();
        assert_eq!(actual, cache.join("textures").canonicalize().unwrap());

        let custom = temp.path().join("custom");
        let actual = prepare_folder(custom.as_os_str(), || {
            panic!("an explicit folder needs no cache")
        })
        .unwrap();
        assert_eq!(actual, custom.canonicalize().unwrap());
    }

    #[test]
    fn texture_store_refuses_a_source_tree_before_making_the_folder() {
        let clone = tempfile::tempdir().unwrap();
        std::fs::write(clone.path().join(darner_core::policy::ROOT_MARKER), []).unwrap();
        let custom = clone.path().join("custom");
        let error = prepare_folder(custom.as_os_str(), || unreachable!()).unwrap_err();
        assert!(matches!(
            error.downcast_ref::<darner_core::PolicyError>(),
            Some(darner_core::PolicyError::InsideRepo { .. })
        ));
        assert!(!custom.exists());

        let cache = clone.path().join("cache");
        assert!(prepare_folder(OsStr::new("1"), || Ok(cache.clone())).is_err());
        assert!(!cache.exists());
    }

    #[test]
    fn texture_store_index_lines_read_back() {
        let key = Key {
            shape: [1024, 512, 11, 16 << 8 | 4, 27],
            level: 3,
            digest: 0x0123_4567_89ab_cdef_0011_2233_4455_6677,
        };
        let entry = Entry {
            blob: 0xffee_ddcc_bbaa_9988_7766_5544_3322_1100,
            levels: 3,
        };
        let (k, e) = parse_line(&line_of(&key, &entry)).expect("a line");
        assert_eq!(k, key);
        assert_eq!((e.blob, e.levels), (entry.blob, entry.levels));
        assert!(parse_line("1 2 3").is_none());
        // The old tree's lines (four numbers of shape) are not taken.
        assert!(parse_line(&format!("1024 512 71 11 3 {:032x} {:032x} 3", 1, 2)).is_none());
    }
    fn view_2d(most: u32, mips: u32, min_lod: f32) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
        D3D12_SHADER_RESOURCE_VIEW_DESC {
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MostDetailedMip: most,
                    MipLevels: mips,
                    PlaneSlice: 0,
                    ResourceMinLODClamp: min_lod,
                },
            },
            ..Default::default()
        }
    }

    fn levels_2d(desc: &D3D12_SHADER_RESOURCE_VIEW_DESC) -> (u32, u32, f32) {
        // SAFETY: made as a 2D view.
        let t = unsafe { desc.Anonymous.Texture2D };
        (t.MostDetailedMip, t.MipLevels, t.ResourceMinLODClamp)
    }

    #[test]
    fn texture_store_views_show_the_filled_levels() {
        // From level 3 with 3 levels filled: from 0, three levels more.
        let mut view = view_2d(3, 2, 3.0);
        from_zero(&mut view, 3);
        assert_eq!(levels_2d(&view), (0, 5, 0.0));
        // All levels to the end stay all levels.
        let mut view = view_2d(2, u32::MAX, 0.0);
        from_zero(&mut view, 3);
        assert_eq!(levels_2d(&view), (0, u32::MAX, 0.0));
        // A view past the filled levels, or from level 0, is left alone.
        let mut view = view_2d(4, 1, 0.0);
        from_zero(&mut view, 3);
        assert_eq!(levels_2d(&view), (4, 1, 0.0));
        let mut view = view_2d(0, 1, 0.0);
        from_zero(&mut view, 3);
        assert_eq!(levels_2d(&view), (0, 1, 0.0));
        // A 2D array view likewise.
        let mut view = D3D12_SHADER_RESOURCE_VIEW_DESC {
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2DARRAY,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2DArray: D3D12_TEX2D_ARRAY_SRV {
                    MostDetailedMip: 1,
                    MipLevels: 3,
                    ArraySize: 1,
                    ..Default::default()
                },
            },
            ..Default::default()
        };
        from_zero(&mut view, 1);
        // SAFETY: made as a 2D array view.
        let t = unsafe { view.Anonymous.Texture2DArray };
        assert_eq!((t.MostDetailedMip, t.MipLevels), (0, 4));
    }
}
