// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Whose service it is, as a picture. The shapes are those of the makers; where each comes from and under which licence
//! is in `res/makers/README.md`. One without a source worth trusting is not in here, and gets a neutral sign.
use crate::state::IconRef;
use crate::ui::{g, Ui};
use smooth_compose::Bitmap;
use smooth_core::color::{rgb, Color};
use smooth_core::path::Path;
use smooth_core::Rect;
use std::mem::ManuallyDrop;
use std::rc::Rc;

enum Look {
    /// An outline in the colour of the words, or in its own.
    Shape(&'static str, Option<u32>),
    /// Several colours that run into each other.
    Picture(&'static [u8]),
}
/// The names it goes by, and what it looks like.
const MAKERS: &[(&[&str], Look)] = &[
    (&["claude", "anthropic"], Look::Shape(include_str!("../res/makers/claude.svg"), Some(0xd97757))),
    (&["codex", "openai", "chatgpt"], Look::Shape(include_str!("../res/makers/openai.svg"), None)),
    (&["antigravity", "google antigravity"], Look::Picture(include_bytes!("../res/makers/antigravity.png"))),
    (&["gemini", "google gemini"], Look::Picture(include_bytes!("../res/makers/gemini.png"))),
    (&["cursor"], Look::Shape(include_str!("../res/makers/cursor.svg"), None)),
    (&["opencode"], Look::Shape(include_str!("../res/makers/opencode.svg"), None)),
    (&["github copilot", "copilot"], Look::Shape(include_str!("../res/makers/copilot.svg"), None)),
    (&["grok", "xai"], Look::Shape(include_str!("../res/makers/grok.svg"), None)),
];
/// How large a mark is among the others: one that is all straight and solid looks heavier than its size.
fn weight(i: usize) -> f32 {
    match MAKERS[i].0[0] {
        "opencode" => 0.86,
        "cursor" => 0.94,
        _ => 1.0,
    }
}
/// All shapes are drawn in a square of this size.
const SIDE: f32 = 24.0;

enum Made {
    Shape(Path, Option<Color>),
    Picture(Rc<Bitmap>),
}
thread_local! {
    /// Made once. They are never let go: when the thread ends it is too late for that (see `logo.rs`).
    static MADE: ManuallyDrop<Vec<Option<Made>>> = ManuallyDrop::new(MAKERS.iter().map(|m| make(&m.1)).collect());
}
fn make(l: &Look) -> Option<Made> {
    Some(match l {
        Look::Shape(svg, own) => Made::Shape(Path::of_svg(svg)?, own.map(rgb)),
        // Many times what is ever shown, and a fraction of the file.
        Look::Picture(png) => smooth_platform::image::decode(png, 160).ok().map(|p| Made::Picture(Bitmap::new(p.w, p.h, p.bgra)))?,
    })
}
/// Which of them `maker` is: "Claude", but also "claude code", and not "Claudette".
fn find(maker: &str) -> Option<usize> {
    let m = maker.trim().to_lowercase();
    MAKERS.iter().position(|(names, _)| names.iter().any(|n| m.strip_prefix(n).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))))
}

/// Everybody whose mark is known, for where there is nothing else to show.
pub const KNOWN: [&str; 6] = ["Claude", "Codex", "Antigravity", "Gemini", "Cursor", "OpenCode"];

/// The mark of `maker` in `r`, with so much of its light. A service nobody knows here lends the icon of its program, if
/// that is on this PC.
pub fn draw(ui: &Ui, maker: &str, r: Rect, light: f32) {
    let known = find(maker).is_some_and(|i| {
        let r = r.center(r.w * weight(i), r.h * weight(i));
        MADE.with(|m| match &m[i] {
            Some(Made::Shape(path, own)) => {
                let col = own.unwrap_or(ui.c.text);
                ui.p.shape(path, SIDE, r, col.alpha(col.a * light));
                true
            }
            Some(Made::Picture(b)) => {
                ui.p.image_fit(b, r, light);
                true
            }
            None => false,
        })
    });
    if known {
        return;
    }
    match ui.st.apps.iter().find(|a| !maker.is_empty() && a.name.eq_ignore_ascii_case(maker)) {
        Some(a) => ui.picture(&IconRef::App(a.id.clone()), r),
        None => ui.p.icon(g::BOLT, r, r.h * 0.72, ui.c.dim.alpha(ui.c.dim.a * light)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_mark_can_be_read() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED).unwrap() };
        for (names, look) in MAKERS {
            assert!(make(look).is_some(), "{names:?}");
        }
        assert!(KNOWN.iter().all(|k| find(k).is_some()));
    }
    #[test]
    fn services_are_known_by_all_their_names() {
        let same = |a: &str, b: &str| find(a).is_some() && find(a) == find(b);
        assert!(same("Claude", "claude code") && same("Codex", "OpenAI") && same("GitHub Copilot", "copilot-cli") && same(" Gemini ", "gemini"));
        for other in ["", "Budget", "Claudette", "Cursory", "My Claude"] {
            assert_eq!(find(other), None, "{other}");
        }
    }
}
