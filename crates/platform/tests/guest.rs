//! A guest (`SMOOTH_GUEST=1`) leaves nothing behind and finds nothing of anybody. In a process of its own, as it is one from the first
//! question on.
use smooth_platform::{agents, secret, util};
use windows::core::{w, HSTRING};
use windows::Win32::Security::Credentials::*;
use windows::Win32::System::Registry::*;

/// Whether Windows itself keeps something under this name, without looking at it.
fn there(name: &str) -> bool {
    let mut p = std::ptr::null_mut();
    let found = unsafe { CredReadW(&HSTRING::from(name), CRED_TYPE_GENERIC, None, &mut p) }.is_ok();
    if found {
        unsafe { CredFree(p.cast()) };
    }
    found
}

#[test]
fn it_leaves_nothing_and_finds_nothing() {
    unsafe { std::env::set_var("SMOOTH_GUEST", "1") };
    assert!(util::guest());
    let name = format!("ButterSmooth/Test/Guest/{}", std::process::id());
    let mut theirs: Vec<u16> = format!("{name}/theirs\0").encode_utf16().collect();
    let mut blob = *b"theirs";
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: windows::core::PWSTR(theirs.as_mut_ptr()),
        CredentialBlob: blob.as_mut_ptr(),
        CredentialBlobSize: 6,
        Persist: CRED_PERSIST_SESSION,
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0).unwrap() };

    assert!(secret::keep(&name, "one".into()) && secret::keep(&name, "two".into()));
    assert_eq!(secret::read(&name, str::to_owned).as_deref(), Some("two"));
    assert!(!there(&name), "it is only kept in here");
    assert!(secret::forget(&name) && secret::read(&name, |_| ()).is_none());
    // What somebody has there is neither found nor deleted.
    let theirs = format!("{name}/theirs");
    assert!(secret::read(&theirs, |_| ()).is_none() && secret::forget(&theirs));
    let still = there(&theirs);
    unsafe { CredDeleteW(&HSTRING::from(&theirs), CRED_TYPE_GENERIC, None).unwrap() };
    assert!(still);

    let path = format!(r"Software\ButterSmooth test {}", std::process::id());
    util::reg_set_text(HKEY_CURRENT_USER, &path, "a", "b").unwrap();
    util::reg_set_u32(HKEY_CURRENT_USER, &path, "c", 1).unwrap();
    assert!(util::reg_bytes(HKEY_CURRENT_USER, &path, "a").is_none() && util::reg_bytes(HKEY_CURRENT_USER, &path, "c").is_none());
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(&path), w!("theirs"), REG_DWORD.0, Some(&1u32 as *const _ as _), 4).ok().unwrap() };
    util::reg_delete(HKEY_CURRENT_USER, &path, "theirs");
    util::reg_delete_tree(HKEY_CURRENT_USER, &path);
    let still = util::reg_u32(HKEY_CURRENT_USER, &path, "theirs");
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&path)).ok().unwrap() };
    assert_eq!(still, Some(1));

    assert!(agents::root().is_none());
}
