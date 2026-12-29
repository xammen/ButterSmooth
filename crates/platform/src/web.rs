//! Fetching documents, and new versions of the program.
use std::ffi::c_void;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void, Option<Arc<Leash>>);
impl Handle {
    fn new(p: *mut c_void) -> Result<Handle> {
        if p.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Handle(p, None))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        if let Some(l) = &self.1 {
            return l.close();
        }
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// Ends a question from another thread, wherever it is: that closes it under the one who waits for the answer.
#[derive(Default)]
pub struct Leash(std::sync::Mutex<(bool, usize)>);
impl Leash {
    fn state(&self) -> std::sync::MutexGuard<'_, (bool, usize)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// `false`: it was cut before there was anything to hold.
    fn hold(&self, h: *mut c_void) -> bool {
        let mut s = self.state();
        s.1 = h as usize;
        !s.0
    }
    /// Whoever comes first closes it, and only once.
    fn close(&self) {
        let h = std::mem::take(&mut self.state().1);
        if h != 0 {
            drop(Handle(h as *mut c_void, None));
        }
    }
    pub fn cut(&self) {
        self.state().0 = true;
        self.close();
    }
    pub fn is_cut(&self) -> bool {
        self.state().0
    }
}

const LIMIT: usize = 8 << 20;
/// For all of an answer. Each piece of it has its own time besides, but a server that sends a byte now and then would never end.
const TIME: Duration = Duration::from_secs(90);

pub fn get(url: &str) -> Result<String> {
    fetch(url, LIMIT, TIME).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// The server has answered that there is no such thing.
pub fn missing(e: &Error) -> bool {
    e.code() == status(404)
}
fn status(code: u32) -> HRESULT {
    HRESULT(0x8019_0000u32 as i32 | code as i32)
}

/// A document as a whole. More than `limit` bytes, or more than `time` for all of them, are an error: half a document looks like a
/// whole one to whoever reads it.
pub fn fetch(url: &str, limit: usize, time: Duration) -> Result<Vec<u8>> {
    let begun = Instant::now();
    let a = Exchange::open("GET", url, "", &[], true)?;
    if a.code != 200 {
        return Err(Error::new(status(a.code), format!("HTTP {}", a.code)));
    }
    a.whole(limit, &|| begun.elapsed() < time)
}

/// What a server said, whatever it was.
pub struct Reply {
    pub status: u32,
    /// How many seconds it wants to be left alone.
    pub wait: Option<u64>,
    pub body: Vec<u8>,
}
/// Say something to a server, with headers of one's own, a line each. Nobody is sent on to another address: the headers
/// may hold a key. More than `limit` bytes are an error.
pub fn send(method: &str, url: &str, headers: &str, body: &[u8], limit: usize) -> Result<Reply> {
    let begun = Instant::now();
    let a = Exchange::open(method, url, headers, body, false)?;
    let body = a.whole(limit, &|| begun.elapsed() < TIME)?;
    Ok(Reply { status: a.code, wait: a.header(WINHTTP_QUERY_RETRY_AFTER).and_then(|s| s.trim().parse().ok()), body })
}

/// Ask for a document, as long as somebody wants it: no more than `limit` bytes, no longer than `time` for all of them, and it is
/// given up between two pieces when `wanted` says no. Nobody is sent on to another address.
pub fn ask(url: &str, limit: usize, time: Duration, wanted: &dyn Fn() -> bool) -> Result<Reply> {
    let begun = Instant::now();
    let a = Exchange::open("GET", url, "", &[], false)?;
    let body = a.whole(limit, &|| begun.elapsed() < time && wanted())?;
    Ok(Reply { status: a.code, wait: a.header(WINHTTP_QUERY_RETRY_AFTER).and_then(|s| s.trim().parse().ok()), body })
}

/// Say something and hear the answer as it comes, piece by piece, for as long as `more` wants another one. It may take minutes
/// before anything is said at all; `leash` ends it at any time. What is no success is heard to the end first.
pub fn listen(url: &str, headers: &str, body: &[u8], leash: &Arc<Leash>, more: impl FnMut(&[u8]) -> bool) -> Result<std::result::Result<(), Reply>> {
    let a = Exchange::begin("POST", url, headers, body, false, Some(leash))?;
    if a.code == 200 {
        return a.read(more).map(Ok);
    }
    let mut out = vec![];
    a.read(|b| {
        out.extend_from_slice(b);
        out.len() < 1 << 20
    })?;
    let ms = a.named(h!("Retry-After-Ms")).and_then(|s| s.trim().parse::<f64>().ok()).map(|m| (m / 1000.0).ceil() as u64);
    Ok(Err(Reply { status: a.code, wait: ms.or_else(|| a.header(WINHTTP_QUERY_RETRY_AFTER).and_then(|s| s.trim().parse().ok())), body: out }))
}

/// Fetch the rest of something large, from byte `from` on, piece by piece, until `more` has had enough or `leash` is cut. It is
/// asked for each piece whether that one continues what is there (`true`) or begins anew, because the server did not go along.
/// Goes where the server sends it, as long as that is encrypted too.
pub fn rest(url: &str, from: u64, leash: &Arc<Leash>, mut more: impl FnMut(bool, &[u8]) -> bool) -> Result<()> {
    let range = if from > 0 { format!("Range: bytes={from}-\r\n") } else { String::new() };
    let a = Exchange::begin("GET", url, &range, &[], true, Some(leash))?;
    // Over a connection that has died nothing comes for ever.
    unsafe { WinHttpSetOption(Some(a.request.0), WINHTTP_OPTION_RECEIVE_TIMEOUT, Some(&20_000u32.to_ne_bytes()))? };
    let goes_on = match a.code {
        200 => false,
        206 => true,
        c => return Err(Error::new(status(c), format!("HTTP {c}"))),
    };
    a.read(|b| more(goes_on, b))
}

/// Tests, and programs built to be looked into, talk to a server of their own on this computer. Nothing else may go unencrypted,
/// and nothing at all in a program that is published.
pub fn practice(url: &str) -> bool {
    cfg!(any(test, debug_assertions)) && url.starts_with("http://127.0.0.1:")
}

/// One question and its answer. What was opened last is closed first.
struct Exchange {
    request: Handle,
    _connection: Handle,
    _session: Handle,
    code: u32,
}
impl Exchange {
    fn open(method: &str, url: &str, headers: &str, body: &[u8], follow: bool) -> Result<Exchange> {
        Self::begin(method, url, headers, body, follow, None)
    }
    /// With a leash, somebody waits for an answer that takes its time.
    fn begin(method: &str, url: &str, headers: &str, body: &[u8], follow: bool, leash: Option<&Arc<Leash>>) -> Result<Exchange> {
        unsafe {
            let wide: Vec<u16> = url.encode_utf16().collect();
            // A length of 0 tells WinHTTP to look for a terminating NUL, which wide does not have.
            if wide.is_empty() {
                return Err(E_INVALIDARG.into());
            }
            let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
            WinHttpCrackUrl(&wide, 0, &mut u)?;
            // Nothing the shell fetches has a reason to travel unencrypted.
            let secure = u.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
            if !secure && !practice(url) {
                return Err(E_INVALIDARG.into());
            }
            let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
            // SAFETY: the host pointer lies inside wide, which outlives this block.
            let after = u.lpszHostName.0.offset_from(wide.as_ptr()) as usize + u.dwHostNameLength as usize;
            let path = HSTRING::from_wide(&request_path(&wide[after..]));
            let agent = HSTRING::from(concat!("ButterSmooth/", env!("CARGO_PKG_VERSION")));
            let proxy = if secure { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY } else { WINHTTP_ACCESS_TYPE_NO_PROXY };
            let s = Handle::new(WinHttpOpen(&agent, proxy, None, None, 0))?;
            let (send, receive) = if leash.is_some() { (60_000, 300_000) } else { (5000, 10_000) };
            WinHttpSetTimeouts(s.0, 5000, 5000, send, receive)?;
            // No compression: with it, reading fails on some machines, and the documents are small.
            let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
            let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let mut r = Handle::new(WinHttpOpenRequest(c.0, &HSTRING::from(method), &path, None, None, std::ptr::null(), flags))?;
            if !follow {
                let off = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
                WinHttpSetOption(Some(r.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&off.to_ne_bytes()))?;
            }
            if let Some(l) = leash {
                r.1 = Some(l.clone());
                if !l.hold(r.0) {
                    return Err(windows::Win32::Foundation::E_ABORT.into());
                }
            }
            let mut head: Vec<u16> = headers.encode_utf16().collect();
            let n = body.len() as u32;
            let sent = WinHttpSendRequest(r.0, (!head.is_empty()).then_some(&head[..]), (n > 0).then_some(body.as_ptr() as _), n, n, 0);
            // There may be a key in it.
            crate::secret::wipe(&mut head);
            sent?;
            WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
            let (mut code, mut n) = (0u32, 4u32);
            WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
            Ok(Exchange { request: r, _connection: c, _session: s, code })
        }
    }
    /// All of it, or an error if that is more than `limit` bytes or `go_on` says no before the end.
    fn whole(&self, limit: usize, go_on: &dyn Fn() -> bool) -> Result<Vec<u8>> {
        let (mut out, mut whole) = (vec![], true);
        self.read(|b| {
            whole = out.len() + b.len() <= limit && go_on();
            if whole {
                out.extend_from_slice(b);
            }
            whole
        })?;
        if whole {
            Ok(out)
        } else {
            Err(E_INVALIDARG.into())
        }
    }
    /// Piece by piece, for as long as `more` wants another one.
    fn read(&self, mut more: impl FnMut(&[u8]) -> bool) -> Result<()> {
        let mut b = [0u8; 16384];
        // Windows says nothing when a line breaks in the middle, so what was announced is counted.
        let mut left = self.header(WINHTTP_QUERY_CONTENT_LENGTH).and_then(|n| n.trim().parse::<u64>().ok()).unwrap_or(0);
        loop {
            let mut n = 0;
            unsafe {
                // Without this question Windows waits until all of `b` is full, and who drips a byte now and then is never left.
                WinHttpQueryDataAvailable(self.request.0, &mut n)?;
                if n > 0 {
                    WinHttpReadData(self.request.0, b.as_mut_ptr() as _, n.min(b.len() as u32), &mut n)?;
                }
            }
            if n == 0 && left > 0 {
                return Err(HRESULT::from_win32(ERROR_WINHTTP_CONNECTION_ERROR).into());
            }
            left = left.saturating_sub(n as u64);
            if n == 0 || !more(&b[..n as usize]) {
                return Ok(());
            }
        }
    }
    fn header(&self, which: u32) -> Option<String> {
        self.look(which, None)
    }
    fn named(&self, name: &HSTRING) -> Option<String> {
        self.look(WINHTTP_QUERY_CUSTOM, Some(name))
    }
    fn look(&self, which: u32, name: Option<&HSTRING>) -> Option<String> {
        let mut b = [0u16; 64];
        let mut n = size_of_val(&b) as u32;
        let name = name.map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
        unsafe { WinHttpQueryHeaders(self.request.0, which, name, Some(b.as_mut_ptr() as _), &mut n, std::ptr::null_mut()) }.ok()?;
        Some(String::from_utf16_lossy(&b[..(n as usize / 2).min(b.len())]))
    }
}

/// What follows the host in a URL, as the path of a request: `:port` is dropped, a missing path
/// becomes `/` (also before a query), and the `#fragment` is never sent.
fn request_path(rest: &[u16]) -> Vec<u16> {
    let rest = rest.strip_prefix(&[b':' as u16]).map_or(rest, |r| {
        let n = r.iter().take_while(|c| (b'0' as u16..=b'9' as u16).contains(c)).count();
        &r[n..]
    });
    let rest = &rest[..rest.iter().position(|c| *c == b'#' as u16).unwrap_or(rest.len())];
    let mut out = vec![];
    if rest.first() != Some(&(b'/' as u16)) {
        out.push(b'/' as u16);
    }
    out.extend_from_slice(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn path(s: &str) -> String {
        String::from_utf16(&request_path(&s.encode_utf16().collect::<Vec<_>>())).unwrap()
    }
    #[test]
    fn a_missing_path_is_the_root() {
        assert_eq!(path(""), "/");
        assert_eq!(path("?ics=1"), "/?ics=1");
        assert_eq!(path(":8443"), "/");
        assert_eq!(path(":8443?x=1#f"), "/?x=1");
    }
    #[test]
    fn paths_stay_and_fragments_go() {
        assert_eq!(path("/a/b?x=1#frag"), "/a/b?x=1");
        assert_eq!(path(":443/cal.ics#top"), "/cal.ics");
    }
    /// A repository on GitHub that has a new name answers at its old address with where it is now.
    #[test]
    fn goes_along_when_something_has_moved() {
        use std::io::{BufRead, BufReader, Write};
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", door.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut s in door.incoming().flatten() {
                let mut head = BufReader::new(s.try_clone().unwrap()).lines().map_while(|l| l.ok()).take_while(|l| !l.is_empty());
                let first = head.next().unwrap_or_default();
                head.for_each(drop);
                let (code, more, body) = if first.contains("/before/") { ("301 Moved Permanently", "Location: /now/latest\r\n", "moved") } else { ("200 OK", "", "the newest") };
                let _ = write!(s, "HTTP/1.1 {code}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        assert_eq!(get(&format!("{at}/before/latest")).unwrap(), "the newest");
    }
    /// A server that answers everybody like this, and then hangs up.
    fn serves(say: impl Fn(&mut std::net::TcpStream) + Send + 'static) -> String {
        use std::io::{BufRead, BufReader};
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/", door.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut s in door.incoming().flatten() {
                BufReader::new(s.try_clone().unwrap()).lines().map_while(|l| l.ok()).take_while(|l| !l.is_empty()).for_each(drop);
                say(&mut s);
            }
        });
        at
    }
    #[test]
    fn half_a_document_is_none() {
        use std::io::Write;
        let long = serves(|s| _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: 50000\r\nConnection: close\r\n\r\n{}", "x".repeat(50_000)));
        assert_eq!(fetch(&long, 50_000, TIME).unwrap().len(), 50_000);
        assert!(fetch(&long, 49_999, TIME).is_err(), "more than anybody asked for, and the end is missing");
        let short = serves(|s| _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: 50000\r\nConnection: close\r\n\r\nxxx"));
        assert!(fetch(&short, 50_000, TIME).is_err(), "it hung up in the middle");
    }
    #[test]
    fn a_server_that_never_ends_is_left() {
        use std::io::Write;
        let slow = serves(|s| {
            let _ = write!(s, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
            while s.write_all(b"x").is_ok() {
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let begun = Instant::now();
        assert!(fetch(&slow, 50_000, Duration::from_millis(300)).is_err());
        assert!(begun.elapsed() < Duration::from_secs(5), "{:?}", begun.elapsed());
    }
    #[test]
    fn only_https_is_fetched() {
        assert!(fetch("http://example.com/a", 10, TIME).is_err());
        assert!(fetch("", 10, TIME).is_err());
    }
}
