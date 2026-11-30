//! Whether the title's CPU touches what shaders wrote: the count that the
//! plan's "landing by need" waits for.
//!
//! Today every piece a submission's shaders changed is fetched from the card
//! and put into title memory (`crate::land`), whether or not the title ever
//! looks at it there. Landing only what the title reads would save the
//! fetches and the merges of the rest, at the price of a wait on a title
//! thread where it does read. How often that is, nothing said.
//!
//! `VICTORY_ONE_POOL_READS=1` (diagnostics builds only; off otherwise) looks
//! at up to [`MOST`] pages of 4 KiB that pieces are landed in, the first ones
//! met. After a landing such a page is taken out of the process's working set
//! (`VirtualUnlock` of a page that is not locked does that and changes
//! nothing of its bytes); before the next landing in it Windows is asked
//! whether it is back in. It is back if anything touched it in between: the
//! title reading or writing it, or a read of ours (a refresh takes a page the
//! title wrote; that is a title write). So a page that is back MAY have been
//! read by the title, and a page that is not was certainly not: the line
//! gives both, and the second is the one landing by need can rely on.
//!
//! What it costs: a soft page fault at the next touch of each such page, and
//! two calls into Windows per landing in one. Changes nothing the title sees.

use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Pages looked at, at most.
const MOST: usize = 256;
const KERNEL_PAGE: usize = 4096;

/// `VICTORY_ONE_POOL_READS=1` (diagnostics builds): the count is taken.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cfg!(feature = "diagnostics") && std::env::var_os("VICTORY_ONE_POOL_READS").is_some_and(|v| v == "1"))
}

/// The pages looked at (their addresses), each taken out of the working set
/// after its last landing.
static PAGES: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Since the last line: landings in a page looked at that found it touched
/// since the landing before, and that found it untouched.
static FOUND: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The first 4 KiB page that lies whole in `[address, address + len)`.
fn page_of(address: usize, len: usize) -> Option<usize> {
    let page = address.checked_next_multiple_of(KERNEL_PAGE)?;
    (page.checked_add(KERNEL_PAGE)? <= address.saturating_add(len)).then_some(page)
}

/// Whether the page at `page` is in the process's working set.
pub(super) fn present(page: usize) -> Option<bool> {
    use windows_sys::Win32::System::ProcessStatus::K32QueryWorkingSetEx;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut asked = [[page, 0usize]];
    // SAFETY: our own process; one entry of two words, as the call fills it.
    let ok = unsafe { K32QueryWorkingSetEx(GetCurrentProcess(), asked.as_mut_ptr().cast(), 16) } != 0;
    // (Bit 0 of the answer: the page is in the process's memory.)
    ok.then_some(asked[0][1] & 1 != 0)
}

/// A piece is about to be landed in title memory `[address, address + len)`.
pub(crate) fn before(address: usize, len: usize) {
    if !on() {
        return;
    }
    let Some(page) = page_of(address, len) else {
        return;
    };
    if !PAGES.lock().unwrap_or_else(|e| e.into_inner()).contains(&page) {
        return;
    }
    if let Some(touched) = present(page) {
        FOUND[usize::from(!touched)].fetch_add(1, Relaxed);
    }
}

/// The piece was landed: its page is looked at from here on, if there is
/// room for one more, and is taken out of the working set.
pub(crate) fn after(address: usize, len: usize) {
    if !on() {
        return;
    }
    let Some(page) = page_of(address, len) else {
        return;
    };
    {
        let mut pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
        if !pages.contains(&page) {
            if pages.len() >= MOST {
                return;
            }
            pages.push(page);
        }
    }
    // SAFETY: a page of title memory the landing just wrote; the call takes a
    // page that is not locked out of the working set and fails otherwise,
    // and changes nothing of what the page holds.
    unsafe { windows_sys::Win32::System::Memory::VirtualUnlock(page as *const std::ffi::c_void, KERNEL_PAGE) };
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    let [touched, untouched] = [0, 1].map(|i| FOUND[i].swap(0, Relaxed));
    let pages = PAGES.lock().unwrap_or_else(|e| e.into_inner()).len();
    if touched + untouched == 0 {
        return;
    }
    tracing::info!(
        "what shaders wrote and was landed, looked at again (VICTORY_ONE_POOL_READS=1, {pages} pages of 4 KiB): of {:.1} landings a frame \
         in those pages, {:.1} found the page touched by the CPU since the landing before (the title may have read it), {:.1} found it \
         untouched (it did not): {:.0} % need not have been landed",
        (touched + untouched) as f64 / frames,
        touched as f64 / frames,
        untouched as f64 / frames,
        untouched as f64 * 100.0 / (touched + untouched) as f64
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A piece's page is the first whole 4 KiB page in it, if it holds one.
    #[test]
    fn the_page_looked_at_lies_whole_in_the_piece() {
        assert_eq!(page_of(0x10000, 0x10000), Some(0x10000));
        assert_eq!(page_of(0x10010, 0x10000), Some(0x11000));
        assert_eq!(page_of(0x10010, 0x1000), None);
        assert_eq!(page_of(0x10000, 0xfff), None);
        assert_eq!(page_of(usize::MAX - 8, 4), None);
    }
}
