//! `LARP_RELAY_PRIORITY`: a higher priority for the two threads that move
//! submissions to and from the card, `larp-relay` (lands flights sent ahead)
//! and `larp-land` (resets the lists of landed flights), off unless set.
//!
//! - `games`: the thread joins the Multimedia Class Scheduler's "Games" task
//!   (`AvSetMmThreadCharacteristicsW`), which raises it above the title's
//!   threads and the translators while it runs; if Windows refuses, it falls
//!   back to `above`.
//! - `above`: `THREAD_PRIORITY_ABOVE_NORMAL`.
//!
//! Unset or empty: both threads keep the process's normal priority, as larp
//! starts them. Speed work, so off by default and kept only if it proves
//! itself (this fork's rule). `avrt.dll` is loaded at the first use, so it
//! is never an import of the exe.
//!
//! From skuza-oss/vodka (github.com/skuza-oss/vodka, `crates/larp-gpu/src/host.rs`,
//! `boost_mmcss_games`, at `8c65543`), where it is on by default (MMCSS on CPUs
//! of more than 12 threads, above normal on smaller ones); here the choice is
//! the switch's, the same on any CPU.

use std::ffi::c_void;
use std::sync::OnceLock;

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
};

/// The environment variable's name.
pub(crate) const SWITCH: &str = "LARP_RELAY_PRIORITY";

/// What the switch asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    Normal,
    Above,
    Games,
}

/// The switch's word: `games`, `above`, or anything else (unset, empty,
/// unknown with a warning from [`larp_core::switch::word_in`]) normal.
fn parse(value: Option<&std::ffi::OsStr>) -> Asked {
    match larp_core::switch::word_in(SWITCH, value, &["games", "above"]) {
        Some(w) if w.eq_ignore_ascii_case("games") => Asked::Games,
        Some(_) => Asked::Above,
        None => Asked::Normal,
    }
}

/// The switch, read once.
fn asked() -> Asked {
    static ASKED: OnceLock<Asked> = OnceLock::new();
    *ASKED.get_or_init(|| parse(std::env::var_os(SWITCH).as_deref()))
}

type SetFn = unsafe extern "system" fn(*const u16, *mut u32) -> *mut c_void;
type RevertFn = unsafe extern "system" fn(*mut c_void) -> i32;

/// `avrt.dll`'s two entry points, loaded at the first use.
fn avrt() -> Option<(SetFn, RevertFn)> {
    static FNS: OnceLock<Option<(SetFn, RevertFn)>> = OnceLock::new();
    *FNS.get_or_init(|| {
        let name: Vec<u16> = "avrt.dll\0".encode_utf16().collect();
        // SAFETY: a null-terminated UTF-16 name; the module stays loaded for
        // the process's life, so the entry points stay valid.
        unsafe {
            let module = LoadLibraryW(name.as_ptr());
            if module.is_null() {
                return None;
            }
            let set = GetProcAddress(module, c"AvSetMmThreadCharacteristicsW".as_ptr().cast())?;
            let revert =
                GetProcAddress(module, c"AvRevertMmThreadCharacteristics".as_ptr().cast())?;
            // SAFETY: the documented signatures of both functions.
            Some((
                std::mem::transmute::<unsafe extern "system" fn() -> isize, SetFn>(set),
                std::mem::transmute::<unsafe extern "system" fn() -> isize, RevertFn>(revert),
            ))
        }
    })
}

/// What [`raise`] did to the thread; leaves the "Games" task when dropped.
#[must_use]
pub(crate) struct Raised {
    task: *mut c_void,
}

impl Drop for Raised {
    fn drop(&mut self) {
        if self.task.is_null() {
            return;
        }
        if let Some((_, revert)) = avrt() {
            // SAFETY: the handle `AvSetMmThreadCharacteristicsW` gave on this
            // thread (the guard is made and dropped on the thread it raised).
            unsafe { revert(self.task) };
        }
    }
}

/// Raises the calling thread as [`SWITCH`] asks; `who` names it in the log.
/// Kept for as long as the thread runs.
pub(crate) fn raise(who: &str) -> Raised {
    let asked = asked();
    let mut task = std::ptr::null_mut();
    let took = match asked {
        Asked::Normal => return Raised { task },
        Asked::Games => match avrt() {
            Some((set, _)) => {
                let name: Vec<u16> = "Games\0".encode_utf16().collect();
                let mut index = 0u32;
                // SAFETY: a null-terminated UTF-16 task name and a valid index.
                task = unsafe { set(name.as_ptr(), &mut index) };
                if task.is_null() {
                    above()
                } else {
                    "the Games task"
                }
            }
            None => above(),
        },
        Asked::Above => above(),
    };
    tracing::info!(
        thread = who,
        priority = took,
        "{SWITCH}: a submission thread raised"
    );
    Raised { task }
}

/// `THREAD_PRIORITY_ABOVE_NORMAL` for the calling thread.
fn above() -> &'static str {
    // SAFETY: the pseudo-handle of the calling thread.
    if unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) } != 0 {
        "above normal"
    } else {
        "normal (refused)"
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn the_switch_reads_its_two_words_and_nothing_else() {
        assert_eq!(parse(None), Asked::Normal);
        assert_eq!(parse(Some(OsStr::new(""))), Asked::Normal);
        assert_eq!(parse(Some(OsStr::new("  "))), Asked::Normal);
        assert_eq!(parse(Some(OsStr::new("1"))), Asked::Normal);
        assert_eq!(parse(Some(OsStr::new("high"))), Asked::Normal);
        assert_eq!(parse(Some(OsStr::new("games"))), Asked::Games);
        assert_eq!(parse(Some(OsStr::new(" GAMES "))), Asked::Games);
        assert_eq!(parse(Some(OsStr::new("above"))), Asked::Above);
        assert_eq!(parse(Some(OsStr::new("Above"))), Asked::Above);
    }

    /// The Games task is joined and left on one thread, and leaving it
    /// takes the priority back.
    #[test]
    fn the_games_task_is_joined_and_left() {
        let Some((set, revert)) = avrt() else {
            return; // no avrt.dll on this machine
        };
        std::thread::spawn(move || {
            let name: Vec<u16> = "Games\0".encode_utf16().collect();
            let mut index = 0u32;
            // SAFETY: as in `raise`.
            let task = unsafe { set(name.as_ptr(), &mut index) };
            if task.is_null() {
                return; // the scheduler service is off
            }
            // SAFETY: the handle just given on this thread.
            assert_ne!(unsafe { revert(task) }, 0);
        })
        .join()
        .unwrap();
    }
}
