//! What Windows does with a notification and with a click on it, tried with a sender of our own. It never pops up (`SuppressPopup`),
//! nothing of any other program is read or changed, and the sender is gone again at the end.
//! `cargo run -p smooth-platform --example sending`
use smooth_platform::{answer, sqlite::Db, util};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Notifications::*;
use windows::UI::Notifications::*;

const ID: &str = "ButterSmooth.Test.Sending";
const CLASS: GUID = GUID::from_u128(0x5b2d3e0a_7f0c_4c57_9d0a_3f1e6a9b7c21);
const CLSID: &str = "{5B2D3E0A-7F0C-4C57-9D0A-3F1E6A9B7C21}";

fn heard() -> PathBuf {
    std::env::temp_dir().join("buttersmooth-test-sending.txt")
}

/// The part of the program that sent it: writes down what it is told.
#[implement(INotificationActivationCallback)]
struct Told;
impl INotificationActivationCallback_Impl for Told_Impl {
    fn Activate(&self, id: &PCWSTR, args: &PCWSTR, data: *const NOTIFICATION_USER_INPUT_DATA, count: u32) -> Result<()> {
        unsafe {
            let fields = if count == 0 { &[] } else { std::slice::from_raw_parts(data, count as usize) };
            let fields: Vec<_> = fields.iter().map(|f| format!("{}={}", f.Key.to_string().unwrap(), f.Value.to_string().unwrap())).collect();
            std::fs::write(heard(), format!("{}|{}|{}", id.to_string()?, args.to_string()?, fields.join(","))).unwrap();
        }
        Ok(())
    }
}
#[implement(IClassFactory)]
struct Factory;
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, out: *mut *mut core::ffi::c_void) -> Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let t: IUnknown = Told.into();
        unsafe { t.query(iid, out).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}
fn serve() {
    unsafe {
        let f: IClassFactory = Factory.into();
        let _c = CoRegisterClassObject(&CLASS, &f, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE).unwrap();
        std::thread::sleep(Duration::from_secs(4));
    }
}

/// Take away everything that was put there.
struct Gone;
impl Drop for Gone {
    fn drop(&mut self) {
        let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&HSTRING::from(ID)));
        for k in [format!(r"Software\Classes\AppUserModelId\{ID}"), format!(r"Software\Classes\CLSID\{CLSID}"), format!(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{ID}")] {
            util::reg_delete_tree(HKEY_CURRENT_USER, &k);
        }
        let _ = std::fs::remove_file(heard());
    }
}
fn show(xml: &str) -> Result<()> {
    let d = XmlDocument::new()?;
    d.LoadXml(&HSTRING::from(xml))?;
    let t = ToastNotification::CreateToastNotification(&d)?;
    t.SetSuppressPopup(true)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(ID))?.Show(&t)
}
/// How many of ours Windows keeps. Asks for the number and for nothing else.
fn kept() -> String {
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join(r"Microsoft\Windows\Notifications\wpndatabase.db");
    let db = Db::open(&p).unwrap();
    let v = db.rows(c"SELECT count(*) FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE h.PrimaryId = 'ButterSmooth.Test.Sending' AND ?1 = 0", 0);
    format!("{v:?}")
}

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    // Started by Windows because somebody asked for the class.
    if std::env::args().any(|a| a == "-Embedding" || a == "/Embedding" || a == "-serve") {
        return serve();
    }
    let m = ToastNotificationManager::GetDefault().unwrap();
    let t = Instant::now();
    let mode = m.NotificationMode();
    println!("mode {mode:?} in {:?}", t.elapsed());
    let t = Instant::now();
    (0..100).for_each(|_| drop(m.NotificationMode()));
    println!("asked again: {:?} each", t.elapsed() / 100);
    let on = m.NotificationModeChanged(&windows::Foundation::TypedEventHandler::new(|_, _| {
        println!("mode changed");
        Ok(())
    }));
    println!("told of changes: {on:?}");

    // Who can be told of a click here. Numbers only.
    let apps = smooth_platform::apps::installed();
    let t = Instant::now();
    let can: Vec<_> = apps.iter().filter(|a| answer::class(&a.id).is_some()).collect();
    println!("{} of {} apps have a class, {} of them from packages, {:?} each", can.len(), apps.len(), can.iter().filter(|a| a.id.contains('!')).count(), t.elapsed() / apps.len().max(1) as u32);
    if std::env::args().any(|a| a == "names") {
        println!("{:?}", can.iter().map(|a| &a.name).collect::<Vec<_>>());
    }

    // The same for those that have sent something, by their ids alone.
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join(r"Microsoft\Windows\Notifications\wpndatabase.db");
    let ids = Db::open(&p).unwrap().rows(c"SELECT PrimaryId FROM NotificationHandler WHERE HandlerType LIKE 'app:%' AND ?1 = 0", 0).unwrap_or_default();
    let (mut packed, mut plain) = ([0, 0], [0, 0]);
    for id in ids.iter().map(|r| &r[0]) {
        let of = if id.contains('!') { &mut packed } else { &mut plain };
        of[0] += 1;
        of[1] += answer::class(id).is_some() as u32;
    }
    println!("senders with a class: {} of {} packages, {} of {} others", packed[1], packed[0], plain[1], plain[0]);

    let _gone = Gone;
    let x = smooth_core::toast::Click::Tell("x".into());
    let me = std::env::current_exe().unwrap();
    let app = format!(r"Software\Classes\AppUserModelId\{ID}");
    util::reg_set_text(HKEY_CURRENT_USER, &app, "DisplayName", "ButterSmooth test").unwrap();
    println!("nobody to tell: {:?}", answer::tell(ID, &x).map_err(|e| e.code()));
    util::reg_set_text(HKEY_CURRENT_USER, &app, "CustomActivator", CLSID).unwrap();
    println!("a class that is not there: {:?}", answer::tell(ID, &x).map_err(|e| e.code()));
    util::reg_set_text(HKEY_CURRENT_USER, &format!(r"Software\Classes\CLSID\{CLSID}\LocalServer32"), "", &format!("\"{}\"", me.display())).unwrap();

    // The way the program reads them. Of everything it is told, only what is ours is looked at.
    let (tx, rx) = std::sync::mpsc::channel();
    let reads = smooth_platform::notify::start(std::sync::Arc::new(move |e| {
        let _ = tx.send(e);
    }));
    std::thread::sleep(Duration::from_secs(1));
    let sent = Instant::now();
    println!(
        "shown: {:?}",
        show(r#"<toast launch="talk=7&amp;x=&quot;a b&quot; /c calc"><visual><binding template="ToastGeneric"><text>Test</text><text>Only a test</text></binding></visual></toast>"#)
    );
    std::thread::sleep(Duration::from_millis(700));
    println!("kept by Windows: {}", kept());
    let ours = loop {
        use smooth_platform::notify::Event;
        match rx.recv_timeout(Duration::from_secs(8)) {
            Ok(Event::Windows(on)) => println!("Windows is quiet: {on:?}"),
            Ok(Event::Denied) => println!("not allowed to read"),
            Ok(Event::All(v, new)) => {
                if let Some(n) = v.into_iter().find(|n| n.aumid == ID) {
                    println!("read after {:?}, new {}, link {:?}, launch {:?}", sent.elapsed(), new.contains(&n.id), n.link, n.launch);
                    break n;
                }
            }
            Err(_) => return println!("it never came"),
        }
    };
    let _ = reads.send(smooth_platform::notify::Cmd::Remove(ours.id));
    let t = Instant::now();
    println!("told: {:?} in {:?}", answer::tell(&ours.aumid, ours.launch.as_ref().unwrap_or(&x)), t.elapsed());
    println!("heard: {:?}", std::fs::read_to_string(heard()));
    std::thread::sleep(Duration::from_millis(1700));
    println!("kept after it was opened: {}", kept());
}
