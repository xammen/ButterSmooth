// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The environment variables that programs get which are started from here.
//!
//! A program inherits those of whoever starts it, and ours are from the time when we were started. Explorer hears of a change and takes it
//! over, and so do we: only what has changed since the last time, so whatever this process was given for itself stays. Nothing of it
//! happens when a program is started, so none of them has to wait for it.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{TOKEN_DUPLICATE, TOKEN_QUERY};
use windows::Win32::System::Environment::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// By name. In Windows `Path` and `PATH` are one and the same, but one of them stays the same from one time to the next.
type Vars = BTreeMap<HSTRING, HSTRING>;
static LAST: Mutex<Option<Vars>> = Mutex::new(None);

/// What somebody who signs in now would get.
fn present() -> Option<Vars> {
    unsafe {
        let (mut token, mut block) = (HANDLE::default(), std::ptr::null_mut());
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token).ok()?;
        let made = CreateEnvironmentBlock(&mut block, Some(token), false);
        let _ = CloseHandle(token);
        made.ok()?;
        let (mut all, mut at) = (Vars::new(), block as *const u16);
        // One after the other, each with a zero behind it, and one more at the end.
        while *at != 0 {
            let whole = PCWSTR(at);
            let line = whole.as_wide();
            at = at.add(line.len() + 1);
            // Some have a name that begins with this sign.
            if let Some(cut) = line.iter().skip(1).position(|c| *c == b'=' as u16) {
                all.insert(HSTRING::from_wide(&line[..cut + 1]), HSTRING::from_wide(&line[cut + 2..]));
            }
        }
        let _ = DestroyEnvironmentBlock(block);
        Some(all)
    }
}
/// What has to be done to get from the ones to the others. `None`: it is gone.
fn changes<'a>(was: &'a Vars, now: &'a Vars) -> Vec<(&'a HSTRING, Option<&'a HSTRING>)> {
    let gone = was.keys().filter(|k| !now.contains_key(*k)).map(|k| (k, None));
    // Those first: one may only be written in another way now.
    gone.chain(now.iter().filter(|(k, v)| was.get(*k) != Some(v)).map(|(k, v)| (k, Some(v)))).collect()
}

/// These are what we have been started with.
pub fn remember() {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = present();
}
/// Take over what has changed since.
pub fn renew() {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let Some(now) = present() else { return };
    if let Some(was) = &*last {
        for (name, value) in changes(was, &now) {
            let _ = unsafe { SetEnvironmentVariableW(name, value.map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()))) };
        }
    }
    *last = Some(now);
}
/// Windows says that something has changed: each of our windows hears it, and an installer says it several times.
pub fn changed() {
    static WAITS: AtomicBool = AtomicBool::new(false);
    if !WAITS.swap(true, SeqCst) {
        crate::util::thread("environment", || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            WAITS.store(false, SeqCst);
            renew();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::reg_set_text;
    use std::os::windows::process::CommandExt;
    use windows::Win32::System::Registry::*;

    /// One of our own among those of the user, for as long as this runs. Nobody is told of it.
    struct Ours(String);
    impl Ours {
        fn set(&self, v: &str) {
            reg_set_text(HKEY_CURRENT_USER, "Environment", &self.0, v).unwrap();
        }
        fn remove(&self) {
            let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, w!("Environment"), &HSTRING::from(&self.0)) };
        }
    }
    impl Drop for Ours {
        fn drop(&mut self) {
            self.remove();
        }
    }
    /// What a program that is started now gets.
    fn gets(name: &str) -> String {
        let out = std::process::Command::new("cmd.exe").args(["/d", "/c", &format!("if defined {name} (echo %{name}%) else (echo -)")]).creation_flags(0x0800_0000).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }
    #[test]
    fn only_what_has_changed_is_touched() {
        let of = |all: &[(&str, &str)]| all.iter().map(|(k, v)| (HSTRING::from(*k), HSTRING::from(*v))).collect::<Vars>();
        let (was, now) = (of(&[("Path", "a"), ("Same", "b"), ("Gone", "c")]), of(&[("Path", "a;d"), ("Same", "b"), ("New", "")]));
        let all: Vec<_> = changes(&was, &now).into_iter().map(|(k, v)| (k.to_string(), v.map(|v| v.to_string()))).collect();
        assert_eq!(all, [("Gone".into(), None), ("New".into(), Some(String::new())), ("Path".into(), Some("a;d".into()))]);
        assert!(changes(&now, &now).is_empty());
        let t = std::time::Instant::now();
        let all = present().unwrap();
        println!("{} variables in {:?}", all.len(), t.elapsed());
        assert!(all.keys().any(|k| k.to_string().eq_ignore_ascii_case("path")) && all.values().all(|v| !v.to_string().contains('\0')));
    }
    #[test]
    fn a_program_gets_what_was_set_since_we_began() {
        let v = Ours(format!("BUTTERSMOOTH_TEST_{}", std::process::id()));
        remember();
        assert_eq!(gets(&v.0), "-");
        for says in ["one", "two"] {
            v.set(says);
            renew();
            assert_eq!(gets(&v.0), says);
        }
        v.remove();
        renew();
        assert_eq!(gets(&v.0), "-");
    }
}
