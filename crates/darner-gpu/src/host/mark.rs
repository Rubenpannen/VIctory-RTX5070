//! F10 while playing, with our window in front: a mark. The log says
//! "MARK <n> at frame <f>" at that moment, so the lines around it tell what
//! was happening, and the next frame presented is saved as a picture,
//! `marks\mark-<n>-f<frame>.png` under the data folder. For test drives: the
//! player presses it at anything that looks wrong. Diagnostics builds.
//!
//! The picture is asked of [`crate::screenshot`], which reads the frame back
//! on its present list and writes the file on a thread of its own, so a mark
//! adds no read-back of its own. It holds the title's data: it goes under the
//! data folder only (never into a source tree,
//! `darner_core::ensure_outside_repo`), and without a data folder only the
//! line is written.
//!
//! `DARNER_MARK_KEY` (on unless `=0`): `0` turns the key off, for a keyboard
//! mapping that wants F10. F10 because F7 and F8 flush textures here
//! (`panel`), F9 captures a frame (`crate::capture`), and the window's own
//! use of F10 is taken away (`darner_hle`'s window procedure answers
//! `SC_KEYMENU` itself).
//!
//! This fork's addition (from the old tree's `host/mark.rs` at the tag
//! `before-darner`, where the key was F7 and the picture was read back at
//! half size by the module itself; that one after foxhound 9ba8dec and
//! aad54d5, readmet3xt-lab).

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F10};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Marks so far.
static MARKS: AtomicU64 = AtomicU64::new(0);

/// The marks folder, made at the first mark; `None` without a data folder or
/// where it may not be.
fn folder() -> Option<&'static PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let dir = darner_core::Config::load().ok()?.data_dir.join("marks");
            if let Err(e) = darner_core::ensure_outside_repo(&dir) {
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

/// The key went down since the last call, with one of our windows in front.
fn pressed() -> bool {
    if !crate::toggled!("DARNER_MARK_KEY") {
        return false;
    }
    static DOWN: AtomicBool = AtomicBool::new(false);
    // SAFETY: a plain query.
    let down = unsafe { GetAsyncKeyState(i32::from(VK_F10)) } < 0;
    if DOWN.swap(down, Ordering::Relaxed) || !down {
        return false;
    }
    let mut process = 0;
    // SAFETY: plain queries; room for the answer.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}

/// At the present of `frame`, before the screenshots asked for are taken: a
/// press of the key writes the mark's line and asks for the frame's picture.
pub(super) fn poll(frame: u64) {
    if !pressed() {
        return;
    }
    let n = MARKS.fetch_add(1, Ordering::Relaxed) + 1;
    match folder() {
        Some(dir) => {
            let path = dir.join(format!("mark-{n}-f{frame}.png"));
            tracing::info!(picture = %path.display(), "MARK {n} at frame {frame}");
            crate::screenshot::request(path);
            // `DARNER_PIX=1`: a GPU capture of the next frame beside the picture.
            super::pix::capture_next(&dir.join(format!("mark-{n}-f{frame}.wpix")));
        }
        None => tracing::info!("MARK {n} at frame {frame}"),
    }
}
