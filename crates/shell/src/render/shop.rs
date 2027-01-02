// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the pictures of the Store page have in them: views that begin with `store-`. A calm day in the language of the picture, nothing that
//! is there to be too long, and no names of others beyond what the program itself has to say. And the large Alt+Tab with pictures in its
//! windows: on the screen those are the window manager's, so for a file they come from a folder.
use super::*;
use crate::views::overview;

fn say(f: &'static str, e: &'static str) -> &'static str {
    if smooth_core::i18n::language_code() == "fr" {
        f
    } else {
        e
    }
}

pub fn dress(st: &mut State, name: &str) {
    names(st);
    match name.split('-').next().unwrap_or_default() {
        "start" | "day" => start(st),
        "calendar" => week(st),
        "clips" => clips(st),
        "mail" => mails(st),
        _ => {}
    }
}
/// Only what every PC has goes by its name, and what somebody has named themselves is in their language.
fn names(st: &mut State) {
    st.apps.iter_mut().filter(|a| a.id == "MSEdge").for_each(|a| a.name = say("Navigateur", "Browser").into());
    let home = say("Le Phare", "Lighthouse");
    st.net.name = home.into();
    st.net.networks.iter_mut().filter(|w| w.connected).for_each(|w| w.ssid = home.into());
    let other = |s: &mut String| match s.as_str() {
        "Headphones" => *s = say("Casque", "Headphones").into(),
        "Keyboard" => *s = say("Clavier", "Keyboard").into(),
        _ => {}
    };
    st.devices.iter_mut().for_each(|d| other(&mut d.name));
    st.sound.devices.iter_mut().for_each(|d| other(&mut d.name));
}
fn start(st: &mut State) {
    let store = |id: &str| format!("{id}_8wekyb3d8bbwe!App");
    let app = |id: String, name: &str| os::apps::App { id, name: name.into(), ..Default::default() };
    st.apps = vec![
        app("Microsoft.Windows.Explorer".into(), say("Explorateur", "Explorer")),
        app("MSEdge".into(), say("Navigateur", "Browser")),
        app(store("Microsoft.WindowsNotepad"), say("Bloc-notes", "Notepad")),
        app(store("Microsoft.WindowsCalculator"), say("Calculatrice", "Calculator")),
        app(store("Microsoft.Paint"), "Paint"),
        app(store("Microsoft.WindowsTerminal"), "Terminal"),
        app("Notes".into(), "Notes"),
        app(store("Microsoft.WindowsCamera"), say("Caméra", "Camera")),
        app(store("Microsoft.WindowsAlarms"), say("Horloge", "Clock")),
        app("Recipes".into(), say("Recettes", "Recipes")),
        app("Photos.Demo".into(), "Photos"),
        app("Maps.Demo".into(), say("Cartes", "Maps")),
        app("Budget.Demo".into(), "Budget"),
        app("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(), say("Paramètres", "Settings")),
    ];
    st.cfg.bar.start_pins = Some(st.apps.iter().map(|a| a.id.clone()).collect());
    let file = |dir: &str, name: &str| (name.to_string(), format!(r"C:\Users\Ada\{dir}\{name}"));
    st.recent = vec![
        file("Documents", say("Liste pour le week-end.docx", "Weekend list.docx")),
        file(say("Images", "Pictures"), say("Port au matin.jpg", "Harbour at dawn.jpg")),
        file("Documents", say("Budget de l’été.xlsx", "Summer budget.xlsx")),
        file(say("Téléchargements", "Downloads"), say("Billets de train.pdf", "Train tickets.pdf")),
    ];
    let day = st.today();
    st.todos = vec![Todo { text: say("Arroser les plantes", "Water the plants").into(), day, ..Default::default() }];
}
fn week(st: &mut State) {
    let other = |t: &mut String| {
        if t.contains("Lyon") {
            *t = say("Revue de conception", "Design review").into();
        } else if t.contains("Charlotte") {
            *t = say("Anniversaire d’Inès", "Inès’s birthday").into();
        }
    };
    st.events.iter_mut().for_each(|e| other(&mut e.title));
    st.own.iter_mut().for_each(|e| other(&mut e.title));
}
/// Copied within the last quarter of an hour.
fn clips(st: &mut State) {
    let utc = os::util::now();
    let pictures: Vec<_> = std::mem::take(&mut st.stash).items.into_iter().filter(|i| matches!(i.kind, StashKind::Image(_))).collect();
    for (n, i) in pictures.into_iter().enumerate() {
        st.stash.push(i.kind, utc - 9000 + n as i64, i.picture);
    }
    let all = [
        (
            700,
            StashKind::Files(vec![format!(r"C:\Users\Ada\Documents\{}", say("Budget de l’été.xlsx", "Summer budget.xlsx")), format!(r"C:\Users\Ada\Downloads\{}", say("Billets.pdf", "Tickets.pdf"))]),
        ),
        (420, StashKind::Text("#FFD97A".into())),
        (
            200,
            StashKind::Text(
                say(
                    "La capitainerie ouvre à huit heures. Prenez le dossier bleu et les deux jeux de clés, et demandez l’horaire des marées à l’accueil.",
                    "The harbour office opens at eight. Bring the blue folder and both sets of keys, and ask for the tide table at the desk.",
                )
                .into(),
            ),
        ),
        (50, StashKind::Text("https://www.example.org/harbour".into())),
        (20, StashKind::Text(say("Rendez-vous à l’entrée nord, 13:00", "Meet at the north entrance, 13:00").into())),
    ];
    for (ago, k) in all {
        st.stash.push(k, utc - ago, None);
    }
    st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
}
fn mails(st: &mut State) {
    if smooth_core::i18n::language_code() == "fr" {
        return;
    }
    for h in st.post.boxes.values_mut().flat_map(|b| b.heads.iter_mut()) {
        match h.name.as_str() {
            "Papa" => h.name = "Dad".into(),
            "Docteur Benoît Lefèvre" => h.name = "Dr Benoît Lefèvre".into(),
            _ => {}
        }
    }
}

/// What is in the windows of the large Alt+Tab: a folder with `1 5 A title.png`, `2 0 Another.png`…, that is the place in the row, the number of
/// the app in `demo`, and what the window is called. They are as large as their pictures.
pub fn live(st: &mut State, dir: &str) -> Vec<(isize, Rc<Bitmap>)> {
    let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "png")).collect();
    files.sort();
    let mut out = vec![];
    for (n, f) in files.iter().enumerate().take(st.switch.len()) {
        let name = f.file_stem().unwrap_or_default().to_string_lossy();
        let mut parts = name.splitn(3, ' ').skip(1);
        let app = parts.next().and_then(|a| a.parse::<usize>().ok()).unwrap_or(0) % st.apps.len();
        let (h, id) = (st.switch[n], st.apps[app].id.clone());
        let Ok(p) = os::image::load(&f.to_string_lossy(), 4096) else { continue };
        let title = format!("{} - {}", parts.next().unwrap_or_default(), st.app_name(&id));
        st.owner.insert(h, id.clone());
        if let Some(w) = st.wins.iter_mut().find(|w| w.hwnd == h) {
            (w.title, w.aumid, w.minimized, w.size) = (title, id, false, (p.w as f32, p.h as f32));
        }
        st.shapes.push((h, (p.w as f32, p.h as f32)));
        out.push((h, Bitmap::new(p.w, p.h, p.bgra)));
    }
    st.switch.truncate(out.len());
    st.selected = st.selected.min(out.len().saturating_sub(1));
    out
}
/// All that lies on the page of the large Alt+Tab, in the order and the places of `overlay/centre.rs` and `compose/thumbs/wall.rs`: the mark, the
/// title, the live pictures with the sign of their program, and the cross as it is under the pointer.
pub fn wall(p: &mut Painter, st: &State, ctx: Ctx, at: Rect, k: f32, live: &[(isize, Rc<Bitmap>)]) {
    let plan = overview::plan(st, ctx);
    // Those are in pixels, and here everything is painted in points.
    let points = |r: Rect| rect(r.x / k, r.y / k, r.w / k, r.h / k);
    if let Some((r, round)) = overview::mark(&plan, st.selected, at, k) {
        // Its line lies within its edge, as that of a `Frame` does.
        let line = (overview::RING * k).round() / k;
        p.stroke(points(r), round / k, line, st.pal.chosen);
    }
    p.inner(plan.line.offset(at.x, at.y), |p| overview::line(p, st, ctx));
    for (i, piece) in overview::pieces(st, &plan, at, k).into_iter().enumerate() {
        let Some((_, b)) = live.iter().find(|l| l.0 == piece.source) else { continue };
        let (r, round) = (points(piece.at), piece.radius / k);
        let bright = if i == st.selected { 1.0 } else { piece.rest };
        p.fill(r.inset(0.5, 0.5), round, Color::BLACK); // typed: under a picture
        p.image(b, r, round, bright);
        if let Some((sign, to)) = &piece.badge {
            p.image(sign, points(*to), 0.0, 1.0);
        }
        if i == st.selected {
            if let Some((seen, _)) = overview::cross(r) {
                p.small(seen, 1.0 / k, |p| overview::draw_cross(p, k, false));
            }
        }
    }
}
