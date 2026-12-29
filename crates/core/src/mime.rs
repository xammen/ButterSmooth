// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
use std::borrow::Cow;

pub const LIMIT: usize = 64 * 1024;

pub fn base64(bytes: &[u8]) -> Vec<u8> {
    decode(bytes, "base64")
}

pub fn decode(bytes: &[u8], encoding: &str) -> Vec<u8> {
    let mut decoded = Vec::with_capacity(bytes.len());
    match encoding {
        "b" | "base64" => {
            let (mut bits, mut count) = (0u16, 0);
            for &byte in bytes {
                let digit = match byte {
                    b'A'..=b'Z' => byte - b'A',
                    b'a'..=b'z' => byte - b'a' + 26,
                    b'0'..=b'9' => byte - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    b'=' => break,
                    _ => continue,
                };
                bits = (bits << 6) | digit as u16;
                count += 6;
                if count >= 8 {
                    count -= 8;
                    decoded.push((bits >> count) as u8);
                }
            }
        }
        "q" | "quoted-printable" => {
            let mut rest = bytes;
            while let Some((&byte, tail)) = rest.split_first() {
                rest = tail;
                match (byte, tail) {
                    (b'=', [b'\r', b'\n', more @ ..] | [b'\n', more @ ..]) => rest = more,
                    (b'=', [high, low, more @ ..]) if high.is_ascii_hexdigit() && low.is_ascii_hexdigit() => {
                        let hex = |byte: u8| (byte as char).to_digit(16).unwrap_or_default() as u8;
                        decoded.push(hex(*high) * 16 + hex(*low));
                        rest = more;
                    }
                    (b'_', _) if encoding == "q" => decoded.push(b' '),
                    _ => decoded.push(byte),
                }
            }
        }
        _ => decoded.extend_from_slice(bytes),
    }
    decoded
}

/// What the upper half of a byte means in the languages of the middle of Europe: ISO-8859-2 from 0xA0 on.
const LATIN2: &str = "\u{a0}Ą˘Ł¤ĽŚ§¨ŠŞŤŹ\u{ad}ŽŻ°ą˛ł´ľśˇ¸šşťź˝žżŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢßŕáâăäĺćçčéęëěíîďđńňóôőö÷řůúűüýţ˙";
/// The same for Windows-1250, from 0x80 up to where both are the same again.
const CP1250: &str = "€�‚�„…†‡�‰Š‹ŚŤŽŹ�‘’“”•–—�™š›śťžź\u{a0}ˇ˘Ł¤Ą¦§¨©Ş«¬\u{ad}®Ż°±˛ł´µ¶·¸ąş»Ľ˝ľż";
const CP1252: &str = "€�‚ƒ„…†‡ˆ‰Š‹Œ�Ž��‘’“”•–—˜™š›œ�žŸ";

type Reader = fn(u32, &[u8]) -> Option<String>;
/// Reads the many other ways to write letters, which Windows knows: a number of its own for each, and the bytes.
pub static READER: std::sync::OnceLock<Reader> = std::sync::OnceLock::new();
/// The number Windows has for it. Those that are still sent in Russian, Chinese, Japanese and a few more.
fn code_page(charset: &str) -> Option<u32> {
    Some(match charset {
        "koi8-r" => 20866,
        "koi8-u" => 21866,
        // The newest one can read what was written by the two before.
        "gb2312" | "gb_2312-80" | "gbk" | "cp936" | "gb18030" => 54936,
        "big5" | "big5-hkscs" | "cp950" => 950,
        "shift_jis" | "shift-jis" | "x-sjis" | "sjis" | "windows-31j" | "cp932" => 932,
        "iso-2022-jp" => 50220,
        "euc-jp" => 20932,
        "euc-kr" | "ks_c_5601-1987" | "cp949" => 949,
        "windows-874" | "tis-620" => 874,
        _ => {
            let number = |start: &str| charset.strip_prefix(start)?.parse::<u32>().ok();
            return number("iso-8859-").filter(|n| (3..=9).contains(n) || *n == 13).map(|n| 28590 + n).or_else(|| number("windows-").or(number("cp")).filter(|n| (1251..=1258).contains(n)));
        }
    })
}

pub fn text<'a>(bytes: &'a [u8], charset: &str) -> Cow<'a, str> {
    let charset = charset.to_ascii_lowercase();
    // From where on a byte is looked up, and in what.
    let tables: &[(u8, &str)] = match charset.as_str() {
        "iso-8859-15" | "latin-9" | "latin9" => {
            let other = |c: char| "¤¦¨´¸¼½¾".chars().position(|x| x == c).and_then(|i| "€ŠšŽžŒœŸ".chars().nth(i)).unwrap_or(c);
            return Cow::Owned(bytes.iter().map(|b| other(*b as char)).collect());
        }
        // Nobody says so, but it is what those have that say nothing: letters of their own in the upper half.
        "" | "us-ascii" | "ascii" if std::str::from_utf8(bytes).is_err_and(|e| e.error_len().is_some()) => &[(128, CP1252)],
        "iso-8859-1" | "latin1" | "latin-1" | "windows-1252" | "cp1252" => &[(128, CP1252)],
        "iso-8859-2" | "latin2" => &[(160, LATIN2)],
        "windows-1250" | "cp1250" => &[(128, CP1250), (160, LATIN2)],
        other => return code_page(other).and_then(|p| READER.get()?(p, bytes)).map_or_else(|| String::from_utf8_lossy(bytes), Cow::Owned),
    };
    let convert = |&byte: &u8| tables.iter().filter(|t| byte >= t.0).find_map(|t| t.1.chars().nth((byte - t.0) as usize)).unwrap_or(byte as char);
    Cow::Owned(bytes.iter().map(convert).collect())
}

pub fn prefix(value: &str, max: usize) -> &str {
    let mut end = max.min(value.len());
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

pub fn subject(mut rest: &str) -> String {
    let mut result = String::new();
    // What the last word said, as bytes: many programs break a letter in two, and the next word has the rest of it.
    let mut open: Option<(&str, Vec<u8>)> = None;
    fn shut(open: &mut Option<(&str, Vec<u8>)>, result: &mut String) {
        if let Some((charset, bytes)) = open.take() {
            result.push_str(&text(&bytes, charset));
        }
    }
    while let Some((before, after)) = rest.split_once("=?") {
        let word = prefix(after, 512);
        let parts = word.split_once('?').and_then(|(charset, tail)| {
            let (enc, tail) = tail.split_once('?')?;
            let (data, _) = tail.split_once("?=")?;
            Some((charset, enc.to_ascii_lowercase(), data))
        });
        let parts = parts.filter(|(_, enc, _)| matches!(enc.as_str(), "q" | "b"));
        let adjacent = parts.is_some() && open.is_some() && before.trim().is_empty();
        if !adjacent {
            shut(&mut open, &mut result);
            result.push_str(before);
        }
        if let Some((charset, enc, data)) = parts {
            let bytes = decode(data.as_bytes(), &enc);
            match &mut open {
                Some((same, all)) if same.eq_ignore_ascii_case(charset) => all.extend(bytes),
                _ => {
                    shut(&mut open, &mut result);
                    open = Some((charset, bytes));
                }
            }
            rest = &after[charset.len() + enc.len() + data.len() + 4..];
        } else {
            result.push_str("=?");
            rest = after;
        }
    }
    shut(&mut open, &mut result);
    result.push_str(rest);
    result
}

/// The letters of languages in which codes are looked for, and the signs that matter around them.
pub fn entity(name: &str) -> Option<char> {
    let number = name.strip_prefix(['#']).and_then(|num| match num.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => num.parse().ok(),
    });
    if let Some(value) = number.and_then(char::from_u32) {
        return Some(value);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" | "rsquo" | "lsquo" => '\'',
        "shy" => '\u{ad}',
        "zwnj" | "zwj" | "lrm" | "rlm" => '\u{200b}',
        "ndash" | "mdash" => '–',
        "colon" => ':',
        "copy" => '©',
        "euro" => '€',
        "pound" => '£',
        "deg" => '°',
        "nbsp" | "ensp" | "emsp" | "thinsp" => ' ',
        "hellip" => '…',
        "bull" => '•',
        "middot" => '·',
        "laquo" => '«',
        "raquo" => '»',
        "ldquo" => '“',
        "rdquo" => '”',
        "bdquo" => '„',
        "trade" => '™',
        "reg" => '®',
        "times" => '×',
        "rarr" => '→',
        "sect" => '§',
        "oelig" => 'œ',
        "OElig" => 'Œ',
        "aelig" => 'æ',
        "szlig" => 'ß',
        "aring" => 'å',
        "Aring" => 'Å',
        "oslash" => 'ø',
        "Oslash" => 'Ø',
        "AElig" => 'Æ',
        "iexcl" => '¡',
        "iquest" => '¿',
        "sbquo" => '‚',
        _ => {
            let letter = name.chars().next()?;
            let accents = match &name[letter.len_utf8()..] {
                "acute" => "aáeéiíoóuúnńcćsśzź",
                "grave" => "aàeèiìoòuù",
                "circ" => "aâeêiîoôuû",
                "uml" => "aäeëiïoöuü",
                "tilde" => "aãnñoõ",
                "cedil" => "cç",
                "caron" => "cčsšzž",
                _ => return None,
            };
            let mut pairs = accents.chars();
            pairs.find(|&c| c == letter.to_ascii_lowercase())?;
            let accented = pairs.next()?;
            if letter.is_ascii_uppercase() {
                accented.to_uppercase().next()?
            } else {
                accented
            }
        }
    })
}

/// The text of a page. Each block begins a new line, since a code is often alone in one; the line breaks of the source mean nothing.
fn html(mut rest: &str, out: &mut String) {
    let words = |text: &str, out: &mut String| out.extend(text.chars().map(|c| if c.is_ascii_whitespace() { ' ' } else { c }));
    while let Some(at) = rest.find(['<', '&']) {
        words(&rest[..at], out);
        let marker = rest.as_bytes()[at];
        rest = &rest[at + 1..];
        if marker == b'<' {
            if rest.starts_with("!--") {
                // "<!-->" is a whole comment.
                let Some(end) = rest[1..].find("-->") else { return };
                rest = &rest[end + 4..];
                continue;
            }
            let Some((tag, tail)) = rest.split_once('>') else { return };
            rest = tail;
            let name = tag.split_ascii_whitespace().next().unwrap_or("").trim_matches('/').to_ascii_lowercase();
            if matches!(name.as_str(), "style" | "script" | "head" | "title") && !tag.starts_with('/') {
                let end = format!("</{name}>");
                let Some(pos) = rest.as_bytes().windows(end.len()).position(|win| win.eq_ignore_ascii_case(end.as_bytes())) else { return };
                rest = &rest[pos + end.len()..];
            }
            match name.as_str() {
                "span" | "b" | "i" | "u" | "strong" | "em" | "font" | "small" | "big" | "mark" | "code" | "tt" | "wbr" => {}
                "a" | "img" => out.push(' '),
                _ => out.push('\n'),
            }
        } else if let Some((name, _)) = prefix(rest, 12).split_once(';') {
            words(entity(name).unwrap_or(' ').encode_utf8(&mut [0; 4]), out);
            rest = &rest[name.len() + 1..];
        } else {
            out.push('&');
        }
    }
    words(rest, out);
}

/// The headers of a message or of a part of it, one on each line, and what comes after them.
pub fn headers(bytes: &[u8]) -> (String, &[u8]) {
    let mut headers = String::new();
    let mut body = bytes;
    for line in bytes.split_inclusive(|&byte| byte == b'\n') {
        body = &body[line.len()..];
        if matches!(line, b"\r\n" | b"\n") {
            break;
        }
        if !line.starts_with(b" ") && !line.starts_with(b"\t") {
            headers.push('\n');
        }
        headers.push_str(String::from_utf8_lossy(line).trim_end());
    }
    (headers, body)
}
pub fn header<'a>(headers: &'a str, name: &str) -> &'a str {
    headers.lines().filter_map(|line| line.split_once(':')).find(|(key, _)| key.eq_ignore_ascii_case(name)).map_or("", |(_, val)| val.trim())
}
/// The parts of a header, cut at each `;` that is not in quotes.
fn items(value: &str) -> impl Iterator<Item = (&str, &str)> {
    let (mut quoted, mut escaped) = (false, false);
    let cut = move |c: char| {
        let taken = std::mem::take(&mut escaped);
        escaped = quoted && c == '\\' && !taken;
        quoted ^= c == '"' && !taken;
        c == ';' && !quoted
    };
    value.split(cut).skip(1).filter_map(|item| item.split_once('=')).map(|(k, v)| (k.trim(), v.trim()))
}
/// What a header says about `name` after its value.
pub fn parameter<'a>(value: &'a str, name: &str) -> &'a str {
    items(value).find(|(key, _)| key.eq_ignore_ascii_case(name)).map_or("", |(_, val)| val.strip_prefix('"').map_or(val, |v| v.strip_suffix('"').unwrap_or(v)))
}
/// The name of a file, in all the ways it is written: as a word, in the way of subjects, or with letters as `%C3%A9` and in pieces
/// (RFC 2231), which counts more than the others.
pub fn file_name(value: &str, name: &str) -> String {
    let bare = |v: &str| v.strip_prefix('"').map_or(v.to_string(), |v| v.strip_suffix('"').unwrap_or(v).replace("\\\"", "\"").replace("\\\\", "\\"));
    let mut pieces: Vec<(u16, bool, &str)> = vec![];
    for (key, val) in items(value) {
        let Some(rest) = key.get(..name.len()).filter(|k| k.eq_ignore_ascii_case(name)).and_then(|_| key[name.len()..].strip_prefix('*')) else { continue };
        let (number, coded) = rest.strip_suffix('*').map_or((rest, rest.is_empty()), |r| (r, true));
        let Some(n) = (if number.is_empty() { Some(0) } else { number.parse().ok() }) else { continue };
        pieces.push((n, coded, val));
    }
    if pieces.is_empty() {
        return subject(&bare(parameter_as_written(value, name)));
    }
    pieces.sort_by_key(|p| p.0);
    let (mut bytes, mut charset) = (vec![], "");
    for (i, (_, coded, val)) in pieces.into_iter().enumerate() {
        if !coded {
            bytes.extend(bare(val).into_bytes());
            continue;
        }
        let mut val = val.trim_matches('"');
        if i == 0 {
            // charset'language'text
            let mut parts = val.splitn(3, '\'');
            if let (Some(c), Some(_), Some(v)) = (parts.next(), parts.next(), parts.next()) {
                (charset, val) = (c, v);
            }
        }
        // The same as quoted-printable with another sign.
        let mut rest = val.as_bytes();
        while let Some((&b, tail)) = rest.split_first() {
            let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
            let pair = tail.first().zip(tail.get(1)).filter(|_| b == b'%').and_then(|(a, b)| Some(hex(*a)? * 16 + hex(*b)?));
            bytes.push(pair.unwrap_or(b));
            rest = if pair.is_some() { &tail[2..] } else { tail };
        }
    }
    text(&bytes, if charset.is_empty() { "utf-8" } else { charset }).into_owned()
}
fn parameter_as_written<'a>(value: &'a str, name: &str) -> &'a str {
    items(value).find(|(key, _)| key.eq_ignore_ascii_case(name)).map_or("", |(_, val)| val)
}
/// The kind of a part, in small letters, such as `text/plain`.
pub fn kind(content: &str) -> String {
    content.split(';').next().unwrap_or("").trim().to_ascii_lowercase()
}
/// The parts of a body, and whether each of them has its end.
pub fn parts<'a>(body: &'a [u8], boundary: &str) -> Vec<(&'a [u8], bool)> {
    let mut found = vec![];
    if boundary.is_empty() || boundary.len() > 200 {
        return found;
    }
    let marker = format!("--{boundary}");
    let mut start = None;
    let mut pos = 0;
    for line in body.split_inclusive(|&byte| byte == b'\n') {
        if let Some(end) = line.trim_ascii_end().strip_prefix(marker.as_bytes()) {
            if matches!(end, b"" | b"--") {
                if let Some(begin) = start {
                    found.push((&body[begin..pos], true));
                }
                if end == b"--" {
                    return found;
                }
                start = Some(pos + line.len());
            }
        }
        pos += line.len();
    }
    found.extend(start.map(|begin| (&body[begin..], false)));
    found
}

/// Of a part that is `cut` the end is missing, because the message was longer than `LIMIT`.
/// `whole`: what has no end yet does not count at all.
fn part(bytes: &[u8], depth: usize, cut: bool, whole: bool, out: &mut String) {
    if depth > 6 || bytes.is_empty() {
        return;
    }
    let (headers, body) = headers(bytes);
    let header = |name: &str| header(&headers, name);
    if header("content-disposition").to_ascii_lowercase().starts_with("attachment") {
        return;
    }
    if depth == 0 {
        out.push_str(&subject(header("subject")));
    }
    let content = header("content-type");
    let kind = kind(content);
    if kind.starts_with("multipart/") {
        for (inner, ends) in parts(body, parameter(content, "boundary")) {
            part(inner, depth + 1, cut && !ends, whole, out);
        }
    } else if matches!(kind.as_str(), "" | "text/plain" | "text/html") {
        let decoded = decode(body, &header("content-transfer-encoding").to_ascii_lowercase());
        let value = text(&decoded, parameter(content, "charset"));
        out.push('\n');
        let begin = out.len();
        if kind == "text/html" {
            html(&value, out);
        } else {
            out.push_str(&value);
        }
        if cut && whole {
            out.truncate(begin);
        } else if cut {
            // Half a code looks like a whole one.
            let kept = prefix(&out[begin..], (out.len() - begin).saturating_sub(48)).rfind(char::is_whitespace).unwrap_or(0);
            out.truncate(begin + kept);
        }
    }
}

pub fn code(bytes: &[u8]) -> Option<String> {
    let mut visible = String::new();
    part(&bytes[..bytes.len().min(LIMIT)], 0, bytes.len() >= LIMIT, false, &mut visible);
    crate::codes::find(&visible)
}
/// The same for a message that is still on its way: by its subject and by those parts of it that are here as a whole. Most
/// services send a short text before the page, so the code is known long before the pictures and the small print.
pub fn code_so_far(bytes: &[u8]) -> Option<String> {
    // The headers have to be complete.
    if headers(bytes).1.is_empty() {
        return None;
    }
    let mut visible = String::new();
    part(&bytes[..bytes.len().min(LIMIT)], 0, true, true, &mut visible);
    crate::codes::find(&visible)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_in_two_words() {
        // Many programs count bytes and break in the middle of a letter.
        assert_eq!(subject("=?UTF-8?B?UsOpdW5pb24gw4k=?= =?UTF-8?Q?t=C3?=\r\n =?utf-8?Q?=A9?= =?utf-8?B?8J+n?= =?utf-8?B?iA==?= x"), "Réunion Été🧈 x");
        assert_eq!(subject("=?iso-8859-1?Q?=E9?= =?utf-8?Q?=C3=A9?= =?utf-8?Q?=C3?= é"), "éé\u{fffd} é");
    }
    #[test]
    fn names_with_everything_in_them() {
        let of = |v: &str| (parameter(v, "name").to_string(), file_name(v, "filename"));
        assert_eq!(parameter("text/plain; name=\"a; charset=x\"; charset=utf-8", "charset"), "utf-8");
        assert_eq!(of("attachment; name=\"a;b=c.pdf\"; filename=\"Invoice; May \\\"26\\\".pdf\"").1, "Invoice; May \"26\".pdf");
        assert_eq!(of("x; name=\"a;b=c.pdf\"").0, "a;b=c.pdf");
        assert_eq!(of("attachment; filename=x.pdf; filename*=UTF-8''R%C3%A9sum%C3%A9%20%E2%82%AC.pdf").1, "Résumé €.pdf");
        assert_eq!(of("attachment; filename*0*=iso-8859-1'fr'fa%E7ade; filename*1=\" 10%20.\"; filename*2=jpg").1, "façade 10%20.jpg");
        assert_eq!(of("attachment; filename=\"=?utf-8?Q?=C3=A9t=C3=A9.png?=\"").1, "été.png");
        assert_eq!(of("attachment").1, "");
        assert_eq!(of("attachment; filename*=UTF-8''%C3%; filename*99999999999999999999=x").1, "\u{fffd}%");
    }
    #[test]
    fn letters_of_western_europe() {
        assert_eq!(text(b"100 \xa4 \xbd", "iso-8859-15"), "100 € œ");
        // Nothing is said about it, and it is no UTF-8.
        assert_eq!((text(b"\xe9t\xe9", ""), text(b"\xe9t\xe9", "us-ascii"), text("été".as_bytes(), "")), ("été".into(), "été".into(), "été".into()));
        assert_eq!(text(&"été".as_bytes()[..4], ""), "ét\u{fffd}", "cut off, and still UTF-8");
        assert_eq!(
            ["Eacute", "eacute", "Uuml", "Ccedil", "Aring", "Oslash", "AElig", "Scaron", "xacute"].map(entity),
            [Some('É'), Some('é'), Some('Ü'), Some('Ç'), Some('Å'), Some('Ø'), Some('Æ'), Some('Š'), None]
        );
    }
    #[test]
    fn encoded_headers() {
        assert_eq!(subject("=?utf-8?B?TG9naW4=?=  =?ISO-8859-1?Q?_cod=E9?="), "Login codé");
        assert_eq!(code(b"Subject: =?utf-8?Q?Login_code?=\r\n =?utf-8?B?IDQ4MjkxMw==?=\r\n\r\n").as_deref(), Some("482913"));
        assert_eq!(text(b"\x80\xe9", "Windows-1252"), "€é");
        assert_eq!(text(b"Za\xbf\xf3\xb3\xe6 g\xea\xb6l\xb1", "ISO-8859-2"), "Zażółć gęślą");
        assert_eq!(text(b"Za\xbf\xf3\xb3\xe6 g\xea\x9cl\xb9", "windows-1250"), "Zażółć gęślą");
    }

    /// What stands in a list of mails and is offered to be copied: only what is said to be a code.
    #[test]
    fn numbers_that_are_offered_and_others() {
        let mail = |subject: &str, kind: &str, body: &str| code(format!("Subject: {subject}\r\nContent-Type: text/{kind}; charset=utf-8\r\n\r\n{body}\r\n").as_bytes());
        for (subject, kind, body) in [
            // Two numbers, and only one is it.
            ("", "plain", "Votre commande n° 771204 vous attend.\r\n\r\nVotre code de connexion est 482 913."),
            ("Bienvenue", "html", "<p>Commande n&deg; 771204. Une question ? 01 84 22 55 90.</p><p>Votre code de connexion :</p><h1>482913</h1>"),
            ("Votre code de sécurité est 482913", "html", "<table><tr><td>Il expire dans 10 minutes.</td></tr></table>"),
        ] {
            assert_eq!(mail(subject, kind, body).as_deref(), Some("482913"), "{body}");
        }
        for (subject, kind, body) in [
            ("Votre commande 582914 est expédiée", "html", "<p>Numéro de suivi : 8291 0482</p><p>Service client : 09 69 39 99 99</p>"),
            ("", "plain", "Rappelez-moi au 06 12 34 56 78 pour la facture 2026-1204."),
            ("Code promo NOEL2026", "html", "<h1>NOEL2026</h1><p>-20 % jusqu'au 31/12/2026</p>"),
        ] {
            assert_eq!(mail(subject, kind, body), None, "{body}");
        }
    }

    #[test]
    fn truncated_multipart_skips_attachments_and_markup() {
        let body = b"Content-Type: multipart/mixed;\r\n boundary=\"Case\"\r\n\r\n--Case\r\nContent-Disposition: attachment\r\n\r\ncode 111111\r\n--Case\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: Quoted-Printable\r\n\r\n<style>code 222222</style><p>Login&nbsp;code <b>48=32=\r\n9&#49;3</b></p>";
        assert_eq!(code(body).as_deref(), Some("482913"));
        assert_eq!(code(b"Subject: code\nContent-Transfer-Encoding: base64\n\nNDgyOTEz").as_deref(), Some("482913"));
    }

    /// Whatever has come of a mail, no other code is told than in the end.
    #[test]
    fn a_code_is_known_before_the_mail_is_there() {
        let mail = "Subject: Bienvenue\r\nContent-Type: multipart/alternative; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nCommande 771204\r\nVotre code de connexion : 482913\r\n\r\n--b\r\nContent-Type: text/html\r\n\r\n<p>Votre code de connexion : 482913</p>\r\n--b--\r\n";
        let text = mail.find("\r\n--b\r\nContent-Type: text/html").unwrap() + 5;
        for n in 0..mail.len() {
            assert_eq!(code_so_far(&mail.as_bytes()[..n]).as_deref(), (n >= text).then_some("482913"), "after {n} of {text}");
        }
        let mail = "Subject: 482913 est votre code de connexion\r\nContent-Type: text/html\r\n\r\n<p>Commande 77";
        assert_eq!(code_so_far(mail.as_bytes()).as_deref(), Some("482913"));
        assert_eq!(code_so_far(&mail.as_bytes()[..60]), None);
    }

    const FOOTER: &str = "<p>Merci, l'équipe. 12 rue de la Paix, 75002 Paris. SIRET 48291377100012. © 2026</p>";

    fn page(subject: &str, body: &str) -> Option<String> {
        code(format!("Subject: {subject}\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<html><head><title>Code 111111</title></head><body>{body}{FOOTER}</body></html>").as_bytes())
    }
    fn plain(subject: &str, body: &str) -> Option<String> {
        code(format!("Subject: {subject}\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{body}\r\n\r\nMerci, l'équipe.\r\n12 rue de la Paix\r\n75002 Paris\r\n© 2026\r\n").as_bytes())
    }
    fn cells(code: &str) -> String {
        let cells: String = code.chars().map(|c| format!("\r\n  <td style=\"width:40px\">{c}</td>")).collect();
        format!("<p>Votre code de vérification :</p><table><tr>{cells}\r\n</tr></table><p>5 minutes</p>")
    }

    /// Mails with a code. All of them are made up.
    #[test]
    fn codes_in_mails() {
        let label = |code: &str| format!("<p>Bonjour,</p><p>Votre code de vérification :</p><h1>{code}</h1><p>Il expire dans 10 minutes.</p>");
        let hello = "Bienvenue chez Acme";
        let cases: Vec<(&str, String, &str)> = vec![
            (hello, label("MX71QA"), "MX71QA"),
            (hello, label("482913"), "482913"),
            (hello, label("MXKTQA"), "MXKTQA"),
            (hello, label("mx71qa"), "mx71qa"),
            (hello, label("mxktqa"), "mxktqa"),
            (hello, label("MX7-1QA"), "MX7-1QA"),
            (hello, label("ABCD-1234"), "ABCD-1234"),
            (hello, label("MXKT-QALB"), "MXKT-QALB"),
            (hello, label("4829-1377"), "48291377"),
            (hello, label("482 913"), "482913"),
            (hello, label("482&nbsp;913"), "482913"),
            (hello, label("482\u{202f}913"), "482913"),
            (hello, label("482‑913"), "482913"),
            (hello, label("G-123456"), "123456"),
            (hello, label("7KQ2X"), "7KQ2X"),
            (hello, label("4&#8203;8&zwnj;2&shy;9\u{200b}1\u{ad}3"), "482913"),
            (hello, label("<span>M</span><span>X</span><span>7</span><span>1</span><span>Q</span><span>A</span>"), "MX71QA"),
            (hello, label("M X 7 1 Q A"), "MX71QA"),
            (hello, label("4 8 2 9 1 3"), "482913"),
            (hello, label("4 8 2 - 9 1 3"), "482913"),
            (hello, cells("MX71QA"), "MX71QA"),
            (hello, cells("482913"), "482913"),
            (hello, cells("MXKTQA"), "MXKTQA"),
            (hello, cells("MX7-1QA"), "MX7-1QA"),
            (hello, "<p>Votre code :</p><table><tr><td>482</td><td>913</td></tr></table>".into(), "482913"),
            (hello, "<table><tr><td>Code</td><td>482913</td></tr><tr><td>Commande</td><td>771204</td></tr></table>".into(), "482913"),
            (hello, "<p>Votre code : 4829</p><p>Commande 771204</p>".into(), "4829"),
            (hello, "<p>Commande 771204</p><p>Votre code : 4829</p>".into(), "4829"),
            (hello, "<p>Votre code : ABCD-1234</p>".into(), "ABCD-1234"),
            (hello, "<p>Saisissez ceci pour continuer :</p><h1>MX71QA</h1>".into(), "MX71QA"),
            (hello, "<p>Utilisez 482913 pour vous connecter.</p>".into(), "482913"),
            (hello, "<h1>482913</h1><p>est votre code de connexion</p>".into(), "482913"),
            (hello, "<h1>482913</h1><p>Votre code de connexion</p>".into(), "482913"),
            (hello, "<p>V&eacute;rification : votre code &agrave; usage unique est <b>7391</b>.</p>".into(), "7391"),
            (hello, "<p>Votre code pour confirmer votre commande : 482913</p>".into(), "482913"),
            (hello, "<p>Votre code pour terminer l'inscription : 482913</p>".into(), "482913"),
            // The code is in the subject.
            ("MX71QA est votre code Acme", "<p>Bonjour.</p>".into(), "MX71QA"),
            ("Votre code Acme : MX71QA", "<p>Bonjour.</p>".into(), "MX71QA"),
            ("482913 - Votre code de connexion", "<p>Bonjour.</p>".into(), "482913"),
            ("Votre code Acme 482913", "<p>Bonjour.</p>".into(), "482913"),
            // Its name is there, and the code far below.
            ("Votre code de vérification", "<p>Bonjour Marie,</p><p>Une connexion a été demandée depuis un PC.</p><p>Voici de quoi continuer.</p><h2>482913</h2>".into(), "482913"),
            // A hidden line for the list of mails, and the filling after it.
            (hello, format!("<div style=\"display:none\">Votre code est 482913{}</div>{}", "&#847;&zwnj;&nbsp;".repeat(60), label("482913")), "482913"),
            // Comments and addresses.
            (hello, format!("<!-- code: 111111 > code: 222222 --><!--[if mso]><p>Code : 333333</p><![endif]-->{}", label("482913")), "482913"),
            (hello, "<!--[if !mso]><!--><p>Votre code : 482913</p><!--<![endif]-->".into(), "482913"),
            (hello, format!("<a href=\"https://acme.example/?code=111111\">https://acme.example/verify?code=222222</a>{}", label("482913")), "482913"),
            // English and others.
            ("Your Acme verification code", "<p>Hi Bob,</p><p>Enter this code to sign in:</p><p><b>MX71QA</b></p><p>Never share this code.</p>".into(), "MX71QA"),
            ("Sign in to Acme", "<p>Here is your code. If you didn't ask for it, ignore this mail.</p><h1>482913</h1>".into(), "482913"),
            ("Sign in to Acme", "<p>Your code to verify your phone number is: 482913</p><p>Order 771204</p>".into(), "482913"),
            ("Sign in to Acme", "<p>482913 is your one-time password for Acme.com.</p>".into(), "482913"),
            ("Welcome", "<p>Your code for Acme.com is <b>482-913</b></p>".into(), "482913"),
            ("Welcome", "<p>Your one-time password</p><p>It expires in 10 minutes.</p><h1>482913</h1>".into(), "482913"),
            ("Welcome", "<p>Enter this to continue:</p><h1>482913</h1>".into(), "482913"),
            ("Zaloguj się", "<p>Twój kod logowania:</p><h1>MX71QA</h1><p>Zamówienie 771204</p>".into(), "MX71QA"),
            ("Zaloguj się", "<p>Twoje hasło jednorazowe to 482913.</p>".into(), "482913"),
            ("Tu cuenta", "<p>Tu c&oacute;digo de verificación es 482913</p>".into(), "482913"),
            ("Il tuo account", "<p>Il tuo codice di sicurezza è 482913</p>".into(), "482913"),
            ("Anmeldung", "<p>Ihr Bestätigungscode lautet: 482913</p><p>Bestellnummer 771204</p>".into(), "482913"),
            ("Anmeldung", "<p>Ihr Code:</p><p>482913</p>".into(), "482913"),
            ("Acme", "<p>Votre code de vérification Acme pour marie@exemple.fr est :</p><p>482913</p>".into(), "482913"),
            ("Acme", "<p>Hi,</p><p>We received a request to access your Acme Account marie@example.com through your email address. Your Acme verification code is:</p><h1>482913</h1><p>If you did not request this code, it is possible that someone else is trying to access.</p>".into(), "482913"),
            ("Your Steam account", "<p>Here is the Steam Guard code you need to login to account marie:</p><h1>7KQ2X</h1>".into(), "7KQ2X"),
            ("[Acme] Please verify your device", "<p>Hey marie! A sign in attempt requires further verification. To complete the sign in, enter the verification code on the unrecognized device.</p><p>Device: Chrome on Windows<br>Verification code: 482913</p>".into(), "482913"),
            ("Acme confirmation code: MX7-1QA", "<p>Confirm your email address</p><p>MX7-1QA</p>".into(), "MX7-1QA"),
            ("Votre code est 482913", "<p>x</p>".into(), "482913"),
            ("482913 is your code", "<p>x</p>".into(), "482913"),
            ("Code de confirmation", "<p>Confirmez votre compte</p><p>Votre code de confirmation est le suivant</p><p>48291</p>".into(), "48291"),
            ("Verify your email", "<p>Verify your email address</p><p>You need to verify your email address to continue. Enter the following code to verify your email address:</p><table><tr><td>482913</td></tr></table><p>In case you were not trying to access, 98101 Seattle</p>".into(), "482913"),
            ("Your temporary login code", "<p>Enter this temporary verification code to continue:</p><p>482913</p>".into(), "482913"),
            ("Code d'accès", "<p>Voici votre code d'accès provisoire : 48291377</p>".into(), "48291377"),
            ("Kod", "<p>Twój kod weryfikacyjny to</p><p>482 913</p><p>ul. Prosta 1, 00-950 Warszawa, tel. 800 302 302</p>".into(), "482913"),
            ("Kod", "<p>Użyj kodu 482913, aby się zalogować</p>".into(), "482913"),
            ("Code", "<p>Utilisez le code suivant :</p><p>482913</p><p>Il est valable 15 minutes.</p>".into(), "482913"),
            ("Code", "<p>Votre code à usage unique</p><p>482913</p><p>12 rue de la Paix</p><p>75002 Paris</p>".into(), "482913"),
            ("Code", "<p>Your code</p><p>Copy the code below</p><p>482913</p>".into(), "482913"),
            ("OTP", "<p>Your OTP for login is <b>482913</b> and is valid for 10 minutes.</p>".into(), "482913"),
            ("OTP", "<p>Use OTP 482913 to log in. Do not share.</p>".into(), "482913"),
            ("PIN", "<p>Your PIN is 4829</p>".into(), "4829"),
            ("Code", "<p>Voici votre code de connexion à Acme. Entrez-le dans l'application.</p><p>482913</p>".into(), "482913"),
            ("Code", "<p><b>Votre code de sécurité</b><br>482913<br><br>Date : 24/12/2026<br>Référence 771204</p>".into(), "482913"),
            ("Acme", "<p>Scan the QR code. Meeting ID: 48291377</p><p>Passcode: 482913</p>".into(), "482913"),
        ];
        let wrong: Vec<_> = cases
            .iter()
            .filter_map(|(subject, body, want)| {
                let got = page(subject, body);
                (got.as_deref() != Some(want)).then(|| format!("{got:?} instead of {want}: {subject} | {}", prefix(body, 160)))
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");

        for (subject, body, want) in [
            ("Bienvenue", "Votre code :\r\n\r\n    MX71QA\r\n", "MX71QA"),
            ("Bienvenue", "Votre code de vérification\r\nest 482913.", "482913"),
            ("Bienvenue", "*Votre code :* *482913*", "482913"),
            ("Bienvenue", "Votre code : 482913<https://acme.example/?code=111111>", "482913"),
            ("Welcome", "https://acme.example/verify?code=111111\r\nYour code: 4829", "4829"),
        ] {
            assert_eq!(plain(subject, body).as_deref(), Some(want), "{body}");
        }
    }

    /// Mails without one. A wrong code is worse than none.
    #[test]
    fn numbers_in_mails() {
        let cases = [
            ("Nouvelle connexion a votre compte", "<p>Bonjour, une connexion depuis Paris.</p>"),
            ("Nouvelle connexion a votre compte", "<p>Si ce n'était pas vous :</p><p>Tél.</p><p>01 84 22 55 90</p><p>75002</p>"),
            ("Votre code de vérification", "<p>Votre code :</p><img src=\"https://acme.example/482913.png\">"),
            ("Votre code de vérification", "<p>Votre code de vérification a été envoyé par SMS.</p><p>75002</p><p>Paris</p>"),
            ("Votre code de vérification", "<p>Il est dans l'application.</p><p>Commande</p><p>771204</p>"),
            ("Votre code de vérification", "<p>Il est dans l'application.</p><p>482913</p><p>771204</p>"),
            ("Bienvenue", "<p>Votre code : CONFIRMER</p>"),
            ("Bienvenue", "<p>Votre code de vérification :</p><p>VALIDER</p>"),
            ("Bienvenue", "<p>Votre code de vérification :</p><p>CONTINUER</p>"),
            ("Bienvenue", "<p>Votre code de vérification :</p><p>B O N J O U R</p>"),
            ("Bienvenue", "<p>Votre code PEUT-ETRE</p>"),
            ("Bienvenue", "<p>Votre code : 10H30</p>"),
            ("Offre", "<p>Code promo HIVER26</p>"),
            ("Offre", "<p>Votre code : HIVER26</p>"),
            ("Offre", "<p>-20 % avec le code</p><h1>HIVER26</h1>"),
            ("Offre", "<p>-20 % avec le code</p><h1>MX71QA</h1>"),
            ("Offre", "<p>Connectez-vous et utilisez le code HIVER26 : une remise vous attend.</p>"),
            ("Votre commande", "<p>Code postal 75002</p>"),
            ("Votre commande", "<p>Code postal :</p><p>75002</p>"),
            ("Votre commande", "<p>Votre code client : 482913</p><p>Code barre 48291377</p>"),
            ("Votre commande", "<p>Numéro de suivi :</p><p>MX71QA48</p><p>Code de retrait : 482913</p>"),
            ("Votre commande", "<p>Total : 4829 €</p><p>Connexion à votre espace client.</p>"),
            ("Votre commande", "<p>Votre code est dans l'application. Commande : 771204</p>"),
            ("Votre commande", "<p>Votre code expire bientôt, commande : 771204</p>"),
            ("Votre commande", "<p>Votre code</p><p>Commande : 771204</p>"),
            ("Votre commande", "<p>Votre code</p><p>Salle : 204512</p>"),
            ("Le code de la route", "<p>Le code de la route 2026 : 482913 candidats.</p>"),
            ("Bienvenue", "<p>Votre code :</p><a href=\"https://acme.example/?code=482913\">https://acme.example/?code=482913</a>"),
            ("Bienvenue", "<!-- Votre code : 482913 -->"),
            ("Bienvenue", "<p>Entrez votre numéro de dossier pour continuer :</p><p>482913</p>"),
            ("New login to your account", "<p>Device: PC. Ticket 771204. Call 800 555 0199.</p>"),
            ("Your code review is ready", "<p>Pull request 482913</p><p>Error code 482913</p>"),
            ("Sale", "<p>Use code SAVE20 for 20% off</p>"),
            ("Sale", "<p>Sign in and use code SAVE20 for a discount</p>"),
            ("Booking", "<p>Your booking is confirmed. Confirmation code: QK7X2M</p>"),
            ("Security", "<p>We sent a code to the number ending in: 5678</p>"),
            ("Security", "<p>Never share your verification code.</p><p>482913</p><p>Order number</p>"),
            ("Rabat", "<p>Kod rabatowy: ZIMA2026</p><p>Kod pocztowy 00950</p>"),
            ("Rabatt", "<p>Ihr Gutscheincode: MX71QA</p><p>Postleitzahl 10115</p>"),
            ("Pedido", "<p>Código postal 28013</p><p>Código de descuento MX71QA</p>"),
            ("Ordine", "<p>Codice sconto MX71QA</p>"),
            ("Acme", "<p>Votre commande 771204 est confirmée. Votre code de sécurité CB n'est jamais demandé.</p>"),
            ("Acme", "<p>Sécurité : changez votre code régulièrement.</p><p>Appelez le 3949</p>"),
            ("Acme", "<p>Your verification code expires soon.</p><p>1600</p><p>Mountain View</p>"),
            ("Acme", "<p>Votre reservation. Code : MX71QA</p>"),
            ("Acme", "<p>New sign-in on Windows. 24 Dec 2026, 14:30. IP 192.168.1.10. Build 26300</p>"),
            ("Acme", "<p>Zamówienie nr 771204. Kod kreskowy 48291377. Kod pocztowy: 00950</p>"),
            ("Acme", "<p>Le code source 482913 est publié, code couleur : 482913</p>"),
            ("Acme", "<p>Votre code est : ci-dessous</p><p>DECOUVRIR</p>"),
            ("Acme", "<p>Your code is ready. Total 48.29 EUR</p><p>48291 points</p>"),
            ("Acme", "<p>Your password was changed.</p><p>482913</p>"),
            ("Acme", "<p>Votre code Wi-Fi : 48291377</p>"),
            ("Acme", "<p>Code TVA FR48291377100, code APE : 6201Z, code NAF 6201Z, Code IBAN : 48291377</p>"),
            ("Acme", "<p>Votre code de vérification</p><p>Si vous n'êtes pas à l'origine</p><p>75002</p>"),
        ];
        let wrong: Vec<_> = cases.iter().filter_map(|(subject, body)| page(subject, body).map(|got| format!("{got}: {subject} | {body}"))).collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn both_versions_of_a_mail() {
        let mail = |text: &str, html: &str| {
            format!("Subject: Bienvenue\r\nContent-Type: multipart/alternative; boundary=x\r\n\r\n--x\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{text}\r\n--x\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}{FOOTER}\r\n--x--\r\n")
        };
        for (text, html) in
            [("Votre code : 482913", "<p>Votre code :</p><h1>482 913</h1>"), ("Affichez ce message en HTML.", "<p>Votre code :</p><h1>482913</h1>"), ("Votre code :\r\n4 8 2 9 1 3", "<img>")]
        {
            assert_eq!(code(mail(text, html).as_bytes()).as_deref(), Some("482913"), "{text}");
        }
    }

    /// Only the beginning of a long mail is read, and it may end in the middle of the code.
    #[test]
    fn long_mails() {
        let head = "Subject: Bienvenue\r\nContent-Type: text/html\r\n\r\n<p>";
        let early = format!("{head}Votre code : 482913</p>{}", "<p>texte</p>".repeat(9000));
        assert_eq!(code(early.as_bytes()).as_deref(), Some("482913"));
        for (shown, whole) in [(4, "482913"), (5, "4829137"), (21, "<b>4</b><b>8</b><b>2</b><b>9</b><b>1</b><b>3</b>"), (38, "<td>4</td><td>8</td><td>2</td><td>9</td><td>1</td>")] {
            let label = "Votre code :";
            let filling = LIMIT - head.len() - label.len() - shown;
            let mail = format!("{head}{}{label}{whole}</p>", "x ".repeat(filling / 2) + &" ".repeat(filling % 2));
            assert_eq!(code(&mail.as_bytes()[..LIMIT]), None, "{whole}");
        }
        let attached =
            format!("Subject: a\r\nContent-Type: multipart/mixed; boundary=x\r\n\r\n--x\r\n\r\nVotre code : 482913\r\n--x\r\nContent-Disposition: attachment\r\n\r\n{}", "QUJD".repeat(20_000));
        assert_eq!(code(attached.as_bytes()).as_deref(), Some("482913"));
    }

    /// Hostile mails end nothing and take no time.
    #[test]
    fn strange_mails() {
        for piece in [
            "<",
            "<!--",
            "<!-->",
            "&",
            "&#x;",
            "&é;",
            "&acute;",
            "&#0;",
            "4 ",
            "4\n",
            "482 ",
            "a-",
            "4-",
            "-",
            "code ",
            "code\n",
            "code:\n4829\n",
            "://",
            "@",
            "İ",
            "x: ",
            "<td>4",
            "482913 is ",
            "\u{ad}",
            " ",
        ] {
            let body = piece.repeat(LIMIT / piece.len());
            let started = std::time::Instant::now();
            for kind in ["html", "plain"] {
                code(format!("Subject: code\r\nContent-Type: text/{kind}\r\n\r\n{body}").as_bytes());
            }
            assert!(started.elapsed().as_secs() < 5, "{piece:?}");
        }
    }
}
