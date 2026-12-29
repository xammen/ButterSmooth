// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The marks of the services named in the settings, as their makers draw them. The files, where they are from and under
//! which licence: `res/marks/README.md`. Nothing is changed about them. A service without a trustworthy source gets a
//! neutral sign, and so does what is no service at all.
use crate::ui::{g, Ui};
use smooth_compose::Drawing;
use smooth_core::color::{rgb, Color};
use smooth_core::guide::Provider;
use smooth_core::Rect;
use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::rc::Rc;

/// One entry for each service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Gmail,
    Icloud,
    ProtonMail,
    Yahoo,
    Fastmail,
    Orange,
    Free,
    Sfr,
    Spotify,
    Github,
    Discord,
    Youtube,
    YoutubeMusic,
    Wikipedia,
    GoogleMaps,
    /// Not a service: a glyph for what has no mark.
    Sign(char),
}
use Mark::*;

macro_rules! file {
    ($n:literal) => {
        include_bytes!(concat!("../res/marks/", $n, ".svg")).as_slice()
    };
}

/// The files, for dark grounds and for light ones.
fn files(m: Mark) -> Option<[&'static [u8]; 2]> {
    let one = |f: &'static [u8]| Some([f, f]);
    match m {
        Gmail => one(file!("gmail")),
        Icloud => one(file!("icloud")),
        ProtonMail => one(file!("proton-mail")),
        Yahoo => one(file!("yahoo")),
        Fastmail => one(file!("fastmail")),
        Orange => one(file!("orange")),
        Free => one(file!("free")),
        Sfr => one(file!("sfr")),
        Spotify => one(file!("spotify")),
        Youtube => one(file!("youtube")),
        YoutubeMusic => one(file!("youtube-music")),
        GoogleMaps => one(file!("google-maps")),
        // These are in one colour, and come in black and in white.
        Github => Some([file!("github-white"), file!("github")]),
        Discord => Some([file!("discord-white"), file!("discord")]),
        Wikipedia => Some([file!("wikipedia-white"), file!("wikipedia")]),
        Sign(_) => None,
    }
}

type Read = RefCell<HashMap<(Mark, bool), Rc<Drawing>>>;
thread_local! {
    /// Never let go: when the thread ends it is too late for that, as in `logo.rs`.
    static READ: ManuallyDrop<Read> = ManuallyDrop::default();
}

/// The mark of Discord as its app has it: white on its own blue, in dark and in light.
pub fn tile(ui: &Ui, m: Mark, r: Rect) {
    ui.p.fill(r, r.h * 0.28, rgb(0x5865f2));
    draw_on(ui, m, r.center(r.w * 0.64, r.h * 0.64), true);
}
/// A mark in the middle of `r`, as large as it fits.
pub fn draw(ui: &Ui, m: Mark, r: Rect) {
    draw_on(ui, m, r, ui.c.dark);
}
fn draw_on(ui: &Ui, m: Mark, r: Rect, dark: bool) {
    let Some(svg) = files(m) else {
        return if let Sign(glyph) = m {
            ui.p.icon(glyph, r, r.h * 0.75, ui.c.dim)
        };
    };
    // A name written out in dark red: it needs a white ground to be read on a dark one.
    let word = m == Free;
    if word {
        ui.p.fill(r, r.h * 0.26, Color::WHITE);
    }
    let d = READ.with(|k| k.borrow_mut().entry((m, dark)).or_insert_with(|| Rc::new(Drawing::new(svg[!dark as usize]))).clone());
    ui.p.drawing(&d, if word { r.inset(r.w * 0.1, 0.0) } else { r });
}

/// Whose mailbox it is, by the server it is read from.
pub fn of_mail(server: &str) -> Mark {
    match Provider::at(server) {
        Provider::Gmail => Gmail,
        Provider::Icloud => Icloud,
        Provider::Proton => ProtonMail,
        Provider::Other => match server {
            "imap.mail.yahoo.com" => Yahoo,
            "imap.fastmail.com" => Fastmail,
            "imap.orange.fr" => Orange,
            "imap.free.fr" => Free,
            "imap.sfr.fr" => Sfr,
            _ => Sign(g::MAIL),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [Mark; 15] = [Gmail, Icloud, ProtonMail, Yahoo, Fastmail, Orange, Free, Sfr, Spotify, Github, Discord, Youtube, YoutubeMusic, Wikipedia, GoogleMaps];
    #[test]
    fn every_mark_can_be_read() {
        for m in ALL {
            for svg in files(m).unwrap() {
                let s = std::str::from_utf8(svg).unwrap();
                // What Direct2D does not know, it leaves out without a word.
                assert!(s.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=") && !s.contains("<style") && !s.contains(" style="), "{m:?}");
            }
        }
    }
    #[test]
    #[ignore = "needs a desktop"]
    fn every_mark_can_be_seen() {
        crate::reel::on_stage();
        let gfx = smooth_compose::Gfx::new().unwrap();
        for m in ALL {
            for svg in files(m).unwrap() {
                let d = Drawing::new(svg);
                let (mut ok, side) = (false, 64);
                let px = gfx.offscreen(side, side, 1.0, |p| ok = p.drawing(&d, p.area())).unwrap();
                assert!(ok && px.chunks(4).filter(|p| p[3] > 200).count() > 200, "{m:?} leaves its place empty");
            }
        }
    }
    #[test]
    fn a_mailbox_is_known_by_its_server() {
        let of = |user: &str| of_mail(smooth_core::mail::guess(user));
        assert_eq!(of("a@gmail.com"), Gmail);
        assert_eq!(of("a@sfr.fr"), Sfr);
        assert_eq!(of("a@gmx.de"), Sign(g::MAIL));
        assert_eq!(of("a@example.com"), Sign(g::MAIL));
        assert_eq!(of_mail("127.0.0.1:1143"), ProtonMail);
    }
}
