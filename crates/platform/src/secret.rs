//! What nobody else should read, kept in Windows Credential Manager.
use std::sync::{Mutex, MutexGuard};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::*;

fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain([0]).collect()
}

/// One at a time: of two that write at once Windows may lose one, although it says that both were kept.
fn alone() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a guest was told (see `util::guest`), gone when it is.
static OURS: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(vec![]);

/// One line of text, under a name. `false`: it was not kept.
pub fn keep(name: &str, secret: String) -> bool {
    if name.contains('\0') || secret.is_empty() || secret.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize || secret.contains(['\n', '\r', '\0']) {
        return false;
    }
    if crate::util::guest() {
        forget(name);
        OURS.lock().unwrap_or_else(|e| e.into_inner()).push((name.into(), secret.into_bytes()));
        return true;
    }
    let (mut name, mut secret) = (wide(name), secret.into_bytes());
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        CredentialBlob: secret.as_mut_ptr(),
        CredentialBlobSize: secret.len() as u32,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    let _alone = alone();
    // Other programs write there too, so look whether it has arrived.
    let there = || look(&name, |s| s.as_bytes() == secret).unwrap_or(false);
    let saved = (0..3).any(|_| unsafe { CredWriteW(&credential, 0).is_ok() } && there());
    wipe(&mut secret);
    saved
}

/// Nothing of it stays in memory after that.
pub fn wiped<T>(s: String, f: impl FnOnce(&str) -> T) -> T {
    let out = f(&s);
    wipe(&mut s.into_bytes());
    out
}
pub fn wipe<T: Default + Clone>(b: &mut [T]) {
    b.fill(T::default());
    // Without this the compiler leaves it out, as nobody reads it again.
    std::hint::black_box(b);
}

/// `true`: it is gone, or was never there.
pub fn forget(name: &str) -> bool {
    if crate::util::guest() {
        let mut ours = OURS.lock().unwrap_or_else(|e| e.into_inner());
        ours.iter_mut().filter(|o| o.0 == name).for_each(|o| wipe(&mut o.1));
        ours.retain(|o| o.0 != name);
        return true;
    }
    let name = wide(name);
    let _alone = alone();
    match unsafe { CredDeleteW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Ok(()) => true,
        Err(error) => error.code() == ERROR_NOT_FOUND.to_hresult(),
    }
}

/// Look at it for as long as `f` takes; our copy is wiped after that.
pub fn read<T>(name: &str, f: impl FnOnce(&str) -> T) -> Option<T> {
    if crate::util::guest() {
        let ours = OURS.lock().unwrap_or_else(|e| e.into_inner());
        return ours.iter().find(|o| o.0 == name).and_then(|o| std::str::from_utf8(&o.1).ok()).map(f);
    }
    let _alone = alone();
    look(&wide(name), f)
}
fn look<T>(name: &[u16], f: impl FnOnce(&str) -> T) -> Option<T> {
    let mut ptr = std::ptr::null_mut();
    unsafe {
        CredReadW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None, &mut ptr).ok()?;
        let record = ptr.as_ref()?;
        let result = if !record.CredentialBlob.is_null() && record.CredentialBlobSize <= CRED_MAX_CREDENTIAL_BLOB_SIZE {
            let bytes = std::slice::from_raw_parts_mut(record.CredentialBlob, record.CredentialBlobSize as usize);
            let result = std::str::from_utf8(bytes).ok().map(f);
            bytes.fill(0);
            result
        } else {
            None
        };
        CredFree(ptr.cast());
        result
    }
}

/// Bytes that only this user on this computer can read again, for what is too much for the Credential Manager.
pub fn seal(b: &[u8]) -> Option<Vec<u8>> {
    protect(b, true)
}
/// `None`: somebody else has written them, or on another computer.
pub fn open(b: &[u8]) -> Option<Vec<u8>> {
    protect(b, false)
}
fn protect(b: &[u8], close: bool) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::*;
    let from = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as _ };
    let mut to = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if close {
            CryptProtectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        } else {
            CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        }
        let all = std::slice::from_raw_parts_mut(to.pbData, to.cbData as usize);
        let out = all.to_vec();
        all.fill(0);
        LocalFree(Some(HLOCAL(to.pbData as _)));
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn none_is_lost_when_many_are_kept_at_once() {
        let threads = (0..8).map(|i| {
            std::thread::spawn(move || {
                let name = format!("Smooth/Test/{}/{i}", std::process::id());
                let right = (0..15).all(|n| keep(&name, format!("{i}-{n}")) && read(&name, str::to_owned) == Some(format!("{i}-{n}")));
                forget(&name) && right
            })
        });
        let threads: Vec<_> = threads.collect();
        assert_eq!(threads.into_iter().map(|t| t.join().unwrap()).filter(|right| !right).count(), 0);
    }
    #[test]
    fn a_secret_is_kept_and_forgotten() {
        let name = format!("Smooth/Test/{}", std::process::id());
        assert_eq!(read(&name, str::len), None);
        assert!(keep(&name, "one".into()) && keep(&name, "two".into()));
        assert_eq!(read(&name, str::to_owned).as_deref(), Some("two"));
        assert!(forget(&name) && forget(&name));
        assert_eq!(read(&name, str::len), None);
        assert!(!keep(&name, String::new()) && !keep(&name, "a\nb".into()) && !keep(&name, "a".repeat(9000)));
    }
}
