// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Against a server on this computer, with files of a few kilobytes. Nothing here talks to anybody else.
use super::*;
use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

const LONG: usize = 60_000;
/// A file as it is on the server, and what the program knows of it.
fn make(name: &'static str, seed: u32) -> (&'static File, Vec<u8>) {
    let mut n = seed;
    let whole: Vec<u8> = (0..LONG).map(|_| (n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345), (n >> 16) as u8).1).collect();
    // One block that is not packed at all.
    let mut gz = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 1];
    gz.extend((LONG as u16).to_le_bytes());
    gz.extend((!(LONG as u16)).to_le_bytes());
    gz.extend(&whole);
    gz.extend([0; 4]);
    gz.extend((LONG as u32).to_le_bytes());
    let own = |s: String| -> &'static str { s.leak() };
    let f = File { name, size: gz.len() as u64, sum: own(sha256(&gz)), whole: LONG as u64, whole_sum: own(sha256(&whole)) };
    (Box::leak(Box::new(f)), gz)
}
/// Serves this file once for each of these, and says from which byte on it was asked for.
fn serve(gz: Vec<u8>, ways: Vec<&'static str>) -> (String, Receiver<usize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for how in ways {
            let (mut c, _): (TcpStream, _) = l.accept().unwrap();
            let (mut head, mut one) = (vec![], [0]);
            while !head.ends_with(b"\r\n\r\n") && c.read(&mut one).is_ok_and(|n| n > 0) {
                head.push(one[0]);
            }
            let head = String::from_utf8_lossy(&head).to_lowercase();
            let from = head.lines().find_map(|l| l.strip_prefix("range: bytes=")?.strip_suffix('-')?.parse::<usize>().ok()).unwrap_or(0);
            let _ = tx.send(from);
            let mut b = gz.clone();
            if how == "changed" {
                b[500] ^= 1;
            }
            let (code, from) = if from > 0 && how != "stubborn" { ("206 Partial Content", from) } else { ("200 OK", 0) };
            let b = &b[from..];
            let _ = c.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()).as_bytes());
            let _ = c.write_all(if how == "breaks" { &b[..b.len() / 2] } else { b });
            if how == "hangs" {
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    });
    (at, rx)
}
fn place(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("buttersmooth-dictation-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}
fn inside(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}
fn try_it(dir: &Path, f: &'static File, url: &str) -> (Result<(), Trouble>, Vec<f32>) {
    let told = Mutex::new(vec![]);
    let done = all(dir, &[f], &|_| url.into(), &Arc::new(Leash::default()), &|p| told.lock().unwrap().push(p));
    (done, told.into_inner().unwrap())
}

#[test]
fn a_line_that_breaks_is_taken_up_again_and_only_a_checked_file_gets_its_name() {
    let dir = place("breaks");
    let (f, gz) = make("breaks.tzf", 1);
    let (url, from) = serve(gz, vec!["breaks", "breaks", "whole"]);
    let (done, told) = try_it(&dir, f, &url);
    assert_eq!(done, Ok(()));
    let from: Vec<_> = from.try_iter().collect();
    assert!(from[0] == 0 && from[1] > 10_000 && from[2] > from[1], "{from:?}");
    assert!(told.is_sorted() && told.last() == Some(&1.0));
    assert!(is_here(&dir, f));
    assert_eq!(inside(&dir), ["breaks.tzf"]);
    // It is there: nobody is asked again.
    assert_eq!(try_it(&dir, f, "http://127.0.0.1:1").0, Ok(()));
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn a_file_that_was_damaged_is_fetched_again() {
    let dir = place("damaged");
    let (f, gz) = make("damaged.tzf", 6);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(f.name), vec![0; LONG]).unwrap();
    // As long as the right one, and that is all the interface looks at.
    assert!(is_here(&dir, f) && !is_right(&dir, f));
    let (url, _from) = serve(gz, vec!["whole"]);
    assert_eq!(try_it(&dir, f, &url).0, Ok(()));
    assert!(is_right(&dir, f));
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn what_was_fetched_before_a_restart_counts() {
    let dir = place("later");
    let (f, gz) = make("later.tzf", 2);
    fs::create_dir_all(&dir).unwrap();
    fs::write(part(&dir, f), &gz[..40_000]).unwrap();
    let (url, from) = serve(gz, vec!["whole"]);
    let (done, told) = try_it(&dir, f, &url);
    assert_eq!((done, from.recv().unwrap()), (Ok(()), 40_000));
    assert!(told[0] > 0.6);
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn a_server_that_begins_anew_is_followed() {
    let dir = place("stubborn");
    let (f, gz) = make("stubborn.tzf", 3);
    let (url, _from) = serve(gz, vec!["breaks", "stubborn"]);
    assert_eq!(try_it(&dir, f, &url).0, Ok(()));
    assert_eq!(inside(&dir), ["stubborn.tzf"]);
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn another_file_is_not_taken_and_the_next_try_begins_at_the_beginning() {
    let dir = place("changed");
    let (f, gz) = make("changed.tzf", 4);
    let (url, from) = serve(gz, vec!["changed", "whole"]);
    assert_eq!(try_it(&dir, f, &url).0, Err(Trouble::Changed));
    assert_eq!(inside(&dir), [""; 0]);
    assert_eq!(try_it(&dir, f, &url).0, Ok(()));
    assert_eq!(from.try_iter().collect::<Vec<_>>(), [0, 0]);
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn whoever_stops_it_hears_no_more_and_keeps_what_has_come() {
    let dir = place("stopped");
    let (f, gz) = make("stopped.tzf", 5);
    // It says there is more, and nothing comes.
    let (url, _from) = serve(gz[..gz.len() / 2].to_vec(), vec!["hangs", "hangs"]);
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let fetch = get(dir.clone(), vec![f], move |_| url.clone(), Arc::new(move |s| tx.lock().unwrap().send(matches!(s, Step::Part(_))).unwrap_or(())));
    let there = (0..300).any(|_| {
        std::thread::sleep(Duration::from_millis(10));
        fs::metadata(part(&dir, f)).map_or(0, |m| m.len()) > 20_000
    });
    assert!(there);
    drop(fetch);
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    assert!(rx.try_iter().all(|part| part));
    assert_eq!(inside(&dir), ["stopped.tzf.gz.part"]);
    fs::remove_dir_all(dir).unwrap();
}
/// The real files against the numbers in the program: `SMOOTH_MODELS` is a folder with them, packed.
#[test]
#[ignore = "needs the files of the engine"]
fn the_numbers_in_the_program_are_those_of_the_files() {
    let from = PathBuf::from(std::env::var_os("SMOOTH_MODELS").expect("SMOOTH_MODELS"));
    let dir = place("real");
    fs::create_dir_all(&dir).unwrap();
    let mut n = 0;
    for f in known().filter(|f| from.join(format!("{}.gz", f.name)).exists()) {
        fs::copy(from.join(format!("{}.gz", f.name)), part(&dir, f)).unwrap();
        let t = std::time::Instant::now();
        assert_eq!(try_it(&dir, f, "http://127.0.0.1:1").0, Ok(()), "{}", f.name);
        println!("{} checked, unpacked and written in {:?}", f.name, t.elapsed());
        n += 1;
    }
    fs::remove_dir_all(&dir).unwrap();
    assert!(n > 0);
}
