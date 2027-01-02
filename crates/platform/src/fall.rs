// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! When Windows ends the program, where was it? A panic says so itself. A heap that is broken or a bad address leaves nothing but a code,
//! which says nothing about whose fault it was.
//!
//! So the file of a crash gets the places the thread was in: the name of a part of Windows, or of the program, and how far in. Nothing
//! else, and no other name: a file from anywhere else is `other`. What is in the memory is never written down.
//!
//! By then nothing can be relied on. Another thread may hold the lock of the heap or of the loader and never let go. So everything that
//! needs memory is ready from the start, and what is left are calls that go straight to the system.
#[cfg(target_arch = "x86_64")]
pub use self::x64::prepare;
#[cfg(not(target_arch = "x86_64"))]
pub fn prepare(_: &std::path::Path, _: &str) {}

#[cfg(target_arch = "x86_64")]
mod x64 {
    use std::ffi::c_void;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    use std::sync::OnceLock;
    use windows::Win32::Foundation::*;
    use windows::Win32::System::Diagnostics::Debug::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Memory::*;

    /// `UNICODE_STRING`, `OBJECT_ATTRIBUTES` and `IO_STATUS_BLOCK`.
    #[repr(C)]
    struct Name {
        bytes: u16,
        room: u16,
        text: *const u16,
    }
    #[repr(C)]
    struct Object {
        size: u32,
        root: *const c_void,
        name: *const Name,
        how: u32,
        security: [*const c_void; 2],
    }
    #[repr(C)]
    struct Said {
        status: isize,
        about: usize,
    }
    windows_core::link!("ntdll.dll" "system" fn NtCreateFile(to: *mut HANDLE, access: u32, what: *const Object, said: *mut Said, size: *const i64, looks: u32, share: u32, make: u32, how: u32, ea: *const c_void, ea_len: u32) -> i32);
    windows_core::link!("ntdll.dll" "system" fn NtWriteFile(to: HANDLE, event: HANDLE, call: *const c_void, with: *const c_void, said: *mut Said, from: *const u8, len: u32, at: *const i64, key: *const u32) -> i32);
    windows_core::link!("ntdll.dll" "system" fn NtClose(h: HANDLE) -> i32);
    windows_core::link!("ntdll.dll" "system" fn NtQueryVirtualMemory(process: HANDLE, at: *const c_void, what: u32, to: *mut c_void, room: usize, len: *mut usize) -> i32);
    windows_core::link!("ntdll.dll" "system" fn RtlLookupFunctionEntry(at: u64, base: *mut u64, past: *mut c_void) -> *mut c_void);
    windows_core::link!("ntdll.dll" "system" fn RtlVirtualUnwind(kind: u32, base: u64, at: u64, entry: *mut c_void, c: *mut CONTEXT, data: *mut *mut c_void, frame: *mut u64, more: *mut c_void) -> *mut c_void);

    /// This process.
    const SELF: HANDLE = HANDLE(-1isize as *mut c_void);
    /// As many places. In front of a broken heap there are ten or so of Windows itself.
    const DEEP: usize = 40;

    struct Ready {
        /// Where the file is, as the system calls it.
        file: Vec<u16>,
        head: Vec<u8>,
        /// `\Windows\`, small.
        windows: String,
        own: usize,
    }
    static READY: OnceLock<Ready> = OnceLock::new();
    static DONE: AtomicBool = AtomicBool::new(false);

    /// From now on `file` says where the program was when Windows ended it. `head` is its first line.
    pub fn prepare(file: &Path, head: &str) {
        let Some(folder) = file.parent().and_then(|p| std::path::absolute(p).ok()).zip(file.file_name()).map(|(p, f)| p.join(f)) else { return };
        let folder = folder.to_string_lossy();
        // `\\server\share` has another name there, and so does what is written like that already.
        let file = match folder.strip_prefix(r"\\") {
            Some(rest) if rest.starts_with(['?', '.']) => return,
            Some(rest) => format!(r"\??\UNC\{rest}"),
            None => format!(r"\??\{folder}"),
        };
        let windows = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
        let windows = format!("{}\\", windows.get(2..).unwrap_or(r"\Windows").to_lowercase());
        let own = unsafe { GetModuleHandleW(None) }.map_or(0, |m| m.0 as usize);
        let ready = Ready { file: file.encode_utf16().collect(), head: format!("{head}\n{}\n", smooth_core::report::STOPPED).into_bytes(), windows, own };
        if READY.set(ready).is_ok() {
            unsafe {
                // A broken heap never comes as far as to the last one asked. Others do, unless somebody gets over them.
                AddVectoredExceptionHandler(1, Some(broken));
                let _ = BEFORE.set(SetUnhandledExceptionFilter(Some(last)));
            }
        }
    }
    static BEFORE: OnceLock<LPTOP_LEVEL_EXCEPTION_FILTER> = OnceLock::new();

    unsafe extern "system" fn broken(e: *mut EXCEPTION_POINTERS) -> i32 {
        unsafe {
            if (*(*e).ExceptionRecord).ExceptionCode == STATUS_HEAP_CORRUPTION {
                note(&*(*e).ContextRecord);
            }
        }
        // It ends all the same, and as it would have.
        EXCEPTION_CONTINUE_SEARCH
    }
    unsafe extern "system" fn last(e: *const EXCEPTION_POINTERS) -> i32 {
        unsafe {
            // With a stack that is full there is no room for any of this.
            if (*(*e).ExceptionRecord).ExceptionCode != STATUS_STACK_OVERFLOW {
                note(&*(*e).ContextRecord);
            }
            BEFORE.get().copied().flatten().map_or(EXCEPTION_CONTINUE_SEARCH, |f| f(e))
        }
    }

    /// Text without any memory of its own.
    struct Text {
        b: [u8; 4096],
        n: usize,
    }
    impl Text {
        fn put(&mut self, s: &[u8]) {
            if let Some(to) = self.b.get_mut(self.n..self.n + s.len()) {
                to.copy_from_slice(s);
                self.n += s.len();
            }
        }
        fn hex(&mut self, v: usize) {
            let digits = (usize::BITS - v.leading_zeros()).div_ceil(4).max(1);
            (0..digits).rev().for_each(|i| self.put(&[b"0123456789abcdef"[v >> (4 * i) & 15]]));
        }
    }

    unsafe fn note(at: &CONTEXT) {
        let Some(ready) = READY.get() else { return };
        if DONE.swap(true, SeqCst) {
            return;
        }
        unsafe {
            let mut t = Text { b: [0; 4096], n: 0 };
            t.put(&ready.head);
            let mut c = *at;
            for n in 0..DEEP {
                if c.Rip == 0 {
                    break;
                }
                t.put(&[b' ', b' ', b'0' + (n / 10) as u8, b'0' + (n % 10) as u8, b':', b' ']);
                place(&mut t, c.Rip as usize, ready);
                t.put(b"\n");
                let (mut base, was) = (0, c.Rsp);
                let entry = RtlLookupFunctionEntry(c.Rip, &mut base, std::ptr::null_mut());
                if entry.is_null() {
                    // It calls nobody, so where it goes back to lies on top.
                    let Some(back) = word(c.Rsp) else { break };
                    (c.Rip, c.Rsp) = (back, c.Rsp + 8);
                } else {
                    let (mut data, mut frame) = (std::ptr::null_mut(), 0);
                    RtlVirtualUnwind(0, base, c.Rip, entry, &mut c, &mut data, &mut frame, std::ptr::null_mut());
                }
                if c.Rsp <= was {
                    break;
                }
            }
            let name = Name { bytes: (ready.file.len() * 2) as u16, room: (ready.file.len() * 2) as u16, text: ready.file.as_ptr() };
            // OBJ_CASE_INSENSITIVE.
            let what = Object { size: size_of::<Object>() as u32, root: std::ptr::null(), name: &name, how: 0x40, security: [std::ptr::null(); 2] };
            let (mut h, mut said) = (HANDLE::default(), Said { status: 0, about: 0 });
            // GENERIC_WRITE and SYNCHRONIZE; a plain file; whoever wants may read it; FILE_OVERWRITE_IF; no folder, and it waits.
            if NtCreateFile(&mut h, 0x4010_0000, &what, &mut said, std::ptr::null(), 0x80, 1, 5, 0x60, std::ptr::null(), 0) >= 0 {
                NtWriteFile(h, HANDLE::default(), std::ptr::null(), std::ptr::null(), &mut said, t.b.as_ptr(), t.n as u32, std::ptr::null(), std::ptr::null());
                NtClose(h);
            }
        }
    }
    /// A word of the stack, if it is there to be read.
    unsafe fn word(at: u64) -> Option<u64> {
        let mut m = MEMORY_BASIC_INFORMATION::default();
        let there = unsafe { NtQueryVirtualMemory(SELF, at as *const c_void, 0, &raw mut m as *mut c_void, size_of_val(&m), std::ptr::null_mut()) } >= 0;
        (there && at.is_multiple_of(8) && m.State == MEM_COMMIT && m.Protect == PAGE_READWRITE).then(|| unsafe { *(at as *const u64) })
    }
    unsafe fn place(t: &mut Text, at: usize, ready: &Ready) {
        #[repr(C)]
        struct Mapped {
            name: Name,
            text: [u16; 300],
        }
        let mut m = MEMORY_BASIC_INFORMATION::default();
        let known = unsafe { NtQueryVirtualMemory(SELF, at as *const c_void, 0, &raw mut m as *mut c_void, size_of_val(&m), std::ptr::null_mut()) } >= 0 && m.Type == MEM_IMAGE;
        if !known {
            return t.put(b"nowhere");
        }
        let base = m.AllocationBase as usize;
        let mut file = Mapped { name: Name { bytes: 0, room: 0, text: std::ptr::null() }, text: [0; 300] };
        // MemoryMappedFilenameInformation.
        let named = unsafe { NtQueryVirtualMemory(SELF, base as *const c_void, 2, &raw mut file as *mut c_void, size_of::<Mapped>(), std::ptr::null_mut()) } >= 0;
        let path = &file.text[..(file.name.bytes as usize / 2).min(300)];
        match part(path, &ready.windows).filter(|_| named) {
            _ if base == ready.own => t.put(b"ButterSmooth.exe"),
            Some(name) => name.iter().for_each(|c| t.put(&[*c as u8])),
            None => t.put(b"other"),
        }
        t.put(b"+0x");
        t.hex(at - base);
    }
    /// The name of a file that belongs to Windows: `\Device\HarddiskVolume3\Windows\System32\ntdll.dll`.
    fn part<'a>(path: &'a [u16], windows: &str) -> Option<&'a [u16]> {
        const S: u16 = b'\\' as u16;
        let small = |c: &u16| if (65..91).contains(c) { c + 32 } else { *c };
        // After the disk, which has two names in front of its own.
        let disk = path.iter().enumerate().filter(|(_, c)| **c == S).nth(2)?.0;
        let rest = &path[disk..];
        let begins = |s: &[u16], w: &str| {
            let mut s = s.iter();
            w.encode_utf16().all(|c| s.next().map(small) == Some(c))
        };
        if !begins(rest, windows) {
            return None;
        }
        let inside = &rest[windows.encode_utf16().count()..];
        if !["system32\\", "winsxs\\", "systemapps\\"].iter().any(|f| begins(inside, f)) {
            return None;
        }
        let name = &inside[inside.iter().rposition(|c| *c == S)? + 1..];
        (name.len() < 60 && name.iter().all(|c| u8::try_from(*c).is_ok_and(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)))).then_some(name)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use smooth_core::report::{stopped, Crash};
        use windows::Win32::System::Memory::{GetProcessHeap, HeapAlloc, HeapCreate, HeapFree, HeapLock, HEAP_FLAGS};

        #[test]
        fn only_parts_of_windows_have_a_name() {
            let name = |p: &str| part(&p.encode_utf16().collect::<Vec<_>>(), r"\windows\").map(String::from_utf16_lossy);
            assert_eq!(name(r"\Device\HarddiskVolume3\Windows\System32\ntdll.dll").as_deref(), Some("ntdll.dll"));
            assert_eq!(name(r"\Device\HarddiskVolume3\WINDOWS\WinSxS\amd64_x\comctl32.dll").as_deref(), Some("comctl32.dll"));
            for other in
                [r"\Device\HarddiskVolume3\Users\Zorglub\taxes.dll", r"\Device\HarddiskVolume3\Windows\Temp\zorglub.dll", r"\Device\HarddiskVolume3\Zorglub\Windows\System32\a.dll", r"\Device", ""]
            {
                assert_eq!(name(other), None, "{other}");
            }
            assert_eq!(name("\\Device\\HarddiskVolume3\\Windows\\System32\\zorglub's own.dll"), None);
        }

        const CHILD: &str = "SMOOTH_TEST_FALL";
        /// How a process ends that does this, and what it left behind.
        fn falls(how: &str) -> (u32, Crash, String) {
            let file = std::env::temp_dir().join(format!("smooth-fall-{}-{how}.txt", std::process::id()));
            // Something from before, and longer.
            std::fs::write(&file, "old ".repeat(3000)).unwrap();
            let name = "fall::x64::tests::child";
            let out = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", name, "--nocapture"]).env(CHILD, how).env("SMOOTH_TEST_FILE", &file).output().unwrap();
            let left = std::fs::read_to_string(&file).unwrap();
            let _ = std::fs::remove_file(&file);
            let code = out.status.code().unwrap() as u32;
            println!("{how}: {code:#X}\n{left}");
            (code, Crash::read(&stopped(code, Some(&left))).unwrap(), left)
        }
        #[test]
        fn a_broken_heap_says_where_it_was() {
            for how in ["twice", "twice, and the heap is taken"] {
                let (code, c, left) = falls(how);
                assert_eq!((code, c.place.as_str(), c.version.as_deref()), (0xC000_0374, "0xC0000374", Some("1.2.3")));
                assert!(left.starts_with("ButterSmooth 1.2.3\nstopped at\n") && !left.contains("old ") && !left.contains('\\'), "{left}");
                assert!(c.frames[0].starts_with("ntdll.dll+0x") && c.frames[1].starts_with("ButterSmooth.exe+0x"), "{:?}", c.frames);
            }
        }
        #[test]
        fn a_bad_address_does_too() {
            let (code, c, _) = falls("address");
            assert_eq!((code, c.place.as_str()), (0xC000_0005, "0xC0000005"));
            assert!(c.frames[0].starts_with("ButterSmooth.exe+0x"), "{:?}", c.frames);
        }
        /// The other process. It breaks only itself, and no window is to tell of it.
        #[test]
        fn child() {
            let Ok(how) = std::env::var(CHILD) else { return };
            unsafe {
                SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
                prepare(Path::new(&std::env::var_os("SMOOTH_TEST_FILE").unwrap()), "ButterSmooth 1.2.3");
                if how == "address" {
                    *std::hint::black_box(8 as *mut u8) = 1;
                }
                let mut heap = GetProcessHeap().unwrap();
                if how.ends_with("taken") {
                    // One of its own breaks. Whoever wants memory of the other one now waits for ever.
                    let all = heap.0 as usize;
                    heap = HeapCreate(HEAP_FLAGS(0), 0, 0).unwrap();
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                        HeapLock(HANDLE(all as *mut c_void)).unwrap();
                        tx.send(()).unwrap();
                        std::thread::sleep(std::time::Duration::from_secs(600));
                    });
                    rx.recv().unwrap();
                }
                let p = HeapAlloc(heap, HEAP_FLAGS(0), 64);
                let _ = HeapFree(heap, HEAP_FLAGS(0), Some(p));
                let _ = HeapFree(heap, HEAP_FLAGS(0), Some(p));
            }
            unreachable!("it went on");
        }
    }
}
