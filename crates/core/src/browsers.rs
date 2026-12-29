// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What there is to know about a browser before somebody puts our extension into it: which one it is, where its page with
//! the extensions is, and how the title of its window tells that this page is in front. No program may open that page or look
//! into it, so the title is all there is.
use crate::sites::spaced;

/// Those that take extensions made for Chromium. Firefox and its family do not.
/// Does this program fetch files as a browser does?
pub fn fetches(exe: &str) -> bool {
    const FOX: [&str; 6] = ["firefox.exe", "librewolf.exe", "waterfox.exe", "zen.exe", "floorp.exe", "arc.exe"];
    Browser::of(exe).is_some() || exe.rsplit(['\\', '/']).next().is_some_and(|n| FOX.iter().any(|f| n.eq_ignore_ascii_case(f)))
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Edge,
    Brave,
    Opera,
    Vivaldi,
    /// Another one of the family. It is not called by a name we would only guess.
    #[default]
    Other,
}
/// Where the switch for the developer mode is, as far as we know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopRight,
    BottomLeft,
}
impl Browser {
    pub fn of(exe: &str) -> Option<Browser> {
        let exe = exe.replace('/', "\\").to_ascii_lowercase();
        Some(match exe.rsplit('\\').next()? {
            // Many are built from Chromium and keep that name.
            "chrome.exe" if exe.contains("\\google\\chrome") => Browser::Chrome,
            "chrome.exe" | "chromium.exe" | "helium.exe" => Browser::Other,
            "msedge.exe" => Browser::Edge,
            "brave.exe" => Browser::Brave,
            "opera.exe" => Browser::Opera,
            "vivaldi.exe" => Browser::Vivaldi,
            _ => return None,
        })
    }
    pub fn name(self) -> Option<&'static str> {
        Some(match self {
            Browser::Chrome => "Chrome",
            Browser::Edge => "Edge",
            Browser::Brave => "Brave",
            Browser::Opera => "Opera",
            Browser::Vivaldi => "Vivaldi",
            Browser::Other => return None,
        })
    }
    /// What has to be typed there. All of them understand the first one.
    pub fn address(self) -> &'static str {
        match self {
            Browser::Edge => "edge://extensions",
            _ => "chrome://extensions",
        }
    }
    /// Looked up for these three. For the others nobody is sent to a wrong corner.
    pub fn switch(self) -> Option<Corner> {
        match self {
            Browser::Chrome | Browser::Vivaldi => Some(Corner::TopRight),
            Browser::Edge => Some(Corner::BottomLeft),
            _ => None,
        }
    }
}

/// How Chrome and Edge call that page, taken from their own files. The language is theirs and need not be ours.
const PAGE: [&str; 43] = [
    "Extensions",
    "Uitbreidings",
    "الإضافات",
    "Разширения",
    "Rozšíření",
    "Udvidelser",
    "Erweiterungen",
    "Επεκτάσεις",
    "Extensiones",
    "Laiendused",
    "Laajennukset",
    "Mga Extension",
    "Proširenja",
    "Bővítmények",
    "Ekstensi",
    "Estensioni",
    "拡張機能",
    "확장 프로그램",
    "확장",
    "Plėtiniai",
    "Paplašinājumi",
    "Pelanjutan",
    "Utvidelser",
    "Extensies",
    "Rozszerzenia",
    "Extensões",
    "Extensii",
    "Расширения",
    "Rozšírenia",
    "Razširitve",
    "Додаци",
    "Tillägg",
    "ส่วนขยาย",
    "Uzantılar",
    "Розширення",
    "Tiện ích",
    "Phần mở rộng",
    "扩展程序",
    "扩展",
    "擴充功能",
    "Extensións",
    "Luzapenak",
    "Viðbætur",
];
/// Whether a window with this title shows the page with the extensions. Behind its name comes the name of the browser, in Edge
/// before that how many more pages there are.
pub fn lists_extensions(title: &str) -> bool {
    let title = spaced(title);
    PAGE.iter().filter_map(|w| title.strip_prefix(w)).any(|rest| {
        let seam = [" - ", " – ", " — "].iter().filter_map(|s| rest.find(s)).min();
        match seam {
            Some(0) => true,
            Some(i) => rest.starts_with(' ') && i < 60 && rest[..i].bytes().any(|b| b.is_ascii_digit()),
            None => rest.is_empty(),
        }
    })
}
/// The browser shows what is in our folder instead of taking it. It does so when the developer mode is off, and only then.
pub fn lists_folder(title: &str, folder: &str) -> bool {
    let plain = |s: &str| spaced(s).replace('/', "\\").to_lowercase();
    let folder = plain(folder);
    let folder = folder.trim_end_matches('\\');
    !folder.is_empty() && plain(title).contains(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_browser_goes_by_its_own_name() {
        for (exe, b) in [
            (r"C:\Program Files\Google\Chrome\Application\chrome.exe", Some(Browser::Chrome)),
            (r"C:\Users\a\AppData\Local\Google\Chrome SxS\Application\chrome.exe", Some(Browser::Chrome)),
            (r"C:\Users\a\AppData\Local\imput\Helium\Application\chrome.exe", Some(Browser::Other)),
            ("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", Some(Browser::Edge)),
            (r"C:\x\BRAVE.EXE", Some(Browser::Brave)),
            (r"C:\x\firefox.exe", None),
            // It draws parts of other programs.
            (r"C:\x\msedgewebview2.exe", None),
            ("", None),
        ] {
            assert_eq!(Browser::of(exe), b, "{exe}");
        }
        assert_eq!((Browser::Edge.address(), Browser::Brave.address()), ("edge://extensions", "chrome://extensions"));
        assert_eq!((Browser::Chrome.switch(), Browser::Edge.switch(), Browser::Other.switch()), (Some(Corner::TopRight), Some(Corner::BottomLeft), None));
    }
    #[test]
    fn the_title_tells_that_the_page_is_open() {
        for yes in [
            "Extensions – Google\u{a0}Chrome for Testing",
            "Extensions - Google Chrome",
            "Extensions et 1 page supplémentaire - Profil\u{a0}1 – Microsoft\u{200b}\u{a0}Edge",
            "Erweiterungen und 12 weitere Seiten - Profil 1 – Microsoft Edge",
            "확장 프로그램 - Chrome",
            "扩展 - Microsoft Edge",
            "拡張機能",
        ] {
            assert!(lists_extensions(yes), "{yes}");
        }
        for no in ["Nouvel onglet - Google Chrome", "Extensions for beginners - YouTube - Google Chrome", "Extensionsify - Google Chrome", "Chrome Web Store - Extensions - Google Chrome", ""] {
            assert!(!lists_extensions(no), "{no}");
        }
    }
    #[test]
    fn a_list_of_our_files_tells_that_the_switch_is_off() {
        let ours = r"C:\Users\Ada\AppData\Local\ButterSmooth\youtube-music\extension";
        assert!(lists_folder("Index de C:\\Users\\Ada\\AppData\\Local\\ButterSmooth\\youtube-music\\extension\\ - Google\u{a0}Chrome", ours));
        assert!(!lists_folder("Index of C:\\Users\\Ada\\ - Google Chrome", ours));
        assert!(!lists_folder("Extensions - Google Chrome", ours) && !lists_folder("anything", ""));
    }
}
