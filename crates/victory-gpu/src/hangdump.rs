//! Hang dump: the stacks of every thread of the process, written to a file
//! of its own when the hang probe (`queue/behind.rs` `hang_probe`) finds no
//! frame presented for a while. The title's watchdog ends the process about
//! 30 s into such a hang ("Unsignaled CrossQueueBarrier", 2026-11-29), and a
//! hang probe line showed our submitting thread inside a submission with the
//! card idle: what each thread waits for says which lock it is.
//!
//! Each thread is suspended alone, its stack walked into memory set aside
//! before (no allocation while one is suspended: it may hold the heap's
//! lock), and resumed at once; names are looked up after all of them run
//! again. Our own frames are named from the program's symbols beside it;
//! the title's and the system's by module and offset.
//!
//! shortcut: `RtlLookupFunctionEntry` takes the loader's function table lock
//! shared; a thread suspended while it loads a module holds it exclusively,
//! and this thread would then wait for it. Rare, and only in a hang.

use std::fmt::Write as _;

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind, UNW_FLAG_NHANDLER,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, GetThreadDescription, OpenThread, ResumeThread, SuspendThread,
    THREAD_GET_CONTEXT, THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
};

/// Frames kept of each stack.
const FRAMES: usize = 40;

/// The threads of this process but the caller's.
fn threads() -> Vec<u32> {
    let mut out = Vec::new();
    // SAFETY: plain queries on a snapshot we own and close.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return out;
        }
        let mut e: THREADENTRY32 = std::mem::zeroed();
        e.dwSize = size_of::<THREADENTRY32>() as u32;
        let (me, pid) = (GetCurrentThreadId(), GetCurrentProcessId());
        let mut ok = Thread32First(snap, &mut e) != 0;
        while ok {
            if e.th32OwnerProcessID == pid && e.th32ThreadID != me {
                out.push(e.th32ThreadID);
            }
            ok = Thread32Next(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// Walks the stack of thread `tid` into `frames`; how many it found.
///
/// # Safety
/// Suspends and resumes the thread; nothing here allocates while it is
/// suspended (`context` is the caller's).
unsafe fn walk(tid: u32, context: &mut CONTEXT, frames: &mut [usize; FRAMES]) -> usize {
    // SAFETY: the caller's; plain calls on a handle we own and close.
    unsafe {
        let handle = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION, 0, tid);
        if handle.is_null() {
            return 0;
        }
        if SuspendThread(handle) == u32::MAX {
            CloseHandle(handle);
            return 0;
        }
        *context = std::mem::zeroed();
        context.ContextFlags = CONTEXT_FULL_AMD64;
        let mut n = 0;
        if GetThreadContext(handle, context) != 0 {
            while n < FRAMES {
                let rip = context.Rip;
                if rip == 0 {
                    break;
                }
                frames[n] = rip as usize;
                n += 1;
                let mut base = 0u64;
                let entry = RtlLookupFunctionEntry(rip, &mut base, std::ptr::null_mut());
                if entry.is_null() {
                    // A leaf: the return address is at the top of the stack.
                    if context.Rsp == 0 || context.Rsp % 8 != 0 {
                        break;
                    }
                    context.Rip = (context.Rsp as *const u64).read_volatile();
                    context.Rsp += 8;
                } else {
                    let mut handler = std::ptr::null_mut();
                    let mut establisher = 0u64;
                    RtlVirtualUnwind(
                        UNW_FLAG_NHANDLER,
                        base,
                        rip,
                        entry,
                        context,
                        &mut handler,
                        &mut establisher,
                        std::ptr::null_mut(),
                    );
                }
                if context.Rip == rip && n > 1 {
                    break;
                }
            }
        }
        ResumeThread(handle);
        CloseHandle(handle);
        n
    }
}

/// A thread's description (its name), if it has one.
fn name_of(tid: u32) -> String {
    // SAFETY: a handle we own and close; the description is the system's to
    // free with `LocalFree`, which we leave (a few bytes, once per hang).
    unsafe {
        let handle = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, tid);
        if handle.is_null() {
            return String::new();
        }
        let mut text = std::ptr::null_mut();
        let hr = GetThreadDescription(handle, &mut text);
        CloseHandle(handle);
        if hr < 0 || text.is_null() {
            return String::new();
        }
        let mut len = 0;
        while *text.add(len) != 0 && len < 256 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(text, len))
    }
}

struct Symbols {
    from_address: unsafe extern "system" fn(*mut std::ffi::c_void, u64, *mut u64, *mut u8) -> i32,
    process: *mut std::ffi::c_void,
}

impl Symbols {
    /// As `timeline/report.rs`: dbghelp from the system folder, our symbols
    /// beside the program.
    fn load() -> Option<Symbols> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExA};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        type Initialize = unsafe extern "system" fn(*mut std::ffi::c_void, *const u16, i32) -> i32;
        type Options = unsafe extern "system" fn(u32) -> u32;
        // SAFETY: the system's own library and functions, by their names and
        // signatures.
        unsafe {
            let module = LoadLibraryExA(c"dbghelp.dll".as_ptr().cast(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if module.is_null() {
                return None;
            }
            let options: Options = std::mem::transmute(GetProcAddress(module, c"SymSetOptions".as_ptr().cast())?);
            let initialize: Initialize = std::mem::transmute(GetProcAddress(module, c"SymInitializeW".as_ptr().cast())?);
            let from_address = std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(*mut std::ffi::c_void, u64, *mut u64, *mut u8) -> i32,
            >(GetProcAddress(module, c"SymFromAddr".as_ptr().cast())?);
            let process = GetCurrentProcess();
            options(0x2 | 0x4 | 0x200);
            let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf())).unwrap_or_default();
            let beside: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(beside.as_os_str()).chain([0]).collect();
            initialize(process, beside.as_ptr(), 1);
            Some(Symbols { from_address, process })
        }
    }

    fn name(&self, address: usize, first: bool) -> Option<String> {
        const NAME: usize = 84;
        const ROOM: usize = 512;
        let mut info = [0u64; (NAME + ROOM) / 8 + 1];
        let at = info.as_mut_ptr().cast::<u8>();
        let mut off = 0u64;
        // A return address points past its call: look one byte back (not for
        // the frame the thread stands in).
        let look = if first { address } else { address - 1 };
        // SAFETY: a buffer of the structure's size and the name's.
        unsafe {
            at.cast::<u32>().write(88);
            at.add(80).cast::<u32>().write(ROOM as u32);
            if (self.from_address)(self.process, look as u64, &mut off, at) == 0 {
                return None;
            }
            let name = std::ffi::CStr::from_ptr(at.add(NAME).cast());
            Some(format!("{}+{:#x}", name.to_string_lossy(), off))
        }
    }
}

/// The module `address` lies in, by file name, and the offset in it.
fn module_of(address: usize) -> String {
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
        GetModuleHandleExW,
    };
    let mut module = std::ptr::null_mut();
    let mut path = [0u16; 260];
    // SAFETY: an address, no name; plain queries.
    unsafe {
        if GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            address as *const u16,
            &mut module,
        ) == 0
        {
            return format!("{address:#x}");
        }
        let n = GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) as usize;
        let full = String::from_utf16_lossy(&path[..n]);
        let file = full.rsplit(['\\', '/']).next().unwrap_or(&full).to_owned();
        format!("{file}+{:#x}", address - module as usize)
    }
}

/// Writes every thread's stack to `%LOCALAPPDATA%\victory\logs\hang-<time>.txt`
/// (or the log folder `VICTORY_HOME` gives) and returns the path.
pub(crate) fn dump(why: &str) -> Option<std::path::PathBuf> {
    let ids = threads();
    // Room for every stack before any thread is suspended.
    let mut stacks: Vec<(u32, usize, [usize; FRAMES])> = Vec::with_capacity(ids.len());
    // SAFETY: zeroed plain data; it is aligned as its type asks.
    let mut context: Box<CONTEXT> = Box::new(unsafe { std::mem::zeroed() });
    for &tid in &ids {
        let mut frames = [0usize; FRAMES];
        // SAFETY: see `walk`: no allocation while the thread is suspended
        // (`stacks` has its room).
        let n = unsafe { walk(tid, &mut context, &mut frames) };
        stacks.push((tid, n, frames));
    }
    // Everything runs again; now names.
    let symbols = Symbols::load();
    let mut text = String::new();
    let _ = writeln!(text, "hang dump: {why}\n{} threads besides the probe's\n", stacks.len());
    for (tid, n, frames) in &stacks {
        let _ = writeln!(text, "thread {tid} \"{}\" ({n} frames)", name_of(*tid));
        for (i, &address) in frames[..*n].iter().enumerate() {
            let module = module_of(address);
            // Ours (victory.exe, a test program of a crate): named from its
            // symbols. Not the title's image (`victory-image-*.dll`).
            let ours = module.starts_with("victory") && !module.starts_with("victory-image");
            let named = if ours {
                symbols.as_ref().and_then(|s| s.name(address, i == 0))
            } else {
                None
            };
            match named {
                Some(name) => {
                    let _ = writeln!(text, "  #{i:<2} {name}  [{module}]");
                }
                None => {
                    let _ = writeln!(text, "  #{i:<2} {module}");
                }
            }
        }
        text.push('\n');
    }
    let dir = std::env::var_os("VICTORY_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|l| std::path::PathBuf::from(l).join("victory")))?
        .join("logs");
    let _ = std::fs::create_dir_all(&dir);
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let path = dir.join(format!("hang-{secs}-{}.txt", std::process::id()));
    std::fs::write(&path, text).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    /// By hand: a thread parked on a lock shows its wait in the dump
    /// (`cargo test -p victory-gpu hangdump -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn a_parked_thread_shows_its_wait() {
        let lock = std::sync::Arc::new(std::sync::Mutex::new(()));
        let held = lock.lock().unwrap();
        let other = lock.clone();
        let t = std::thread::Builder::new()
            .name("parked-on-a-lock".into())
            .spawn(move || drop(other.lock()))
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let path = super::dump("test").expect("written");
        let text = std::fs::read_to_string(&path).unwrap();
        drop(held);
        t.join().unwrap();
        let _ = std::fs::remove_file(&path);
        let parked = text.split("\n\n").find(|s| s.contains("parked-on-a-lock")).expect("the thread is in it");
        println!("{parked}");
        assert!(parked.lines().count() > 3, "a stack of several frames");
    }
}
