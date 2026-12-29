// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The tasks and files that Windows shows in the menu of a button on its taskbar. The files with them are read by `core/jump.rs`; this
//! finds them, keeps to the settings, and starts what was chosen. Nothing here is ever written, and nothing that leads to another
//! computer is touched before somebody clicks it.
use crate::image::{self, Pixels};
use crate::util::{reg_u32, take, text};
use smooth_core::jump::{self, far, Kind, Link, MOST};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::*;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, SHOW_WINDOW_CMD, SW_SHOWNORMAL};

/// So many files at most, and so many tasks.
pub const FILES: usize = 6;
const TASKS: usize = 8;

/// What to start.
#[derive(Clone, Debug, PartialEq)]
pub enum Go {
    /// A shortcut, byte for byte as the program has registered it.
    Link(Arc<[u8]>),
    File(String),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    pub icon: Option<Pixels>,
    pub go: Go,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Head {
    Pinned,
    Recent,
    Frequent,
    /// As the program calls it.
    Own(String),
    Tasks,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub head: Head,
    pub entries: Vec<Entry>,
}

/// Where Windows keeps them.
pub fn place() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Recent"))
}
/// Whether Windows may show what was used lately: "Show recommended files in Start, recent files in File Explorer, and items in Jump Lists",
/// and what a company has decided.
pub fn allowed() -> bool {
    const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    let forbidden = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().any(|root| reg_u32(root, POLICY, "NoRecentDocsHistory").is_some_and(|v| v != 0));
    !forbidden && reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Start_TrackDocs") != Some(0)
}

/// The names a program may go by: `ids` as they are, and paths the way Windows writes them for programs that have not given themselves a name.
pub fn names(ids: &[String]) -> Vec<String> {
    // The narrower folders first.
    let folders = [&FOLDERID_ProgramFilesX64, &FOLDERID_ProgramFilesX86, &FOLDERID_System, &FOLDERID_SystemX86, &FOLDERID_Windows];
    let mut out: Vec<String> = vec![];
    for id in ids.iter().filter(|id| !id.is_empty()) {
        let known = folders.iter().filter(|_| id.contains(":\\")).find_map(|f| {
            let dir = unsafe { SHGetKnownFolderPath(*f, KF_FLAG_DEFAULT, None) }.ok().map(take)?;
            let rest = id.get(..dir.len()).filter(|d| d.eq_ignore_ascii_case(&dir)).and_then(|_| id[dir.len()..].strip_prefix('\\'))?;
            Some(format!("{{{:?}}}\\{rest}", f))
        });
        for name in known.into_iter().chain([id.clone()]) {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&name)) {
                out.push(name);
            }
        }
    }
    out
}
fn bytes(path: &Path) -> Option<Vec<u8>> {
    let mut b = vec![];
    let f = std::fs::File::open(path).ok()?;
    if f.metadata().ok()?.len() > MOST {
        return None;
    }
    // It may grow while it is read.
    f.take(MOST).read_to_end(&mut b).ok()?;
    Some(b)
}

/// What an app with one of these names has to offer, in the order in which it is shown. `history`: also what was used lately, and not only
/// what somebody has pinned.
pub fn read(place: &Path, ids: &[String], history: bool) -> Vec<Section> {
    let names: Vec<String> = names(ids).iter().map(|n| jump::name(n)).collect();
    let file = |dir: &str, end: &str| names.iter().find_map(|n| bytes(&place.join(dir).join(format!("{n}.{end}-ms"))));
    let groups = file("CustomDestinations", "customDestinations").map(|b| jump::custom(&b)).unwrap_or_default();
    let seen = file("AutomaticDestinations", "automaticDestinations").map(|b| jump::automatic(&b)).unwrap_or_default();
    let mut left = FILES;
    let mut taken: Vec<String> = vec![];
    let mut docs = |head: Head, all: &mut dyn Iterator<Item = &jump::Doc>, left: &mut usize| {
        let mut entries = vec![];
        for d in all {
            if *left == 0 {
                break;
            }
            let Some(path) = there(&d.path) else { continue };
            let small = path.to_lowercase();
            if !taken.contains(&small) {
                taken.push(small);
                *left -= 1;
                entries.push(Entry { title: jump::called(&path).into(), icon: kind_icon(&path), go: Go::File(path) });
            }
        }
        Section { head, entries }
    };
    let mut out = vec![docs(Head::Pinned, &mut seen.iter().filter(|d| d.pin.is_some()), &mut left)];
    let mut tasks = vec![];
    // Whoever registers a list says what is in it. All others get what was used lately.
    let usual = [jump::Group { kind: Kind::Recent, links: vec![] }];
    for g in if groups.is_empty() { &usual[..] } else { &groups[..] } {
        let free = seen.iter().filter(|d| d.pin.is_none());
        match &g.kind {
            Kind::Tasks => tasks.extend(g.links.iter().filter(|l| !l.line).filter_map(entry).take(TASKS)),
            _ if !history => {}
            Kind::Recent => out.push(docs(Head::Recent, &mut free.into_iter(), &mut left)),
            Kind::Frequent => {
                let mut often: Vec<_> = free.collect();
                often.sort_by(|a, b| b.uses.total_cmp(&a.uses));
                out.push(docs(Head::Frequent, &mut often.into_iter(), &mut left));
            }
            Kind::Own(name) => {
                let entries: Vec<_> = g.links.iter().filter(|l| !l.line).filter_map(entry).take(left).collect();
                left -= entries.len();
                out.push(Section { head: Head::Own(said(name).unwrap_or_default()), entries });
            }
        }
    }
    out.push(Section { head: Head::Tasks, entries: tasks });
    out.retain(|s| !s.entries.is_empty());
    out
}

/// Whether a path leads to another computer: also by a letter that stands for one. Asking what a drive is does not wake it.
fn distant(path: &str) -> bool {
    far(path) || path.get(..3).is_some_and(|root| unsafe { GetDriveTypeW(&HSTRING::from(root)) } == 4)
}
/// Whether a path is on a disk that stays in this computer. All others may be slow to answer.
fn fixed(path: &str) -> bool {
    path.as_bytes().get(1..3) == Some(b":\\") && path.as_bytes()[0].is_ascii_alphabetic() && unsafe { GetDriveTypeW(&HSTRING::from(&path[..3])) } == 3
}
/// The path of a file or folder, unless it is known to be gone. One on another computer is believed.
fn there(path: &str) -> Option<String> {
    let path = match path.strip_prefix("knownfolder:") {
        Some(id) => {
            let id = unsafe { CLSIDFromString(&HSTRING::from(id)) }.ok()?;
            unsafe { SHGetKnownFolderPath(&id, KF_FLAG_DONT_VERIFY, None) }.ok().map(take)?
        }
        None => path.to_string(),
    };
    let drive = path.as_bytes().get(1..3) == Some(b":\\") && path.as_bytes()[0].is_ascii_alphabetic();
    if !drive && !far(&path) {
        return None;
    }
    (!fixed(&path) || Path::new(&path).exists()).then_some(path)
}
fn expand(s: &str) -> String {
    if !s.contains('%') {
        return s.into();
    }
    let mut out = vec![0u16; 32_768];
    unsafe { ExpandEnvironmentStringsW(&HSTRING::from(s), Some(&mut out)) };
    text(&out)
}
/// A text as it is, or the one that `@file,-number` stands for. `None` if there is nothing to read.
fn said(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || s.starts_with("ms-resource:") {
        return None;
    }
    let Some(file) = s.strip_prefix('@') else { return Some(s.into()) };
    let file = expand(file);
    if distant(&file) {
        return None;
    }
    let mut out = [0u16; 512];
    unsafe { SHLoadIndirectString(&HSTRING::from(format!("@{file}")), &mut out, None) }.ok()?;
    Some(text(&out)).filter(|t| !t.is_empty())
}
fn entry(l: &Link) -> Option<Entry> {
    let title = said(&l.title).or_else(|| Some(jump::called(&l.target).to_string()).filter(|t| !t.is_empty()))?;
    let (file, n) = if l.icon.0.is_empty() { (&l.target, 0) } else { (&l.icon.0, l.icon.1) };
    Some(Entry { title, icon: icon_in(&expand(file), n), go: Go::Link(l.raw.clone().into()) })
}
/// An icon of a program or a library on this computer.
fn icon_in(file: &str, n: i32) -> Option<Pixels> {
    if file.as_bytes().get(1..3) != Some(b":\\") || distant(file) {
        return None;
    }
    unsafe {
        let mut h = HICON::default();
        SHDefExtractIconW(&HSTRING::from(file), n, 0, Some(&mut h), None, 32).ok().ok()?;
        let p = image::from_hicon(h);
        let _ = DestroyIcon(h);
        p
    }
}
/// The icon of its kind, by the end of its name alone: the file itself is not looked at.
fn kind_icon(path: &str) -> Option<Pixels> {
    let folder = fixed(path) && Path::new(path).is_dir();
    let (name, is) = if folder { ("folder".into(), FILE_ATTRIBUTE_DIRECTORY) } else { (format!("a.{}", Path::new(path).extension()?.to_string_lossy()), FILE_ATTRIBUTE_NORMAL) };
    unsafe {
        let mut i = SHFILEINFOW::default();
        if SHGetFileInfoW(&HSTRING::from(name), is, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_USEFILEATTRIBUTES | SHGFI_ICON | SHGFI_LARGEICON) == 0 {
            return None;
        }
        let p = image::from_hicon(i.hIcon);
        let _ = DestroyIcon(i.hIcon);
        p
    }
}

/// Start it. `app` is the id of the app whose list it was in, and `program` its file: a document is opened by that one, if it is one of
/// those that can.
pub fn start(go: &Go, app: &str, program: &str) -> bool {
    crate::util::step_up();
    match go {
        Go::Link(raw) => follow(raw).is_ok(),
        Go::File(path) => open_in(path, app, program).is_ok() || crate::util::open(path),
    }
}
/// What a shortcut leads to, with exactly its arguments. Nothing of it goes through a command line of ours.
fn follow(raw: &[u8]) -> Result<()> {
    let l = jump::read(raw).ok_or(E_INVALIDARG)?;
    unsafe {
        if !l.app.is_empty() && !l.context.is_empty() {
            let m: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL)?;
            return m.ActivateApplication(&HSTRING::from(&l.app), &HSTRING::from(&l.context), AO_NONE).map(|_| ());
        }
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell.cast::<IPersistStream>()?.Load(&SHCreateMemStream(Some(raw)).ok_or(E_OUTOFMEMORY)?)?;
        let (target, dir, args) = (expand(&l.target), expand(&l.dir), HSTRING::from(&l.args));
        let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC, ..Default::default() };
        let (file, dir) = (HSTRING::from(&target), HSTRING::from(&dir));
        let mut ids = std::ptr::null_mut();
        if target.is_empty() {
            // Something that has no path. The shell knows what it is.
            ids = shell.GetIDList()?;
            (i.fMask, i.lpIDList) = (i.fMask | SEE_MASK_IDLIST, ids as _);
        } else {
            i.lpFile = PCWSTR(file.as_ptr());
        }
        (i.lpParameters, i.lpDirectory) = (PCWSTR(args.as_ptr()), PCWSTR(dir.as_ptr()));
        let show = shell.GetShowCmd().unwrap_or(SW_SHOWNORMAL);
        i.nShow = if show == SHOW_WINDOW_CMD(0) { SW_SHOWNORMAL.0 } else { show.0 };
        // "Run as administrator" is a mark on the shortcut.
        if raw.get(21).is_some_and(|b| b & 0x20 != 0) {
            i.lpVerb = w!("runas");
        }
        let done = ShellExecuteExW(&mut i);
        CoTaskMemFree(Some(ids as _));
        done
    }
}
/// The way "Open with" does it.
fn open_in(path: &str, app: &str, program: &str) -> Result<()> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        if app.contains('!') {
            let m: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL)?;
            return m.ActivateForFile(&HSTRING::from(app), &SHCreateShellItemArrayFromShellItem::<_, IShellItemArray>(&item)?, w!("open")).map(|_| ());
        }
        let end = Path::new(path).extension().ok_or(E_INVALIDARG)?.to_string_lossy().into_owned();
        if program.is_empty() {
            return Err(E_INVALIDARG.into());
        }
        let all: IEnumAssocHandlers = SHAssocEnumHandlers(&HSTRING::from(format!(".{end}")), ASSOC_FILTER_NONE)?;
        loop {
            let (mut one, mut n) = ([None], 0);
            if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                return Err(E_FAIL.into());
            }
            let Some(h) = one[0].take() else { continue };
            if h.GetName().map(take).is_ok_and(|name| name.eq_ignore_ascii_case(program)) {
                return h.Invoke(&item.BindToHandler::<_, IDataObject>(None, &BHID_DataObject)?);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWMINNOACTIVE;

    fn com() {
        unsafe { _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    }
    /// A shortcut as Windows itself writes it.
    fn link(exe: &str, args: &str, title: &str) -> Vec<u8> {
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            l.SetPath(&HSTRING::from(exe)).unwrap();
            l.SetArguments(&HSTRING::from(args)).unwrap();
            // In the background, and small.
            l.SetShowCmd(SW_SHOWMINNOACTIVE).unwrap();
            let p: IPropertyStore = l.cast().unwrap();
            p.SetValue(&PKEY_Title, &title.into()).unwrap();
            p.Commit().unwrap();
            let s = SHCreateMemStream(None).unwrap();
            l.cast::<IPersistStream>().unwrap().Save(&s, true).unwrap();
            let mut b = vec![0u8; 65_536];
            let mut n = 0;
            s.Seek(0, STREAM_SEEK_SET, None).unwrap();
            s.Read(b.as_mut_ptr() as _, b.len() as u32, Some(&mut n)).ok().unwrap();
            b.truncate(n as usize);
            b
        }
    }
    /// A folder like the one of Windows, with one app in it that has these tasks and files.
    fn place(id: &str, tasks: &[Vec<u8>], files: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("butter-jumps-{id}-{}", std::process::id()));
        let group = |kind: u32, name: Option<&str>, links: &[Vec<u8>]| {
            let mut b = kind.to_le_bytes().to_vec();
            if let Some(name) = name {
                b.extend((name.encode_utf16().count() as u16).to_le_bytes());
                b.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
            }
            b.extend((links.len() as u32).to_le_bytes());
            for l in links {
                b.extend([0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
                b.extend(l);
            }
            b.extend(0xbabf_fbabu32.to_le_bytes());
            b
        };
        let files: Vec<_> = files.iter().map(|f| link(f, "", "")).collect();
        let all = [2u32.to_le_bytes().to_vec(), 2u32.to_le_bytes().to_vec(), 0u32.to_le_bytes().to_vec(), group(0, Some("Closed lately"), &files), group(2, None, tasks)].concat();
        std::fs::create_dir_all(dir.join("CustomDestinations")).unwrap();
        std::fs::write(dir.join("CustomDestinations").join(format!("{}.customDestinations-ms", jump::name(id))), all).unwrap();
        dir
    }
    #[test]
    fn what_windows_writes_is_read_and_the_settings_count() {
        com();
        let exe = r"C:\Windows\System32\notepad.exe";
        let dir = place("read", &[link(exe, "--new \"a b\" %PATH% & c", "New note")], &[r"C:\Windows\win.ini", r"\\nobody.invalid\share\plan.txt"]);
        let since = std::time::Instant::now();
        let all = read(&dir, &["read".into()], true);
        assert!(since.elapsed().as_millis() < 1500, "it has asked another computer: {:?}", since.elapsed());
        let heads: Vec<_> = all.iter().map(|s| (&s.head, s.entries.iter().map(|e| e.title.as_str()).collect::<Vec<_>>())).collect();
        assert_eq!(heads, [(&Head::Own("Closed lately".into()), vec!["win.ini", "plan.txt"]), (&Head::Tasks, vec!["New note"])]);
        assert!(all[1].entries[0].icon.is_some() && all[0].entries[1].icon.is_none());
        let less = read(&dir, &["read".into()], false);
        assert!(less.len() == 1 && less[0].head == Head::Tasks, "only what somebody does not mind");
        assert!(read(&dir, &["another".into()], true).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
    /// It is started with these words between quotes, and says what it was given.
    #[test]
    #[ignore = "started by the tests after it"]
    fn child() {
        if let Some(to) = std::env::var_os("BUTTER_JUMP") {
            let told = unsafe { windows::Win32::System::Environment::GetCommandLineW().to_string() }.unwrap();
            std::fs::write(to, told).unwrap();
        }
    }
    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
    /// The test after this one once more, on a desktop nobody sees, so that what it starts is there as well.
    #[test]
    #[ignore = "starts a program"]
    fn arguments_arrive_as_they_were_written() {
        use windows::Win32::System::Threading::*;
        let name = format!("ButterJump{}", std::process::id());
        let mut desk: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let me = std::env::current_exe().unwrap();
        let mut line: Vec<u16> = format!("\"{}\" --ignored --exact jumps::tests::on_a_desktop_of_its_own", me.display()).encode_utf16().chain([0]).collect();
        unsafe {
            CreateDesktopW(PCWSTR(desk.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            let s = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(desk.as_mut_ptr()), ..Default::default() };
            let mut p = PROCESS_INFORMATION::default();
            CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, None, &s, &mut p).unwrap();
            assert_eq!(WaitForSingleObject(p.hProcess, 20_000), WAIT_OBJECT_0);
            let mut code = 1;
            GetExitCodeProcess(p.hProcess, &mut code).unwrap();
            assert_eq!(code, 0);
        }
    }
    #[test]
    #[ignore = "started by the test before it"]
    fn on_a_desktop_of_its_own() {
        com();
        let me = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let args = r#"--ignored --exact jumps::tests::child "a b" c\"d %PATH% & echo ^x | y;z > "é ñ""#;
        let to = std::env::temp_dir().join(format!("butter-jump-{}.txt", std::process::id()));
        unsafe { std::env::set_var("BUTTER_JUMP", &to) };
        assert!(start(&Go::Link(link(&me, args, "x").into()), "", ""));
        let told = (0..100).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            std::fs::read_to_string(&to).ok().filter(|t| !t.is_empty())
        });
        assert!(told.as_deref().is_some_and(|t| t.trim_end().ends_with(args)), "{told:?}");
        std::fs::remove_file(to).unwrap();
        assert!(!start(&Go::Link(vec![1, 2, 3].into()), "", ""), "that is no shortcut");
    }
}
