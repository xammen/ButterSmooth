//! Every parser gets damaged versions of what it expects. None may panic or run for long: what
//! they read comes from the network, from other programs and from people.
use smooth_core::date::Date;
use smooth_core::*;

/// Small and repeatable (xorshift).
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

fn damage(seed: &str, d: &mut Dice) -> String {
    const BITS: &[&str] = &["€", "ż", "😀", "\u{0}", "\u{301}", "-", "9999999999999999999", "\"", ":", ";", "=", ",", "\n", "", " ", "0", "{", "[", "(", "^", "e", "."];
    let mut c: Vec<char> = seed.chars().collect();
    for _ in 0..1 + d.roll(4) {
        let at = d.roll(c.len() + 1);
        match d.roll(4) {
            0 => c.truncate(at),
            1 if at < c.len() => drop(c.remove(at)),
            2 if at < c.len() => {
                let to = (at + d.roll(12)).min(c.len());
                let piece: Vec<char> = c[at..to].to_vec();
                c.splice(at..at, piece);
            }
            _ => drop(c.splice(at..at, BITS[d.roll(BITS.len())].chars())),
        }
    }
    c.into_iter().collect()
}

fn feed(seeds: &[&str], mut f: impl FnMut(&str)) {
    let mut d = Dice(0x9E37_79B9_7F4A_7C15);
    for s in seeds {
        f(s);
        for _ in 0..4000 {
            f(&damage(s, &mut d));
        }
    }
}

#[test]
fn mail_replies_and_mime() {
    let mut dice = Dice(1234567);
    feed(
        &[
            "Subject: =?utf-8?Q?login_code?=\r\nContent-type: multipart/alternative; boundary=x\r\n\r\n--x\r\nContent-Type: text/html\r\n\r\n<p>&#49;23456</p>",
            "Content-Transfer-Encoding: quoted-printable\n\n=FF=00",
            "From: Acme <a@acme.example>\r\nSubject: Verify your e-mail\r\nContent-Type: text/html\r\n\r\n<div style=\"font-size:0px\"><p style=\"font-size:16px\">Please verify your email address.</p><a href=\"https://acme.example/v?token=eyJhbGciOiJIUzI1NiJ9&amp;a=b\">Verify email</a></div>",
            "From: Żółw <a@acme.example>\r\nSubject: メールアドレスの確認\r\n\r\nメールアドレスを確認する:\r\nhttps://acme.example/v?token=eyJhbGciOiJIUzI1NiJ9 (https://acme.example/é)\r\n",
        ],
        |value| {
            let mut session = mail::Session::default();
            let mut body = value.as_bytes().to_vec();
            let pos = dice.roll(body.len() + 1);
            body.insert(pos, dice.roll(256) as u8);
            let prefix = format!("* OK\nL OK\nC OK\n* OK [UIDNEXT 1]\nE OK\n* 1 EXISTS\n* 1 FETCH (UID 1 BODY[] {{{}}}\n", body.len());
            if let Some(p) = letter::Letter::read(&body).pass {
                // Whatever becomes of it, it leads to a house that can be shown.
                assert!(p.to().starts_with("https://") && p.short(20).chars().count() <= 20 && p.house().contains('.') && p.house().is_ascii(), "{value}");
            }
            let _ = session.receive(prefix.as_bytes());
            let _ = session.receive(&body);
            let _ = session.receive(b")\nF OK\n");
            let _ = session.receive(&body);
        },
    );
}

#[test]
fn calendars() {
    let (from, to) = (Date::new(2026, 12, 1), Date::new(2027, 2, 1));
    feed(
        &[
            "BEGIN:VEVENT\nUID:a\nSUMMARY:Stand\\, up\nDTSTART;TZID=Europe/Warsaw:20261130T093000\nDTEND:20261130T100000Z\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,-1FR;UNTIL=20270101\nEXDATE:20261225T093000\nEND:VEVENT",
            "BEGIN:VEVENT\nSUMMARY:x\nDTSTART;VALUE=DATE:19900315\nDURATION:P1DT2H\nRRULE:FREQ=MONTHLY;COUNT=400;BYDAY=2TU\nRECURRENCE-ID:20261223T093000\nEND:VEVENT",
            "BEGIN:VEVENT\nUID:a\nDTSTART:20260101T090000\nRRULE:FREQ=YEARLY;INTERVAL=2;BYWEEKNO=1,-1,53;BYDAY=MO;WKST=SU\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID;RANGE=THISANDFUTURE:20261228T090000\nDTSTART:20261230T100000\nDURATION:PT1H\nEND:VEVENT",
            "BEGIN:VEVENT\nDTSTART:20260101T090000\nRRULE:FREQ=HOURLY;INTERVAL=5;BYHOUR=9,10,14;BYMINUTE=0,30;BYYEARDAY=-1,1,200;BYSETPOS=-1,2;BYMONTHDAY=-1,1\nEND:VEVENT",
            "BEGIN:VEVENT\nDTSTART:20260101\nRRULE:FREQ=DAILY\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20240229\nRRULE:FREQ=YEARLY\nEND:VEVENT",
            "BEGIN:VCALENDAR\nBEGIN:VTIMEZONE\nTZID:A\nBEGIN:STANDARD\nDTSTART:16010101T020000\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\nEND:STANDARD\nBEGIN:DAYLIGHT\nDTSTART:19700308T020000\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\nRDATE:20260308T020000\nEND:DAYLIGHT\nEND:VTIMEZONE\nBEGIN:VEVENT\nDTSTART;TZID=\"A\":20261130T093000\nRRULE:FREQ=WEEKLY;UNTIL=20270101T000000Z\nEND:VEVENT",
        ],
        |t| drop(ics::events(t, from, to, &|x| x + 3600)),
    );
}

#[test]
fn network_answers() {
    feed(&[r#"{"results":[{"name":"London","latitude":51.5,"longitude":-0.1,"country":"UK","admin1":"England"}]}"#], |t| drop(feeds::towns(t)));
    feed(
        &[
            r#"{"current":{"temperature_2m":1.5,"apparent_temperature":-2,"relative_humidity_2m":80,"wind_speed_10m":12,"weather_code":3,"is_day":1},"hourly":{"time":["2026-12-24T00:00"],"temperature_2m":[1],"weather_code":[61],"precipitation_probability":[40]},"daily":{"time":["2026-12-24"],"temperature_2m_min":[0],"temperature_2m_max":[4],"weather_code":[0]}}"#,
        ],
        |t| drop(feeds::weather(t)),
    );
    feed(&[r#"<td data-date="2026-12-24" id="c-1" data-level="2"></td><tool-tip for="c-1">13 contributions on December 24th.</tool-tip>"#], |t| drop(feeds::contributions(t)));
    feed(&["\"libraryfolders\"\n{\n \"0\"\n {\n  \"path\"\t\t\"C:\\\\Games\"\n }\n}"], |t| assert!(feeds::vdf(t, "path").len() < 100));
}

#[test]
fn releases() {
    feed(
        &[
            r##"{"tag_name":"v0.3.0","html_url":"https://github.com/xammen/ButterSmooth/releases/tag/v0.3.0","body":"Hi\n## New\n- **a** [b](c) `d`\n  e","assets":[{"name":"smooth.exe","size":3000000,"digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","url":"https://api.github.com/repos/xammen/ButterSmooth/releases/assets/1","browser_download_url":"https://github.com/xammen/ButterSmooth/releases/download/v0.3.0/ButterSmooth.exe"}]}"##,
        ],
        |t| drop(release::read(t)),
    );
}

#[test]
fn plan_limits() {
    let look = |p: usage::Plan| {
        for w in &p.windows {
            let _ = (w.current(1_782_290_000), w.runs_out(1_782_290_000), w.gone(1_782_290_000));
        }
        let _ = p.main(Default::default(), 1_782_290_000);
    };
    feed(&[r#"{"rate_limits":{"five_hour":{"used_percentage":58.2,"resets_at":1782300000},"seven_day":{"used_percentage":34,"resets_at":1782900000}},"model":{"display_name":"x"}}"#], |t| {
        usage::claude(t, 1_782_290_000).into_iter().for_each(look)
    });
    feed(&[r#"{"version":2,"samples":[{"t":1782280000000,"org":"x","u":{"fh":9,"sd":28}},{"t":1782289000000,"org":"x","u":{"fh":12,"sd":28}}]}"#], |t| {
        usage::claude_app(t, 1_782_290_000).into_iter().for_each(look)
    });
    feed(
        &[
            r#"{"displayName":"Work","driver":"cursor","instanceId":"cursor_work","enabled":true,"usageLimits":{"checkedAt":"2026-12-24T21:05:33.309Z","windows":[{"label":"Overall","usedPercent":66.6,"resetsAt":"2027-01-16T12:10:54.000Z","windowDurationMins":44640}],"resetCredits":{"availableCount":1}}}"#,
            r#"[{"name":"Budget","windows":[{"label":"Tokens","used":40,"of":200,"resets_at":"2027-02-01T00:00:00+02:00","minutes":43200}]}]"#,
        ],
        |t| usage::own(t, "file", 0).into_iter().for_each(look),
    );
    feed(&[r#"<toast><visual><image placement="appLogoOverride" hint-crop="circle" src="file:///C%3A/a%C4%85.png"/></visual></toast>"#], |t| drop(smooth_core::toast::face(t)));
    feed(&[r#"<toast activationType="protocol" launch="ms-settings:a&amp;b"><visual/></toast>"#], |t| drop(smooth_core::toast::link(t)));
    feed(
        &[
            r#"{"timestamp":"2026-12-24T10:00:00Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":81.0,"window_minutes":300,"resets_at":1782300000},"secondary":{"used_percent":61.0,"window_minutes":10080,"resets_in_seconds":4000},"plan_type":"plus"}}}"#,
        ],
        |t| drop(usage::codex(t, 0)),
    );
}

#[test]
fn typed_text() {
    let today = Date::new(2026, 12, 24);
    feed(&["Dentist at 3 pm tomorrow", "Dentysta jutro o 15:30", "Obiad w czwartek 12.00", "1h 30m"], |t| {
        let _ = (quickadd::parse(t, today, today), quickadd::duration(t));
    });
    feed(&["2*(3+4)^2/sqrt(2)", "15% of 80", "-2^-3^2", "1,234.5+1,00,000"], |t| drop((calc::eval(t, false, false).map(calc::show), calc::eval(t, true, false), calc::eval(t, true, true))));
    feed(&["Your code is 482 913", "Kod: 4829-13, ważny 5 minut", "G-482913 is your verification code", "Votre code :\n\nM X 7 - 1 Q A\nCommande 771204"], |t| drop(codes::find(t)));
    feed(&["yt lo fi", "github.com/x?a=b", "wiki Łódź"], |t| {
        let _ = (search::score(t, "Visual Studio Code"), search::score("code", t), search::shortcut(t), search::as_url(t), search::encode(t));
    });
    let text = toml_of(&config::Config::default());
    feed(&[&text], |t| {
        let c = config::Config::parse(t);
        assert!(c.bar.order.contains(&config::Island::Apps) && (0.3..=0.95).contains(&c.look.tint));
    });
}

fn toml_of(c: &config::Config) -> String {
    let p = std::env::temp_dir().join(format!("buttersmooth-garbage-{}.toml", std::process::id()));
    c.save(&p).unwrap();
    let t = std::fs::read_to_string(&p).unwrap();
    let _ = std::fs::remove_file(p);
    t
}

#[test]
fn spotify_replies() {
    let get = |target: &str| format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:43879\r\n\r\n");
    feed(&[&get("/callback?code=abc&state=xyz"), &get("/callback?error=access_denied&state=xyz")], |t| drop(spotify::callback(t, 43879, "xyz")));
    let song = r#"{"type":"track","uri":"spotify:track:0123456789abcdefghijAB","name":"A","artists":[{"name":"B"}],"album":{"name":"C","uri":"spotify:album:0123456789abcdefghijAB","images":[{"url":"https://i.scdn.co/image/ab","width":64}]},"track_number":3,"disc_number":1}"#;
    feed(
        &[
            &format!(r#"{{"currently_playing":{song},"queue":[{song},{song}]}}"#),
            &format!(r#"{{"tracks":{{"items":[{song},null]}}}}"#),
            &format!(
                r#"{{"best_match":{{"items":[{song}]}},"albums":{{"items":[{{"type":"album","uri":"spotify:album:0123456789abcdefghijAB","name":"A","album_type":"single","release_date":"1999-01","artists":[{{"name":"B","uri":"spotify:artist:0123456789abcdefghijAB"}}]}}],"next":"n"}}}}"#
            ),
            &format!(
                r#"{{"type":"album","uri":"spotify:album:0123456789abcdefghijAB","name":"A","album_type":"single","release_date":"1999-01","artists":[{{"name":"B","uri":"spotify:artist:0123456789abcdefghijAB"}}],"tracks":{{"total":60,"next":"n","items":[{song}]}}}}"#
            ),
            &format!(r#"{{"total":9,"next":null,"items":[{{"is_local":false,"item":{song}}},{{"is_local":true,"item":{{"uri":"spotify:local:a:b:c:1","name":"L","duration_ms":1000}}}},null]}}"#),
            r#"{"items":[{"name":"P","uri":"spotify:playlist:0123456789abcdefghijAB","images":null,"owner":{"display_name":"O"}}]}"#,
            r#"{"access_token":"a","token_type":"Bearer","expires_in":3600,"refresh_token":"r","scope":"user-library-read"}"#,
            r#"{"error":{"status":429,"message":"m","reason":"QUOTA_EXCEEDED"}}"#,
            r#"{"error":"invalid_grant","error_description":"d"}"#,
            "[true]",
        ],
        |t| {
            let b = t.as_bytes();
            let (q, _) = (
                spotify::queue(b),
                (
                    spotify::playlists(7, b),
                    spotify::albums(u32::MAX, b),
                    spotify::shown("spotify:playlist:a", b),
                    spotify::named("spotify:playlist:a", b),
                    spotify::found(b),
                    spotify::liked(b),
                    spotify::tokens(b),
                ),
            );
            if let Some(q) = q {
                let _ = spotify::skips(&q, "spotify:track:0123456789abcdefghijAB", 1);
            }
            for u in ["album:0123456789abcdefghijAB", "artist:0123456789abcdefghijAB", "playlist:0123456789abcdefghijAB", "collection:tracks"].map(|k| format!("spotify:{k}")) {
                let _ = (spotify::page(&u, b), spotify::rest(&u, u32::MAX, b));
            }
            for status in [200, 400, 401, 403, 404, 429, 503] {
                let _ = (spotify::fault(status, b, None), spotify::token_fault(status, b, Some(u64::MAX)));
            }
        },
    );
    feed(&["0123456789abcdef0123456789abcdef", "spotify:track:0123456789abcdefghijAB", "https://i.scdn.co/image/ab", "https://open.spotify.com/playlist/ab?si=1"], |t| {
        let _ = (spotify::client_id(t), spotify::uri(t), spotify::picture(t), spotify::pasted(t));
    });
}

#[test]
fn the_pipe_of_discord() {
    use company::{Frames, Room, Said};
    let state = r#"{"voice_state":{"mute":false,"self_deaf":true},"user":{"id":"190320984123768832","username":"b","discriminator":"7479","avatar":"b004ec"},"nick":"Ada 😀"}"#;
    feed(
        &[
            &format!(r#"{{"cmd":"GET_SELECTED_VOICE_CHANNEL","data":{{"id":"199737254929760257","name":"General","type":2,"voice_states":[{state}]}},"nonce":"3"}}"#),
            &format!(r#"{{"cmd":"DISPATCH","data":{state},"evt":"VOICE_STATE_CREATE"}}"#),
            r#"{"cmd":"DISPATCH","data":{"user_id":"190320984123768832"},"evt":"SPEAKING_START"}"#,
            r#"{"cmd":"AUTHORIZE","data":{"code":5000,"message":"no"},"evt":"ERROR","nonce":"1"}"#,
            r#"{"access_token":"a","token_type":"Bearer","expires_in":604800,"refresh_token":"b"}"#,
        ],
        |t| {
            let b = t.as_bytes();
            let mut room = Room { id: "1".into(), name: String::new(), people: vec![] };
            match company::read(b) {
                Said::Answer(_, v) => {
                    let _ = (Room::read(&v), company::voice(&v));
                }
                Said::News(n) => room.hear(&n),
                _ => {}
            }
            assert!(room.people.iter().all(|p| company::is_picture(&p.picture) && !p.name.is_empty()));
            let _ = (company::tokens(b), company::hung_up(b), company::no_tokens(400, b, true), company::client_id(t));
            let mut f = Frames::default();
            f.push(b);
            let _ = f.take();
        },
    );
}

#[test]
fn text_fields() {
    use edit::{Move, TextBox};
    let mut d = Dice(7);
    let mut t = TextBox::new("zażółć 😀 gęślą\u{301} jaźń");
    for _ in 0..20_000 {
        let m = [Move::Left, Move::Right, Move::WordLeft, Move::WordRight, Move::Start, Move::End][d.roll(6)];
        match d.roll(6) {
            0 => t.insert(["a", "", "😀\u{301}", "x y\nz", "ż"][d.roll(5)]),
            1 => t.delete(m),
            2 => t.place(d.roll(60), d.roll(2) == 0),
            3 => t.select_all(),
            _ => t.go(m, d.roll(2) == 0),
        }
        let (a, b) = t.selection();
        assert!(a <= b && b <= t.len());
        let _ = (t.selected(), t.before(b));
    }
}

/// What somebody writes on purpose, as long as it may get: all of it has to be read at once, on a stack as small as that of a
/// thread of the shell.
fn quickly<T: Send + 'static>(what: &str, f: impl FnOnce() -> T + Send + 'static) -> T {
    let begun = std::time::Instant::now();
    let out = std::thread::Builder::new().stack_size(512 << 10).spawn(f).unwrap().join().unwrap_or_else(|_| panic!("{what}"));
    assert!(begun.elapsed().as_secs_f32() < 4.0, "{what} took {:?}", begun.elapsed());
    out
}
const LONG: usize = 60_000;
/// Over and over again, up to that length.
fn over(s: &str) -> String {
    s.repeat(LONG / s.len())
}

#[test]
fn answers_of_assistants() {
    use markdown::{inline, leads, parse, Carry, Kind};
    feed(
        &[
            "# Un **titre**\n\n1. a `b` [c](https://d.fr \"e\")\n   - [x] f\n\n> g ~~h~~\n\n| a | b |\n|:-:|--:|\n| `|` | 2 |\n\n```rust\nlet a = \"b\"; // c\n```",
            "Voir <https://a.fr/b> ou https://c.fr/d(e). *f **g*** _h_ ![i](https://j.fr)",
        ],
        |t| {
            for open in [false, true] {
                for b in parse(t, open) {
                    for l in [&b.line].into_iter().chain(if let Kind::Table(_, rows) = &b.kind { rows.iter().flatten().collect() } else { vec![] }) {
                        assert_eq!(l.spans.iter().map(|s| s.len as usize).sum::<usize>(), l.text.encode_utf16().count());
                        assert!(l.links.iter().all(|l| leads(l)));
                    }
                    if let Kind::Code(lang) = &b.kind {
                        let _ = markdown::colours(lang, &b.line.text, &mut Carry::default());
                    }
                }
            }
        },
    );
    let nested = |a: &str, b: &str| a.repeat(LONG / 24) + "x" + &b.repeat(LONG / 24);
    let all = [
        ("links in links", nested("[", "](https://a.fr)")),
        ("brackets", over("[")),
        ("brackets in brackets", nested("[", "]")),
        ("brackets that are none", over("[a](")),
        ("pictures", over("![")),
        ("angles", over("<") + ">"),
        ("addresses in angles", over("<https://a.fr ")),
        ("strokes", over("` `` ")),
        ("more and more strokes", (1..340).map(|n| "`".repeat(n) + " ").collect()),
        ("stars", over("*a **b ")),
        ("addresses", over("https://a.fr/ ")),
        ("an address with many ends", format!("https://a.fr/{}", over(")"))),
        ("quotes", over(">")),
        ("lists", over("- ")),
        ("a deep list", (0..340).map(|n| " ".repeat(n) + "- a\n").collect()),
        ("tables", over("|a\n|-\n")),
        ("strokes of the pen", over("\\")),
        ("fences", over("```\n")),
        ("one word", over("a")),
    ];
    for (what, s) in all {
        quickly(what, move || {
            for open in [false, true] {
                parse(&s, open);
                inline(&s, open);
            }
        });
    }
    // Nobody can look at a table that is wider than this, but it would fill the memory.
    let wide = format!("{}\n{}\n{}", "|a".repeat(9_000), "|-".repeat(9_000), "|\n".repeat(20_000));
    let cells = quickly("a wide table", move || parse(&wide, false).iter().map(|b| if let Kind::Table(_, rows) = &b.kind { rows.iter().map(Vec::len).sum() } else { 0 }).sum::<usize>());
    assert!(cells < 100_000, "{cells}");
    for lang in ["rust", "python", "html", "sql", "json", "css", "bash", "c"] {
        for s in ["/*", "\"", "'", "<!--", "<a ", "\\", "a", "1", "#", "--"] {
            quickly(lang, move || markdown::colours(lang, &over(s), &mut Carry::default()));
        }
    }
}

#[test]
fn links_that_are_none() {
    let bad = [
        "javascript:alert(1)",
        "file:///C:/Windows/notepad.exe",
        "file://server/share",
        "\\\\server\\share",
        "//server/share",
        "ms-settings:about",
        "search-ms:query=a",
        "data:text/html,a",
        "vbscript:a",
        "https:\\\\server\\share",
        "http:///a",
        "https://a.fr/\" --inspect",
        "https://a.fr/\u{202e}gnp.exe",
        "https://a.fr/\u{200b}b",
        "https://a.fr/\nb",
        " https://a.fr",
    ];
    for b in bad {
        assert!(!markdown::leads(b), "{b:?}");
        let html = format!("Content-Type: text/html\n\n<p>a <a href='{b}'>here</a></p>");
        for x in letter::Letter::read(html.as_bytes()).blocks {
            if let letter::Block::Link { to, .. } = x {
                assert!(markdown::leads(&to), "{b:?} became {to:?}");
            }
        }
    }
    // Words that name another address say where they really lead.
    for (md, says) in [
        ("[https://bank.fr](https://evil.com/a)", "https://bank.fr (evil.com)"),
        ("[**bank.fr**](https://bank.fr@evil.com)", "bank.fr (evil.com)"),
        ("[bank.fr](https://www.bank.fr/a)", "bank.fr"),
        ("[here](https://evil.com)", "here"),
    ] {
        assert_eq!(markdown::inline(md, false).text, says);
    }
    assert!(markdown::leads("https://a.fr/b?c=d#e") && markdown::leads("mailto:a@b.fr"));
}

/// Nothing in it turns the writing around, hides, or is a control character.
fn honest(s: &str, lines: bool) {
    let bad = |c: char| {
        c.is_control() && !(lines && c == '\n')
            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{61c}' | '\u{feff}' | '\u{ad}' | '\u{e0000}'..='\u{e007f}')
    };
    assert!(!s.contains(bad), "{:?}", s.chars().take(200).collect::<String>());
}

#[test]
fn letters_of_strangers() {
    use letter::{Block, Head, Letter};
    let see = |b: &[u8]| {
        let h = Head::read(1, 0, false, b);
        for s in [&h.name, &h.address, &h.subject, &h.id] {
            honest(s, false);
        }
        assert!(
            h.name.chars().count() <= 130 && h.address.len() <= 260 && h.subject.chars().count() <= 330 && h.id.len() <= 998,
            "{} {} {} {}",
            h.name.len(),
            h.address.len(),
            h.subject.len(),
            h.id.len()
        );
        let _ = (h.initial(), h.hue());
        let l = Letter::read(b);
        for x in &l.blocks {
            match x {
                Block::Link { text, to } => {
                    honest(text, false);
                    honest(to, false);
                    let _ = (letter::host(to), letter::pretends(text, to));
                }
                Block::Title(t) | Block::Text(t) | Block::Item(t) | Block::Quote(t) => honest(t, true),
            }
        }
        l.files.iter().for_each(|f| honest(f, false));
        assert!(l.files.len() <= 50 && l.files.iter().all(|f| f.chars().count() <= 130) && l.blocks.len() <= 400);
    };
    feed(
        &[
            "From: \"=?utf-8?B?w4lsb2RpZQ==?=\" <e@a.fr>\nSubject: a \u{202e}b\nMessage-ID: <1@a>\nContent-Type: multipart/mixed; boundary=x\n\n--x\nContent-Type: text/html; charset=windows-1252\nContent-Transfer-Encoding: quoted-printable\n\n<h1>a=\n</h1><p>b <a href=\"https://c.fr\">c.fr</a><br><br>d&#8238;&eacute;</p><ul><li>e</ul><blockquote>f</blockquote>\n--x\nContent-Disposition: attachment; filename=\"a\u{202e}fdp.exe\"\n\ng\n--x--",
            "From: a@b.fr (C)\nContent-Type: text/plain\n\nBonjour,\n> a\n- b\nhttps://c.fr/d.\n\n-- \nE",
        ],
        |t| see(t.as_bytes()),
    );
    let html = |s: String| format!("Content-Type: text/html\n\n{s}");
    let parts = |s: &str| format!("Content-Type: multipart/mixed; boundary=x\n\n{}", s.repeat(4 * LONG / s.len()));
    let all = [
        ("a name", format!("From: {} <a@b.fr>\n\n", over("a"))),
        ("an address", format!("From: <{}@b.fr>\n\n", over("a"))),
        ("a subject", format!("Subject: {}\n\n", over("=?utf-8?Q?=E2=80=AE?="))),
        ("a number", format!("Message-ID: <{}>\n\n", over("a"))),
        ("headers", over("A: b\n") + "\n"),
        ("one header", format!("Subject: a\n{}", over(" b\n"))),
        ("tags", html(over("<a "))),
        ("quotes", html(over("<a href=\""))),
        ("quotes in one tag", html(format!("<a {}>", over("=\"a\" ")))),
        ("comments", html(over("<!--"))),
        ("divisions", html(over("<div>"))),
        ("hidden ones", html(over("<div style=\"display:none\">"))),
        ("tables", html(over("<table><tr><td>"))),
        ("breaks", html(over("<br>"))),
        ("entities", html(over("&"))),
        ("blanks", html(over(" "))),
        ("links", html((0..LONG / 8).map(|n| format!("<a href=http://a/{n}>{n}</a>")).collect())),
        ("styles", html(over("<style>"))),
        ("parts", parts("--x\n\na\n")),
        ("files", parts("--x\nContent-Disposition: attachment; filename=a.pdf\n\n\n")),
        ("nested parts", over("Content-Type: multipart/mixed; boundary=x\n\n--x\n")),
        ("quoted lines", format!("\n{}", over("> "))),
        ("addresses", format!("\n{}", over("https://a.fr/"))),
        ("lines", format!("\n{}", over("a\n"))),
        ("one word", format!("\n{}", over("a"))),
    ];
    for (what, s) in all {
        quickly(what, move || see(s.as_bytes()));
    }
    // Times of a server that makes no sense.
    for t in ["1-Jan-2026 9223372036854775807:0:0 +0000", "1-Jan-2026 0:9223372036854775807:0 +0000", "1-Jan-2026 0:0:0 +9223372036854775807", "99-Jan-2026 0:0:0 +0000", "1-Jan-2026 -5:0:0 +0000"] {
        assert_eq!(letter::arrival(t), None, "{t}");
    }
}

#[test]
fn codes_in_long_texts() {
    for s in ["code 482913 ", "code ", "482913 ", "4 8 2 9 1 3 ", "code: ", "a.", "\n", "code\n482913\n", "https://a.fr/ ", "482-913", "é", "."] {
        quickly(s, move || codes::find(&over(s)));
    }
}

#[test]
fn a_server_that_cannot_count() {
    use mail::{Action, Session};
    // Signed in, and the list of the last messages is asked for.
    let ready = || {
        let mut s = Session::default();
        s.receive(b"* OK\r\nL OK\r\n* CAPABILITY IDLE MOVE\r\nC OK\r\n* 2 EXISTS\r\n* OK [UIDVALIDITY 7] a\r\n* OK [UIDNEXT 3] b\r\nE OK\r\nD OK\r\n").unwrap();
        s
    };
    // A stranger decides how long a subject is. The box must not go blind for that.
    let mut s = ready();
    let long = format!("From: a@b.fr\r\nSubject: {}\r\n\r\n", over("a"));
    let said = format!("* 1 FETCH (UID 1 FLAGS () BODY[HEADER] {{{}}}\r\n{long})\r\n* 2 FETCH (UID 2 FLAGS () BODY[HEADER] {{22}}\r\nFrom: c@d.fr\r\nTo: e\r\n)\r\nH OK\r\n", long.len());
    let mut all = vec![];
    for piece in said.as_bytes().chunks(8192) {
        all.extend(s.receive(piece).expect("the mailbox is given up"));
    }
    let heads = all.iter().find_map(|a| if let Action::List(7, h) = a { Some(h) } else { None }).unwrap();
    assert_eq!(heads.iter().map(|h| (h.uid, h.address.as_str())).collect::<Vec<_>>(), [(1, "a@b.fr"), (2, "c@d.fr")]);
    // Nothing is laid out in memory because somebody only says that it comes.
    for n in ["4294967295", "18446744073709551615", "99999999999999999999999", "-1", "a", ""] {
        let _ = ready().receive(format!("* 1 FETCH (UID 1 BODY[HEADER] {{{n}}}\r\nab").as_bytes());
    }
    let mut dice = Dice(99);
    feed(
        &[
            "* 1 FETCH (UID 1 FLAGS (\\Seen) INTERNALDATE \"27-Dec-2026 09:40:00 +0100\" BODY[HEADER] {5}\r\nTo: a)\r\nH OK\r\n+ idling\r\n* 3 EXISTS\r\n* 1 EXPUNGE\r\nI OK\r\n* 2 FETCH (UID 3 FLAGS () BODY[]<0> {5}\r\nTo: a)\r\nF OK\r\n",
            "* LIST (\\Trash) \"/\" \"a &AOk- b\"\r\n* LIST () NIL {3}\r\nabc\r\nD OK\r\n* 4294967295 EXISTS\r\n* 0 EXPUNGE\r\n* 1 FETCH (UID 4294967295 FLAGS ())\r\n",
        ],
        |t| {
            let mut s = ready();
            for piece in t.as_bytes().chunks(1 + dice.roll(40)) {
                if s.receive(piece).is_err() {
                    break;
                }
                if dice.roll(8) == 0 {
                    let o = [mail::Order::Open(1), mail::Order::Seen(1, true), mail::Order::Move(1, mail::Place::Trash)][dice.roll(3)];
                    s.order(7, o);
                }
            }
            s.undone();
        },
    );
}

#[test]
fn streams_of_assistants() {
    use chat::{End, Maker, Reader, Said};
    let seeds = [
        "event: a\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"é😀\"}}\n\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\n",
        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"é\"}\n\ndata: {\"type\":\"error\",\"message\":\"x\"}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"a\"}]},\"finishReason\":\"STOP\"}]}\r\n\r\n",
        ": x\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"é\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: {\"error\":{\"code\":429,\"message\":\"free-models-per-day\",\"metadata\":{\"headers\":{\"X-RateLimit-Reset\":\"99\"}}}}\n\n",
    ];
    let mut dice = Dice(5);
    feed(&seeds, |t| {
        for m in Maker::ALL {
            let mut r = Reader::new(m);
            for piece in t.as_bytes().chunks(1 + dice.roll(30)) {
                r.feed(piece);
            }
            let _ = r.done();
        }
        for status in [200, 400, 401, 403, 404, 429, 503] {
            let _ = chat::trouble(Maker::ALL[dice.roll(4)], status, Some(u64::MAX), t.as_bytes(), i64::MAX / 2);
        }
        if let Ok(v) = serde_json::from_str(t) {
            let _ = Maker::ALL.map(|m| chat::models(m, std::slice::from_ref(&v), "2026-12-27"));
        }
    });
    // An event without an end is given up, and says so at once: nobody goes on to listen.
    let mut r = Reader::new(Maker::Claude);
    let piece = [b'a'; 1 << 20];
    let end = (0..64).find_map(|_| r.feed(&piece).into_iter().find(|s| matches!(s, Said::End(End::Trouble(_)))));
    assert!(end.is_some());
    // Nor is a stream that goes on for ever, one small piece after the other.
    let mut r = Reader::new(Maker::ChatGpt);
    let line = format!("data: {{\"type\":\"response.output_text.delta\",\"delta\":\"{}\"}}\n\n", "a".repeat(9000));
    let mut text = 0;
    let mut end = None;
    for _ in 0..2000 {
        for s in r.feed(line.as_bytes()) {
            match s {
                Said::Text(t) => text += t.len(),
                Said::End(e) => end = Some(e),
            }
        }
        if end.is_some() {
            break;
        }
    }
    assert!(end == Some(End::Long) && text > 500_000 && text < 4_000_000, "{end:?} {text}");
}

#[test]
fn what_codex_says() {
    use codex::{Talker, Wish};
    let said = || vec![chat::Message { mine: true, text: "a".into(), ..Default::default() }];
    feed(
        &[
            r#"{"id":2,"result":{"account":{"type":"chatgpt"}}}"#,
            r#"{"id":4,"result":{"config":{"mcp_servers":{"a":{}}}}}"#,
            r#"{"id":5,"result":{"thread":{"id":"t"},"modelProvider":"openai","approvalPolicy":"never","instructionSources":[]}}"#,
            r#"{"id":6,"result":{"data":[{"tools":{}}]}}"#,
            r#"{"method":"item/agentMessage/delta","params":{"delta":"a"}}"#,
            r#"{"method":"turn/completed","params":{"turn":{"status":"failed","error":{"codexErrorInfo":{"a":{"httpStatusCode":503}}}}}}"#,
            r#"{"id":9,"result":{"rateLimits":{"primary":{"usedPercent":100,"resetsAt":50}}}}"#,
        ],
        |t| {
            let mut c = Talker::new(Wish::Ask { model: "a".into(), said: said() }, "x", |_| None);
            c.hear(t);
            c.hear(t);
        },
    );
}

#[test]
fn what_the_page_with_the_music_says() {
    use tube::{pictures, read, Said};
    feed(
        &[
            r#"{"t":"play","song":{"id":"a","name":"A (Official Video)","by":[{"name":"B","id":"UCa"}],"album":{"id":"MPREb_a","name":"C"},"cover":"https://lh3.googleusercontent.com/a=w226-h226-l90-rj","lasts":200},"title":"A","by":"B","on":true,"at":1.5,"when":1798000000000,"long":200.4,"rate":1,"live":false,"next":true,"back":true,"seek":true}"#,
            r#"{"t":"now","song":{"id":"a","name":"A"},"next":[{"id":"b","name":"B","cover":"https://i.ytimg.com/vi/b/hq720.jpg"}],"title":"A","by":"B","playing":true,"signed":true,"liked":true,"repeat":1}"#,
            r#"{"t":"loud","v":42,"m":false}"#,
        ],
        |t| {
            if let Some(Said::Play(Some(p))) = read(t.as_bytes()) {
                let far = p.reached(1.8e12);
                assert!(far.is_finite() && far >= 0.0 && p.at >= 0.0 && (0.1..=8.0).contains(&p.rate) && (p.lasts == 0.0 || far <= p.lasts), "{t}");
                assert!(!p.seek || p.lasts > 0.0);
                assert!(p.song.cover.iter().flat_map(|c| pictures(c, 544)).all(|u| tube::picture(&u)));
            }
        },
    );
    feed(&["https://lh3.googleusercontent.com/a=w226-h226-l90-rj", "https://i.ytimg.com/vi/ab-_1/hq720.jpg?sqp=1"], |u| assert!(pictures(u, 544).iter().all(|u| tube::picture(u))));
}

#[test]
fn what_comes_back_from_the_browser() {
    use accounts::{came, public, refused, signed, tokens, Gate};
    feed(
        &["GET /chatgpt?code=a%20b&state=S&client_id=c HTTP/1.1\r\nHost: 127.0.0.1:7\r\n\r\n", "GET /callback?error=access_denied HTTP/1.1\r\nHost: localhost:7\r\nSec-Fetch-Mode: navigate\r\n\r\n"],
        |t| {
            for g in [Gate::ChatGpt, Gate::Router] {
                let _ = came(g, t, 7, "S", "");
            }
        },
    );
    feed(
        &[
            r#"{"access_token":"a","expires_in":9223372036854775807,"scope":"x"}"#,
            r#"{"keys":[{"kid":"k","kty":"RSA","n":"AQAB","e":"AQAB"}]}"#,
            r#"{"data":[{"id":"a/b-3b:free","name":"é: b","created":1,"context_length":99999,"pricing":{"prompt":"0","completion":"0"},"architecture":{"input_modalities":["text"],"output_modalities":["text"]}}]}"#,
        ],
        |t| {
            let _ = (tokens(t.as_bytes()), refused(400, t.as_bytes()), public(t.as_bytes(), "k"), accounts::router_key(t.as_bytes()));
            if let Ok(v) = serde_json::from_str(t) {
                let _ = chat::models(chat::Maker::Router, &[v], "2026-12-27");
            }
        },
    );
    feed(&["eyJhbGciOiJSUzI1NiJ9.eyJhdWQiOiJjIn0.AAAA"], |t| drop(signed(t, "c", "n", 0)));
}

#[test]
fn a_server_that_talks_nonsense_about_the_sorting() {
    use mail::{Action, Order, Place, Session};
    // Twice as many answers as questions, numbers of nobody, and a folder that is not there.
    let ready = |google: bool| {
        let mut s = Session::default();
        s.sorts = Some("me@x.fr".into());
        let can = if google { "X-GM-EXT-1" } else { "" };
        s.receive(
            format!("* OK\r\nL OK\r\n* CAPABILITY IDLE MOVE {can}\r\nC OK\r\n* LIST (\\Junk) \"/\" \"Spam\"\r\n* 2 EXISTS\r\n* OK [UIDVALIDITY 7] a\r\n* OK [UIDNEXT 3] b\r\nE OK\r\nD OK\r\n")
                .as_bytes(),
        )
        .unwrap();
        s
    };
    // A line of numbers as long as somebody likes.
    let many = format!("* 2 FETCH (UID 2 FLAGS () BODY[HEADER] {{14}}\r\nFrom: c@d.fr\r\n)\r\nH OK\r\n* SEARCH{}\r\nK1 OK\r\nK2 OK\r\nK3 OK\r\n", over(" 4294967295 0 -1 2"));
    let mut s = ready(true);
    let mut all = vec![];
    for piece in many.as_bytes().chunks(8192) {
        match s.receive(piece) {
            Ok(a) => all.extend(a),
            Err(_) => break,
        }
    }
    assert!(all.iter().all(|a| !matches!(a, Action::Kinds(k) if k.len() > 2)));
    let mut dice = Dice(2027);
    feed(
        &[
            "* 1 FETCH (UID 1 FLAGS () BODY[HEADER] {29}\r\nList-Id: a\r\nPrecedence: bulk)\r\nH OK\r\n* SEARCH 1 2\r\nK1 OK\r\nK2 NO\r\n* SEARCH\r\nK3 BAD\r\n+ idling\r\n* 3 EXISTS\r\nI OK\r\n* 3 FETCH (UID 3 FLAGS () BODY[]<0> {5}\r\nTo: a)\r\nF OK\r\n",
            "+ idling\r\nI OK\r\n* 1 EXISTS\r\n* OK [UIDVALIDITY 9] a\r\nS OK\r\n* 1 FETCH (UID 4 FLAGS () BODY[HEADER] {5}\r\nTo: a)\r\nJ OK\r\nB OK\r\nG OK\r\n* 0 EXISTS\r\nS NO\r\nM NO\r\n",
            // How many there are, and what lies further back.
            "* ESEARCH (TAG \"U1\") UID COUNT 4294967295\r\nU1 OK\r\n* ESEARCH (TAG \"U2\") COUNT -1\r\nU2 OK\r\n* ESEARCH\r\nU3 NO\r\nU4 OK\r\n* SEARCH 1 0 4294967295 7\r\nQ OK\r\n* 1 FETCH (UID 1 FLAGS () BODY[HEADER] {5}\r\nTo: a)\r\nH OK\r\nQ BAD\r\nH NO\r\n",
        ],
        |t| {
            let mut s = ready(dice.roll(2) == 0);
            for piece in t.as_bytes().chunks(1 + dice.roll(40)) {
                if s.receive(piece).is_err() {
                    break;
                }
                match dice.roll(12) {
                    0 => drop(s.order(7, [Order::Junk, Order::OpenJunk(9, 4), Order::NotJunk(9, 4), Order::Open(1), Order::Move(1, Place::Junk)][dice.roll(5)])),
                    1 => drop(s.sort_again()),
                    2 => drop(s.more([kinds::Kind::Promotions, kinds::Kind::Social, kinds::Kind::Updates][dice.roll(3)])),
                    _ => {}
                }
            }
            s.undone();
        },
    );
    // What a message says about itself, however it is written.
    feed(&["List-Unsubscribe: <https://a.fr>\r\nPrecedence: bulk\r\nFrom: =?utf-8?Q?a?= <news@a.fr>\r\nAuto-Submitted: ", "\r\n \r\nList-Id: é <é.é>\r\nIn-Reply-To: <"], |t| {
        smooth_core::kinds::guess(t, "me@x.fr");
    });
}
