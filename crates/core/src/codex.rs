// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! ChatGPT through the helper of OpenAI, with the account of the user: for plans that cannot be used directly. It is the part of
//! Codex that is made to be built into other programs (`codex app-server`): it takes a line of JSON and answers with others.
//! Here is what is said and what is made of the answers; who fetches and starts it is in `platform/helper.rs`.
//!
//! Codex is made to work on a computer. Here it only talks: everything it could do anything with is switched off, that is
//! checked before it hears a question, and should it ever begin to do something all the same, that is the end of it.
use crate::chat::{base64, clean, End, Message, Model, Picture, Said, Trouble, LONGEST};
use serde_json::{json, Map, Value};

/// What it could do, as the version we fetch calls it. That one has to know every name in here, or it will not start: whoever
/// takes a newer one goes through this list again.
const OFF: [&str; 42] = [
    "shell_tool",
    "unified_exec",
    "unified_exec_tty",
    "view_image",
    "sleep_tool",
    "shell_snapshot",
    "code_mode_host",
    "hooks",
    "multi_agent",
    "multi_agent_v2",
    "apps",
    "plugins",
    "remote_plugin",
    "plugin_sharing",
    "tool_suggest",
    "skill_mcp_dependency_install",
    "in_app_browser",
    "browser_annotation_api",
    "in_app_local_automation",
    "in_app_chat",
    "in_app_dictation",
    "in_app_voice",
    "in_app_updates",
    "daemon_updates",
    "daemon_auto_start",
    "browser_use",
    "browser_use_full_cdp_access",
    "browser_use_external",
    "computer_use",
    "image_generation",
    "goals",
    "memories",
    "external_agent_memory_import",
    "apply_patch_freeform",
    "model_catalog_in_context",
    "workspace_dependencies",
    "tool_call_mcp_elicitation",
    "auth_elicitation",
    "statsig_gates",
    "guardian_approval",
    "instant_interrupt",
    "default_mode_request_user_input",
];
/// Its settings. There are no others: its home is a folder of ours, and the Codex somebody works with is left alone.
const SETTINGS: [&str; 16] = [
    "model_provider=\"openai\"",
    "notify=[]",
    "project_doc_max_bytes=0",
    "web_search=\"disabled\"",
    "agents.enabled=false",
    "include_permissions_instructions=false",
    "include_environment_context=false",
    "include_apps_instructions=false",
    "include_collaboration_mode_instructions=false",
    "developer_instructions=\"\"",
    "skills.include_instructions=false",
    "approval_policy=\"never\"",
    "sandbox_mode=\"read-only\"",
    // The key to the account belongs to Windows, not into a file. Nobody is told what is done here.
    "cli_auth_credentials_store=\"keyring\"",
    "analytics.enabled=false",
    "check_for_update_on_startup=false",
];
/// In place of the long instructions for working on code.
const MANNER: &str = "You are ChatGPT. Answer in the language of the user, in Markdown.";

/// What to start it with. `models`: the file with what `plain` made.
pub fn arguments(models: Option<&str>) -> Vec<String> {
    let set = SETTINGS.iter().map(|s| s.to_string()).chain(OFF.iter().map(|f| format!("features.{f}=false")));
    let set = set.chain(models.map(|m| format!("model_catalog_json={}", json!(m))));
    set.flat_map(|s| ["-c".to_string(), s]).chain(["--strict-config".to_string()]).collect()
}
/// A list of models with nothing but this one, as one that can only talk. Which tools it gets depends on that list too, and no
/// setting takes away the one that writes files.
pub fn plain(id: &str) -> String {
    json!({"models": [{
        "slug": id,
        "display_name": id,
        "description": null,
        "base_instructions": MANNER,
        "supported_reasoning_levels": [],
        "shell_type": "disabled",
        "visibility": "list",
        "supported_in_api": true,
        "priority": 1,
        "availability_nux": null,
        "upgrade": null,
        "support_verbosity": false,
        "default_verbosity": null,
        "apply_patch_tool_type": null,
        "truncation_policy": {"mode": "tokens", "limit": 10000},
        "supports_parallel_tool_calls": false,
        "context_window": 272000,
        "experimental_supported_tools": [],
        "input_modalities": ["text", "image"],
        "include_apps_usage_instructions": false,
    }]})
    .to_string()
}

/// What is wanted of it.
pub enum Wish {
    /// Let somebody sign in.
    SignIn,
    /// Give back what it was allowed.
    SignOut,
    /// Who is signed in, and which models there are.
    Look,
    Ask {
        model: String,
        said: Vec<Message>,
    },
}

/// What came of a line it said.
#[derive(Debug, PartialEq)]
pub enum Out {
    /// Say this to it.
    Tell(String),
    /// This page is where somebody signs in.
    Page(String),
    /// Whether they did, or whether it has let go of the account.
    Done(bool),
    /// It is signed in with a ChatGPT account. These are the models.
    Models(Vec<Model>),
    Said(Said),
    /// It takes back what it has said.
    Withdrawn,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Hello = 1,
    Account,
    Models,
    Config,
    Thread,
    Tools,
    Before,
    Turn,
    Limits,
    SignIn,
    SignOut,
}

/// The bytes of a picture.
type Look = dyn FnMut(&Picture) -> Option<Vec<u8>>;

pub struct Talker {
    wish: Wish,
    folder: String,
    look: Box<Look>,
    thread: String,
    asked: bool,
    said: usize,
    over: bool,
}

impl Talker {
    /// `folder`: an empty one. `look`: the bytes of a picture.
    pub fn new(wish: Wish, folder: &str, look: impl FnMut(&Picture) -> Option<Vec<u8>> + 'static) -> Talker {
        Talker { wish, folder: folder.into(), look: Box::new(look), thread: String::new(), asked: false, said: 0, over: false }
    }
    /// The first words.
    pub fn hello(&self, version: &str) -> String {
        Self::call(Step::Hello, "initialize", json!({"clientInfo": {"name": "buttersmooth", "title": crate::NAME, "version": version}}))
    }
    /// Which model is asked, if one is.
    pub fn model(&self) -> Option<&str> {
        match &self.wish {
            Wish::Ask { model, .. } => Some(model),
            _ => None,
        }
    }
    /// It has heard the question, or waits for somebody to sign in.
    pub fn asked(&self) -> bool {
        self.asked
    }
    pub fn signing_in(&self) -> bool {
        matches!(self.wish, Wish::SignIn)
    }
    /// Nothing more is wanted of it.
    pub fn over(&self) -> bool {
        self.over
    }
    fn call(id: Step, method: &str, params: Value) -> String {
        json!({"id": id as i32, "method": method, "params": params}).to_string()
    }
    fn tell(id: Step, method: &str, params: Value) -> Vec<Out> {
        vec![Out::Tell(Self::call(id, method, params))]
    }
    fn end(&mut self, e: End) -> Vec<Out> {
        self.over = true;
        vec![Out::Said(Said::End(e))]
    }
    fn stop(&mut self, t: Trouble) -> Vec<Out> {
        self.end(End::Trouble(t))
    }
    pub fn hear(&mut self, line: &str) -> Vec<Out> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return vec![] };
        if self.over {
            return vec![];
        }
        match (v.get("id"), v["method"].as_str()) {
            // It asks for something: to be allowed to do what it should not even want to do.
            (Some(_), Some(_)) => self.stop(Trouble::Odd),
            (Some(id), None) => self.answered(id.as_i64().unwrap_or(0), &v),
            (None, Some(m)) => self.told(m, &v["params"]),
            _ => vec![],
        }
    }
    fn answered(&mut self, id: i64, v: &Value) -> Vec<Out> {
        let (r, bad) = (&v["result"], v["error"].is_object());
        let is = |s: Step| id == s as i64;
        if is(Step::Limits) {
            // The one that is full, or the one that ends last if both are.
            let l = &r["rateLimits"];
            let full = ["primary", "secondary"].iter().map(|k| &l[*k]).filter(|w| w["usedPercent"].as_i64().unwrap_or(0) >= 100).filter_map(|w| w["resetsAt"].as_i64()).max();
            return self.stop(Trouble::Used(full));
        }
        if bad && matches!(self.wish, Wish::SignIn | Wish::SignOut) {
            self.over = true;
            return vec![Out::Done(false)];
        }
        if bad {
            return self.stop(Trouble::OldProgram);
        }
        if is(Step::Hello) {
            let next = match self.wish {
                Wish::SignIn => Self::call(Step::SignIn, "account/login/start", json!({"type": "chatgpt"})),
                Wish::SignOut => Self::call(Step::SignOut, "account/logout", Value::Null),
                _ => Self::call(Step::Account, "account/read", json!({"refreshToken": false})),
            };
            return vec![Out::Tell(json!({"method": "initialized"}).to_string()), Out::Tell(next)];
        }
        if is(Step::SignIn) {
            // It is opened in the browser, so it has to be theirs.
            let Some(page) = r["authUrl"].as_str().filter(|u| u.starts_with("https://auth.openai.com/") && u.bytes().all(|b| b.is_ascii_graphic())) else {
                self.over = true;
                return vec![Out::Done(false)];
            };
            self.asked = true;
            return vec![Out::Page(page.into())];
        }
        if is(Step::SignOut) {
            self.over = true;
            return vec![Out::Done(true)];
        }
        if is(Step::Account) {
            // Only the account of a person will do.
            if r["account"]["type"] != "chatgpt" {
                return self.stop(Trouble::SignIn);
            }
            return match self.wish {
                Wish::Look | Wish::SignIn | Wish::SignOut => Self::tell(Step::Models, "model/list", json!({})),
                Wish::Ask { .. } => Self::tell(Step::Config, "config/read", json!({"includeLayers": false, "cwd": self.folder})),
            };
        }
        if is(Step::Models) {
            self.over = true;
            return vec![Out::Models(models(r))];
        }
        if is(Step::Config) {
            let servers: Map<String, Value> = r["config"]["mcp_servers"].as_object().into_iter().flatten().map(|(k, _)| (k.clone(), json!({"enabled": false}))).collect();
            let Wish::Ask { model, .. } = &self.wish else { return vec![] };
            return Self::tell(
                Step::Thread,
                "thread/start",
                json!({"cwd": self.folder, "ephemeral": true, "approvalPolicy": "never", "sandbox": "read-only", "modelProvider": "openai", "model": model, "baseInstructions": MANNER, "config": {"mcp_servers": servers}}),
            );
        }
        if is(Step::Thread) {
            let thread = r["thread"]["id"].as_str().unwrap_or("").to_string();
            let clean = r["modelProvider"] == "openai" && r["instructionSources"].as_array().is_none_or(Vec::is_empty) && r["approvalPolicy"] == "never";
            if thread.is_empty() || !clean {
                return self.stop(Trouble::OldProgram);
            }
            self.thread = thread;
            return Self::tell(Step::Tools, "mcpServerStatus/list", json!({"threadId": self.thread, "detail": "toolsAndAuthOnly"}));
        }
        if is(Step::Tools) {
            let Some(all) = r["data"].as_array() else { return self.stop(Trouble::OldProgram) };
            if all.iter().any(|s| s["tools"].as_object().is_some_and(|t| !t.is_empty())) {
                return self.stop(Trouble::OldProgram);
            }
            let Wish::Ask { said, .. } = &self.wish else { return vec![] };
            let before = &said[..said.len().saturating_sub(1)];
            if before.is_empty() {
                return self.turn();
            }
            let items: Vec<Value> = before
                .iter()
                .map(|m| {
                    let (role, kind) = if m.mine { ("user", "input_text") } else { ("assistant", "output_text") };
                    let mut c: Vec<Value> = m.pictures.iter().filter_map(|p| Some(json!({"type": "input_image", "image_url": address(p, &(self.look)(p)?)}))).collect();
                    if !m.text.is_empty() {
                        c.push(json!({"type": kind, "text": m.text}));
                    }
                    json!({"type": "message", "role": role, "content": c})
                })
                .collect();
            return Self::tell(Step::Before, "thread/inject_items", json!({"threadId": self.thread, "items": items}));
        }
        if is(Step::Before) {
            return self.turn();
        }
        vec![]
    }
    fn turn(&mut self) -> Vec<Out> {
        let Wish::Ask { said, .. } = &self.wish else { return vec![] };
        let Some(m) = said.last() else { return self.stop(Trouble::Odd) };
        let mut input: Vec<Value> = m.pictures.iter().filter_map(|p| Some(json!({"type": "image", "url": address(p, &(self.look)(p)?)}))).collect();
        if !m.text.is_empty() {
            input.push(json!({"type": "text", "text": m.text}));
        }
        self.asked = true;
        Self::tell(Step::Turn, "turn/start", json!({"threadId": self.thread, "input": input}))
    }
    fn told(&mut self, method: &str, p: &Value) -> Vec<Out> {
        match method {
            "account/login/completed" if matches!(self.wish, Wish::SignIn) => {
                self.over = true;
                vec![Out::Done(p["success"] == true)]
            }
            "item/agentMessage/delta" => {
                let Some(s) = p["delta"].as_str().map(clean).filter(|s| !s.is_empty()) else { return vec![] };
                self.said += s.len();
                let mut out = vec![Out::Said(Said::Text(s))];
                if self.said > LONGEST {
                    out.extend(self.end(End::Long));
                }
                out
            }
            "item/started" | "item/completed" => match p["item"]["type"].as_str() {
                Some("userMessage" | "reasoning" | "contextCompaction") => vec![],
                Some("agentMessage") => {
                    if matches!(p["item"]["moderation"]["display"]["mode"].as_str(), Some("hide" | "block")) {
                        let mut out = vec![Out::Withdrawn];
                        out.extend(self.stop(Trouble::Refused));
                        return out;
                    }
                    vec![]
                }
                _ => self.stop(Trouble::Odd),
            },
            "error" if p["willRetry"] != true => self.failed(&p["error"]),
            "turn/completed" => match p["turn"]["status"].as_str() {
                Some("completed") => self.end(End::Whole),
                Some("interrupted") => self.end(End::Stopped),
                _ => self.failed(&p["turn"]["error"]),
            },
            _ => vec![],
        }
    }
    fn failed(&mut self, e: &Value) -> Vec<Out> {
        let info = &e["codexErrorInfo"];
        let code = info.as_object().and_then(|o| o.values().next()).and_then(|v| v["httpStatusCode"].as_u64());
        let t = match info.as_str() {
            Some("usageLimitExceeded" | "sessionBudgetExceeded" | "rateLimitExceeded") => {
                // Until when it does not say by itself.
                return Self::tell(Step::Limits, "account/rateLimits/read", Value::Null);
            }
            Some("contextWindowExceeded") => Trouble::TooLong,
            Some("serverOverloaded" | "internalServerError" | "policyCapacityUnavailable" | "flexUnavailable") => Trouble::Busy,
            Some("modelNotFound") => Trouble::NoModel,
            Some("unauthorized") => Trouble::SignIn,
            Some("cyberPolicy" | "bioPolicy" | "misalignmentPolicyViolation") => Trouble::Refused,
            Some(s) if s.ends_with("SpendLimitExceeded") => Trouble::Spent,
            _ => match code {
                Some(401) => Trouble::SignIn,
                Some(500..) => Trouble::Busy,
                None if info.is_object() => Trouble::Offline,
                _ => Trouble::Odd,
            },
        };
        self.stop(t)
    }
    /// It went away in the middle, or never understood what was said.
    pub fn gone(&self) -> Trouble {
        if self.thread.is_empty() {
            Trouble::OldProgram
        } else {
            Trouble::Lost
        }
    }
}
fn address(p: &Picture, bytes: &[u8]) -> String {
    format!("data:{};base64,{}", p.kind, base64(bytes))
}
fn models(r: &Value) -> Vec<Model> {
    let all = r["data"].as_array().into_iter().flatten().filter(|m| m["hidden"] != true);
    all.filter_map(|m| {
        let eyes = m["inputModalities"].as_array().is_none_or(|a| a.iter().any(|i| i == "image"));
        let id = m["model"].as_str().or(m["id"].as_str())?;
        Some(Model { id: id.into(), name: m["displayName"].as_str().unwrap_or(id).into(), eyes, room: 0, first: m["isDefault"] == true, paid: None })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said() -> Vec<Message> {
        ["Bonjour", "Salut", "Et ça ?"].iter().enumerate().map(|(i, t)| Message { mine: i % 2 == 0, text: t.to_string(), ..Default::default() }).collect()
    }
    fn talker(n: usize) -> Talker {
        let s = said();
        Talker::new(Wish::Ask { model: "gpt".into(), said: s[3 - n..].to_vec() }, "C:\\empty", |_| Some(vec![1]))
    }
    /// What it says next, as a method and its parameters.
    fn asks(o: Vec<Out>) -> (String, Value) {
        match o.into_iter().last() {
            Some(Out::Tell(s)) => {
                let v: Value = serde_json::from_str(&s).unwrap();
                (v["method"].as_str().unwrap().into(), v["params"].clone())
            }
            o => panic!("{o:?}"),
        }
    }
    fn answer(t: &mut Talker, id: i32, r: Value) -> Vec<Out> {
        t.hear(&json!({"id": id, "result": r}).to_string())
    }
    fn bad(t: Trouble) -> Vec<Out> {
        vec![Out::Said(Said::End(End::Trouble(t)))]
    }
    /// Up to the question.
    fn ready(t: &mut Talker) -> Vec<Out> {
        answer(t, 1, json!({}));
        answer(t, 2, json!({"account": {"type": "chatgpt"}}));
        answer(t, 4, json!({"config": {"mcp_servers": {"files": {"command": "x"}}}}));
        answer(t, 5, json!({"thread": {"id": "t1"}, "modelProvider": "openai", "instructionSources": [], "approvalPolicy": "never"}));
        answer(t, 6, json!({"data": [{"name": "files", "tools": {}}]}))
    }

    #[test]
    fn it_is_asked_with_nothing_in_its_hands() {
        let mut t = talker(3);
        assert_eq!(asks(answer(&mut t, 1, json!({}))).0, "account/read");
        assert_eq!(asks(answer(&mut t, 2, json!({"account": {"type": "chatgpt", "email": "x"}}))).0, "config/read");
        let (m, p) = asks(answer(&mut t, 4, json!({"config": {"mcp_servers": {"files": {}, "a.b": {}}}})));
        assert_eq!((m.as_str(), p["config"].clone()), ("thread/start", json!({"mcp_servers": {"files": {"enabled": false}, "a.b": {"enabled": false}}})));
        assert_eq!((p["ephemeral"].as_bool(), p["sandbox"].as_str(), p["approvalPolicy"].as_str()), (Some(true), Some("read-only"), Some("never")));
        assert_eq!(asks(answer(&mut t, 5, json!({"thread": {"id": "t1"}, "modelProvider": "openai", "approvalPolicy": "never"}))).0, "mcpServerStatus/list");
        let (m, p) = asks(answer(&mut t, 6, json!({"data": []})));
        assert_eq!((m.as_str(), p["items"].as_array().unwrap().len(), p["items"][1]["content"][0]["type"].as_str()), ("thread/inject_items", 2, Some("output_text")));
        let (m, p) = asks(answer(&mut t, 7, json!({})));
        assert_eq!((m.as_str(), p["input"][0]["text"].as_str()), ("turn/start", Some("Et ça ?")));
        let say = |t: &mut Talker, m: &str, p: Value| t.hear(&json!({"method": m, "params": p}).to_string());
        assert_eq!(say(&mut t, "item/started", json!({"item": {"type": "agentMessage"}})), []);
        assert_eq!(say(&mut t, "item/agentMessage/delta", json!({"delta": "Oui"})), [Out::Said(Said::Text("Oui".into()))]);
        assert_eq!(say(&mut t, "turn/completed", json!({"turn": {"status": "completed"}})), [Out::Said(Said::End(End::Whole))]);
        assert!(t.over());
    }
    #[test]
    fn only_with_the_account_of_a_person() {
        for a in [json!({"type": "apiKey"}), Value::Null, json!({"type": "amazonBedrock"})] {
            let mut t = talker(1);
            assert_eq!(answer(&mut t, 2, json!({"account": a})), bad(Trouble::SignIn));
            assert!(t.over() && answer(&mut t, 4, json!({})).is_empty());
        }
    }
    #[test]
    fn whatever_it_could_do_is_the_end_of_it() {
        // It still has a tool, instructions from somewhere, or another company behind it.
        let mut t = talker(1);
        answer(&mut t, 5, json!({"thread": {"id": "t1"}, "modelProvider": "openai", "approvalPolicy": "never"}));
        assert_eq!(answer(&mut t, 6, json!({"data": [{"tools": {"read": {}}}]})), bad(Trouble::OldProgram));
        for r in [
            json!({"thread": {"id": "a"}, "modelProvider": "other", "approvalPolicy": "never"}),
            json!({"thread": {"id": "a"}, "modelProvider": "openai", "approvalPolicy": "never", "instructionSources": ["C:\\AGENTS.md"]}),
            json!({"thread": {"id": "a"}, "modelProvider": "openai", "approvalPolicy": "onRequest"}),
        ] {
            assert_eq!(answer(&mut talker(1), 5, r), bad(Trouble::OldProgram));
        }
        // It wants to do something, or asks whether it may.
        for l in [
            r#"{"method":"item/started","params":{"item":{"type":"commandExecution"}}}"#,
            r#"{"method":"item/started","params":{"item":{"type":"brandNew"}}}"#,
            r#"{"id":9,"method":"item/commandExecution/requestApproval","params":{}}"#,
        ] {
            let mut t = talker(1);
            assert_eq!(asks(ready(&mut t)).0, "turn/start");
            assert_eq!(t.hear(l), bad(Trouble::Odd));
            assert!(t.over());
        }
    }
    #[test]
    fn what_goes_wrong() {
        let fail = |info: Value| {
            let mut t = talker(1);
            ready(&mut t);
            let o = t.hear(&json!({"method": "error", "params": {"willRetry": false, "error": {"message": "x", "codexErrorInfo": info}}}).to_string());
            (t, o)
        };
        let (mut t, o) = fail(json!("usageLimitExceeded"));
        assert_eq!(asks(o).0, "account/rateLimits/read");
        assert_eq!(answer(&mut t, 9, json!({"rateLimits": {"primary": {"usedPercent": 100, "resetsAt": 50}, "secondary": {"usedPercent": 40, "resetsAt": 90}}})), bad(Trouble::Used(Some(50))));
        assert_eq!(fail(json!("contextWindowExceeded")).1, bad(Trouble::TooLong));
        assert_eq!(fail(json!({"httpConnectionFailed": {"httpStatusCode": null}})).1, bad(Trouble::Offline));
        assert_eq!(fail(json!({"responseStreamDisconnected": {"httpStatusCode": 503}})).1, bad(Trouble::Busy));
        assert_eq!(fail(Value::Null).1, bad(Trouble::Odd));
        let mut t = talker(1);
        assert_eq!((t.gone(), t.hear("junk"), t.hear("{}")), (Trouble::OldProgram, vec![], vec![]));
        ready(&mut t);
        assert_eq!(t.gone(), Trouble::Lost);
        assert_eq!(t.hear(r#"{"method":"error","params":{"willRetry":true,"error":{}}}"#), []);
        let hidden = r#"{"method":"item/completed","params":{"item":{"type":"agentMessage","moderation":{"moderated":true,"display":{"mode":"block"}}}}}"#;
        assert_eq!(t.hear(hidden)[0], Out::Withdrawn);
    }
    #[test]
    fn who_is_there() {
        let mut t = Talker::new(Wish::Look, "", |_| None);
        assert_eq!(asks(answer(&mut t, 2, json!({"account": {"type": "chatgpt"}}))).0, "model/list");
        let o = answer(&mut t, 3, json!({"data": [{"id": "a", "model": "a", "displayName": "A", "isDefault": true, "inputModalities": ["text"]}, {"id": "b", "displayName": "B", "hidden": true}]}));
        assert_eq!(o, [Out::Models(vec![Model { id: "a".into(), name: "A".into(), eyes: false, room: 0, first: true, paid: None }])]);
    }
    #[test]
    fn it_can_do_nothing_but_talk() {
        let a = arguments(Some("C:\\a b\\m.json")).join(" ");
        assert!(a.starts_with("-c model_provider=\"openai\"") && a.ends_with("--strict-config"));
        for off in ["shell_tool", "apply_patch_freeform", "browser_use", "computer_use", "plugins", "hooks", "memories"] {
            assert!(a.contains(&format!("-c features.{off}=false ")), "{off}");
        }
        assert!(a.contains("cli_auth_credentials_store=\"keyring\""));
        assert!(a.contains(r#"-c model_catalog_json="C:\\a b\\m.json""#), "{a}");
        let m = &serde_json::from_str::<Value>(&plain("gpt-x")).unwrap()["models"][0];
        assert_eq!((m["slug"].as_str(), m["shell_type"].as_str(), m["apply_patch_tool_type"].is_null()), (Some("gpt-x"), Some("disabled"), true));
        assert_eq!(m["experimental_supported_tools"], json!([]));
    }
    #[test]
    fn somebody_signs_in_and_out() {
        let new = |w| Talker::new(w, "", |_| None);
        let mut t = new(Wish::SignIn);
        assert_eq!(asks(answer(&mut t, 1, json!({}))), ("account/login/start".into(), json!({"type": "chatgpt"})));
        assert_eq!(answer(&mut t, 10, json!({"authUrl": "https://auth.openai.com/oauth/authorize?a=b", "loginId": "1"})), [Out::Page("https://auth.openai.com/oauth/authorize?a=b".into())]);
        assert!(t.asked() && !t.over());
        assert_eq!(t.hear(r#"{"method":"account/updated","params":{}}"#), []);
        assert_eq!(t.hear(r#"{"method":"account/login/completed","params":{"success":true}}"#), [Out::Done(true)]);
        assert!(t.over());
        // Only OpenAI's own page is ever opened.
        for page in ["https://evil.example/", "https://auth.openai.com.evil.example/", "file:///c:/x.exe", "https://auth.openai.com/a b"] {
            assert_eq!(answer(&mut new(Wish::SignIn), 10, json!({"authUrl": page})), [Out::Done(false)]);
        }
        let mut t = new(Wish::SignOut);
        assert_eq!(asks(answer(&mut t, 1, json!({}))).0, "account/logout");
        assert_eq!(answer(&mut t, 11, json!({})), [Out::Done(true)]);
    }
}
