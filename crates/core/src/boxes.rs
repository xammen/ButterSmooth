// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Several mailboxes beside each other: what each is called, by which colour it is known, and whether two addresses are one.
//! A name is made of what tells the addresses apart, so nobody has to think of one while connecting.
use crate::config::Mailbox;
use crate::mail::domain;

/// So many colours there are. Beyond that they begin again, and the sign is an outline.
pub const COLOURS: u8 = 6;
/// As many letters as a name can have.
pub const LONGEST: usize = 24;

/// The same mailbox has the same key, however its address is written.
pub fn key(address: &str) -> String {
    let address = address.trim().to_lowercase();
    let Some((local, host)) = address.rsplit_once('@') else { return address };
    let bare = local.split('+').next().unwrap_or(local);
    let without = |signs: &[char]| bare.chars().filter(|c| !signs.contains(c)).collect::<String>();
    match host {
        "gmail.com" | "googlemail.com" => without(&['.']) + "@gmail.com",
        "icloud.com" | "me.com" | "mac.com" => format!("{bare}@icloud.com"),
        "proton.me" | "protonmail.com" | "protonmail.ch" | "pm.me" => without(&['.', '-', '_']) + "@proton.me",
        _ => address,
    }
}
pub fn same(a: &str, b: &str) -> bool {
    key(a) == key(b)
}

/// The provider, or the house whose domain it is.
fn house(address: &str) -> String {
    let host = domain(address);
    let known = match host.as_str() {
        "gmail.com" | "googlemail.com" => "Gmail",
        "icloud.com" | "me.com" | "mac.com" => "iCloud",
        "proton.me" | "protonmail.com" | "protonmail.ch" | "pm.me" => "Proton",
        "orange.fr" | "wanadoo.fr" => "Orange",
        "free.fr" => "Free",
        "sfr.fr" | "neuf.fr" => "SFR",
        "laposte.net" => "La Poste",
        "ymail.com" | "rocketmail.com" => "Yahoo",
        h if h.starts_with("yahoo.") => "Yahoo",
        h if h.starts_with("gmx.") => "GMX",
        h if h.starts_with("fastmail.") => "Fastmail",
        _ => "",
    };
    if !known.is_empty() {
        return known.into();
    }
    let parts: Vec<&str> = host.split('.').collect();
    // `example.co.uk` is not the house of "co".
    let at = match parts.len() {
        0 | 1 => 0,
        n if n > 2 && parts[n - 2].len() <= 3 => n - 3,
        n => n - 2,
    };
    large(parts.get(at).copied().unwrap_or(""))
}
fn large(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
fn local(address: &str) -> &str {
    address.rsplit_once('@').map_or(address, |a| a.0)
}
fn words(address: &str) -> Vec<String> {
    local(address).split(['.', '_', '-', '+']).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}
/// What tells this one from the others of its house. Nothing, if it is what they all begin with.
fn special(address: &str, others: &[&str]) -> String {
    let all: Vec<_> = others.iter().map(|o| words(o)).collect();
    let own: Vec<_> = words(address).into_iter().filter(|w| !all.iter().all(|o| o.contains(w))).collect();
    let name = large(&own.join(" "));
    // Long ones that begin alike would look alike once they are cut, so it is the end that is shown.
    let alike = |o: &&str| words(o).join(" ").chars().zip(own.join(" ").chars()).take_while(|(a, b)| a == b).count() >= 8;
    let n = name.chars().count();
    // A single letter says too little. With what stands before it, it can be found again.
    if n == 1 {
        let whole: Vec<char> = local(address).chars().collect();
        return "…".to_string() + &whole[whole.len().saturating_sub(8)..].iter().collect::<String>();
    }
    if n > 16 && others.iter().any(alike) {
        return "…".to_string() + &name.chars().skip(n - 12).collect::<String>();
    }
    name
}

/// Nothing is different that the connection has to know about.
pub fn connects_alike(a: &Mailbox, b: &Mailbox) -> bool {
    (a.enabled, &a.server, &a.user, &a.fingerprint) == (b.enabled, &b.server, &b.user, &b.fingerprint)
}
/// What the mailboxes are called, in their order. No two are called the same.
pub fn names(all: &[Mailbox]) -> Vec<String> {
    let houses: Vec<_> = all.iter().map(|m| house(&m.user)).collect();
    let mut out: Vec<String> = all
        .iter()
        .enumerate()
        .map(|(i, m)| {
            if !m.name.is_empty() {
                return m.name.clone();
            }
            let others: Vec<&str> = all.iter().enumerate().filter(|(k, _)| *k != i && houses[*k] == houses[i]).map(|(_, o)| o.user.as_str()).collect();
            let name = if others.is_empty() { String::new() } else { special(&m.user, &others) };
            if name.is_empty() {
                houses[i].clone()
            } else {
                name
            }
        })
        .collect();
    let lower: Vec<_> = out.iter().map(|n| n.to_lowercase()).collect();
    for (i, m) in all.iter().enumerate() {
        if m.name.is_empty() && (out[i].is_empty() || lower.iter().filter(|n| **n == lower[i]).count() > 1) {
            out[i].clone_from(&m.user);
        }
    }
    out
}
/// Call it something else. Nothing, or what it is called anyway, leaves the name to us.
pub fn rename(all: &mut [Mailbox], user: &str, name: &str) {
    let Some(i) = all.iter().position(|m| m.user == user) else { return };
    let was = std::mem::take(&mut all[i].name);
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST).collect();
    let name = name.trim_end().to_string();
    let now = names(all);
    if name.is_empty() || name == now[i] && was != name {
        return;
    }
    let taken = |n: &str| now.iter().enumerate().any(|(k, o)| k != i && o.to_lowercase() == n.to_lowercase());
    all[i].name = (2..).map(|n| format!("{name} {n}")).find(|n| !taken(n)).filter(|_| taken(&name)).unwrap_or(name);
}

/// Every mailbox gets a colour nobody else has, and keeps it.
pub fn colour(all: &mut [Mailbox]) {
    for i in 0..all.len() {
        let taken = |c: u8, before: &[Mailbox]| before.iter().any(|m| m.colour == c);
        if all[i].colour == 0 || all[i].colour > 2 * COLOURS || taken(all[i].colour, &all[..i]) {
            all[i].colour = (1..=2 * COLOURS).find(|c| !all.iter().any(|m| m.colour == *c)).unwrap_or((i % (2 * COLOURS as usize)) as u8 + 1);
        }
    }
}
/// Another colour for this one. Whoever had it takes the old one.
pub fn paint(all: &mut [Mailbox], user: &str, colour: u8) {
    let Some(i) = all.iter().position(|m| m.user == user) else { return };
    let was = std::mem::replace(&mut all[i].colour, colour);
    if let Some(o) = all.iter_mut().find(|m| m.user != user && m.colour == colour) {
        o.colour = was;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(users: &[&str]) -> Vec<Mailbox> {
        users.iter().map(|u| Mailbox { user: u.to_string(), enabled: true, ..Default::default() }).collect()
    }
    fn called(users: &[&str]) -> String {
        names(&all(users)).join(", ")
    }
    #[test]
    fn a_name_is_what_tells_them_apart() {
        assert_eq!(called(&["camille@gmail.com", "camille@icloud.com", "c.d@orange.fr"]), "Gmail, iCloud, Orange");
        assert_eq!(called(&["camille.delacroix@gmail.com", "camille.travail@gmail.com", "camille@icloud.com"]), "Delacroix, Travail, iCloud");
        assert_eq!(called(&["camille@gmail.com", "camille.pro@gmail.com"]), "Gmail, Pro");
        assert_eq!(called(&["zoe@gmail.com", "camille.d@gmail.com"]), "Zoe, Camille d");
        assert_eq!(called(&["contact@atelier-delacroix.fr", "me@example.co.uk", "a@mail.univ-lyon.fr"]), "Atelier-delacroix, Example, Univ-lyon");
        // Long ones that are alike for most of their length.
        assert_eq!(
            called(&["association.saint-jean.tresorerie@gmail.com", "association.saint-jean.secretariat@gmail.com", "association.saint-jean.benevoles@gmail.com"]),
            "Tresorerie, Secretariat, Benevoles"
        );
        assert_eq!(called(&["associationsaintjeantresorerie@gmail.com", "associationsaintjeansecretariat@gmail.com"]), "…antresorerie, …nsecretariat");
        // When nothing else tells them apart, the address does.
        assert_eq!(called(&["contact@atelier.fr", "contact@atelier.com"]), "contact@atelier.fr, contact@atelier.com");
        assert_eq!(called(&["camille.1@gmail.com", "camille.2@gmail.com"]), "…amille.1, …amille.2");
        assert_eq!(called(&["", "x"]).matches(", ").count(), 1);
    }
    #[test]
    fn a_name_of_ones_own() {
        let mut v = all(&["camille.delacroix@gmail.com", "camille.travail@gmail.com", "camille@orange.fr"]);
        rename(&mut v, "camille.delacroix@gmail.com", "  Perso  ");
        // The others keep what they were called.
        assert_eq!(names(&v), ["Perso", "Travail", "Orange"]);
        // Two are never called the same.
        rename(&mut v, "camille@orange.fr", "perso");
        assert_eq!(names(&v), ["Perso", "Travail", "perso 2"]);
        rename(&mut v, "camille@orange.fr", "");
        rename(&mut v, "camille.delacroix@gmail.com", " ");
        assert!(v.iter().all(|m| m.name.is_empty()));
        // What it is called anyway is not written down.
        rename(&mut v, "camille@orange.fr", "Orange");
        assert_eq!(v[2].name, "");
        rename(&mut v, "camille@orange.fr", &"é".repeat(60));
        assert_eq!(v[2].name.chars().count(), LONGEST);
        // One keeps the name somebody gave, also if it is typed again.
        rename(&mut v, "camille@orange.fr", "Maison");
        rename(&mut v, "camille@orange.fr", "Maison");
        assert_eq!(v[2].name, "Maison");
        // Another mailbox comes along with that name by itself.
        rename(&mut v, "camille@orange.fr", "iCloud");
        v.extend(all(&["camille@icloud.com"]));
        assert_eq!(names(&v)[2..], ["iCloud", "camille@icloud.com"]);
    }
    #[test]
    fn no_two_colours_are_alike() {
        let mut v = all(&["a@x.fr", "b@x.fr", "c@x.fr", "d@x.fr"]);
        v[1].colour = 1;
        v[3].colour = 200;
        colour(&mut v);
        assert_eq!(v.iter().map(|m| m.colour).collect::<Vec<_>>(), [2, 1, 3, 4]);
        paint(&mut v, "a@x.fr", 3);
        assert_eq!(v.iter().map(|m| m.colour).collect::<Vec<_>>(), [3, 1, 2, 4]);
        paint(&mut v, "a@x.fr", 6);
        v.remove(1);
        v.extend(all(&["e@x.fr"]));
        colour(&mut v);
        assert_eq!(v.iter().map(|m| m.colour).collect::<Vec<_>>(), [6, 2, 4, 1]);
        let mut many = all(&["a"; 20]);
        colour(&mut many);
        let first: std::collections::HashSet<_> = many[..12].iter().map(|m| m.colour).collect();
        assert!(first.len() == 12 && many.iter().all(|m| (1..=12).contains(&m.colour)));
    }
    #[test]
    fn one_mailbox_with_two_spellings() {
        for (a, b) in [
            ("Camille.Delacroix@gmail.com", "camilledelacroix+achats@googlemail.com"),
            ("camille@me.com", " camille@icloud.com"),
            ("camille-d@proton.me", "camille.d@protonmail.com"),
            ("A@Orange.fr", "a@orange.fr"),
        ] {
            assert!(same(a, b), "{a} {b}");
        }
        for (a, b) in [("a.b@orange.fr", "ab@orange.fr"), ("camille@gmail.com", "camille@icloud.com"), ("a@gmail.com", "b@gmail.com"), ("a+b@orange.fr", "a@orange.fr")] {
            assert!(!same(a, b), "{a} {b}");
        }
    }
}
