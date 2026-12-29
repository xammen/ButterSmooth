// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Closing the hungriest programs from the list that shows them: which may be closed, how far each has got, and
//! which row stands where. A program is asked first, like by the cross of its window. Ending it by force is a second
//! step, only offered, and only taken when somebody clicks it.

/// One process for good: Windows gives the number of one that ended to another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id {
    pub created: u64,
    pub pid: u32,
}

/// What Windows says about a process. `None`: it would not say.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub pid: u32,
    pub path: String,
    pub session: Option<u32>,
    /// It runs for the same user as we do.
    pub ours: Option<bool>,
    pub elevated: Option<bool>,
    /// Windows stops when it ends.
    pub critical: Option<bool>,
    pub protected: Option<bool>,
    /// Windows would let us end it.
    pub may_end: bool,
}
/// The same about ourselves.
#[derive(Clone, Debug, Default)]
pub struct Here {
    pub path: String,
    pub session: Option<u32>,
    pub elevated: bool,
    /// The folder Windows is in.
    pub windows: String,
    /// The process that draws the desktop.
    pub shell: u32,
}
/// Why a program cannot be closed from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Windows,
    Ours,
    /// It draws pages inside other programs.
    Shared,
    /// Of Windows itself, or of somebody else who is signed in.
    Account,
    /// Has rights we do not have, mostly those of an administrator.
    Rights,
    /// It guards the computer, or Windows guards it.
    Guarded,
    Unknown,
}

fn plain(path: &str) -> String {
    let p = path.replace('/', "\\").to_lowercase();
    p.strip_prefix(r"\\?\").unwrap_or(&p).trim_end_matches('\\').to_string()
}
fn file(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}
/// Folders of programs that look after the computer. Most are guarded by Windows or refuse by themselves; this is for the rest.
const GUARDS: [&str; 22] = [
    "windows defender",
    "windows defender advanced threat protection",
    "microsoft security client",
    "avast software",
    "avg",
    "avira",
    "bitdefender",
    "bitdefender agent",
    "crowdstrike",
    "eset",
    "f-secure",
    "g data",
    "kaspersky lab",
    "malwarebytes",
    "mcafee",
    "mcafee.com",
    "norton",
    "norton security",
    "riot vanguard",
    "sentinelone",
    "sophos",
    "trend micro",
];
fn shared(path: &str) -> bool {
    file(path) == "msedgewebview2.exe"
}

/// The program, what an update makes of it, and the same under the name it had before 0.1.0.
fn is_ours(file: &str) -> bool {
    ["buttersmooth", "smooth"].iter().filter_map(|n| file.strip_prefix(n)).any(|rest| matches!(rest, ".exe" | ".old.exe" | ".new.exe"))
}
/// Why this process has to be left alone, or `None` if it may be closed. Whatever is not known counts against it.
pub fn refusal(f: &Facts, here: &Here) -> Option<Why> {
    let (path, windows, own) = (plain(&f.path), plain(&here.windows), plain(&here.path));
    if f.pid <= 4 || f.critical == Some(true) || f.pid == here.shell {
        return Some(Why::Windows);
    }
    if file(&path).is_empty() || !path.contains('\\') || windows.is_empty() || own.is_empty() {
        return Some(Why::Unknown);
    }
    if path.strip_prefix(&windows).is_some_and(|r| r.starts_with('\\')) {
        return Some(Why::Windows);
    }
    // The watcher, another copy, and the old version during an update.
    if path == own || is_ours(file(&path)) {
        return Some(Why::Ours);
    }
    if shared(&path) {
        return Some(Why::Shared);
    }
    if f.protected == Some(true) || file(&path) == "sechealthui.exe" || path.split('\\').any(|p| GUARDS.contains(&p)) {
        return Some(Why::Guarded);
    }
    match (f.session, here.session) {
        (Some(a), Some(b)) if a == b => {}
        (Some(_), Some(_)) => return Some(Why::Account),
        _ => return Some(Why::Unknown),
    }
    if f.ours == Some(false) {
        return Some(Why::Account);
    }
    // In our own session only those above us do not show whom they run for.
    if f.ours.is_none() || f.elevated == Some(true) && !here.elevated {
        return Some(Why::Rights);
    }
    if f.elevated.is_none() || f.critical.is_none() || f.protected.is_none() {
        return Some(Why::Unknown);
    }
    (!f.may_end).then_some(Why::Guarded)
}

/// A running process: which one, who started it, and its program.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub id: Id,
    pub parent: u32,
    pub exe: String,
}
/// Whether `a` was started by one of `them`. The number of a parent that ended may belong to somebody younger by now.
fn child(a: &Running, them: &[Id]) -> bool {
    them.iter().any(|p| p.pid == a.parent && p.pid != a.id.pid && p.created <= a.id.created)
}
/// What belongs to a program that was asked to close: the processes it had then and is left with, and those of the same
/// file they have started since. A copy opened meanwhile by the user is somebody else.
pub fn family(asked: &[Id], exe: &str, now: &[Running]) -> Vec<Id> {
    let same: Vec<&Running> = now.iter().filter(|r| r.exe.eq_ignore_ascii_case(exe)).collect();
    let mut out: Vec<Id> = same.iter().map(|r| r.id).filter(|i| asked.contains(i)).collect();
    loop {
        let more: Vec<Id> = same.iter().filter(|r| !out.contains(&r.id) && child(r, &out)).map(|r| r.id).collect();
        if more.is_empty() {
            // The oldest first: it is the one that would start the others again.
            out.sort_unstable();
            return out;
        }
        out.extend(more);
    }
}
/// Whether other work is going on inside a program: a terminal with its shells, an editor with what it runs, or
/// several copies of something that has no window.
pub fn hosts(ids: &[Id], exe: &str, all: &[Running]) -> bool {
    let other = |r: &&Running| !r.exe.is_empty() && !r.exe.eq_ignore_ascii_case(exe);
    all.iter().filter(other).any(|r| {
        let p = plain(&r.exe);
        file(&p) != "conhost.exe" && !shared(&p) && child(r, ids)
    }) || all.iter().filter(|r| ids.contains(&r.id) && !child(r, ids)).count() > 1
}

/// A program and what it takes, its processes added together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub exe: String,
    pub cpu: f32,
    pub memory: u64,
    pub ids: Vec<Id>,
    pub no: Option<Why>,
    /// Other work may be going on in it.
    pub hosts: bool,
}

/// What a program that was asked to close looks like now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub alive: usize,
    /// One of its windows, 0 if there is none.
    pub window: isize,
    /// A dialog of it is open, and the window behind it waits.
    pub asks: bool,
    pub hung: bool,
}

/// How far closing has got. Times are in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Rest,
    Asked(u64),
    /// It has a question, most likely whether to save.
    Question,
    /// The question is gone: it closes now, or it stays.
    Answered(u64),
    /// It is still there, and can be ended by force.
    Offered(u64),
    Ending(u64),
    /// Windows did not let us.
    Refused(u64),
    /// It has ended, and gave back that much memory if that is known.
    Gone(u64, Option<u64>),
}

/// What can be clicked in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Close,
    /// End it by force.
    Force,
    /// Let it be after all.
    Leave,
    /// Bring its window forward.
    Show,
}

/// How long a program has to close by itself.
pub const PATIENCE: u64 = 5000;
/// One that no longer answers its window will not get there.
const HUNG: u64 = 2000;
/// After a question: either it goes now, or somebody chose to go on working.
const DECIDED: u64 = 2000;
const ENDING: u64 = 4000;
const COMPLAINT: u64 = 4000;
/// How long a row says that its program is gone.
const LINGER: u64 = 1800;
/// The second click of a double click must not reach what has just appeared.
const HASTE: u64 = 600;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub program: Program,
    pub phase: Phase,
    /// A window of it that can be shown.
    pub window: isize,
    /// What it took when it was asked.
    pub took: u64,
}
impl Row {
    /// Whether the cross can be used.
    pub fn closable(&self) -> bool {
        self.program.no.is_none() && !self.program.ids.is_empty() && matches!(self.phase, Phase::Rest | Phase::Question)
    }
    fn saw(&mut self, s: Seen, now: u64) {
        let late = |at: u64, by: u64| now.saturating_sub(at) >= by;
        if matches!(self.phase, Phase::Rest | Phase::Gone(..)) {
            return;
        }
        if s.alive == 0 {
            self.phase = Phase::Gone(now, (self.took > 0).then_some(self.took));
            return;
        }
        self.window = s.window;
        self.phase = match self.phase {
            Phase::Asked(at) if s.hung && late(at, HUNG) => Phase::Offered(now),
            Phase::Asked(_) | Phase::Answered(_) if s.asks && !s.hung => Phase::Question,
            Phase::Asked(at) if late(at, PATIENCE) => Phase::Offered(now),
            Phase::Question if s.hung => Phase::Offered(now),
            Phase::Question if !s.asks => Phase::Answered(now),
            // Its windows are gone, so it is on its way out and may be writing something.
            Phase::Answered(at) if s.window == 0 => Phase::Asked(at),
            Phase::Answered(at) if late(at, DECIDED) => Phase::Rest,
            Phase::Ending(at) if late(at, ENDING) => Phase::Refused(now),
            Phase::Refused(at) if late(at, COMPLAINT) => Phase::Rest,
            p => p,
        };
    }
}

/// The list on show.
#[derive(Clone, Debug, Default)]
pub struct Rows {
    pub list: Vec<Row>,
    /// Goes up when a row leaves and the ones below close up.
    pub turn: u32,
    /// Nothing can be closed yet: the order is still a guess.
    pub early: bool,
}
impl Rows {
    pub const MOST: usize = 6;

    pub fn row(&self, exe: &str) -> Option<&Row> {
        self.list.iter().find(|r| r.program.exe == exe)
    }
    fn find(&mut self, exe: &str) -> Option<&mut Row> {
        self.list.iter_mut().find(|r| r.program.exe == exe)
    }
    /// Those whose processes have to be looked at.
    pub fn watched(&self) -> impl Iterator<Item = &Row> {
        self.list.iter().filter(|r| !matches!(r.phase, Phase::Rest | Phase::Gone(..)))
    }
    /// Whether something is about to happen any moment.
    pub fn hurried(&self) -> bool {
        self.watched().any(|r| matches!(r.phase, Phase::Asked(_) | Phase::Answered(_) | Phase::Ending(_)))
    }

    /// New numbers, the hungriest first, with everything that is on show and still runs. `held`: somebody is aiming at
    /// the list, so every row stays where it is. Otherwise only those that are being closed do.
    pub fn update(&mut self, mut fresh: Vec<Program>, held: bool, now: u64) {
        let old = std::mem::take(&mut self.list);
        let mut take = |exe: &str| fresh.iter().position(|p| p.exe == exe).map(|i| fresh.remove(i));
        let mut kept: Vec<Option<Row>> = vec![];
        for mut r in old {
            let gone = matches!(r.phase, Phase::Gone(at, _) if now.saturating_sub(at) >= LINGER);
            if !held && (gone || r.phase == Phase::Rest) {
                self.turn += gone as u32;
                kept.push(None);
                continue;
            }
            match (take(&r.program.exe), r.phase) {
                (_, Phase::Gone(..)) => {}
                (Some(p), Phase::Rest) => r.program = p,
                // The processes stay those that were asked.
                (Some(p), _) => (r.program.cpu, r.program.memory) = (p.cpu, p.memory),
                (None, Phase::Rest) => r.phase = Phase::Gone(now, None),
                (None, _) => {}
            }
            kept.push(Some(r));
        }
        let mut next = fresh.into_iter().map(|program| Row { program, ..Row::default() });
        if held && !kept.is_empty() {
            self.list = kept.into_iter().flatten().collect();
            return;
        }
        let many = kept.len().max(Self::MOST);
        kept.resize(many, None);
        for slot in kept.iter_mut().filter(|s| s.is_none()) {
            *slot = next.next();
        }
        self.list = kept.into_iter().flatten().collect();
    }

    /// The cross was clicked. The program to ask, if this is the first step. When it has a question open, another
    /// click means that nobody wants to answer.
    pub fn close(&mut self, exe: &str, now: u64) -> Option<Program> {
        if self.early {
            return None;
        }
        let r = self.find(exe).filter(|r| r.closable())?;
        if r.phase == Phase::Question {
            r.phase = Phase::Offered(now);
            return None;
        }
        (r.phase, r.took, r.window) = (Phase::Asked(now), 0, 0);
        Some(r.program.clone())
    }
    /// It has been asked: what its processes took at that moment, or why it was left alone. Without a window there was nobody to ask.
    pub fn asked(&mut self, exe: &str, r: Result<(u64, isize), Why>, now: u64) {
        let Some(row) = self.find(exe).filter(|r| matches!(r.phase, Phase::Asked(_))) else { return };
        match r {
            Ok((took, window)) => {
                (row.took, row.window) = (took, window);
                if window == 0 {
                    row.phase = Phase::Offered(now);
                }
            }
            Err(w) => (row.program.no, row.phase) = (Some(w), Phase::Rest),
        }
    }
    pub fn saw(&mut self, exe: &str, s: Seen, now: u64) {
        if let Some(r) = self.find(exe) {
            r.saw(s, now);
        }
    }
    /// End it by force. The program, only if that was on offer long enough to be read.
    pub fn force(&mut self, exe: &str, now: u64) -> Option<Program> {
        let r = self.find(exe).filter(|r| matches!(r.phase, Phase::Offered(at) if now.saturating_sub(at) >= HASTE))?;
        r.phase = Phase::Ending(now);
        Some(r.program.clone())
    }
    /// Force came to nothing.
    pub fn refused(&mut self, exe: &str, now: u64) {
        if let Some(r) = self.find(exe).filter(|r| matches!(r.phase, Phase::Ending(_))) {
            r.phase = Phase::Refused(now);
        }
    }
    /// Never mind.
    pub fn leave(&mut self, exe: &str) {
        if let Some(r) = self.find(exe).filter(|r| matches!(r.phase, Phase::Offered(_))) {
            r.phase = Phase::Rest;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> Here {
        Here { path: r"C:\Users\ada\Apps\ButterSmooth.exe".into(), session: Some(1), elevated: false, windows: r"C:\WINDOWS".into(), shell: 900 }
    }
    fn good(path: &str) -> Facts {
        Facts { pid: 50, path: path.into(), session: Some(1), ours: Some(true), elevated: Some(false), critical: Some(false), protected: Some(false), may_end: true }
    }
    const CHROME: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";

    #[test]
    fn an_ordinary_program_may_be_closed() {
        for p in [CHROME, r"D:\Games\x\game.exe", r"C:\Program Files\WindowsApps\Notepad_1\Notepad.exe", r"C:\Windows Tools\a.exe", r"\\server\share\tool.exe"] {
            assert_eq!(refusal(&good(p), &here()), None, "{p}");
        }
    }
    #[test]
    fn windows_is_left_alone() {
        for p in ["csrss", "wininit", "winlogon", "lsass", "services", "smss", "svchost", "dwm"] {
            assert_eq!(refusal(&good(&format!(r"C:\Windows\System32\{p}.exe")), &here()), Some(Why::Windows));
        }
        for p in [r"C:\Windows\explorer.exe", r"c:\windows\SystemApps\x\StartMenuExperienceHost.exe", r"\\?\C:\Windows\System32\cmd.exe", "C:/Windows/System32/a.exe"] {
            assert_eq!(refusal(&good(p), &here()), Some(Why::Windows), "{p}");
        }
        assert_eq!(refusal(&Facts { pid: 4, ..good("") }, &here()), Some(Why::Windows));
        assert_eq!(refusal(&Facts { critical: Some(true), ..good(CHROME) }, &here()), Some(Why::Windows));
        assert_eq!(refusal(&Facts { pid: 900, ..good(r"C:\Other\shell.exe") }, &here()), Some(Why::Windows), "another desktop");
    }
    #[test]
    fn neither_this_program_nor_its_watcher() {
        for p in [r"c:\users\ADA\apps\buttersmooth.exe", r"D:\build\ButterSmooth.exe", r"C:\Users\ada\Apps\ButterSmooth.old.exe", r"D:\before\smooth.exe"] {
            assert_eq!(refusal(&good(p), &here()), Some(Why::Ours), "{p}");
        }
        // Whatever the file is called.
        let other = Here { path: r"D:\x\renamed.exe".into(), ..here() };
        assert_eq!(refusal(&good(r"D:\x\renamed.exe"), &other), Some(Why::Ours));
    }
    #[test]
    fn others_are_left_alone_with_a_reason() {
        let f = good(CHROME);
        assert_eq!(refusal(&Facts { session: Some(0), ours: None, ..f.clone() }, &here()), Some(Why::Account));
        assert_eq!(refusal(&Facts { ours: Some(false), ..f.clone() }, &here()), Some(Why::Account));
        assert_eq!(refusal(&Facts { ours: None, elevated: None, ..f.clone() }, &here()), Some(Why::Rights));
        let up = Facts { elevated: Some(true), ..f.clone() };
        assert_eq!(refusal(&up, &here()), Some(Why::Rights));
        assert_eq!(refusal(&up, &Here { elevated: true, ..here() }), None);
        assert_eq!(refusal(&Facts { protected: Some(true), ..f.clone() }, &here()), Some(Why::Guarded));
        assert_eq!(refusal(&Facts { may_end: false, ..f }, &here()), Some(Why::Guarded));
        assert_eq!(refusal(&good(r"C:\Program Files\ESET\ESET Security\eguiProxy.exe"), &here()), Some(Why::Guarded));
        assert_eq!(refusal(&good(r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\1\msedgewebview2.exe"), &here()), Some(Why::Shared));
    }
    #[test]
    fn what_is_not_known_counts_against_closing() {
        let f = good(CHROME);
        for (n, f) in [
            Facts { path: String::new(), ..f.clone() },
            Facts { path: "Registry".into(), ..f.clone() },
            Facts { session: None, ..f.clone() },
            Facts { elevated: None, ..f.clone() },
            Facts { critical: None, ..f.clone() },
            Facts { protected: None, ..f.clone() },
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(refusal(f, &here()), Some(Why::Unknown), "{n}");
        }
        assert!(refusal(&Facts::default(), &here()).is_some());
        for h in [Here { windows: String::new(), ..here() }, Here { path: String::new(), ..here() }, Here { session: None, ..here() }] {
            assert_eq!(refusal(&f, &h), Some(Why::Unknown));
        }
    }

    fn id(pid: u32, created: u64) -> Id {
        Id { pid, created }
    }
    fn run(pid: u32, created: u64, parent: u32, exe: &str) -> Running {
        Running { id: id(pid, created), parent, exe: exe.into() }
    }
    #[test]
    fn a_family_is_what_was_asked_and_what_it_started() {
        let asked = [id(10, 100), id(11, 110), id(12, 120)];
        let now = [
            run(11, 110, 10, "a"),
            // 12 ended, and somebody else has its number.
            run(12, 500, 1, "a"),
            run(20, 510, 11, "A"),
            run(21, 520, 20, "a"),
            // Started by the user meanwhile, and another program started by it.
            run(30, 530, 1, "a"),
            run(31, 540, 11, "b"),
        ];
        assert_eq!(family(&asked, "a", &now), [id(11, 110), id(20, 510), id(21, 520)]);
        assert!(family(&asked, "a", &now[1..2]).is_empty());
        // Older than its supposed parent: that number was given out again.
        assert_eq!(family(&asked, "a", &[run(11, 110, 1, "a"), run(40, 50, 11, "a")]), [id(11, 110)]);
    }
    #[test]
    fn a_terminal_has_work_inside() {
        let t = [id(10, 100)];
        assert!(hosts(&t, "term", &[run(10, 100, 1, "term"), run(11, 110, 10, r"C:\Windows\System32\cmd.exe")]));
        assert!(!hosts(&t, "term", &[run(10, 100, 1, "term"), run(11, 110, 10, r"C:\Windows\System32\conhost.exe"), run(12, 110, 7, "x")]));
        let two = [id(10, 100), id(11, 110)];
        assert!(!hosts(&two, "a", &[run(10, 100, 1, "a"), run(11, 110, 10, "a")]), "a browser and its helper");
        assert!(hosts(&two, "a", &[run(10, 100, 1, "a"), run(11, 110, 1, "a")]), "two servers that have nothing in common");
    }

    fn program(exe: &str, memory: u64) -> Program {
        Program { exe: exe.into(), memory, ids: vec![id(memory as u32, 1)], ..Default::default() }
    }
    fn list(s: &str) -> Vec<Program> {
        s.chars().enumerate().map(|(i, c)| program(&c.to_string(), 100 - i as u64)).collect()
    }
    fn names(r: &Rows) -> String {
        r.list.iter().map(|r| r.program.exe.as_str()).collect()
    }
    fn seen(window: isize) -> Seen {
        Seen { alive: 1, window, ..Default::default() }
    }
    fn rows(s: &str) -> Rows {
        let mut r = Rows::default();
        r.update(list(s), false, 0);
        r
    }
    fn phase(r: &Rows, exe: &str) -> Phase {
        r.row(exe).unwrap().phase
    }

    #[test]
    fn nothing_moves_under_the_pointer() {
        let mut r = rows("abcdef");
        r.update(list("fagbcde"), true, 1);
        assert_eq!(names(&r), "abcdef");
        assert_eq!(r.row("f").unwrap().program.memory, 100, "but the numbers go on");
        // One that ended by itself keeps its place too, and nobody can click it.
        r.update(list("facde"), true, 2);
        assert_eq!((names(&r).as_str(), phase(&r, "b")), ("abcdef", Phase::Gone(2, None)));
        assert!(!r.row("b").unwrap().closable());
        r.update(list("facdeg"), true, 60_000);
        assert_eq!((names(&r).as_str(), r.turn), ("abcdef", 0));
        r.update(list("facdeg"), false, 60_001);
        assert_eq!((names(&r).as_str(), r.turn), ("facdeg", 1));
    }
    #[test]
    fn the_first_list_shows_even_when_held() {
        let mut r = Rows::default();
        r.update(list("abc"), true, 0);
        assert_eq!(names(&r), "abc");
    }
    #[test]
    fn what_is_being_closed_keeps_its_place() {
        let mut r = rows("abcdef");
        r.close("b", 10).unwrap();
        // It has shrunk, and is reported because it is on show.
        r.update(list("cafdegb"), false, 20);
        assert_eq!(names(&r), "cbafde");
        assert_eq!(r.row("b").unwrap().program.ids, [id(99, 1)], "still those that were asked");
        r.saw("b", Seen::default(), 30);
        r.update(list("cafdeg"), false, 40);
        assert_eq!(names(&r), "cbafde");
        r.update(list("cafdeg"), false, 30 + LINGER);
        assert_eq!((names(&r).as_str(), r.turn), ("cafdeg", 1));
    }
    #[test]
    fn a_program_that_closes_is_gone_and_says_what_it_gave_back() {
        let mut r = rows("ab");
        assert_eq!(r.close("a", 0).unwrap().ids, [id(100, 1)]);
        assert!(r.close("a", 1).is_none(), "asked once");
        r.asked("a", Ok((777, 5)), 2);
        r.saw("a", seen(5), 1000);
        assert_eq!(phase(&r, "a"), Phase::Asked(0));
        r.saw("a", Seen::default(), 1200);
        assert_eq!(phase(&r, "a"), Phase::Gone(1200, Some(777)));
        assert!(r.watched().next().is_none());
    }
    #[test]
    fn force_is_only_offered() {
        let mut r = rows("ab");
        assert!(r.force("a", 0).is_none());
        r.close("a", 0);
        assert!(r.force("a", 1000).is_none());
        r.asked("a", Ok((1, 5)), 1);
        // However long it takes, it is never ended without the click.
        for t in (0..600_000).step_by(300) {
            r.saw("a", seen(5), t);
            assert!(!matches!(phase(&r, "a"), Phase::Ending(_)));
        }
        assert!(matches!(phase(&r, "a"), Phase::Offered(t) if (PATIENCE..PATIENCE + 300).contains(&t)));
        assert_eq!(r.force("a", 700_000).unwrap().exe, "a");
        assert!(r.force("a", 700_001).is_none(), "once");
        r.saw("a", seen(5), 700_000 + ENDING);
        assert!(matches!(phase(&r, "a"), Phase::Refused(_)));
        r.saw("a", seen(5), 700_000 + ENDING + COMPLAINT);
        assert_eq!(phase(&r, "a"), Phase::Rest);
    }
    #[test]
    fn without_a_window_the_offer_comes_at_once_but_not_for_a_double_click() {
        let mut r = rows("ab");
        r.close("a", 0);
        r.asked("a", Ok((1, 0)), 10);
        assert_eq!(phase(&r, "a"), Phase::Offered(10));
        assert!(r.force("a", 300).is_none() && r.close("a", 300).is_none());
        r.leave("a");
        assert_eq!(phase(&r, "a"), Phase::Rest);
    }
    #[test]
    fn a_question_is_not_a_program_that_is_stuck() {
        let mut r = rows("ab");
        r.close("a", 0);
        r.asked("a", Ok((1, 5)), 1);
        let asks = Seen { asks: true, ..seen(5) };
        for t in [300, 60_000, 600_000] {
            r.saw("a", asks, t);
            assert_eq!(phase(&r, "a"), Phase::Question);
        }
        assert!(r.force("a", 600_001).is_none());
        // Cancelled: somebody goes on working, and the row is as before.
        r.saw("a", seen(5), 600_300);
        assert_eq!(phase(&r, "a"), Phase::Answered(600_300));
        r.saw("a", seen(5), 600_300 + DECIDED);
        assert_eq!(phase(&r, "a"), Phase::Rest);
        // Saved: the window is gone, and it has time to finish.
        r.close("a", 700_000);
        r.saw("a", asks, 700_300);
        r.saw("a", seen(0), 700_600);
        r.saw("a", seen(0), 700_900);
        assert_eq!(phase(&r, "a"), Phase::Asked(700_600));
        r.saw("a", Seen::default(), 701_200);
        assert!(matches!(phase(&r, "a"), Phase::Gone(..)));
    }
    #[test]
    fn a_question_nobody_answers_can_be_passed_over() {
        let mut r = rows("ab");
        r.close("a", 0);
        r.saw("a", Seen { asks: true, ..seen(5) }, 300);
        assert!(r.close("a", 400).is_none());
        assert_eq!(phase(&r, "a"), Phase::Offered(400));
        r.saw("a", Seen { asks: true, ..seen(5) }, 700);
        assert_eq!(phase(&r, "a"), Phase::Offered(400));
    }
    #[test]
    fn one_that_hangs_is_offered_sooner() {
        let mut r = rows("ab");
        r.close("a", 0);
        let hung = Seen { hung: true, asks: true, ..seen(5) };
        r.saw("a", hung, 300);
        assert_eq!(phase(&r, "a"), Phase::Asked(0));
        r.saw("a", hung, HUNG);
        assert_eq!(phase(&r, "a"), Phase::Offered(HUNG));
    }
    #[test]
    fn a_second_look_can_forbid_it() {
        let mut r = rows("ab");
        r.close("a", 0);
        r.asked("a", Err(Why::Rights), 10);
        let row = r.row("a").unwrap();
        assert!(row.phase == Phase::Rest && row.program.no == Some(Why::Rights) && !row.closable());
        assert!(r.close("a", 20).is_none());
        r.early = true;
        assert!(r.close("b", 20).is_none(), "the order is not settled yet");
    }
}
