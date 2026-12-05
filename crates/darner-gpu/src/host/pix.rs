//! `DARNER_PIX=1` (diagnostics builds): PIX's GPU capturer
//! (`WinPixGpuCapturer.dll` of the newest PIX installed under
//! `C:\Program Files\Microsoft PIX`) is loaded before the device is made, a
//! mark ([`super::mark`], F10) also takes a GPU capture of the next frame
//! (`mark-<n>-f<frame>.wpix` in the marks folder under the data folder, opened
//! in PIX), and every pipeline bound is named in its list with a marker, for a
//! capture to say which pass is which. A capture costs seconds. Off unless
//! `=1`.
//!
//! `crate::marks` (`DARNER_COPY_MARKS`) names the copies in a trace taken from
//! outside; this loads the capturer and takes the capture itself.
//!
//! This fork's addition (from the old tree's `host/pix.rs` at the tag
//! `before-darner`; that one from sixmoon 98174e1 and c1ef7c9, srmoon).

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::ID3D12GraphicsCommandList;

/// The capturer's `CaptureNextFrame`: (file name, frame count) -> HRESULT.
type CaptureNextFrame = unsafe extern "system" fn(*const u16, u32) -> i32;

/// The capturer's export, once it is loaded.
static CAPTURE: OnceLock<CaptureNextFrame> = OnceLock::new();

/// Loads PIX's capturer with `DARNER_PIX=1`. Called before the device is
/// made: the capturer has to be there first.
pub(super) fn load() {
    if std::env::var_os("DARNER_PIX").is_none_or(|v| v != "1") {
        return;
    }
    let root = Path::new(r"C:\Program Files\Microsoft PIX");
    let newest: Option<PathBuf> = std::fs::read_dir(root)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("WinPixGpuCapturer.dll"))
        .filter(|p| p.is_file())
        .max();
    let Some(dll) = newest else {
        tracing::warn!("DARNER_PIX=1: no PIX installed (WinPixGpuCapturer.dll not found)");
        return;
    };
    let wide: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a plain load of Microsoft's capturer, by its full path.
    let module = unsafe { windows_sys::Win32::System::LibraryLoader::LoadLibraryW(wide.as_ptr()) };
    if module.is_null() {
        tracing::warn!(dll = %dll.display(), "DARNER_PIX=1: PIX's capturer did not load");
        return;
    }
    // SAFETY: a loaded module and a name that ends in a zero.
    let f = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetProcAddress(
            module,
            c"CaptureNextFrame".as_ptr().cast(),
        )
    };
    let Some(f) = f else {
        tracing::warn!(dll = %dll.display(), "DARNER_PIX=1: no CaptureNextFrame in PIX's capturer");
        return;
    };
    // SAFETY: the export's signature, as PIX's own header calls it.
    let f =
        unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, CaptureNextFrame>(f) };
    let _ = CAPTURE.set(f);
    tracing::info!(
        dll = %dll.display(),
        "DARNER_PIX=1: PIX's GPU capturer loaded; a mark (F10) takes a capture of the next frame"
    );
}

/// Whether PIX's capturer is loaded.
pub(crate) fn loaded() -> bool {
    CAPTURE.get().is_some()
}

/// A GPU capture of the next frame into `path`, if the capturer is loaded.
pub(super) fn capture_next(path: &Path) {
    let Some(capture) = CAPTURE.get() else {
        return;
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the capturer's export; the path lives through the call.
    let hr = unsafe { capture(wide.as_ptr(), 1) };
    tracing::warn!(
        hr = format_args!("{:#x}", hr as u32),
        file = %path.display(),
        "mark: PIX capture of the next frame asked for"
    );
}

/// With the capturer loaded: the pipeline `name` just bound in `list`, as a
/// marker of the capture.
pub(crate) fn name_pipeline(list: &ID3D12GraphicsCommandList, name: &str) {
    if !loaded() {
        return;
    }
    let text: Vec<u16> = name.encode_utf16().chain([0]).collect();
    const UNICODE: u32 = 0;
    // SAFETY: an open list; the marker is copied when recorded.
    unsafe { list.SetMarker(UNICODE, Some(text.as_ptr().cast()), 2 * text.len() as u32) };
}
