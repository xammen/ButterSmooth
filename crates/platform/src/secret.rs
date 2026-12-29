// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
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

/// Keep everything whose name begins with `from` under one that begins with `to` as well. The first stays. `false`: not all of it.
pub fn copy_all(from: &str, to: &str) -> bool {
    if crate::util::guest() {
        return true;
    }
    // Read first and kept afterwards, as each of the two waits for the other. What cannot be read is of no use there either.
    let one = |n: &String| read(n, str::to_owned).is_none_or(|s| keep(&format!("{to}{}", &n[from.len()..]), s));
    names(from).is_some_and(|all| all.iter().all(one))
}
/// `None`: Windows does not say.
fn names(begin: &str) -> Option<Vec<String>> {
    let (mut n, mut all) = (0, std::ptr::null_mut());
    let filter = wide(&format!("{begin}*"));
    let _alone = alone();
    unsafe {
        if let Err(e) = CredEnumerateW(PCWSTR(filter.as_ptr()), None, &mut n, &mut all) {
            return (e.code() == ERROR_NOT_FOUND.to_hresult()).then(Vec::new);
        }
        let named = std::slice::from_raw_parts(all, n as usize).iter().filter_map(|c| c.as_ref()).filter(|c| c.Type == CRED_TYPE_GENERIC);
        let out = named.filter_map(|c| c.TargetName.to_string().ok()).filter(|n| n.starts_with(begin)).collect();
        CredFree(all.cast());
        Some(out)
    }
}

/// Bytes that only this user on this computer can read again, for what is too much for the Credential Manager.
///
/// Windows does that for a user with something slow, 40 ms for each megabyte. So it only gets a key, made for these bytes alone,
/// and the bytes are locked with that: AES-256-GCM, which also says whether somebody has changed them.
pub fn seal(b: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
    let (mut key, mut nonce) = ([0; 32], [0; NONCE]);
    for r in [&mut key[..], &mut nonce[..]] {
        unsafe { BCryptGenRandom(None, r, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().ok()?;
    }
    let mut tag = [0; TAG];
    let done = protect(&key, true).zip(aes(&key, &mut nonce, &mut tag, b, true));
    wipe(&mut key);
    let (key, out) = done?;
    Some([SIGN, &(key.len() as u16).to_le_bytes(), &key, &nonce, &tag, &out].concat())
}
/// `None`: somebody else has written them, or on another computer.
pub fn open(b: &[u8]) -> Option<Vec<u8>> {
    let Some(b) = b.strip_prefix(SIGN) else { return protect(b, false) };
    let (n, b) = b.split_first_chunk::<2>()?;
    let (key, b) = b.split_at_checked(u16::from_le_bytes(*n) as usize)?;
    let (nonce, b) = b.split_first_chunk::<NONCE>()?;
    let (tag, b) = b.split_first_chunk::<TAG>()?;
    let mut key = protect(key, false)?;
    let out = aes(&key, &mut nonce.clone(), &mut tag.clone(), b, false);
    wipe(&mut key);
    out
}
/// What Windows itself has locked begins otherwise.
const SIGN: &[u8] = b"BSg1";
const NONCE: usize = 12;
const TAG: usize = 16;
fn aes(key: &[u8], nonce: &mut [u8; NONCE], tag: &mut [u8; TAG], b: &[u8], close: bool) -> Option<Vec<u8>> {
    use windows::Win32::Security::Cryptography::*;
    let how = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
        cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
        dwInfoVersion: 1,
        pbNonce: nonce.as_mut_ptr(),
        cbNonce: NONCE as u32,
        pbTag: tag.as_mut_ptr(),
        cbTag: TAG as u32,
        ..Default::default()
    };
    let (mut out, mut n, mut k) = (vec![0; b.len()], 0, BCRYPT_KEY_HANDLE::default());
    let how = Some(&how as *const _ as *const _);
    let done = unsafe {
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut k, None, key, 0).ok().ok()?;
        let done = match close {
            true => BCryptEncrypt(k, Some(b), how, None, Some(&mut out), &mut n, BCRYPT_FLAGS(0)),
            false => BCryptDecrypt(k, Some(b), how, None, Some(&mut out), &mut n, BCRYPT_FLAGS(0)),
        };
        let _ = BCryptDestroyKey(k);
        done
    };
    (done.is_ok() && n as usize == out.len()).then_some(out)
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
                let name = format!("ButterSmooth/Test/{}/{i}", std::process::id());
                let right = (0..15).all(|n| keep(&name, format!("{i}-{n}")) && read(&name, str::to_owned) == Some(format!("{i}-{n}")));
                forget(&name) && right
            })
        });
        let threads: Vec<_> = threads.collect();
        assert_eq!(threads.into_iter().map(|t| t.join().unwrap()).filter(|right| !right).count(), 0);
    }
    #[test]
    fn sealed_bytes_open_again_and_only_as_they_were() {
        for n in [0, 1, 15, 16, 17, 4000, 3_000_001] {
            let b: Vec<u8> = (0..n as u32).map(|i| (i * 7 + i / 251) as u8).collect();
            let (s, again) = (seal(&b).unwrap(), seal(&b).unwrap());
            assert!(open(&s).unwrap() == b && open(&again).unwrap() == b && s != again, "{n}");
            assert!(n < 16 || !s.windows(16).any(|w| w == &b[..16]));
        }
        let s = seal(b"what was copied").unwrap();
        for i in 0..s.len() {
            let mut t = s.clone();
            t[i] ^= 1;
            // Windows does not mind some of the bytes around the key. What comes out is never something else.
            let to = 6 + u16::from_le_bytes([s[4], s[5]]) as usize;
            assert!(open(&t).is_none_or(|o| i < to && o == b"what was copied"), "byte {i} was changed");
            assert_eq!(open(&s[..i]), None, "only {i} bytes of it");
        }
        assert_eq!(open(&[&s[..], b"x"].concat()), None);
        // As versions before this one locked it.
        assert_eq!(open(&protect(b"from before", true).unwrap()).as_deref(), Some(&b"from before"[..]));
    }
    #[test]
    fn a_secret_is_kept_and_forgotten() {
        let name = format!("ButterSmooth/Test/{}", std::process::id());
        assert_eq!(read(&name, str::len), None);
        assert!(keep(&name, "one".into()) && keep(&name, "two".into()));
        assert_eq!(read(&name, str::to_owned).as_deref(), Some("two"));
        assert!(forget(&name) && forget(&name));
        assert_eq!(read(&name, str::len), None);
        assert!(!keep(&name, String::new()) && !keep(&name, "a\nb".into()) && !keep(&name, "a".repeat(9000)));
    }
}
