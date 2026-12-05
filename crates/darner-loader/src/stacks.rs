//! Where every thread is: `DARNER_STACKS=<seconds>[,<seconds>...]` prints
//! each thread's unwound stack as `module+rva` that many seconds after
//! [`dump_stacks_on_schedule`], to find what a title waits on;
//! `DARNER_STALL_STACKS=<ms>[,<dumps>]` prints them when no frame has been
//! presented for that long ([`dump_stacks_on_stall`]).

use std::collections::HashMap;
use std::ffi::c_void;
use std::time::Duration;

use windows_sys::Wdk::System::Threading::{
    NtQueryInformationThread, ThreadBasicInformation, ThreadQuerySetWin32StartAddress,
};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, ReadProcessMemory,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetThreadDescription, OpenThread, ResumeThread,
    SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};

use crate::crash::{MAX_FRAMES, locate, unwind_copy};
use crate::profile::cpu;

/// The most of a stack copied for a walk ([rames_of]), and the zeros after.
const COPY_BYTES: usize = 512 << 10;
const COPY_SLACK: usize = 64 << 10;

thread_local! {
    /// A walking thread's copy of the stack it walks, made before any suspend.
    static COPY: std::cell::RefCell<Vec<u8>> = std::cell::RefCell::new(vec![0; COPY_BYTES + COPY_SLACK]);
}

/// Reads `DARNER_STACKS` and, if set, starts a thread that prints every
/// thread's stack at each listed time (seconds from now).
pub fn dump_stacks_on_schedule() {
    let Ok(list) = std::env::var("DARNER_STACKS") else {
        return;
    };
    let times = schedule(&list);
    let start = std::time::Instant::now();
    std::thread::spawn(move || {
        for at in times {
            std::thread::sleep(at.saturating_sub(start.elapsed()));
            dump_stacks();
        }
    });
}

/// Dumps a stall gets at most: at `<ms>`, `2 * <ms>` and `3 * <ms>`.
const PER_STALL: u32 = 3;
/// The window each thread's processor time is measured over before a dump.
const RAN_WINDOW: Duration = Duration::from_millis(200);

/// Reads `DARNER_STALL_STACKS=<ms>[,<dumps>]` (unset or empty: 1000 ms;
/// `0`: off) and starts a thread
/// that prints every thread's stack once no frame has been presented for
/// `<ms>` milliseconds, and again each further `<ms>` the stall lasts (at
/// most [`PER_STALL`] times a stall and `<dumps>` times a run, 12 if not
/// given). Before each dump it measures what every thread ran in the next
/// 200 ms, and prints the busiest first: a thread that spins shows near
/// 200 ms, one that waits near 0, with its stack saying on what. `since`
/// says how many milliseconds ago the last frame was presented (`None`
/// before the first: the wait for the first frame is not a stall).
///
/// Debugging aid, for the long stalls in play whose cause the logs do not show: on by
/// default in diagnostics builds, so a run that did not ask for it has the dumps of its
/// stalls too. `darner_gpu`'s stall report (`DARNER_STALL_REPORT`) says which threads were
/// busy, once, after 15 s; this says where each thread stood, from the first second.
///
/// This fork's addition (from the old tree's `stacks.rs` at the tag `before-darner`).
pub fn dump_stacks_on_stall(since: fn() -> Option<u64>) {
    let text = std::env::var("DARNER_STALL_STACKS").unwrap_or_default();
    let Some((after, most)) = stall_asked(&text) else {
        eprintln!("Darner: DARNER_STALL_STACKS={text} is not <ms>[,<dumps>]");
        return;
    };
    if after == 0 || most == 0 {
        return;
    }
    std::thread::spawn(move || {
        let (mut left, mut this_stall, mut next) = (most, 0u32, after);
        while left > 0 {
            std::thread::sleep(Duration::from_millis(50));
            let Some(ms) = since() else {
                continue;
            };
            if ms < after {
                (this_stall, next) = (0, after);
                continue;
            }
            if ms < next || this_stall >= PER_STALL {
                continue;
            }
            this_stall += 1;
            left -= 1;
            next = ms + after;
            let ran = ran_in(RAN_WINDOW);
            let mut ids = other_threads();
            ids.sort_by_key(|id| std::cmp::Reverse(ran.get(id).copied().unwrap_or(0)));
            eprintln!(
                "Darner: no frame presented for {ms} ms (stall dump {this_stall} of this \
                 stall, {left} left); stacks of {} threads, busiest first by what each ran in \
                 the {} ms before this dump",
                ids.len(),
                RAN_WINDOW.as_millis()
            );
            print_stacks(ids, Some((&ran, RAN_WINDOW.as_millis() as u64)));
        }
    });
}

/// `<ms>[,<dumps>]` of `DARNER_STALL_STACKS`: 1000 ms if empty, 0 (off) as
/// it is, else at least 100 ms; 12 dumps if not given.
fn stall_asked(text: &str) -> Option<(u64, u32)> {
    if text.trim().is_empty() {
        return Some((1000, 12));
    }
    let mut parts = text.split(',').map(str::trim);
    let after = match parts.next()?.parse::<u64>().ok()? {
        0 => 0,
        ms => ms.max(100),
    };
    let most = match parts.next() {
        Some(n) => n.parse().ok()?,
        None => 12,
    };
    Some((after, most))
}

/// Each other thread's processor time (100 ns) in the next `window`.
fn ran_in(window: Duration) -> HashMap<u32, u64> {
    let open: Vec<(u32, HANDLE)> = other_threads()
        .into_iter()
        .filter_map(|id| {
            // SAFETY: opens a thread of our own process to query its times.
            let thread = unsafe { OpenThread(THREAD_QUERY_INFORMATION, 0, id) };
            (!thread.is_null()).then_some((id, thread))
        })
        .collect();
    let first: Vec<u64> = open.iter().map(|&(_, t)| cpu(t)).collect();
    std::thread::sleep(window);
    let ran = open
        .iter()
        .zip(first)
        .map(|(&(id, t), first)| (id, cpu(t).saturating_sub(first)))
        .collect();
    for (_, thread) in open {
        // SAFETY: opened above.
        unsafe { CloseHandle(thread) };
    }
    ran
}

/// The times in a `DARNER_STACKS` list (seconds, comma-separated), in
/// order. Negative times are now; times no `Duration` holds (`inf`, `NaN`,
/// `1e20`) are left out instead of panicking the dump thread.
fn schedule(list: &str) -> Vec<std::time::Duration> {
    let mut times: Vec<_> = list
        .split(',')
        .filter_map(|t| t.trim().parse::<f64>().ok())
        .filter(|t| !t.is_nan())
        .filter_map(|t| std::time::Duration::try_from_secs_f64(t.max(0.0)).ok())
        .collect();
    times.sort();
    times
}

/// `THREAD_BASIC_INFORMATION` (ntddk).
#[repr(C)]
struct BasicInfo {
    exit_status: i32,
    teb: *const usize,
    client_id: [usize; 2],
    affinity: usize,
    priority: i32,
    base_priority: i32,
}

/// `GetThreadContext` wants a 16-byte aligned context.
#[repr(C, align(16))]
struct Aligned(CONTEXT);

/// The ids of this process's threads but the caller's.
pub(crate) fn other_threads() -> Vec<u32> {
    // SAFETY: plain queries and a snapshot of this process's threads.
    let (me, process, snapshot) = unsafe {
        (
            GetCurrentThreadId(),
            GetCurrentProcessId(),
            CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0),
        )
    };
    if snapshot == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    let mut ids = Vec::new();
    // SAFETY: zeroed is a valid THREADENTRY32; its size is set before use.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    // SAFETY: `snapshot` is open; `entry` is sized.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == process && entry.th32ThreadID != me {
            ids.push(entry.th32ThreadID);
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: we opened it.
    unsafe { CloseHandle(snapshot) };
    ids
}

/// Prints every other thread's stack to stderr. Each thread is suspended
/// only while its context is read and unwound into a buffer allocated
/// beforehand (it may hold the heap lock).
pub fn dump_stacks() {
    let ids = other_threads();
    eprintln!("Darner: stacks of {} threads", ids.len());
    print_stacks(ids, None);
}

/// Prints the stacks of `ids`, in that order; with `ran` (each thread's
/// processor time in a window, 100 ns, and the window's length in ms), each
/// thread's line says what it ran in it.
fn print_stacks(ids: Vec<u32>, ran: Option<(&HashMap<u32, u64>, u64)>) {
    for id in ids {
        // SAFETY: opens a thread of our own process.
        let thread = unsafe {
            OpenThread(
                THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
                0,
                id,
            )
        };
        if thread.is_null() {
            continue;
        }
        let (frames, (priority, base, affinity)) = frames_of(thread);
        let busy = ran
            .map(|(ran, window)| {
                let ms = ran.get(&id).copied().unwrap_or(0) as f64 / 10_000.0;
                format!(" ran {ms:.1} ms of {window}")
            })
            .unwrap_or_default();
        eprintln!(
            "  thread {id} \"{}\" start {} priority {priority} (base {base}) affinity {affinity:#x}{busy}",
            name_of(thread),
            locate(start_of(thread))
        );
        for (i, pc) in frames.into_iter().enumerate() {
            eprintln!("    #{i:<2} {}", locate(pc as usize));
        }
        // SAFETY: we opened it.
        unsafe { CloseHandle(thread) };
    }
}

/// The thread's frames and its current and base scheduling priority (0-31).
pub(crate) fn frames_of(thread: HANDLE) -> (Vec<u64>, (i32, i32, usize)) {
    let mut frames = Vec::with_capacity(MAX_FRAMES);
    // The copy's buffer is made now, before the suspend below (a suspended
    // thread may hold the heap's lock).
    COPY.with(|_| ());
    let mut info: BasicInfo = BasicInfo {
        exit_status: 0,
        teb: std::ptr::null(),
        client_id: [0; 2],
        affinity: 0,
        priority: 0,
        base_priority: 0,
    };
    // Suspended first: a running thread may exit and free its TEB between
    // the query and the read below.
    // SAFETY: a thread of this process that is not this one.
    if unsafe { SuspendThread(thread) } == u32::MAX {
        return (frames, (0, 0, 0));
    }
    // SAFETY: writes `info`, whose layout and size are the system's.
    let status = unsafe {
        NtQueryInformationThread(
            thread,
            ThreadBasicInformation,
            (&raw mut info).cast(),
            size_of::<BasicInfo>() as u32,
            std::ptr::null_mut(),
        )
    };
    if status != 0 || info.teb.is_null() {
        // SAFETY: suspended above.
        unsafe { ResumeThread(thread) };
        return (frames, (0, 0, 0));
    }
    // SAFETY: the TEB of a suspended thread of this process: its NT_TIB
    // holds the stack base at +8 and the stack limit at +0x10.
    let (high, low) = unsafe { (info.teb.add(1).read(), info.teb.add(2).read()) };
    // SAFETY: zeroed is a valid CONTEXT.
    let mut context = Aligned(unsafe { std::mem::zeroed() });
    context.0.ContextFlags = CONTEXT_FULL_AMD64;
    // (Local addition, port-3090.) The stack is copied while the thread is
    // suspended and unwound after the resume, in the copy (unwind_copy):
    // unwinding the live stack read pages the thread had not committed and
    // faulted. The read goes through the kernel, which fails where memory is
    // missing instead of faulting; the buffer was made before the suspend.
    let _ = (low, high);
    let copied = COPY.with(|copy| {
        let mut copy = copy.borrow_mut();
        let mut got = None;
        // SAFETY: reads and resumes the thread suspended above; nothing until
        // the resume allocates or takes a lock the thread could hold.
        unsafe {
            if GetThreadContext(thread, &mut context.0) != 0 {
                let rsp = context.0.Rsp as usize;
                let want = high.saturating_sub(rsp).min(COPY_BYTES);
                let mut read = 0usize;
                let ok = rsp >= low
                    && want > 0
                    && ReadProcessMemory(GetCurrentProcess(), rsp as *const c_void, copy.as_mut_ptr().cast(), want, &mut read) != 0;
                got = Some(if ok { want } else { read });
            }
            ResumeThread(thread);
        }
        if let Some(len) = got {
            copy[len..].fill(0);
            unwind_copy(context.0, &copy, len, &mut frames, MAX_FRAMES);
        }
        got.is_some()
    });
    let _ = copied;
    (frames, (info.priority, info.base_priority, info.affinity))
}

pub(crate) fn start_of(thread: HANDLE) -> usize {
    let mut start = 0usize;
    // SAFETY: writes one pointer-sized start address.
    unsafe {
        NtQueryInformationThread(
            thread,
            ThreadQuerySetWin32StartAddress,
            (&raw mut start).cast(),
            size_of::<usize>() as u32,
            std::ptr::null_mut(),
        )
    };
    start
}

pub(crate) fn name_of(thread: HANDLE) -> String {
    let mut name = std::ptr::null_mut();
    // SAFETY: the system allocates the string; we free it with LocalFree.
    unsafe {
        if GetThreadDescription(thread, &mut name) < 0 || name.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|&i| *name.add(i) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(name, len));
        LocalFree(name.cast::<c_void>());
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_threads_stack_unwinds_to_its_start() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        let parked = std::thread::spawn(move || {
            // SAFETY: plain query.
            tx.send(unsafe { GetCurrentThreadId() }).unwrap();
            stop_rx.recv().ok();
        });
        let id = rx.recv().unwrap();
        // SAFETY: a thread of this process.
        let thread = unsafe {
            OpenThread(
                THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
                0,
                id,
            )
        };
        assert!(!thread.is_null());
        let (frames, _) = frames_of(thread);
        // Waiting in the kernel, several frames down from the thread start.
        assert!(frames.len() >= 3, "{frames:?}");
        assert!(start_of(thread) != 0);
        // SAFETY: opened above.
        unsafe { CloseHandle(thread) };
        dump_stacks();
        stop_tx.send(()).unwrap();
        parked.join().unwrap();
    }

    /// Times no `Duration` holds are left out instead of panicking the dump
    /// thread (`from_secs_f64` panicked on `inf`); the rest come in order.
    #[test]
    fn schedules_skip_times_out_of_range() {
        let secs = |list| {
            schedule(list)
                .iter()
                .map(|d| d.as_secs_f64())
                .collect::<Vec<_>>()
        };
        assert_eq!(secs("30, 5,x,-2,inf,NaN,1e20"), [0.0, 5.0, 30.0]);
        assert!(schedule("").is_empty());
    }

    /// `<ms>[,<dumps>]`: 12 dumps if not given, at least 100 ms, nothing for
    /// text that is not numbers; unset or empty is 1000 ms, 0 is off.
    #[test]
    fn stall_switch_reads_its_time_and_dumps() {
        assert_eq!(stall_asked(""), Some((1000, 12)));
        assert_eq!(stall_asked("0"), Some((0, 12)));
        assert_eq!(stall_asked("1000"), Some((1000, 12)));
        assert_eq!(stall_asked(" 1500 , 4"), Some((1500, 4)));
        assert_eq!(stall_asked("10"), Some((100, 12)));
        assert_eq!(stall_asked("x"), None);
        assert_eq!(stall_asked("1000,x"), None);
    }

    /// A thread that spins shows processor time in the window, one that
    /// waits shows (nearly) none.
    #[test]
    fn ran_in_tells_spinning_from_waiting() {
        use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
        static STOP: AtomicBool = AtomicBool::new(false);
        let (tx, rx) = std::sync::mpsc::channel();
        let spin = std::thread::spawn(move || {
            // SAFETY: plain query.
            tx.send(unsafe { GetCurrentThreadId() }).unwrap();
            while !STOP.load(Relaxed) {
                std::hint::spin_loop();
            }
        });
        let id = rx.recv().unwrap();
        let ran = ran_in(Duration::from_millis(100));
        STOP.store(true, Relaxed);
        spin.join().unwrap();
        // 100 ms of 100 ns units; a loaded machine may give it less.
        assert!(ran.get(&id).copied().unwrap_or(0) > 200_000, "{ran:?}");
    }
}
