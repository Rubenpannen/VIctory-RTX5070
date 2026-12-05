//! Finding a flag of the title by difference: `DARNER_MEMDIFF=1` (a
//! debugging switch) lets F5 copy the title's writable sections as group A
//! and F11 as group B. After each copy, once both groups have one, the
//! bytes whose value is the same in every copy of A, the same in every copy
//! of B and not the same between the two are listed in `diff.txt`. The
//! copies (`a-<n>-<section>.bin`, `b-<n>-<section>.bin`) and the list go to
//! a folder made for the run under the one given (the data folder's
//! `memdiff\<seconds since 1970>`): the title's data, never the repository.
//!
//! Meant for a state the title shows and a test in its code reads: copies
//! taken in free roam where its pause menu offers Save (A) and in missions
//! where Save is greyed out (B) leave the bytes that tell the two apart, the
//! more copies of each (other places, other missions) the fewer. Only the
//! image's sections are copied, not the heap. The keys reach the title too.
//!
//! F5 and F11 because F7 and F8 flush textures here and F9 captures a frame.
//!
//! This fork's addition (from the old tree's `memdiff.rs` at the tag
//! `before-darner`, where the keys were F8 and F9).

use std::path::{Path, PathBuf};
use std::time::Duration;

use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F5, VK_F11};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const PAGE: usize = 0x1000;
/// Lines of runs written to `diff.txt` at most.
const MAX_LINES: usize = 50_000;

/// A writable section of the title's image.
#[derive(Debug, Clone)]
pub struct Region {
    pub name: String,
    /// Offset in the image, page-aligned.
    pub rva: usize,
    pub len: usize,
}

/// One copy of a region: its bytes, and for each page whether it could be
/// read (unreadable pages are zeros).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub bytes: Vec<u8>,
    pub readable: Vec<bool>,
}

impl Snapshot {
    fn byte(&self, at: usize) -> Option<u8> {
        self.readable[at / PAGE].then_some(self.bytes[at])
    }
}

/// Reads `DARNER_MEMDIFF` and, if it is 1, starts the thread that takes a
/// copy of `regions` of the image at `base` on each F5 (group A) and F11
/// (group B) while a window of this process has the focus, writing to a
/// new folder under `dir`.
pub fn memdiff_on_keys(base: usize, regions: Vec<Region>, dir: PathBuf) {
    // Debugging aid: DARNER_MEMDIFF=1 (diagnostics builds) copies the
    // title's writable sections on F5 (group A) and F11 (group B) and lists
    // the bytes that tell the groups apart (module comment).
    if std::env::var("DARNER_MEMDIFF").ok().as_deref() != Some("1") {
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let dir = dir.join(stamp.to_string());
    if let Err(e) = darner_core::ensure_outside_repo(&dir) {
        eprintln!("Darner: memdiff: not started, {e}");
        return;
    }
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!(
            "Darner: memdiff: not started, {} could not be made: {e}",
            dir.display()
        );
        return;
    }
    let total: usize = regions.iter().map(|r| r.len).sum();
    eprintln!(
        "Darner: memdiff: F5 copies the title's {} MB of sections as group A (Save offered), F11 as group B (Save greyed out); files in {}",
        total >> 20,
        dir.display()
    );
    let _ = std::thread::Builder::new()
        .name("memdiff".into())
        .spawn(move || {
            let mut groups: [Vec<Vec<Snapshot>>; 2] = [Vec::new(), Vec::new()];
            let mut was = [false; 2];
            loop {
                std::thread::sleep(Duration::from_millis(20));
                let mut process = 0;
                // SAFETY: plain queries; room for the answer.
                unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
                let ours = process == std::process::id();
                for (g, vk) in [VK_F5, VK_F11].into_iter().enumerate() {
                    // SAFETY: a plain query.
                    let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                    if down && !was[g] {
                        let copies: Vec<Snapshot> = regions
                            .iter()
                            // SAFETY: the regions are sections of the mapped
                            // image, which stays mapped while the title runs.
                            .map(|r| unsafe { copy_region(base + r.rva, r.len) })
                            .collect();
                        let label = ["a", "b"][g];
                        let n = groups[g].len() + 1;
                        for (r, c) in regions.iter().zip(&copies) {
                            let file = dir.join(format!(
                                "{label}-{n}-{}.bin",
                                r.name.trim_start_matches('.')
                            ));
                            if let Err(e) = std::fs::write(&file, &c.bytes) {
                                eprintln!("Darner: memdiff: {} not written: {e}", file.display());
                            }
                        }
                        groups[g].push(copies);
                        report(&dir, &regions, &groups, label, n);
                    }
                    was[g] = down;
                }
            }
        });
}

/// Writes `diff.txt` for the copies so far and says in the log what it holds.
fn report(dir: &Path, regions: &[Region], groups: &[Vec<Vec<Snapshot>>; 2], label: &str, n: usize) {
    let [a, b] = groups;
    if a.is_empty() || b.is_empty() {
        eprintln!(
            "Darner: memdiff: copy {label}-{n} taken ({} of A, {} of B); the list needs one of each",
            a.len(),
            b.len()
        );
        return;
    }
    let mut runs = Vec::new();
    for (i, r) in regions.iter().enumerate() {
        let a: Vec<&Snapshot> = a.iter().map(|c| &c[i]).collect();
        let b: Vec<&Snapshot> = b.iter().map(|c| &c[i]).collect();
        runs.extend(
            group_runs(&differences(&a, &b))
                .into_iter()
                .map(|run| (r.rva + run.at, run)),
        );
    }
    let bytes: usize = runs.iter().map(|(_, r)| r.a.len()).sum();
    let flags = runs.iter().filter(|(_, r)| r.looks_like_flag()).count();
    // Flag-like runs first, then the rest by address.
    runs.sort_by_key(|(rva, r)| (!r.looks_like_flag(), *rva));
    let mut text = format!(
        "# {} copies of A (Save offered), {} of B (Save greyed out): {bytes} bytes in {} runs tell them apart, {flags} of them flag-like (1 to 4 bytes of 0 and 1)\n# title+rva  length  A  B\n",
        a.len(),
        b.len(),
        runs.len()
    );
    for (rva, run) in runs.iter().take(MAX_LINES) {
        let hex = |v: &[u8]| {
            v.iter()
                .map(|x| format!("{x:02x}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let mark = if run.looks_like_flag() { "  flag" } else { "" };
        text += &format!(
            "{rva:#x}  {}  A: {}  B: {}{mark}\n",
            run.a.len(),
            hex(run.a.as_slice()),
            hex(run.b.as_slice())
        );
    }
    if runs.len() > MAX_LINES {
        text += &format!("# {} more runs left out\n", runs.len() - MAX_LINES);
    }
    let file = dir.join("diff.txt");
    match std::fs::write(&file, text) {
        Ok(()) => eprintln!(
            "Darner: memdiff: copy {label}-{n} taken ({} of A, {} of B): {bytes} bytes in {} runs tell them apart, {flags} flag-like; listed in {}",
            a.len(),
            b.len(),
            runs.len(),
            file.display()
        ),
        Err(e) => eprintln!("Darner: memdiff: {} not written: {e}", file.display()),
    }
}

/// Copies `[at, at + len)`, page by page as far as Windows says each is
/// readable (committed, neither guarded nor without access).
///
/// # Safety
/// The range lies in memory reserved by the process (the title's image).
unsafe fn copy_region(at: usize, len: usize) -> Snapshot {
    let mut bytes = vec![0u8; len];
    let mut readable = vec![false; len.div_ceil(PAGE)];
    let end = at + len;
    let mut here = at;
    while here < end {
        // SAFETY: zeroed is a valid MEMORY_BASIC_INFORMATION.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a plain query with room for the answer.
        let got = unsafe {
            VirtualQuery(
                here as *const _,
                &mut info,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if got == 0 {
            break;
        }
        let next = (info.BaseAddress as usize + info.RegionSize)
            .min(end)
            .max(here + 1);
        let ok = info.State == MEM_COMMIT
            && info.Protect != 0
            && info.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0;
        if ok {
            let from = here - at;
            for (i, byte) in bytes[from..next - at].iter_mut().enumerate() {
                // SAFETY: committed and readable (asked just now); the title
                // writes it meanwhile, hence volatile.
                *byte = unsafe { ((here + i) as *const u8).read_volatile() };
            }
            readable[from / PAGE..(next - at).div_ceil(PAGE)].fill(true);
        }
        here = next;
    }
    Snapshot { bytes, readable }
}

/// The bytes that tell group `a` from group `b` (copies of one region):
/// `(offset, value in A, value in B)` for each byte that has one value in
/// every copy of A, another in every copy of B, and was readable in all.
pub fn differences(a: &[&Snapshot], b: &[&Snapshot]) -> Vec<(usize, u8, u8)> {
    let (Some(first_a), Some(first_b)) = (a.first(), b.first()) else {
        return Vec::new();
    };
    let len = first_a.bytes.len();
    let same = |group: &[&Snapshot], at: usize| -> Option<u8> {
        let v = group[0].byte(at)?;
        group[1..]
            .iter()
            .all(|c| c.byte(at) == Some(v))
            .then_some(v)
    };
    (0..len)
        .filter(|&at| first_a.bytes[at] != first_b.bytes[at])
        .filter_map(|at| {
            let (x, y) = (same(a, at)?, same(b, at)?);
            (x != y).then_some((at, x, y))
        })
        .collect()
}

/// Neighbouring differing bytes, taken together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// Offset of the first byte in its region.
    pub at: usize,
    pub a: Vec<u8>,
    pub b: Vec<u8>,
}

impl Run {
    /// One to four bytes of 0 and 1 in both groups: a bool, or a few.
    pub fn looks_like_flag(&self) -> bool {
        self.a.len() <= 4 && self.a.iter().chain(&self.b).all(|&v| v <= 1)
    }
}

/// `differences` gathered into runs of consecutive offsets.
pub fn group_runs(diffs: &[(usize, u8, u8)]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for &(at, x, y) in diffs {
        match runs.last_mut() {
            Some(run) if run.at + run.a.len() == at => {
                run.a.push(x);
                run.b.push(y);
            }
            _ => runs.push(Run {
                at,
                a: vec![x],
                b: vec![y],
            }),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(bytes: &[u8]) -> Snapshot {
        Snapshot {
            bytes: bytes.to_vec(),
            readable: vec![true; bytes.len().div_ceil(PAGE)],
        }
    }

    #[test]
    fn only_bytes_steady_in_each_group_and_unlike_between_them() {
        // 0: a flag, 0 in A and 1 in B; 1: noise, changes within A;
        // 2: the same everywhere; 3..5: a counter, 2 bytes, steady per group.
        let a1 = snapshot(&[0, 7, 5, 0x10, 0x20]);
        let a2 = snapshot(&[0, 8, 5, 0x10, 0x20]);
        let b1 = snapshot(&[1, 9, 5, 0x11, 0x21]);
        let b2 = snapshot(&[1, 9, 5, 0x11, 0x21]);
        let d = differences(&[&a1, &a2], &[&b1, &b2]);
        assert_eq!(d, vec![(0, 0, 1), (3, 0x10, 0x11), (4, 0x20, 0x21)]);
        let runs = group_runs(&d);
        assert_eq!(runs.len(), 2);
        assert!(runs[0].looks_like_flag());
        assert_eq!(
            runs[1],
            Run {
                at: 3,
                a: vec![0x10, 0x20],
                b: vec![0x11, 0x21]
            }
        );
        assert!(!runs[1].looks_like_flag());
    }

    #[test]
    fn unreadable_pages_are_left_out() {
        let mut a = snapshot(&[0u8; PAGE * 2]);
        let b = snapshot(&[1u8; PAGE * 2]);
        a.readable[1] = false;
        let d = differences(&[&a], &[&b]);
        assert_eq!(d.len(), PAGE);
        assert!(d.iter().all(|&(at, _, _)| at < PAGE));
    }

    #[test]
    fn a_copy_of_our_own_memory_is_whole() {
        let mine: Vec<u8> = (0..PAGE * 3).map(|i| (i % 251) as u8).collect();
        // SAFETY: our own vector, alive throughout.
        let c = unsafe { copy_region(mine.as_ptr() as usize, mine.len()) };
        assert_eq!(c.bytes, mine);
        assert!(c.readable.iter().all(|&r| r));
    }
}
