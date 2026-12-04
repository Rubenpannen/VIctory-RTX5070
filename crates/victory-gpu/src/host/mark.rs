//! F8 while playing, with our window in front: a mark. The log says
//! "MARK <n> at frame <f>" at that moment, so the lines around it tell what
//! was happening, and the frame being presented is saved as a half-size
//! picture, `marks\mark-<n>-f<frame>.png` under the data folder, on a thread
//! of its own once its list has run. For test drives: the player presses it at
//! anything that looks wrong. In every build. The pictures hold the title's
//! data: they go under the data folder only (never into a source tree,
//! `victory_core::ensure_outside_repo`), and without a data folder only the
//! line is written.
//!
//! `VICTORY_MARK_KEY` (on unless `=0`): `0` turns the key off (for a keyboard
//! mapping that wants F8). In a diagnostics build with `VICTORY_MEMDIFF=1`,
//! which takes F8 and F9, the mark is on F7.
//!
//! (From foxhound 9ba8dec and aad54d5, readmet3xt-lab.)

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F7, VK_F8};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Marks so far.
static MARKS: AtomicU64 = AtomicU64::new(0);

/// The data folder ([`set_folder`]).
static DATA: OnceLock<PathBuf> = OnceLock::new();

/// The data folder is `folder`: the pictures go into its `marks` folder.
pub(crate) fn set_folder(folder: PathBuf) {
    let _ = DATA.set(folder);
}

/// The marks folder, made at the first mark; `None` without a data folder or
/// where it may not be.
fn folder() -> Option<&'static PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let dir = DATA.get()?.join("marks");
            if let Err(e) = victory_core::ensure_outside_repo(&dir) {
                tracing::warn!(error = %e, "mark: no pictures");
                return None;
            }
            if let Err(e) = std::fs::create_dir_all(&dir) {
                tracing::warn!(error = %e, dir = %dir.display(), "mark: no pictures");
                return None;
            }
            Some(dir)
        })
        .as_ref()
}

/// The key that marks: F8, F7 where `VICTORY_MEMDIFF=1` has F8 (diagnostics
/// builds); `None` with `VICTORY_MARK_KEY=0`.
fn key() -> Option<u16> {
    static KEY: OnceLock<Option<u16>> = OnceLock::new();
    *KEY.get_or_init(|| {
        if std::env::var_os("VICTORY_MARK_KEY").is_some_and(|v| v == "0") {
            return None;
        }
        let memdiff = cfg!(feature = "diagnostics")
            && std::env::var("VICTORY_MEMDIFF").ok().as_deref() == Some("1");
        Some(if memdiff { VK_F7 } else { VK_F8 })
    })
}

/// The key went down since the last call, with one of our windows in front.
pub(super) fn pressed() -> bool {
    let Some(key) = key() else {
        return false;
    };
    static DOWN: AtomicBool = AtomicBool::new(false);
    // SAFETY: a plain query.
    let down = unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
    if DOWN.swap(down, Ordering::Relaxed) || !down {
        return false;
    }
    let mut process = 0;
    // SAFETY: plain queries; room for the answer.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}

/// A mark taken: its number, its frame and the frame's copy on its way.
pub(super) struct Taken {
    n: u64,
    frame: u64,
    buffer: ID3D12Resource,
    footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
}

/// After [`pressed`]: the mark's line, and a copy of `texture` (in the
/// copy-source state) recorded into `list`.
pub(super) fn take(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
    frame: u64,
) -> Option<Taken> {
    let n = MARKS.fetch_add(1, Ordering::Relaxed) + 1;
    tracing::warn!(
        "MARK {n} at frame {frame}: the player marked this moment; the picture follows as \
         mark-{n}-f{frame}.png in the marks folder"
    );
    // `VICTORY_PIX=1`: a GPU capture of the next frame as well.
    #[cfg(feature = "diagnostics")]
    if let Some(dir) = folder() {
        super::pix::capture_next(&dir.join(format!("mark-{n}-f{frame}.wpix")));
    }
    folder()?;
    let (buffer, footprint) = read_back(device, list, texture)?;
    Some(Taken {
        n,
        frame,
        buffer,
        footprint,
    })
}

/// The list with `taken` went to the card as submission `flown` (0: it has
/// run): saved on a thread of its own once it has run.
pub(super) fn sent(taken: Taken, flown: u64) {
    let _ = std::thread::Builder::new()
        .name("victory mark".into())
        .spawn(move || {
            // At most ten seconds (a removed device finishes nothing).
            let since = std::time::Instant::now();
            while crate::host::submissions().1 < flown {
                if since.elapsed().as_secs() >= 10 {
                    tracing::warn!(
                        mark = taken.n,
                        "mark: picture not saved, its copy never ran"
                    );
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let Some(dir) = folder() else { return };
            let path = dir.join(format!("mark-{}-f{}.png", taken.n, taken.frame));
            save(&path, &taken.buffer, &taken.footprint);
        });
}

/// A copy of `texture` (in the copy-source state, one subresource) recorded
/// into a read-back buffer.
fn read_back(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
) -> Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)> {
    let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let mut total = 0;
    // SAFETY: a live texture; outputs for one subresource.
    unsafe {
        let desc = texture.GetDesc();
        device.GetCopyableFootprints(
            &desc,
            0,
            1,
            0,
            Some(&mut footprint),
            None,
            None,
            Some(&mut total),
        );
    }
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_READBACK,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: total,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: plain creation; an open list; locations naming live resources,
    // which the list holds until it has run (the buffer is moved into the
    // thread that waits for it).
    unsafe {
        device
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut buffer,
            )
            .ok()?;
        let buffer = buffer?;
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&buffer),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: footprint,
            },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        Some((buffer, footprint))
    }
}

/// How a shown image's texels are laid out, of those a mark saves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Texels {
    Rgba8,
    Bgra8,
    /// R10G10B10A2_UNORM: the top 8 bits of each channel.
    Rgb10a2,
}

fn texels(format: DXGI_FORMAT) -> Option<Texels> {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => Some(Texels::Rgba8),
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => Some(Texels::Bgra8),
        DXGI_FORMAT_R10G10B10A2_UNORM => Some(Texels::Rgb10a2),
        _ => None,
    }
}

/// The read-back (its copy run) saved as the PNG `path`, at half size.
fn save(path: &Path, buffer: &ID3D12Resource, footprint: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT) {
    let f = footprint.Footprint;
    let Some(kind) = texels(f.Format) else {
        tracing::warn!(
            format = f.Format.0,
            "mark: picture not saved, the shown image is of a format it does not take"
        );
        return;
    };
    let (width, height, pitch) = (f.Width as usize, f.Height as usize, f.RowPitch as usize);
    let mut data = std::ptr::null_mut();
    // SAFETY: the copy has run (the caller waited for it); the mapping spans
    // the footprint's rows.
    let (w, h, raw) = unsafe {
        if buffer.Map(0, None, Some(&mut data)).is_err() {
            return;
        }
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), pitch * height);
        let half = half_size(kind, width, height, pitch, rows);
        buffer.Unmap(0, None);
        half
    };
    match std::fs::write(path, png(w, h, &raw)) {
        Ok(()) => tracing::info!(path = %path.display(), "mark: picture saved"),
        Err(e) => tracing::warn!(error = %e, path = %path.display(), "mark: picture not saved"),
    }
}

/// Every other texel of every other row of `rows` (`width * height` texels of
/// 4 bytes, `pitch` bytes a row) as rows of 8-bit RGB, each behind its PNG
/// filter byte (0), with their width and height.
fn half_size(
    kind: Texels,
    width: usize,
    height: usize,
    pitch: usize,
    rows: &[u8],
) -> (u32, u32, Vec<u8>) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(0);
        let row = &rows[(2 * y).min(height.saturating_sub(1)) * pitch..];
        for x in 0..w {
            let p = &row[(2 * x).min(width.saturating_sub(1)) * 4..][..4];
            match kind {
                Texels::Rgba8 => raw.extend_from_slice(&p[..3]),
                Texels::Bgra8 => raw.extend([p[2], p[1], p[0]]),
                Texels::Rgb10a2 => {
                    let v = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                    raw.extend([(v >> 2) as u8, (v >> 12) as u8, (v >> 22) as u8]);
                }
            }
        }
    }
    (w as u32, h as u32, raw)
}

/// A PNG of rows of 8-bit RGB, each behind its filter byte.
fn png(w: u32, h: u32, raw: &[u8]) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(w.to_be_bytes());
    header.extend(h.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &header);
    let mut compressed = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (idat, _) = zlib_rs::compress_slice(&mut compressed, raw, zlib_rs::DeflateConfig::new(3));
    chunk(&mut png, b"IDAT", idat);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend(kind);
    png.extend(data);
    let mut crc = !0u32;
    for &b in &png[start..] {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    png.extend((!crc).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::{Texels, half_size, png};

    /// A 1x1 picture is a well-formed PNG: signature, IHDR of 13 bytes, IEND
    /// last with its known check value.
    #[test]
    fn a_tiny_png_is_well_formed() {
        let png = png(1, 1, &[0, 10, 20, 30]);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[8..16], &[0, 0, 0, 13, b'I', b'H', b'D', b'R']);
        let end = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82];
        assert_eq!(&png[png.len() - 12..], &end);
    }

    /// Half size takes the top-left texel of each 2x2 block, past the row
    /// padding, in RGB order whatever the layout.
    #[test]
    fn half_size_takes_every_other_texel_as_rgb() {
        // 4x2 texels, a row of 20 bytes (4 of padding).
        let mut rows = vec![0u8; 40];
        rows[0..4].copy_from_slice(&[1, 2, 3, 255]);
        rows[8..12].copy_from_slice(&[4, 5, 6, 255]);
        assert_eq!(
            half_size(Texels::Rgba8, 4, 2, 20, &rows),
            (2, 1, vec![0, 1, 2, 3, 4, 5, 6])
        );
        assert_eq!(
            half_size(Texels::Bgra8, 4, 2, 20, &rows),
            (2, 1, vec![0, 3, 2, 1, 6, 5, 4])
        );
        // Red 0x3ff, green 0x200, blue 0.
        let v = (0x3ffu32 | 0x200 << 10).to_le_bytes();
        assert_eq!(
            half_size(Texels::Rgb10a2, 1, 1, 4, &v),
            (1, 1, vec![0, 255, 128, 0])
        );
    }
}
