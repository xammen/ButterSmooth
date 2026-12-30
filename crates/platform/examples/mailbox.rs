//! A mailbox that is only played: a small IMAP server on this PC, with messages that are made up. The tests talk to it, and
//! a build for trying things out can: `cargo run -p smooth-platform --example mailbox -- 1430`, then start that with
//! `SMOOTH_REHEARSE_MAIL=1430`. It behaves like Google's, down to the names of its folders, or like a plain one.
#![allow(dead_code)]
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Message {
    pub uid: u32,
    pub seen: bool,
    pub deleted: bool,
    pub at: String,
    pub source: String,
    /// How Google has sorted it, in the words of its search field.
    pub category: Option<&'static str>,
}
pub struct Mailbox {
    /// The inbox first.
    pub folders: Vec<(&'static str, &'static str, Vec<Message>)>,
    pub able: &'static str,
    pub refuses: Option<&'static str>,
    /// The next command that begins like this does not work, once.
    pub trips: Option<&'static str>,
    /// Not once but every time.
    pub always: bool,
    /// How long it thinks before every answer.
    pub slow: Duration,
    /// How long after a message has come those that wait in `IDLE` hear of it. Whoever asks is told at once.
    pub late: Duration,
    /// When the last one came.
    pub came: Instant,
    /// Forgets what was sent together with the end of an `IDLE`, as some servers do.
    pub forgets: bool,
    /// Never answers a command that begins like this, or hangs up on it.
    pub mute: Option<&'static str>,
    pub drops: Option<&'static str>,
    /// With the next command that begins like this a mail comes that says so.
    pub brings: Option<(&'static str, String)>,
    /// Does not know what is in none of the categories.
    pub poor: bool,
    pub said: Vec<String>,
    /// How many bytes it had sent when each of these was said.
    pub before: Vec<usize>,
    /// How many bytes it has sent.
    pub sent: usize,
    pub next: u32,
}
pub type Shared = Arc<Mutex<Mailbox>>;

impl Mailbox {
    pub fn google() -> Mailbox {
        Mailbox {
            folders: vec![
                ("INBOX", "\\HasNoChildren", vec![]),
                ("[Gmail]/Tous les messages", "\\All \\HasNoChildren", vec![]),
                ("[Gmail]/Corbeille", "\\HasNoChildren \\Trash", vec![]),
                ("[Gmail]/Spam", "\\HasNoChildren \\Junk", vec![]),
            ],
            able: "IMAP4rev1 UNSELECT IDLE NAMESPACE QUOTA ID XLIST CHILDREN X-GM-EXT-1 UIDPLUS COMPRESS=DEFLATE ENABLE MOVE CONDSTORE ESEARCH UTF8=ACCEPT",
            refuses: None,
            trips: None,
            always: false,
            slow: Duration::ZERO,
            late: Duration::ZERO,
            came: Instant::now(),
            forgets: false,
            mute: None,
            drops: None,
            brings: None,
            poor: false,
            said: vec![],
            before: vec![],
            sent: 0,
            next: 1,
        }
    }
    pub fn plain() -> Mailbox {
        Mailbox { folders: vec![("INBOX", "", vec![]), ("INBOX.Trash", "", vec![]), ("INBOX.Junk", "", vec![])], able: "IMAP4rev1 UIDPLUS", ..Self::google() }
    }
    pub fn put(&mut self, from: &str, subject: &str, at: &str, seen: bool, rest: &str) -> u32 {
        let uid = self.next;
        self.next += 1;
        let source = format!("From: {from}\r\nTo: <moi@exemple.fr>\r\nSubject: {subject}\r\nMessage-ID: <{uid}@exemple.fr>\r\n{rest}");
        self.folders[0].2.push(Message { uid, seen, deleted: false, at: at.into(), source, category: None });
        self.came = Instant::now();
        uid
    }
    /// The last one was sorted like this by Google.
    pub fn sorted(&mut self, category: &'static str) {
        self.folders[0].2.last_mut().unwrap().category = Some(category);
    }
    /// The last one goes to the folder with the spam.
    pub fn as_junk(&mut self) {
        let m = self.folders[0].2.pop().unwrap();
        self.folders.last_mut().unwrap().2.push(m);
    }
}

/// Listen on this port, or on any that is free. Returns which.
pub fn serve(port: u16, mailbox: Shared) -> u16 {
    let door = TcpListener::bind(("127.0.0.1", port)).expect("the port is taken");
    let port = door.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for guest in door.incoming().flatten() {
            let mailbox = mailbox.clone();
            std::thread::spawn(move || talk(guest, &mailbox));
        }
    });
    port
}

/// The same server, but far away: `trip` is how long a word takes there and its answer back, and `rate` how many bytes come in a
/// millisecond. Returns the port on this side. What is said without waiting for an answer travels together, as it does on the net.
pub fn far(port: u16, trip: Duration, rate: usize) -> u16 {
    fn carry(mut from: TcpStream, mut to: TcpStream, way: Duration, rate: usize) {
        let (tx, rx) = std::sync::mpsc::channel::<(Instant, Vec<u8>)>();
        std::thread::spawn(move || {
            for (due, bytes) in rx {
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                for piece in bytes.chunks(1400) {
                    if to.write_all(piece).is_err() {
                        return;
                    }
                    if rate < 1 << 20 {
                        std::thread::sleep(Duration::from_secs_f64(piece.len() as f64 / rate as f64 / 1000.0));
                    }
                }
            }
            let _ = to.shutdown(std::net::Shutdown::Both);
        });
        let mut b = [0; 65536];
        while let Ok(n @ 1..) = from.read(&mut b) {
            if tx.send((Instant::now() + way, b[..n].to_vec())).is_err() {
                return;
            }
        }
    }
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = door.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for guest in door.incoming().flatten() {
            let Ok(host) = TcpStream::connect(("127.0.0.1", port)) else { return };
            for s in [&guest, &host] {
                let _ = s.set_nodelay(true);
            }
            let (a, b) = (guest.try_clone().unwrap(), host.try_clone().unwrap());
            std::thread::spawn(move || carry(guest, host, trip / 2, usize::MAX));
            std::thread::spawn(move || carry(b, a, trip / 2, rate));
        }
    });
    at
}
/// A code as services send it: a short text, and the same as a page of about `long` bytes.
pub fn code_mail(code: &str, long: usize) -> String {
    const LINE: &str = "<p style=\"margin:0;padding:0\">Merci de votre confiance.</p>\r\n";
    let page = format!("<html><body><p>Votre code de connexion :</p><h1>{code}</h1>{}</body></html>", LINE.repeat(long / LINE.len()));
    let part = |kind: &str, what: &str| format!("--b\r\nContent-Type: text/{kind}; charset=utf-8\r\n\r\n{what}\r\n");
    let text = part("plain", &format!("Votre code de connexion : {code}\r\n"));
    format!("MIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=\"b\"\r\n\r\n{text}{}--b--\r\n", part("html", &page))
}

fn fetched(m: &Message, count: usize, what: &str) -> Vec<u8> {
    let flags = [("\\Seen", m.seen), ("\\Deleted", m.deleted)].iter().filter(|f| f.1).map(|f| f.0).collect::<Vec<_>>().join(" ");
    if !what.contains("BODY") {
        return format!("* {count} FETCH (UID {} FLAGS ({flags}))\r\n", m.uid).into_bytes();
    }
    let fields = what.split_once("HEADER.FIELDS (").and_then(|x| Some(x.1.split_once(')')?.0));
    let body = if let Some(fields) = fields {
        let head = m.source.split("\r\n\r\n").next().unwrap_or("");
        // A line that begins with a space belongs to the one before.
        let mut wanted = false;
        let mut kept = String::new();
        for l in head.split("\r\n") {
            if !l.starts_with(' ') {
                wanted = l.split_once(':').is_some_and(|(k, _)| fields.split(' ').any(|f| f.eq_ignore_ascii_case(k)));
            }
            if wanted {
                kept += &format!("{l}\r\n");
            }
        }
        kept + "\r\n"
    } else {
        m.source.clone()
    };
    let most = what.split_once("<0.").and_then(|x| x.1.split_once('>')?.0.parse().ok()).unwrap_or(usize::MAX);
    let body = &body.as_bytes()[..body.len().min(most)];
    let name = fields.map_or("BODY[]<0>".into(), |f| format!("BODY[HEADER.FIELDS ({f})]"));
    let mut out = format!("* {count} FETCH (UID {} FLAGS ({flags}) INTERNALDATE \"{}\" {name} {{{}}}\r\n", m.uid, m.at, body.len()).into_bytes();
    out.extend(body);
    out.extend(b")\r\n");
    out
}

/// Is this number among `3:5,9,12:*`?
fn within(which: &str, n: u32) -> bool {
    which.split(',').any(|r| {
        let (from, to) = r.split_once(':').unwrap_or((r, r));
        (from.parse().unwrap_or(0)..=to.parse().unwrap_or(u32::MAX)).contains(&n)
    })
}
/// Which of them these are: `3:*` counted from the first, or `UID 5:9` by their numbers.
fn among(all: &[Message], words: &[&str]) -> Vec<u32> {
    let by_uid = words[0] == "UID";
    let which = words[by_uid as usize];
    all.iter().enumerate().filter(|(i, m)| within(which, if by_uid { m.uid } else { *i as u32 + 1 })).map(|x| x.1.uid).collect()
}

fn talk(mut guest: TcpStream, mailbox: &Shared) -> Option<()> {
    guest.set_nodelay(true).ok()?;
    guest.write_all(b"* OK a mailbox that is only played\r\n").ok()?;
    let mut lines = BufReader::new(guest.try_clone().ok()?);
    let mut writable = false;
    // The folder that is open.
    let mut here = 0;
    // What this guest has been told is in the inbox.
    let mut told: Vec<(u32, bool)> = vec![];
    let state = |m: &Mailbox, here: usize| m.folders[here].2.iter().map(|m| (m.uid, m.seen)).collect::<Vec<_>>();
    // What has changed since, the way servers say it.
    let news = |told: &mut Vec<(u32, bool)>, m: &Mailbox, here: usize| {
        let all = &m.folders[here].2;
        let mut out = String::new();
        while let Some(i) = told.iter().position(|t| !all.iter().any(|x| x.uid == t.0)) {
            told.remove(i);
            out += &format!("* {} EXPUNGE\r\n", i + 1);
        }
        for (i, x) in all.iter().enumerate() {
            match told.get_mut(i) {
                Some(t) if t.1 != x.seen => {
                    t.1 = x.seen;
                    out += &format!("* {} FETCH (FLAGS ({}))\r\n", i + 1, if x.seen { "\\Seen" } else { "" });
                }
                Some(_) => {}
                None => told.push((x.uid, x.seen)),
            }
        }
        if out.is_empty() && told.is_empty() {
            out
        } else {
            out + &format!("* {} EXISTS\r\n", told.len())
        }
    };
    loop {
        let mut line = String::new();
        if lines.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        let (tag, command) = line.split_once(' ').unwrap_or((line, ""));
        let slow = mailbox.lock().unwrap().slow;
        std::thread::sleep(slow);
        let mut m = mailbox.lock().unwrap();
        let login = command.starts_with("LOGIN");
        let sent = m.sent;
        m.before.push(sent);
        m.said.push(if login { "LOGIN".into() } else { command.to_string() });
        if m.drops.take_if(|d| command.starts_with(*d)).is_some() {
            return None;
        }
        if let Some((_, rest)) = m.brings.take_if(|b| command.starts_with(b.0)) {
            m.put("Acme <a@acme.example>", "Bienvenue", "27-Dec-2026 11:00:00 +0100", false, &rest);
        }
        if m.mute.is_some_and(|d| command.starts_with(d)) {
            continue;
        }
        let mut out: Vec<u8> = vec![];
        let mut end = "OK done".to_string();
        let words: Vec<&str> = command.split(' ').collect();
        match words[..] {
            _ if m.trips.is_some_and(|t| command.starts_with(t)) => {
                m.trips = m.trips.filter(|_| m.always);
                end = "NO [UNAVAILABLE] not now".into();
            }
            ["LOGIN", ..] => {
                if let Some(why) = m.refuses {
                    end = format!("NO {why}");
                }
            }
            ["CAPABILITY"] => out.extend(format!("* CAPABILITY {}\r\n", m.able).bytes()),
            ["SELECT" | "EXAMINE", ..] => {
                let name = command.split_once(' ')?.1.trim_matches('"');
                match m.folders.iter().position(|f| f.0 == name) {
                    Some(at) => {
                        (writable, here) = (words[0] == "SELECT", at);
                        told = state(&m, here);
                        out.extend(format!("* {} EXISTS\r\n* 0 RECENT\r\n* OK [UIDVALIDITY {}] one\r\n* OK [UIDNEXT {}] next\r\n", told.len(), 7 + here, m.next).bytes());
                        end = format!("OK [READ-{}] done", if writable { "WRITE" } else { "ONLY" });
                    }
                    None => end = "NO [NONEXISTENT] no such folder".into(),
                }
            }
            ["UID", "SEARCH", ..] if m.poor && command.contains(" X-GM-RAW \"-") => end = "BAD Could not parse command".into(),
            ["UID", "SEARCH", ref what @ ..] if m.able.contains("X-GM-EXT-1") => {
                let raw = command.split_once("X-GM-RAW \"")?.1.trim_end_matches('"');
                let counts = command.contains("RETURN (COUNT) UNSEEN");
                let found = if counts { m.folders[here].2.iter().filter(|x| !x.seen).map(|x| x.uid).collect() } else { among(&m.folders[here].2, what) };
                // `a OR b`, or `-a -b` for what is in none of them.
                let fits = |x: &Message| match raw.starts_with('-') {
                    true => raw.split(' ').all(|r| x.category.is_none_or(|c| r.strip_prefix("-category:") != Some(c))),
                    false => x.category.is_some_and(|c| raw.split(" OR ").any(|r| r.strip_prefix("category:") == Some(c))),
                };
                let kinds: std::collections::HashMap<u32, bool> = m.folders[here].2.iter().map(|x| (x.uid, fits(x))).collect();
                let found: Vec<u32> = found.into_iter().filter(|u| kinds[u]).collect();
                let said = match counts {
                    true => format!("* ESEARCH (TAG \"{tag}\") UID COUNT {}\r\n", found.len()),
                    false => format!("* SEARCH{}\r\n", found.iter().map(|u| format!(" {u}")).collect::<String>()),
                };
                out.extend(said.bytes());
            }
            ["LIST", ..] => {
                for (name, flags, _) in &m.folders {
                    out.extend(format!("* LIST ({flags}) \"{}\" \"{name}\"\r\n", if name.contains('.') { '.' } else { '/' }).bytes());
                }
            }
            ["FETCH", which, ..] => {
                for (i, x) in m.folders[here].2.iter().enumerate().filter(|(i, _)| within(which, *i as u32 + 1)) {
                    out.extend(fetched(x, i + 1, command));
                }
            }
            ["UID", "FETCH", which, ..] => {
                let peeks = command.contains("PEEK");
                for (i, x) in m.folders[here].2.iter_mut().enumerate().filter(|(_, x)| within(which, x.uid)) {
                    x.seen |= !peeks;
                    out.extend(fetched(x, i + 1, command));
                }
            }
            ["UID", "STORE" | "MOVE" | "COPY" | "EXPUNGE", ..] if !writable => end = "NO [READ-ONLY] not in here".into(),
            ["UID", "STORE", which, how, ref flags @ ..] => {
                let uid: u32 = which.parse().ok()?;
                let flags = flags.join(" ");
                for x in m.folders[here].2.iter_mut().filter(|x| x.uid == uid) {
                    let on = how.starts_with('+');
                    x.seen = if flags.contains("\\Seen") { on } else { x.seen };
                    x.deleted = if flags.contains("\\Deleted") { on } else { x.deleted };
                }
                // Whoever has said it knows already.
                told = told.iter().map(|t| (t.0, m.folders[here].2.iter().find(|x| x.uid == t.0).map_or(t.1, |x| x.seen))).collect();
            }
            ["UID", how @ ("MOVE" | "COPY"), which, ..] => {
                let uid: u32 = which.parse().ok()?;
                let to = command.splitn(4, ' ').nth(3)?.trim_matches('"').to_string();
                match (m.folders.iter().position(|f| f.0 == to), m.folders[here].2.iter().position(|x| x.uid == uid)) {
                    (Some(to), Some(at)) => {
                        let mut x = if how == "MOVE" { m.folders[here].2.remove(at) } else { m.folders[here].2[at].clone() };
                        if to == 0 {
                            x.uid = m.next;
                            m.next += 1;
                        }
                        m.folders[to].2.push(x);
                    }
                    (None, _) => end = "NO [TRYCREATE] no such folder".into(),
                    _ => {}
                }
                out.extend(news(&mut told, &m, here).bytes());
            }
            ["UID", "EXPUNGE", which] => {
                let uid: u32 = which.parse().ok()?;
                m.folders[here].2.retain(|x| x.uid != uid || !x.deleted);
                out.extend(news(&mut told, &m, here).bytes());
            }
            ["NOOP"] => out.extend(news(&mut told, &m, here).bytes()),
            ["STATUS", "INBOX", "(UIDNEXT)"] => out.extend(format!("* STATUS \"INBOX\" (UIDNEXT {})\r\n", m.next).bytes()),
            ["IDLE"] => {
                drop(m);
                guest.write_all(b"+ idling\r\n").ok()?;
                lines.get_ref().set_read_timeout(Some(Duration::from_millis(20))).ok()?;
                let mut heard = String::new();
                loop {
                    let mut byte = [0];
                    match lines.read(&mut byte) {
                        Ok(0) => return None,
                        Ok(_) => heard.push(byte[0] as char),
                        Err(_) => {
                            let more = {
                                let m = mailbox.lock().unwrap();
                                if told == state(&m, here) || m.came.elapsed() < m.late {
                                    String::new()
                                } else {
                                    news(&mut told, &m, here)
                                }
                            };
                            guest.write_all(more.as_bytes()).ok()?;
                        }
                    }
                    if heard.ends_with("\r\n") {
                        break;
                    }
                }
                lines.get_ref().set_read_timeout(None).ok()?;
                if mailbox.lock().unwrap().forgets {
                    // All that has come so far.
                    std::thread::sleep(Duration::from_millis(20));
                    let n = lines.buffer().len();
                    lines.consume(n);
                }
                m = mailbox.lock().unwrap();
                end = if heard.trim() == "DONE" { "OK done".into() } else { "BAD what?".into() };
            }
            _ => end = "BAD I do not know that".into(),
        }
        out.extend(format!("{tag} {end}\r\n").bytes());
        m.sent += out.len();
        drop(m);
        // In pieces, as the net does it.
        for piece in out.chunks(701) {
            guest.write_all(piece).ok()?;
        }
    }
}

/// A morning's worth of made-up mail.
pub fn morning(m: &mut Mailbox) {
    let html = |s: &str| format!("Content-Type: text/html; charset=utf-8\r\n\r\n<html><body>{s}</body></html>\r\n");
    m.put(
        "Alliance locative <contact@exemple.fr>",
        "Votre quittance de loyer pour novembre",
        "25-Dec-2026 18:20:00 +0100",
        true,
        &html("<p>Bonjour,</p><p>Vous trouverez votre quittance en pièce jointe.</p>"),
    );
    m.put(
        "Banque du Rhône <info@banque.exemple>",
        "Votre relevé de compte est disponible",
        "26-Dec-2026 10:05:00 +0100",
        true,
        &html("<h1>Votre relevé</h1><p>Il est <a href=\"https://banque.exemple/releve\">dans votre espace</a>.</p>"),
    );
    m.put(
        "Élodie Marchand <elodie@exemple.fr>",
        "Les photos de dimanche",
        "27-Dec-2026 08:12:00 +0100",
        true,
        "Content-Type: text/plain; charset=utf-8\r\n\r\nCoucou,\r\n\r\nelles sont là : https://photos.exemple.fr/dimanche\r\n\r\nBises\r\n",
    );
    m.put("Acme <no-reply@acme.example>", "Votre code de connexion", "27-Dec-2026 09:40:00 +0100", false, &html("<p>Votre code de connexion :</p><h1>482913</h1><p>Il expire dans 10 minutes.</p>"));
}

/// So many of all sorts, as they lie in a mailbox that is used. Every tenth is from somebody.
pub fn all_sorts(m: &mut Mailbox, n: usize) {
    const LEAVES: &str = "List-Unsubscribe: <https://courrier.exemple/u/3f9c2a7e5b1d4c8890ab>,\r\n <mailto:u@courrier.exemple>\r\nList-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n";
    for i in 0..n {
        let (from, subject, more, category) = match i % 10 {
            0 => ("Élodie Marchand <elodie@exemple.fr>", "On se voit samedi ?", "", None),
            1 | 4 | 7 => ("Maison Verte <bonjour@maisonverte.exemple>", "Les nouveautés de la semaine", LEAVES, Some("promotions")),
            2 | 5 => ("LinkedIn <messages-noreply@linkedin.com>", "Vous avez 3 nouvelles invitations", LEAVES, Some("social")),
            3 => ("Club photo <club@liste.exemple>", "[club] Sortie de dimanche", "List-Id: <club.liste.exemple>\r\nList-Post: <mailto:club@liste.exemple>\r\nPrecedence: list\r\n", Some("forums")),
            _ => ("Colis Rapide <suivi@colisrapide.exemple>", "Votre colis est en route", LEAVES, Some("updates")),
        };
        m.put(from, subject, "26-Dec-2026 10:00:00 +0100", i % 3 > 0, &format!("{more}\r\nBonjour\r\n"));
        m.folders[0].2.last_mut().unwrap().category = category;
    }
}

/// An inbox in which nearly all wants to sell something: of ten mails nine are advertising, or say so of themselves, and one is from
/// somebody. One of three was not read.
pub fn mostly_shops(m: &mut Mailbox, n: usize) {
    for i in 0..n {
        let (from, subject, more, category) = match i % 10 {
            0 => ("Élodie Marchand <elodie@exemple.fr>", "On se voit samedi ?", "", None),
            _ => (
                "Maison Verte <bonjour@maisonverte.exemple>",
                "Les nouveautés de la semaine",
                "List-Unsubscribe: <https://courrier.exemple/u/3f9c2a7e5b1d4c8890ab>\r\nList-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n",
                Some("promotions"),
            ),
        };
        m.put(from, subject, "26-Dec-2026 10:00:00 +0100", i % 3 > 0, &format!("{more}\r\nBonjour\r\n"));
        m.folders[0].2.last_mut().unwrap().category = category;
    }
}

fn main() {
    let port = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(1430);
    let mailbox = Arc::new(Mutex::new(Mailbox::google()));
    morning(&mut mailbox.lock().unwrap());
    println!("listening on {}; every line typed here is a new mail", serve(port, mailbox.clone()));
    for line in std::io::stdin().lines().map_while(Result::ok) {
        mailbox.lock().unwrap().put("Camille Durand <camille@exemple.fr>", &line, "27-Dec-2026 12:00:00 +0100", false, "\r\nBonjour\r\n");
    }
    loop {
        std::thread::park();
    }
}
