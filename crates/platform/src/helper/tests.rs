// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
use super::*;
use smooth_core::chat::{End, Message, Said};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The program that plays the helper: this one, asked to run only the test below.
fn pretend(how: &str) -> Program {
    let folder = std::env::temp_dir().join(format!("buttersmooth-helper-{}-{how}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let first = ["helper::tests::an_actor", "--exact", "--nocapture", "--ignored", "--"].map(String::from).to_vec();
    let set = vec![("SMOOTH_ACTOR".into(), how.into())];
    Program { exe: std::env::current_exe().unwrap(), first, set, folder, patience: [Duration::from_secs(20); 2], sign_in: Duration::from_secs(20), last: Duration::ZERO }
}
#[test]
#[ignore = "plays the helper for the others"]
fn an_actor() {
    let Ok(how) = std::env::var("SMOOTH_ACTOR") else { return };
    let args: Vec<String> = std::env::args().collect();
    if how == "deaf" {
        std::thread::sleep(Duration::from_secs(60));
    }
    assert!(args.windows(2).any(|a| a == ["-c", "features.shell_tool=false"]), "{args:?}");
    assert!(std::env::var("OPENAI_API_KEY").is_err());
    println!();
    if how == "babbles" {
        println!("Hello! {{\"id\": 1\nnull\n[]\n{{\"id\":\"x\",\"result\":7}}\n{{\"method\":7}}\n{}", "x".repeat(1 << 20));
        std::process::exit(0);
    }
    let say = |s: String| println!("{s}");
    for l in std::io::stdin().lines().map_while(std::result::Result::ok) {
        let v: serde_json::Value = serde_json::from_str(&l).unwrap();
        let ok = |r: &str| say(format!("{{\"id\":{},\"result\":{r}}}", v["id"]));
        match v["method"].as_str().unwrap() {
            "initialize" => ok("{}"),
            "account/read" => ok(if how == "nobody" { r#"{"account":null}"# } else { r#"{"account":{"type":"chatgpt"}}"# }),
            "account/login/start" => {
                ok(r#"{"type":"chatgpt","loginId":"1","authUrl":"https://auth.openai.com/oauth/authorize?a=b"}"#);
                match how.as_str() {
                    "closed" => {}
                    "dies" => std::process::exit(3),
                    how => say(format!("{{\"method\":\"account/login/completed\",\"params\":{{\"success\":{}}}}}", how != "denied")),
                }
            }
            "model/list" => ok(r#"{"data":[{"id":"gpt-x","displayName":"GPT X","isDefault":true}]}"#),
            "config/read" => ok(r#"{"config":{"mcp_servers":{}}}"#),
            "thread/start" => ok(r#"{"thread":{"id":"t"},"modelProvider":"openai","approvalPolicy":"never"}"#),
            "mcpServerStatus/list" => ok(r#"{"data":[]}"#),
            "turn/start" => {
                // Whom it is asked for has no tools.
                let file = args.iter().find_map(|a| a.strip_prefix("model_catalog_json=")).unwrap();
                let list = std::fs::read_to_string(serde_json::from_str::<String>(file).unwrap()).unwrap();
                assert_eq!(list, codex::plain("gpt-x"));
                if how == "dies" {
                    std::process::exit(3);
                }
                let delta = |s: &str| say(format!("{{\"method\":\"item/agentMessage/delta\",\"params\":{{\"delta\":\"{s}\"}}}}"));
                delta("O");
                if how == "hangs" {
                    // With a child of its own, which must go too.
                    let mut c = Command::new("cmd").args(["/c", "ping -n 60 127.0.0.1 >nul"]).spawn().unwrap();
                    std::fs::write("child", c.id().to_string()).unwrap();
                    let _ = c.wait();
                }
                delta("ui");
                say(r#"{"method":"turn/completed","params":{"turn":{"status":"completed"}}}"#.into());
            }
            _ => {}
        }
    }
    std::process::exit(0);
}
fn through(p: &Program, end: &Ending, wish: Wish) -> (Vec<Out>, Option<Trouble>) {
    let mut all = vec![];
    let gone = p.talk(Talker::new(wish, "x", |_| None), end, &mut |o| all.push(o));
    (all, gone)
}
fn wish() -> Wish {
    Wish::Ask { model: "gpt-x".into(), said: vec![Message { mine: true, text: "Réponds juste : oui".into(), ..Default::default() }] }
}
#[test]
fn it_is_asked_and_heard() {
    let text = |s: &str| Out::Said(Said::Text(s.into()));
    let p = pretend("well");
    assert_eq!(through(&p, &Ending::default(), wish()), (vec![text("O"), text("ui"), Out::Said(Said::End(End::Whole))], None));
    let of = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
    let left = std::fs::read_dir(p.folder.parent().unwrap()).unwrap().flatten().any(|e| e.path().is_file() && of(&e.path()).starts_with(&of(&p.folder)));
    assert!(!left, "the list of models is still there");
    assert!(matches!(&through(&p, &Ending::default(), Wish::Look).0[..], [Out::Models(v)] if v[0].name == "GPT X" && v[0].first));
    assert_eq!(through(&pretend("nobody"), &Ending::default(), wish()), (vec![Out::Said(Said::End(End::Trouble(Trouble::SignIn)))], None));
    assert_eq!(through(&pretend("dies"), &Ending::default(), wish()), (vec![], Some(Trouble::Lost)));
    let none = Program { exe: "C:\\nowhere\\codex.exe".into(), ..pretend("none") };
    assert_eq!(through(&none, &Ending::default(), wish()).1, Some(Trouble::NoProgram));
}
#[test]
fn somebody_signs_in() {
    let enter = |how: &str| {
        let said = Mutex::new(vec![]);
        let p = Program { sign_in: Duration::from_secs(2), ..pretend(how) };
        let r = p.sign_in(&Ending::default(), &|s| said.lock().unwrap().push(s));
        (r, said.into_inner().unwrap())
    };
    let page = Step::Page("https://auth.openai.com/oauth/authorize?a=b".into());
    assert_eq!(enter("well"), (Ok(()), vec![page.clone(), Step::Done(None)]));
    assert_eq!(enter("denied"), (Err(Snag::Denied), vec![page.clone()]));
    assert_eq!(enter("closed"), (Err(Snag::Late), vec![page]));
    assert_eq!(enter("babbles").0, Err(Snag::Dead));
}
#[test]
fn stopping_it_takes_everything_with_it() {
    let p = pretend("hangs");
    let _ = std::fs::remove_file(p.folder.join("child"));
    let end = Arc::new(Ending::default());
    let (e, child) = (end.clone(), p.folder.join("child"));
    let t = std::thread::spawn(move || through(&p, &e, wish()));
    let begun = Instant::now();
    let id = loop {
        assert!(begun.elapsed() < Duration::from_secs(20));
        if let Some(id) = std::fs::read_to_string(&child).ok().and_then(|s| s.parse::<u32>().ok()) {
            break id;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(util::process_path(id).is_some());
    let begun = Instant::now();
    end.end();
    assert_eq!(t.join().unwrap().0, [Out::Said(Said::Text("O".into()))]);
    assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
    std::thread::sleep(Duration::from_millis(200));
    assert!(util::process_path(id).is_none(), "its child is still there");
}
#[test]
fn one_that_says_nothing_or_nonsense_is_given_up() {
    for (how, bad) in [("deaf", Trouble::Busy), ("babbles", Trouble::OldProgram)] {
        let p = Program { patience: [Duration::from_secs(2); 2], ..pretend(how) };
        let begun = Instant::now();
        assert_eq!(through(&p, &Ending::default(), wish()), (vec![], Some(bad)), "{how}");
        assert!(begun.elapsed() < Duration::from_secs(8), "{how}: {:?}", begun.elapsed());
    }
    // It has begun to answer, and then nothing more comes.
    let p = Program { patience: [Duration::from_secs(20), Duration::from_secs(1)], ..pretend("hangs") };
    assert_eq!(through(&p, &Ending::default(), wish()), (vec![Out::Said(Said::Text("O".into()))], Some(Trouble::Lost)));
}

/// Something small in place of the real one: 200 000 letters, packed by hand as one block that repeats them.
struct Fake {
    shelf: Shelf,
    /// How often it was asked, and from which byte on.
    asked: Arc<Mutex<Vec<u64>>>,
}
const WHOLE: usize = 100_000;
fn packed() -> Vec<u8> {
    // A frame with its size in it and one block of a byte that is repeated.
    let mut b = vec![0x28, 0xb5, 0x2f, 0xfd, 0xa0];
    b.extend((WHOLE as u32).to_le_bytes());
    b.extend(&(((WHOLE as u32) << 3 | 1 << 1 | 1).to_le_bytes()[..3]));
    b.push(b'x');
    b
}
/// `cuts`: after how many bytes the line goes dead, one time after the other.
fn fake(name: &str, body: Vec<u8>, cuts: Vec<usize>, signed: fn(&Path) -> bool) -> Fake {
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/x.zst", door.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(vec![]));
    let (n, sent) = (asked.clone(), body);
    std::thread::spawn(move || {
        let mut cuts = cuts.into_iter();
        for mut s in door.incoming().flatten() {
            let head: Vec<String> = BufReader::new(s.try_clone().unwrap()).lines().map_while(|l| l.ok()).take_while(|l| !l.is_empty()).collect();
            let from = head.iter().find_map(|l| l.strip_prefix("Range: bytes=")?.strip_suffix('-')?.parse::<usize>().ok()).unwrap_or(0);
            n.lock().unwrap().push(from as u64);
            let rest = &sent[from.min(sent.len())..];
            let part = &rest[..cuts.next().unwrap_or(rest.len()).min(rest.len())];
            let _ = write!(s, "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if from > 0 { "206 Partial Content" } else { "200 OK" }, rest.len());
            let _ = s.write_all(part);
            // What was sent arrives before the line goes dead.
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    let whole = util::sha256(&vec![b'x'; WHOLE]);
    let releases = vec![
        Release { version: "2", url: url.leak(), packed: (packed().len() as u64, util::sha256(&packed()).leak()), whole: (WHOLE as u64, whole.leak()) },
        Release { version: "1", url: "", packed: (1, ""), whole: (3, util::sha256(b"old").leak()) },
    ];
    let dir = std::env::temp_dir().join(format!("buttersmooth-shelf-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Fake { shelf: Shelf { dir, releases: releases.leak(), signed }, asked }
}
impl Fake {
    fn fetch(&self) -> (Result<(), Snag>, Vec<Step>) {
        let said = Mutex::new(vec![]);
        let r = self.shelf.fetch(&Ending::default(), &|s| said.lock().unwrap().push(s));
        (r, said.into_inner().unwrap())
    }
    fn left(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.shelf.dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.shelf.dir);
    }
}
#[test]
fn it_is_fetched_once_and_goes_again() {
    // The line breaks twice on the way, and it goes on where it was.
    let f = fake("well", packed(), vec![5, 3], |_| true);
    // An older one that somebody has works until there is the new one.
    std::fs::create_dir_all(f.shelf.dir.join("1")).unwrap();
    std::fs::write(f.shelf.dir.join("1").join(EXE), "old").unwrap();
    let s = f.shelf.state();
    assert_eq!((s.version, s.old, s.part), (Some("1"), true, false));
    assert!(f.shelf.program().is_some_and(|p| p.exe.ends_with("1\\codex-app-server.exe")));
    let (r, said) = f.fetch();
    assert_eq!(r, Ok(()));
    assert_eq!(*f.asked.lock().unwrap(), [0, 5, 8]);
    assert_eq!((said.first(), said.last()), (Some(&Step::Fetching(0, 13)), Some(&Step::Checking)));
    assert_eq!(f.left(), ["2", "checked", "empty", "home"], "nothing of the way there is left");
    let s = f.shelf.state();
    assert!(s.version == Some("2") && !s.old && !s.signed_in && s.bytes > 0);
    println!("{WHOLE} bytes take {} on the disk", s.bytes);
    let p = f.shelf.program().unwrap();
    assert_eq!(std::fs::read(&p.exe).unwrap(), vec![b'x'; WHOLE]);
    assert!(p.set[0].1.ends_with("home"));
    // Asked again, nobody goes anywhere.
    assert_eq!((f.fetch().0, f.asked.lock().unwrap().len()), (Ok(()), 3));
    // Somebody has written into it: it is never started again.
    let mut b = vec![b'x'; WHOLE];
    b[7] = b'y';
    std::fs::write(&p.exe, b).unwrap();
    assert!(f.shelf.program().is_none() && f.shelf.state().version.is_none());
    assert_eq!(f.fetch().0, Ok(()));
    assert!(f.shelf.remove() && !f.shelf.dir.exists() && f.shelf.remove());
}
#[test]
fn what_is_not_right_is_thrown_away() {
    let mut other = packed();
    *other.last_mut().unwrap() = b'y';
    let f = fake("other", other, vec![], |_| true);
    assert_eq!(f.fetch().0, Err(Snag::False));
    assert!(f.left().is_empty() && f.shelf.program().is_none(), "{:?}", f.left());
    let f = fake("unsigned", packed(), vec![], |_| false);
    assert_eq!(f.fetch().0, Err(Snag::False));
    assert!(f.left().is_empty(), "{:?}", f.left());
}
#[test]
fn it_goes_on_another_day() {
    let f = fake("later", packed(), vec![4, 0, 0, 0], |_| true);
    assert_eq!(f.fetch().0, Err(Snag::Cut));
    assert!(f.shelf.state().part && f.left() == ["download"]);
    assert_eq!(f.fetch().0, Ok(()));
    assert!(f.asked.lock().unwrap().iter().skip(1).all(|n| *n == 4));
    // There is no network at all.
    let mut f = fake("offline", packed(), vec![], |_| true);
    f.shelf.releases = vec![Release { url: "http://127.0.0.1:9/x", ..Release { version: "2", url: "", packed: (13, ""), whole: (9, "") } }].leak();
    assert_eq!(f.fetch().0, Err(Snag::Offline));
    // More than any disk holds.
    f.shelf.releases = vec![Release { version: "2", url: "", packed: (13, ""), whole: (1 << 60, "") }].leak();
    assert!(matches!(f.fetch().0, Err(Snag::Room(mb)) if mb > 1000));
    // Stopped by hand, between two pieces.
    let f = fake("stopped", packed(), vec![], |_| true);
    let end = Ending::default();
    end.end();
    assert_eq!(f.shelf.fetch(&end, &|_| {}), Err(Snag::Cut));
}
#[test]
fn who_has_signed_a_program() {
    // Windows' own are signed in a list elsewhere or in themselves; ours is not signed at all.
    assert_eq!(signer(&std::env::current_exe().unwrap()), None);
    let edge = Path::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe");
    if edge.is_file() {
        assert_eq!(signer(edge).as_deref(), Some("Microsoft Corporation"));
    }
    assert_eq!(credential(Path::new(r"\\?\C:\a")), format!("secrets|{}.codex", &util::sha256(br"\\?\C:\a")[..16]));
    assert!(!is_ours(r"C:\Windows\explorer.exe") && is_ours(&util::data_dir().join("helper").join("1").join(EXE).to_string_lossy().to_uppercase()));
}

/// The real one, from OpenAI, into a folder of its own: fetched, checked, started and taken away again. Nobody signs in.
/// `SMOOTH_HOME=<new folder> cargo test -p smooth-platform the_real_helper -- --ignored --nocapture`
#[test]
#[ignore = "fetches 78 MB from OpenAI"]
fn the_real_helper() {
    if std::env::var_os("SMOOTH_HOME").is_none() {
        return;
    }
    let shelf = Shelf::real();
    std::fs::create_dir_all(&shelf.dir).unwrap();
    // The first megabytes may be here already, so that a run is short: `SMOOTH_PART=<the file as published>`.
    if let Some(p) = std::env::var_os("SMOOTH_PART") {
        let all = std::fs::read(p).unwrap();
        std::fs::write(shelf.part(), &all[..all.len() - (3 << 20)]).unwrap();
    }
    let (begun, at) = (Instant::now(), Mutex::new(vec![]));
    let r = shelf.fetch(&Ending::default(), &|s| {
        if !matches!(s, Step::Fetching(..)) || at.lock().unwrap().is_empty() {
            at.lock().unwrap().push((begun.elapsed(), s));
        }
    });
    println!("{r:?} after {:?}: {:?}", begun.elapsed(), at.lock().unwrap());
    r.unwrap();
    let s = shelf.state();
    println!("{s:?}");
    for _ in 0..3 {
        let (t, p) = (Instant::now(), shelf.program().unwrap());
        let found = t.elapsed();
        let o = through(&p, &Ending::default(), Wish::Look);
        println!("checked in {found:?}, answered after {:?}: {o:?}", t.elapsed());
        assert_eq!(o.0, [Out::Said(Said::End(End::Trouble(Trouble::SignIn)))]);
    }
    // Up to the page, and no further.
    let end = Arc::new(Ending::default());
    let e = end.clone();
    let r = shelf.program().unwrap().sign_in(&end, &move |s| {
        if let Step::Page(p) = s {
            println!("{}…", &p[..50]);
            e.end();
        }
    });
    println!("given up: {r:?}");
    assert!(shelf.remove() && !shelf.dir.exists());
}
