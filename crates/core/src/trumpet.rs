// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What BetterTrumpet says and understands: the volume mixer from the same hand. It listens on a pipe for one line and answers
//! with one line of JSON (`docs/CLI.md` and `EarTrumpet/CLI/CliHandler.cs` there). It is never needed. What it adds is moving an
//! app to another output, and presets.
use serde_json::Value;

pub const NAME: &str = "BetterTrumpet";
pub const HOME: &str = "https://bettertrumpet.com";
/// Longer answers than that are not from it.
pub const LIMIT: usize = 1 << 20;

/// The pipe of the one in this session of Windows.
pub fn pipe(session: u32) -> String {
    format!(r"\\.\pipe\BetterTrumpet_IPC_v1_{session}")
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// The name of the program without `.exe`; of an app from the Store the folder it is in.
    pub exe: String,
    pub name: String,
    /// Its process. 0: this version does not say.
    pub pid: u32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    /// The same as Windows has.
    pub id: String,
    pub name: String,
    pub apps: Vec<App>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preset {
    pub name: String,
    /// In its own words: "Speakers · 1 device · 3 apps".
    pub summary: String,
    pub last: bool,
}

/// All that is known of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub version: String,
    /// What it can do beyond 3.5, in its own words; see `OPEN_SETTINGS` and the others.
    pub can: Vec<String>,
    /// It runs, but still looks for the outputs.
    pub starting: bool,
    pub outputs: Vec<Output>,
    pub presets: Vec<Preset>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// It does not run.
    Away,
    /// It runs and does not answer.
    Silent,
    /// Somebody else has its pipe.
    Stranger,
    /// It said no, in its own words.
    Refused(String),
    /// There is a preset of that name, and saving would write over it.
    Taken,
}

pub const PING: &str = "ping";
pub const OUTPUTS: &str = "list-devices";
pub const PRESETS: &str = "list-profiles";

/// What newer ones say they can do, in the answer to `ping`. Nobody finds that out by trying: a word that 3.5 does not know is
/// taken for the name of a preset, and that would be applied.
pub const OPEN_SETTINGS: &str = "open-settings";
pub const OPEN_MIXER: &str = "open-mixer";
/// An app by its process and an output by its id, and back to the output of Windows.
pub const BY_ID: &str = "set-device-by-id";
/// Instead of the id of an output: whatever Windows plays through.
pub const DEFAULT: &str = "default";

#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /// The app as `address` calls it, and the name of the output.
    Move(String, String),
    /// The process, and the id of the output or `DEFAULT`.
    Exact(u32, String),
    Apply(String),
    /// Keep how it sounds now under a name that is still free.
    Save(String),
    /// Take this one away for good.
    Delete(String),
    Settings,
    Mixer,
    Next,
    Previous,
}
impl Wish {
    pub fn line(&self) -> String {
        match self {
            Wish::Move(app, to) => format!("set-device {} {}", quoted(app), quoted(to)),
            Wish::Exact(pid, to) => format!("set-device --pid {pid} --device-id {}", quoted(to)),
            Wish::Save(name) => format!("save {}", quoted(name)),
            Wish::Delete(name) => format!("delete {}", quoted(name)),
            Wish::Settings => OPEN_SETTINGS.into(),
            Wish::Mixer => OPEN_MIXER.into(),
            Wish::Apply(name) => format!("apply-profile {}", quoted(name)),
            Wish::Next => "preset-next".into(),
            Wish::Previous => "preset-prev".into(),
        }
    }
}
/// It takes quotation marks out wherever they are, and a new line would be the next command.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace(|c: char| c == '"' || c.is_control(), ""))
}
/// Whether it would find this again after reading it.
fn sayable(s: &str) -> bool {
    !s.trim().is_empty() && !s.contains(|c: char| c == '"' || c.is_control())
}
/// What somebody has typed, as the name of a preset it can have. `None`: there is nothing left of it. What begins with a dash
/// would be read as an instruction.
pub fn preset_name(typed: &str) -> Option<String> {
    let s: String = typed.chars().filter(|c| *c != '"' && !c.is_control()).collect();
    let s: String = s.trim().trim_start_matches(['-', '/', ' ']).chars().take(NAME_LENGTH).collect();
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}
pub const NAME_LENGTH: usize = 60;
/// Saving under a name that is there already writes over it, however it is spelt.
pub fn taken(all: &[Preset], name: &str) -> bool {
    all.iter().any(|p| p.name.trim().to_lowercase() == name.trim().to_lowercase())
}

/// What an answer is about, or why there is none.
pub fn answer(line: &str) -> Result<Value, Trouble> {
    let v: Value = serde_json::from_str(line.trim()).map_err(|_| Trouble::Silent)?;
    match v.get("error").and_then(Value::as_str) {
        Some(e) => Err(Trouble::Refused(e.chars().take(200).collect())),
        None => Ok(v),
    }
}
fn text(v: &Value, name: &str) -> String {
    v[name].as_str().unwrap_or_default().trim().to_string()
}
pub fn version(v: &Value) -> Option<String> {
    (v["status"] == "ok").then(|| text(v, "version"))
}
/// What it says it can do. 3.5 says nothing about that.
pub fn can(v: &Value) -> Vec<String> {
    v["features"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}
pub fn outputs(v: &Value) -> Vec<Output> {
    let app = |a: &Value| App { exe: text(a, "exeName"), name: text(a, "name"), pid: a["processId"].as_u64().and_then(|p| p.try_into().ok()).unwrap_or(0) };
    let all = v.as_array().into_iter().flatten();
    all.map(|d| Output { id: text(d, "id"), name: text(d, "name"), apps: d["apps"].as_array().into_iter().flatten().map(app).collect() }).filter(|d| !d.id.is_empty()).collect()
}
pub fn presets(v: &Value) -> Vec<Preset> {
    let all = v.as_array().into_iter().flatten();
    all.map(|p| Preset { name: text(p, "name"), summary: text(p, "summary"), last: p["lastApplied"] == true }).filter(|p| sayable(&p.name)).collect()
}
/// The preset that has been applied.
pub fn applied(v: &Value) -> Option<String> {
    Some(text(v, "preset")).filter(|p| !p.is_empty())
}

fn stem(path: &str) -> &str {
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
    file.len().checked_sub(4).filter(|i| file.is_char_boundary(*i) && file[*i..].eq_ignore_ascii_case(".exe")).map_or(file, |i| &file[..i])
}

impl Known {
    /// Does this app of it belong to the program with that path?
    fn is(a: &App, exe: &str) -> bool {
        if a.exe.contains('\\') {
            return exe.len() > a.exe.len() && exe.is_char_boundary(a.exe.len()) && exe[..a.exe.len()].eq_ignore_ascii_case(&a.exe);
        }
        !a.exe.is_empty() && stem(&a.exe).eq_ignore_ascii_case(stem(exe))
    }
    /// What to call the program with that path so that this one moves and nothing else does. BetterTrumpet moves everything whose
    /// name has these letters somewhere in it, so "Code" would take "T3 Code" along. `None`: there is no safe way to say it.
    pub fn address(&self, exe: &str) -> Option<String> {
        let all = || self.outputs.iter().flat_map(|o| &o.apps);
        let has = |long: &str, short: &str| long.to_lowercase().contains(&short.to_lowercase());
        let safe = |q: &&str| sayable(q) && all().filter(|a| has(&a.exe, q) || has(&a.name, q)).all(|a| Self::is(a, exe));
        let own = || all().filter(|a| Self::is(a, exe));
        let names = own().map(|a| a.exe.as_str()).chain(own().map(|a| a.name.as_str()));
        names.into_iter().find(safe).map(String::from)
    }
    /// The same for an output: it takes the first one of that name.
    pub fn output(&self, id: &str) -> Option<String> {
        let o = self.outputs.iter().find(|o| o.id.eq_ignore_ascii_case(id)).filter(|o| sayable(&o.name))?;
        let first = self.outputs.iter().find(|x| x.name.to_lowercase() == o.name.to_lowercase())?;
        (first.id == o.id).then(|| o.name.clone())
    }
    pub fn can(&self, what: &str) -> bool {
        self.can.iter().any(|c| c == what)
    }
    /// Move the program with that path to an output of Windows, or back to where Windows plays (`DEFAULT`). Nothing: there is no
    /// way to say it without a doubt.
    pub fn moves(&self, exe: &str, output: &str) -> Vec<Wish> {
        if self.can(BY_ID) {
            let its = self.outputs.iter().flat_map(|o| &o.apps).filter(|a| a.pid != 0 && Self::is(a, exe));
            let mut pids: Vec<u32> = its.map(|a| a.pid).collect();
            pids.sort();
            pids.dedup();
            if !pids.is_empty() {
                return pids.into_iter().map(|p| Wish::Exact(p, output.into())).collect();
            }
        }
        // By its name it cannot be sent back.
        if output == DEFAULT {
            return vec![];
        }
        self.address(exe).zip(self.output(output)).map(|(app, to)| Wish::Move(app, to)).into_iter().collect()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// As `ListDevices` and `ListProfiles` write them.
    pub const DEVICES: &str = r#"[{"id":"{0.0.0.00000000}.{a}","name":"Casque (Arctis Nova 7)","volume":80,"isMuted":false,"isDefault":true,"apps":[{"id":"1","name":"Spotify","exeName":"Spotify","volume":65,"isMuted":false},{"id":"2","name":"Visual Studio Code","exeName":"Code","volume":100,"isMuted":false},{"id":"3","name":"T3 Code","exeName":"T3 Code (Alpha)","volume":100,"isMuted":false},{"id":"4","name":"System sounds","exeName":"*SystemSounds","volume":100,"isMuted":false}]},{"id":"{0.0.0.00000000}.{b}","name":"Enceintes (Realtek(R) Audio)","volume":50,"isMuted":true,"isDefault":false,"apps":[{"id":"5","name":"Films et TV","exeName":"C:\\Program Files\\WindowsApps\\Microsoft.ZuneVideo_10","volume":40,"isMuted":false}]},{"id":"{0.0.0.00000000}.{c}","name":"Enceintes (Realtek(R) Audio)","volume":50,"isMuted":true,"isDefault":false,"apps":[]}]"#;
    pub const PROFILES: &str = r#"[{"name":"Jeu","slug":"jeu","devices":1,"apps":3,"createdAt":"2026-10-03 21:40","summary":"Casque · 1 device · 3 apps","includeDeviceVolumes":true,"includeAppVolumes":true,"routeApps":false,"defaults":{"output":"Casque"},"lastApplied":true},{"name":"Soirée film","slug":"soiree-film","devices":0,"apps":1,"createdAt":"","summary":"1 app","includeDeviceVolumes":false,"includeAppVolumes":true,"routeApps":true,"defaults":{},"lastApplied":false}]"#;

    fn known() -> Known {
        Known { version: "3.5.3.0".into(), outputs: outputs(&answer(DEVICES).unwrap()), presets: presets(&answer(PROFILES).unwrap()), ..Default::default() }
    }
    #[test]
    fn its_answers_are_understood() {
        let k = known();
        assert_eq!((k.outputs.len(), k.outputs[0].apps.len(), k.outputs[1].name.as_str()), (3, 4, "Enceintes (Realtek(R) Audio)"));
        assert_eq!(k.presets.iter().map(|p| (p.name.as_str(), p.last)).collect::<Vec<_>>(), [("Jeu", true), ("Soirée film", false)]);
        assert_eq!(version(&answer(r#"{"status":"ok","version":"3.5.3.0"}"#).unwrap()).as_deref(), Some("3.5.3.0"));
        assert_eq!(answer(r#"{"error":"audio not ready"}"#), Err(Trouble::Refused("audio not ready".into())));
        for odd in ["", "{", "null", "[1,{}]", r#"{"id":3}"#] {
            let v = answer(odd).unwrap_or_default();
            assert!(outputs(&v).is_empty() && presets(&v).is_empty() && version(&v).is_none());
        }
    }
    #[test]
    fn only_the_app_that_was_meant_is_moved() {
        let k = known();
        let to = |exe: &str| k.address(exe);
        assert_eq!(to(r"C:\Users\me\AppData\Roaming\Spotify\Spotify.exe").as_deref(), Some("Spotify"));
        // "Code" is in "T3 Code" too, but its whole name is not.
        assert_eq!(to(r"C:\Program Files\VS\Code.exe").as_deref(), Some("Visual Studio Code"));
        assert_eq!(to(r"C:\Apps\T3 Code (Alpha).exe").as_deref(), Some("T3 Code (Alpha)"));
        assert_eq!(to(r"C:\Program Files\WindowsApps\Microsoft.ZuneVideo_10\Video.UI.exe").as_deref(), Some(r"C:\Program Files\WindowsApps\Microsoft.ZuneVideo_10"));
        assert_eq!(to(r"C:\Apps\silent.exe"), None);
        let mut two = k.clone();
        two.outputs[0].apps = vec![App { exe: "Code".into(), name: "Code".into(), pid: 0 }, App { exe: "T3 Code".into(), name: "T3 Code".into(), pid: 0 }];
        assert_eq!(two.address(r"C:\Code.exe"), None, "rather not at all than the wrong one");
        assert_eq!(two.address(r"C:\T3 Code.exe").as_deref(), Some("T3 Code"));
    }
    #[test]
    fn of_two_outputs_with_one_name_only_the_first_can_be_named() {
        let k = known();
        assert_eq!(k.output("{0.0.0.00000000}.{A}").as_deref(), Some("Casque (Arctis Nova 7)"));
        assert!(k.output("{0.0.0.00000000}.{b}").is_some() && k.output("{0.0.0.00000000}.{c}").is_none() && k.output("").is_none());
    }
    #[test]
    fn a_newer_one_is_told_exactly_and_an_older_one_never_hears_of_it() {
        let mut k = known();
        let spotify = r"C:\Spotify\Spotify.exe";
        assert_eq!(k.moves(spotify, "{0.0.0.00000000}.{b}"), [Wish::Move("Spotify".into(), "Enceintes (Realtek(R) Audio)".into())]);
        assert!(k.moves(spotify, DEFAULT).is_empty() && k.moves(spotify, "{0.0.0.00000000}.{c}").is_empty());
        let old = answer(r#"{"status":"ok","version":"3.5.3.0"}"#).unwrap();
        assert!(can(&old).is_empty());
        let new = answer(r#"{"status":"ok","version":"3.6.0.0","ready":true,"features":["open-settings","open-mixer","set-device-by-id"]}"#).unwrap();
        k.can = can(&new);
        // It says so, but gives no process: then by its name, as before.
        assert!(matches!(&k.moves(spotify, "{0.0.0.00000000}.{b}")[..], [Wish::Move(..)]));
        k.outputs[0].apps[0].pid = 40;
        k.outputs[1].apps.push(App { exe: "Spotify".into(), name: "Spotify".into(), pid: 44 });
        assert_eq!(k.moves(spotify, "{0.0.0.00000000}.{c}"), [Wish::Exact(40, "{0.0.0.00000000}.{c}".into()), Wish::Exact(44, "{0.0.0.00000000}.{c}".into())]);
        assert_eq!(k.moves(spotify, DEFAULT)[0].line(), r#"set-device --pid 40 --device-id "default""#);
        assert!(k.can(OPEN_SETTINGS) && !known().can(OPEN_SETTINGS));
    }
    #[test]
    fn a_preset_gets_a_name_that_is_free_and_can_be_said() {
        assert_eq!(preset_name("  --all-devices \"x\"\n").as_deref(), Some("all-devices x"));
        assert_eq!((preset_name(" - "), preset_name("")), (None, None));
        assert_eq!(preset_name(&"a".repeat(200)).unwrap().len(), NAME_LENGTH);
        let k = known();
        assert!(taken(&k.presets, " soirée FILM") && !taken(&k.presets, "Nuit"));
        assert_eq!(Wish::Save("Nuit calme".into()).line(), r#"save "Nuit calme""#);
        assert_eq!(Wish::Delete("Nuit calme".into()).line(), r#"delete "Nuit calme""#);
    }
    #[test]
    fn a_name_cannot_become_a_command() {
        assert_eq!(Wish::Move("Spotify".into(), "Casque (Arctis Nova 7)".into()).line(), r#"set-device "Spotify" "Casque (Arctis Nova 7)""#);
        assert_eq!(Wish::Apply("a\"\ndelete b".into()).line(), r#"apply-profile "adelete b""#);
        let bad = presets(&serde_json::json!([{"name": "a\nb"}, {"name": "x\"y"}, {"name": " "}, {"name": "ok"}]));
        assert_eq!(bad.len(), 1);
    }
}
