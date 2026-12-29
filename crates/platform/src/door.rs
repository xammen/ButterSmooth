// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Where the browser comes back to after somebody has signed in: a door on this computer that only opens to programs on it, and
//! only until somebody has answered.
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// What the browser shows in the end.
#[derive(Clone, Copy, Debug, Default)]
pub struct Page {
    pub language: &'static str,
    pub good: (&'static str, &'static str),
    pub bad: (&'static str, &'static str),
}
impl Page {
    pub fn sheet(&self, good: bool) -> String {
        let (language, (title, text)) = (self.language, if good { self.good } else { self.bad });
        format!(
            "<!doctype html><html lang=\"{language}\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>ButterSmooth</title>\
             <style>:root{{color-scheme:light dark}}body{{font:16px/1.5 'Segoe UI Variable Text','Segoe UI',sans-serif;display:grid;place-content:center;min-height:90vh;margin:0;padding:24px;box-sizing:border-box}}\
             main{{max-width:26em}}h1{{font-size:24px;line-height:1.25;margin:0 0 8px}}p{{margin:0;opacity:.75}}</style><main><h1>{title}</h1><p>{text}</p></main></html>"
        )
    }
}

/// One that any free port will do for, under both numbers this computer has for itself: `localhost` can mean either.
pub fn open() -> Option<(Vec<TcpListener>, u16)> {
    let first = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let port = first.local_addr().ok()?.port();
    let all: Vec<TcpListener> = [Some(first), TcpListener::bind((Ipv6Addr::LOCALHOST, port)).ok()].into_iter().flatten().collect();
    all.iter().all(|d| d.set_nonblocking(true).is_ok()).then_some((all, port))
}

/// The first visitor who says what we wait for, as long as `still` wants one. Browsers knock more than once, some without a word.
pub fn wait<T>(doors: &[TcpListener], patience: Duration, still: &dyn Fn() -> bool, read: &dyn Fn(&str) -> Option<T>) -> Option<(TcpStream, T)> {
    const WORDS: usize = 8 << 10;
    let end = Instant::now() + patience;
    let mut guests: Vec<(TcpStream, Vec<u8>, Instant)> = vec![];
    while Instant::now() < end && still() {
        for door in doors {
            while let Ok((s, _)) = door.accept() {
                if guests.len() < 16 && s.set_nonblocking(true).is_ok() {
                    guests.push((s, vec![], Instant::now()));
                }
            }
        }
        let mut i = 0;
        while i < guests.len() {
            let (s, said, since) = &mut guests[i];
            let mut b = [0u8; 2048];
            let gone = match s.read(&mut b) {
                Ok(0) => true,
                Ok(n) => {
                    said.extend_from_slice(&b[..n]);
                    false
                }
                Err(e) => e.kind() != ErrorKind::WouldBlock,
            };
            if said.windows(4).any(|w| w == b"\r\n\r\n") {
                let (s, said, _) = guests.swap_remove(i);
                match read(&String::from_utf8_lossy(&said)) {
                    None => reply(s, "404 Not Found", ""),
                    Some(c) => return Some((s, c)),
                }
            } else if gone || said.len() > WORDS || since.elapsed() > Duration::from_secs(10) {
                guests.swap_remove(i);
            } else {
                i += 1;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

pub fn reply(mut s: TcpStream, status: &str, html: &str) {
    let _ = s.set_nonblocking(false);
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    // It loads nothing, runs nothing, and does not tell the address it had.
    let head = "Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close";
    let _ = s.write_all(format!("HTTP/1.1 {status}\r\n{head}\r\nContent-Length: {}\r\n\r\n{html}", html.len()).as_bytes());
    let _ = s.shutdown(std::net::Shutdown::Write);
}
