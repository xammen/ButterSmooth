// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Talking with Claude, ChatGPT and Gemini, and with many others through OpenRouter: what is asked, how the answers are read, what is kept of it, and how words that
//! arrive in lumps turn into a steady flow. Who carries it there and back is in `platform/chat.rs`.
use crate::i18n::tr;
use crate::search::fold;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Maker {
    #[default]
    Claude,
    #[serde(rename = "chatgpt")]
    ChatGpt,
    Gemini,
    /// A place where one account reaches the models of many companies, some of them for nothing.
    #[serde(rename = "openrouter")]
    Router,
}
impl Maker {
    pub const ALL: [Maker; 4] = [Maker::Claude, Maker::ChatGpt, Maker::Gemini, Maker::Router];
    /// Those that can be asked with a key that somebody has made.
    pub const KEYS: [Maker; 3] = [Maker::Claude, Maker::ChatGpt, Maker::Gemini];
    pub fn name(self) -> &'static str {
        match self {
            Maker::Claude => "Claude",
            Maker::ChatGpt => "ChatGPT",
            Maker::Gemini => "Gemini",
            Maker::Router => "OpenRouter",
        }
    }
    /// Who one has an account with.
    pub fn company(self) -> &'static str {
        match self {
            Maker::Claude => "Anthropic",
            Maker::ChatGpt => "OpenAI",
            Maker::Gemini => "Google",
            Maker::Router => "OpenRouter",
        }
    }
    /// Where keys are made.
    pub fn keys(self) -> &'static str {
        match self {
            Maker::Claude => "https://platform.claude.com/settings/keys",
            Maker::ChatGpt => "https://platform.openai.com/settings/organization/api-keys",
            Maker::Gemini => "https://aistudio.google.com/api-keys",
            Maker::Router => "https://openrouter.ai/settings/keys",
        }
    }
    /// Where a key is paid for.
    pub fn billing(self) -> &'static str {
        match self {
            Maker::Claude => "https://platform.claude.com/settings/billing",
            Maker::ChatGpt => "https://platform.openai.com/settings/organization/billing",
            Maker::Gemini => "https://aistudio.google.com/api-keys",
            Maker::Router => "https://openrouter.ai/settings/credits",
        }
    }
    fn host(self) -> &'static str {
        match self {
            Maker::Claude => "https://api.anthropic.com",
            Maker::ChatGpt => "https://api.openai.com",
            Maker::Gemini => "https://generativelanguage.googleapis.com",
            Maker::Router => "https://openrouter.ai",
        }
    }
    /// The lines in front of every request.
    pub fn headers(self, key: &str) -> String {
        let own = match self {
            Maker::Claude => format!("x-api-key: {key}\r\nanthropic-version: 2026-10-21"),
            Maker::ChatGpt | Maker::Router => format!("Authorization: Bearer {key}"),
            Maker::Gemini => format!("x-goog-api-key: {key}"),
        };
        format!("{own}\r\nContent-Type: application/json\r\n")
    }
}

/// Who is called by name in what was typed, and what is to be asked: "demander à Claude pourquoi le ciel est bleu".
pub fn called(typed: &str) -> Option<(Maker, &str)> {
    const LEADS: [&str; 5] = ["ask ", "demander à ", "demander a ", "demande à ", "zapytaj "];
    const NAMES: [(&str, Maker); 5] = [("openrouter", Maker::Router), ("claude", Maker::Claude), ("chatgpt", Maker::ChatGpt), ("chat gpt", Maker::ChatGpt), ("gemini", Maker::Gemini)];
    fn after<'a>(s: &'a str, word: &str) -> Option<&'a str> {
        let n = s.char_indices().nth(word.chars().count()).map_or(s.len(), |c| c.0);
        (s[..n].to_lowercase() == word).then(|| &s[n..])
    }
    let s = typed.trim();
    let s = LEADS.iter().find_map(|l| after(s, l)).unwrap_or(s).trim_start();
    let (m, rest) = NAMES.iter().find_map(|(n, m)| Some((*m, after(s, n)?)))?;
    // "Claudette" is somebody else.
    if rest.chars().next().is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    Some((m, rest.trim_start_matches([' ', ',', ':']).trim()))
}
/// Whether that is something to ask rather than the name of something to open.
pub fn asks(typed: &str) -> bool {
    typed.trim_end().ends_with('?') || typed.split_whitespace().count() > 3
}
/// Whether a pasted line can be a key at all: it goes into a header, so nothing in it may end one.
pub fn sound(key: &str) -> bool {
    (16..=400).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// It can look at pictures.
    pub eyes: bool,
    /// The most it may write in one answer; 0 for not known.
    pub room: u32,
    /// The one to begin with.
    pub first: bool,
    /// Whether each question costs money, where some do and some do not.
    pub paid: Option<bool>,
}
/// Which models there were the last time, so that nobody has to wait for that.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub program: bool,
    /// With an account that is asked directly.
    pub account: bool,
    pub at: i64,
    pub models: Vec<Model>,
}

/// Where the list of the models is, from `after` on.
pub fn list_url(m: Maker, after: Option<&str>) -> String {
    let (host, after) = (m.host(), after.map(crate::search::encode));
    match m {
        Maker::Claude => format!("{host}/v1/models?limit=1000{}", after.map_or(String::new(), |a| format!("&after_id={a}"))),
        Maker::ChatGpt => format!("{host}/v1/models{}", after.map_or(String::new(), |a| format!("?after={a}"))),
        Maker::Gemini => format!("{host}/v1beta/models?pageSize=1000{}", after.map_or(String::new(), |a| format!("&pageToken={a}"))),
        Maker::Router => format!("{host}/api/v1/models"),
    }
}
/// What to ask for next, if this was not all.
pub fn list_next(m: Maker, v: &Value) -> Option<String> {
    let s = match m {
        Maker::Gemini => &v["nextPageToken"],
        _ if v["has_more"] == true => &v["last_id"],
        _ => return None,
    };
    s.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

/// The numbers in a name, to know which one is newer.
fn version(id: &str) -> Vec<u32> {
    let mut v: Vec<u32> = id.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty() && s.len() < 4).filter_map(|s| s.parse().ok()).collect();
    v.truncate(2);
    v.resize(2, 0);
    v
}
/// `gpt-6.2-sol` as people write it.
fn written(id: &str) -> String {
    let mut out = String::new();
    for (i, p) in id.split('-').enumerate() {
        let big = |s: &str| crate::i18n::capital(s);
        match (i, p) {
            (0, "gpt") => out += "GPT",
            (0, _) => out += &if p.starts_with('o') { p.to_string() } else { big(p) },
            (1, _) if out == "GPT" => out += &format!("-{p}"),
            (_, "mini" | "nano") => out += &format!(" {p}"),
            _ => out += &format!(" {}", big(p)),
        }
    }
    out
}

/// The models one can write with, the best to begin with first. No name is known here: what is new shows by itself. `lists`: all
/// pages of the answer. `today`: as `2026-12-27`.
pub fn models(m: Maker, lists: &[Value], today: &str) -> Vec<Model> {
    if m == Maker::Router {
        return many(lists, today);
    }
    // With an account the list comes in another form, in the order it is meant.
    if let Some(all) = lists.first().and_then(|l| l["models"].as_array()).filter(|_| m == Maker::ChatGpt) {
        let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        let shown = all.iter().filter(|x| !text(x, "slug").is_empty() && x["visibility"].as_str().is_none_or(|v| v == "list"));
        return shown
            .enumerate()
            .map(|(i, x)| {
                let (id, name) = (text(x, "slug"), text(x, "display_name"));
                let eyes = x["input_modalities"].as_array().is_none_or(|a| a.iter().any(|i| i == "image"));
                Model { name: if name.is_empty() { written(&id) } else { name }, id, eyes, first: i == 0, ..Default::default() }
            })
            .collect();
    }
    let all = |k: &str| lists.iter().flat_map(|l| l[k].as_array().into_iter().flatten()).cloned().collect::<Vec<Value>>();
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    // Made for something else than talking.
    const OTHER: [&str; 24] = [
        "audio",
        "image",
        "realtime",
        "transcribe",
        "tts",
        "search",
        "instruct",
        "embedding",
        "moderation",
        "codex",
        "cyber",
        "live",
        "banana",
        "omni",
        "robotics",
        "computer",
        "translate",
        "preview",
        "exp",
        "vision",
        "gemma",
        "learnlm",
        "aqa",
        "research",
    ];
    let talks = |id: &str| !id.split(['-', '.', '_']).any(|p| OTHER.contains(&p));
    // The same model as it was on some day.
    let dated = |id: &str| id.split('-').any(|p| p.len() >= 4 && p.bytes().all(|b| b.is_ascii_digit()));
    // What is meant for every day: better than the small ones and cheaper than the largest, or free where there is such a thing.
    let usual: &[&str] = match m {
        Maker::Claude => &["opus"],
        Maker::ChatGpt => &["sol"],
        // A key without money behind it can use these too.
        Maker::Gemini => &["helium", "flash"],
        Maker::Router => &[],
    };
    let mut v: Vec<(String, Vec<u32>, Model)> = vec![];
    match m {
        Maker::Claude => {
            for x in all("data") {
                let (id, name) = (text(&x, "id"), text(&x, "display_name"));
                let short = name.strip_prefix("Claude ").unwrap_or(&name).to_string();
                let eyes = x["capabilities"]["image_input"]["supported"].as_bool().unwrap_or(true);
                let room = x["max_tokens"].as_u64().unwrap_or(0) as u32;
                v.push((text(&x, "created_at"), version(&id), Model { name: if short.is_empty() { id.clone() } else { short }, id, eyes, room, first: false, paid: None }));
            }
        }
        Maker::ChatGpt => {
            for x in all("data") {
                let id = text(&x, "id");
                let o = id.strip_prefix('o').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
                let over = x["shutdown_date"].as_str().is_some_and(|d| d <= today);
                if (id.starts_with("gpt-") || o) && talks(&id) && !dated(&id) && !over {
                    v.push((String::new(), if o { vec![0, 0] } else { version(&id) }, Model { name: written(&id), id, eyes: true, room: 0, first: false, paid: None }));
                }
            }
        }
        Maker::Gemini => {
            for x in all("models") {
                let id = text(&x, "name").trim_start_matches("models/").to_string();
                let writes = x["supportedGenerationMethods"].as_array().is_some_and(|a| a.iter().any(|m| m == "generateContent"));
                if id.starts_with("gemini-") && writes && talks(&id) && !dated(&id) && !id.ends_with("-latest") {
                    let name = text(&x, "displayName");
                    let short = name.strip_prefix("Gemini ").unwrap_or(&name).to_string();
                    // One without a number is always the newest of its kind.
                    let v2 = if id.bytes().any(|b| b.is_ascii_digit()) { version(&id) } else { vec![u32::MAX, 0] };
                    v.push((String::new(), v2, Model { name: if short.is_empty() { id.clone() } else { short }, id, eyes: true, room: 0, first: false, paid: None }));
                }
            }
        }
        Maker::Router => {}
    }
    v.sort_by(|a, b| (&b.0, &b.1).cmp(&(&a.0, &a.1)).then(a.2.id.len().cmp(&b.2.id.len())));
    let mut v: Vec<Model> = v.into_iter().map(|x| x.2).collect();
    v.dedup_by(|a, b| a.id == b.id);
    let of = |id: &str, w: &str| id.split('-').any(|p| p == w) && !id.contains("lite");
    let first = usual.iter().find_map(|w| v.iter().position(|m| of(&m.id, w))).unwrap_or(0);
    if let Some(m) = v.get_mut(first) {
        m.first = true;
    }
    v
}

/// A few out of the hundreds at OpenRouter: first those that cost nothing, one of each company, then the newest of the three
/// everybody knows. The one to begin with never costs anything, and a list without a free one has none to begin with.
fn many(lists: &[Value], today: &str) -> Vec<Model> {
    const FREE: usize = 6;
    const PAID: usize = 2;
    // Whose free models are good at talking, the best first. Others come after them, the newest first.
    const GOOD: [&str; 7] = ["z-ai", "deepseek", "qwen", "openai", "google", "nvidia", "meta-llama"];
    // Made for something else than talking.
    const OTHER: [&str; 19] =
        ["toolcall", "guard", "safety", "safeguard", "cyber", "daybreak", "coder", "codex", "code", "audio", "image", "embed", "ocr", "preview", "search", "research", "router", "lyria", "fast"];
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let has = |v: &Value, k: &str, w: &str| v["architecture"][k].as_array().is_some_and(|a| a.iter().any(|x| x == w));
    let costs = |v: &Value| ["prompt", "completion"].iter().any(|k| v["pricing"][k].as_str().and_then(|p| p.parse::<f64>().ok()).is_none_or(|p| p != 0.0));
    // So many billions of numbers are in it: with too few of them nobody has a good conversation.
    let tiny = |id: &str| id.split(['-', ':']).filter_map(|p| p.strip_suffix('b')?.parse::<f32>().ok()).any(|b| b < 9.0);
    let mut all: Vec<(&Value, String, String)> = lists
        .iter()
        .flat_map(|l| l["data"].as_array().into_iter().flatten())
        .map(|v| {
            let id = text(v, "id");
            let company = id.split('/').next().unwrap_or("").to_string();
            (v, id, company)
        })
        .filter(|(v, id, _)| {
            let over = v["expiration_date"].as_str().is_some_and(|d| d <= today);
            let alone = v["architecture"]["output_modalities"].as_array().is_some_and(|a| a.len() == 1);
            let talks = has(v, "input_modalities", "text") && has(v, "output_modalities", "text") && alone && v["context_length"].as_u64().unwrap_or(0) >= 32_000;
            id.contains('/') && id.len() < 200 && !id.starts_with('~') && !over && talks && !tiny(id) && !id.split(['/', '-', ':', '.']).any(|p| OTHER.contains(&p))
        })
        .collect();
    all.sort_by(|a, b| b.0["created"].as_i64().cmp(&a.0["created"].as_i64()).then(a.1.cmp(&b.1)));
    let make = |v: &Value, id: &str, paid: bool| {
        let name = text(v, "name");
        // "Z.ai: GLM 5.3 (free)"
        let short = name.split_once(": ").map_or(name.as_str(), |n| n.1).trim_end_matches("(free)").trim();
        let short = clean(if short.is_empty() { id } else { short });
        Model { id: id.into(), name: short, eyes: has(v, "input_modalities", "image"), room: 0, first: false, paid: Some(paid) }
    };
    let mut free: Vec<(usize, &str, Model)> = vec![];
    for (v, id, company) in all.iter().filter(|(v, id, _)| id.ends_with(":free") && !costs(v)) {
        if !free.iter().any(|f| f.1 == company) {
            free.push((GOOD.iter().position(|g| g == company).unwrap_or(GOOD.len()), company, make(v, id, false)));
        }
    }
    free.sort_by_key(|f| f.0);
    let mut out: Vec<Model> = free.into_iter().take(FREE).map(|f| f.2).collect();
    if let Some(m) = out.first_mut() {
        m.first = true;
    }
    for (company, family) in [("anthropic", "claude-"), ("openai", "gpt-"), ("google", "gemini-")] {
        let of = all.iter().filter(|(v, id, c)| c == company && !id.contains(':') && id[company.len() + 1..].starts_with(family) && !id.ends_with("-pro") && costs(v));
        out.extend(of.take(PAID).map(|(v, id, _)| make(v, id, true)));
    }
    out
}

/// The one that was chosen, as long as there is such a one, or the one to begin with.
pub fn chosen<'a>(all: &'a [Model], id: &str) -> Option<&'a Model> {
    // Nobody is asked for money without having chosen that.
    let free = |m: &&Model| m.paid != Some(true);
    all.iter().find(|m| m.id == id).or_else(|| all.iter().filter(free).find(|m| m.first)).or_else(|| all.iter().find(free))
}

/// Something that went wrong. It is kept with the answer, so it may only ever get more kinds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Trouble {
    NoKey,
    BadKey,
    NotAllowed,
    /// The account of the key has no money left.
    NoCredit,
    /// Until when, in seconds since 1970, if they say so.
    Limit(Option<i64>),
    /// A limit that somebody has set for what a key may cost.
    Spent,
    Busy,
    Offline,
    Lost,
    TooLong,
    NoModel,
    Refused,
    SignIn,
    /// Of before: Codex was signed in, but with a key.
    Metered,
    NoProgram,
    OldProgram,
    /// What a plan or an account without money holds is used up. Until when, if they say so.
    Used(Option<i64>),
    /// This plan cannot be used from here.
    Plan,
    /// Somebody has forbidden all those at OpenRouter that would answer.
    Private,
    #[serde(other)]
    Odd,
}
/// What helps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remedy {
    Again,
    Key,
    Billing,
    Model,
    New,
    /// Sign in once more. The question goes on by itself.
    SignIn,
    /// See how much is used up, or ask somebody else.
    Used,
    /// Another way in.
    Way,
    Privacy,
}
impl Trouble {
    /// One sentence. `when`: how a moment is written.
    pub fn says(self, m: Maker, when: impl Fn(i64) -> String) -> String {
        let s = match self {
            Trouble::NoKey => tr("{} has no key yet. Add one in the settings."),
            Trouble::BadKey => tr("{} does not accept this key. It may have been deleted: make a new one."),
            Trouble::NotAllowed => tr("This key is not allowed to use this model of {}. Choose another one."),
            Trouble::NoCredit => tr("There is no credit left on your {} account. Add some to go on."),
            Trouble::Limit(Some(t)) => return tr("You have reached your limit with {name}. You can go on {when}.").replace("{name}", m.name()).replace("{when}", &when(t)),
            Trouble::Limit(None) => tr("You have reached your limit with {}. Wait a little, then try again."),
            Trouble::Spent => tr("The monthly spending limit of your {} account has been reached. You can raise it there."),
            Trouble::Busy => tr("{} has too much to do right now. Try again in a moment."),
            Trouble::Offline => tr("{} cannot be reached. Check your connection, then try again."),
            Trouble::Lost => tr("The connection to {} was lost before the end of the answer."),
            Trouble::TooLong => tr("This conversation has become too long for this model of {}. Begin a new one."),
            Trouble::NoModel => tr("{} no longer offers this model. Choose another one."),
            Trouble::Refused => tr("{} did not want to answer this. Ask it in another way."),
            Trouble::SignIn | Trouble::Metered => tr("You are no longer signed in to {}. Sign in again, and your question goes on by itself."),
            Trouble::NoProgram => tr("The program from OpenAI is no longer on this PC. Fetch it again to go on."),
            Trouble::OldProgram => tr("The program from OpenAI does not answer as it should. Try again, or fetch it once more in the settings."),
            Trouble::Used(Some(t)) if m == Maker::Router => return tr("Your free questions for today are used up. You can go on {when}.").replace("{when}", &when(t)),
            Trouble::Used(None) if m == Maker::Router => tr("Your free questions for today are used up. There will be new ones tomorrow."),
            Trouble::Used(Some(t)) => return tr("Everything in your {name} plan is used up for now. You can go on {when}.").replace("{name}", m.name()).replace("{when}", &when(t)),
            Trouble::Used(None) => tr("Everything in your {} plan is used up for now. Your page there says when you can go on."),
            Trouble::Plan => tr("Your {} plan cannot be used this way. There is another one."),
            Trouble::Private => tr("Your {} settings do not allow the companies behind this free model. You can change that there, or choose another model."),
            Trouble::Odd => tr("{} gave an answer that makes no sense. Try again."),
        };
        s.replace("{}", m.name())
    }
    pub fn remedy(self) -> Remedy {
        match self {
            Trouble::NoKey | Trouble::BadKey => Remedy::Key,
            Trouble::SignIn | Trouble::Metered | Trouble::NoProgram => Remedy::SignIn,
            Trouble::Used(_) => Remedy::Used,
            Trouble::Plan => Remedy::Way,
            Trouble::Private => Remedy::Privacy,
            Trouble::NoCredit | Trouble::Spent => Remedy::Billing,
            Trouble::NotAllowed | Trouble::NoModel => Remedy::Model,
            Trouble::TooLong => Remedy::New,
            _ => Remedy::Again,
        }
    }
}

/// What a server means that did not answer with 200. `wait`: how long it wants to be left alone, in seconds.
pub fn trouble(m: Maker, status: u32, wait: Option<u64>, body: &[u8], now: i64) -> Trouble {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    if m == Maker::Router {
        return elsewhere(status, wait, &v, now);
    }
    // Google sends a list when it was asked for a stream.
    let e = if v.is_array() { &v[0]["error"] } else { &v["error"] };
    let kind = match m {
        Maker::Claude => e["type"].as_str(),
        Maker::ChatGpt => e["code"].as_str().or(e["type"].as_str()),
        Maker::Gemini => e["status"].as_str(),
        Maker::Router => None,
    };
    let said = e["message"].as_str().unwrap_or("").to_lowercase();
    let details = || e["details"].as_array().into_iter().flatten();
    let wait = wait.or_else(|| details().find_map(|d| d["retryDelay"].as_str()?.trim_end_matches('s').parse::<f64>().ok()).map(|s| s.ceil() as u64));
    let limit = Trouble::Limit(wait.filter(|w| *w > 0 && *w < 40 * 86400).map(|w| now + w as i64));
    match kind.unwrap_or("") {
        "credit_balance_exhausted" | "insufficient_quota" | "billing_error" => return Trouble::NoCredit,
        k if k.ends_with("spend_limit_exceeded") || k == "organization_usage_limit_exceeded" => return Trouble::Spent,
        // With an account.
        "subscription_sharing_usage_limit_exceeded" => return Trouble::Used(None),
        "subscription_sharing_user_not_eligible" | "chatpass_v2_scope_not_authorized" => return Trouble::Plan,
        "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => return Trouble::Busy,
        "subscription_sharing_invalid_user" => return Trouble::SignIn,
        "invalid_api_key" | "authentication_error" | "UNAUTHENTICATED" => return Trouble::BadKey,
        "context_length_exceeded" => return Trouble::TooLong,
        "model_not_found" => return Trouble::NoModel,
        "content_policy_violation" => return Trouble::Refused,
        "overloaded_error" => return Trouble::Busy,
        "rate_limit_error" | "rate_limit_exceeded" | "slow_down" => return limit,
        _ => {}
    }
    match status {
        400 if details().any(|d| d["reason"] == "API_KEY_INVALID") || said.contains("api key not valid") => Trouble::BadKey,
        400 if said.contains("credit balance") => Trouble::NoCredit,
        400 if ["prompt is too long", "context window", "context length", "token count", "too many tokens"].iter().any(|s| said.contains(s)) => Trouble::TooLong,
        401 => Trouble::BadKey,
        402 => Trouble::NoCredit,
        403 => Trouble::NotAllowed,
        404 => Trouble::NoModel,
        413 => Trouble::TooLong,
        429 => limit,
        500.. => Trouble::Busy,
        _ => Trouble::Odd,
    }
}

/// The same for OpenRouter, which passes on what others say.
fn elsewhere(status: u32, wait: Option<u64>, v: &Value, now: i64) -> Trouble {
    let e = &v["error"];
    let said = e["message"].as_str().unwrap_or("").to_lowercase();
    // What came in the middle of an answer brings its own number.
    let status = e["code"].as_u64().map_or(status, |c| c as u32);
    match status {
        401 => Trouble::SignIn,
        402 => Trouble::NoCredit,
        403 if said.contains("moderation") || said.contains("flagged") => Trouble::Refused,
        403 => Trouble::NotAllowed,
        404 if said.contains("data policy") || said.contains("privacy") => Trouble::Private,
        404 => Trouble::NoModel,
        400 | 413 if ["context length", "too long", "too many tokens", "maximum context"].iter().any(|s| said.contains(s)) => Trouble::TooLong,
        429 if said.contains("per-day") || said.contains("per day") => {
            let at = &e["metadata"]["headers"]["X-RateLimit-Reset"];
            let at = at.as_i64().or_else(|| at.as_str()?.parse().ok()).map(|ms| ms / 1000);
            Trouble::Used(at.filter(|t| *t > now && *t < now.saturating_add(40 * 86400)))
        }
        429 if said.contains("per-min") || said.contains("per min") => Trouble::Limit(wait.filter(|w| *w > 0 && *w < 3600).map(|w| now + w as i64)),
        // Many share the free ones.
        408 | 429 | 500.. => Trouble::Busy,
        _ => Trouble::Odd,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    /// The file it is in, beside the conversations.
    pub file: String,
    /// `image/png`.
    pub kind: String,
    pub w: u32,
    pub h: u32,
}

/// How an answer ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum End {
    #[default]
    Whole,
    /// By the user.
    Stopped,
    /// There was no room for more.
    Long,
    Trouble(Trouble),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Message {
    /// Written by the user.
    pub mine: bool,
    pub text: String,
    pub pictures: Vec<Picture>,
    /// Whose answer it is, and which model that was, as people call it.
    pub maker: Maker,
    pub model: String,
    pub at: i64,
    pub end: End,
}

/// A conversation. The user asks and is answered, in turns.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Talk {
    pub id: String,
    pub title: String,
    /// By the user, so it is not named after the first question any more.
    pub named: bool,
    /// When something was last said, in seconds since 1970.
    pub used: i64,
    pub messages: Vec<Message>,
}
impl Talk {
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }
    /// A question, and the place where its answer will be.
    pub fn ask(&mut self, text: &str, pictures: Vec<Picture>, maker: Maker, model: &str, now: i64) {
        self.messages.push(Message { mine: true, text: text.trim().into(), pictures, at: now, ..Default::default() });
        self.answer(maker, model, now);
        if !self.named && self.messages.len() == 2 {
            self.title = title(&self.messages[0].text);
        }
    }
    fn answer(&mut self, maker: Maker, model: &str, now: i64) {
        self.messages.push(Message { maker, model: model.into(), at: now, ..Default::default() });
        self.used = now;
    }
    /// Another answer in place of the last one.
    pub fn again(&mut self, maker: Maker, model: &str, now: i64) -> bool {
        if self.messages.last().is_some_and(|m| !m.mine) {
            self.messages.pop();
        }
        let can = self.messages.last().is_some_and(|m| m.mine);
        if can {
            self.answer(maker, model, now);
        }
        can
    }
    /// The last question, to be asked in other words. What was said after it goes with it.
    pub fn take_back(&mut self) -> Option<Message> {
        let i = self.last_question()?;
        let m = self.messages.drain(i..).next();
        if self.is_empty() && !self.named {
            self.title.clear();
        }
        m
    }
    pub fn last_question(&self) -> Option<usize> {
        self.messages.iter().rposition(|m| m.mine)
    }
    /// What has been said so far, for the next answer: the last one is still empty, and those that never came say nothing.
    pub fn said(&self) -> impl Iterator<Item = &Message> {
        self.messages.iter().filter(|m| m.mine || !m.text.trim().is_empty())
    }
}
/// The beginning of a question, up to the end of a word.
pub fn title(s: &str) -> String {
    const MOST: usize = 60;
    let s = s.split_whitespace().take(MOST).collect::<Vec<_>>().join(" ");
    let s = s.trim_start_matches(['#', '*', '>', '`', '-', ' ']);
    if s.chars().count() <= MOST {
        return s.into();
    }
    let cut: String = s.chars().take(MOST).collect();
    let end = cut.rfind(' ').filter(|i| *i > MOST / 2).unwrap_or(cut.len());
    format!("{}…", cut[..end].trim_end_matches([',', ';', ':', '.', ' ']))
}

/// The conversations in which all these words appear, those with them in the title first. The order stays otherwise.
pub fn find(all: &[Talk], typed: &str) -> Vec<usize> {
    let flat = |s: &str| s.chars().flat_map(char::to_lowercase).map(fold).collect::<String>();
    let words: Vec<String> = flat(typed).split_whitespace().map(str::to_string).collect();
    if words.is_empty() {
        return (0..all.len()).collect();
    }
    let mut out: Vec<(bool, usize)> = vec![];
    for (i, t) in all.iter().enumerate() {
        let name = flat(&t.title);
        let mut left: Vec<&String> = words.iter().filter(|w| !name.contains(w.as_str())).collect();
        let named = left.is_empty();
        for m in &t.messages {
            if left.is_empty() {
                break;
            }
            let text = flat(&m.text);
            left.retain(|w| !text.contains(w.as_str()));
        }
        if left.is_empty() {
            out.push((!named, i));
        }
    }
    out.sort();
    out.into_iter().map(|x| x.1).collect()
}

pub fn base64(b: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (c.get(1).copied().unwrap_or(0) as u32) << 8 | c.get(2).copied().unwrap_or(0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { SIGNS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// The most that is asked for at once, where a number has to be given.
const ROOM: u32 = 64_000;

/// Where a question goes to and what is in it: what was said so far and nothing else, no instructions of ours either.
/// `look`: the bytes of a picture.
pub fn question(m: Maker, model: &Model, said: &[Message], mut look: impl FnMut(&Picture) -> Option<Vec<u8>>) -> (String, Vec<u8>) {
    let mut seen = |x: &Message| -> Vec<(String, String)> {
        if model.eyes {
            x.pictures.iter().filter_map(|p| Some((p.kind.clone(), base64(&look(p)?)))).collect()
        } else {
            vec![]
        }
    };
    let host = m.host();
    let (url, body) = match m {
        Maker::Claude => {
            let messages: Vec<Value> = said
                .iter()
                .map(|x| {
                    let mut c: Vec<Value> = seen(x).into_iter().map(|(kind, data)| json!({"type": "image", "source": {"type": "base64", "media_type": kind, "data": data}})).collect();
                    if !x.text.trim().is_empty() {
                        c.push(json!({"type": "text", "text": x.text.trim_end()}));
                    }
                    json!({"role": if x.mine { "user" } else { "assistant" }, "content": c})
                })
                .collect();
            let room = if model.room == 0 { 8192 } else { model.room.min(ROOM) };
            (format!("{host}/v1/messages"), json!({"model": model.id, "max_tokens": room, "stream": true, "messages": messages}))
        }
        Maker::ChatGpt => {
            let input: Vec<Value> = said
                .iter()
                .map(|x| {
                    if !x.mine {
                        return json!({"role": "assistant", "content": x.text});
                    }
                    let mut c: Vec<Value> = seen(x).into_iter().map(|(kind, data)| json!({"type": "input_image", "image_url": format!("data:{kind};base64,{data}"), "detail": "auto"})).collect();
                    if !x.text.trim().is_empty() {
                        c.push(json!({"type": "input_text", "text": x.text}));
                    }
                    json!({"role": "user", "content": c})
                })
                .collect();
            (format!("{host}/v1/responses"), json!({"model": model.id, "input": input, "store": false, "stream": true}))
        }
        Maker::Gemini => {
            let contents: Vec<Value> = said
                .iter()
                .map(|x| {
                    let mut p: Vec<Value> = seen(x).into_iter().map(|(kind, data)| json!({"inlineData": {"mimeType": kind, "data": data}})).collect();
                    if !x.text.trim().is_empty() {
                        p.push(json!({"text": x.text}));
                    }
                    json!({"role": if x.mine { "user" } else { "model" }, "parts": p})
                })
                .collect();
            (format!("{host}/v1beta/models/{}:streamGenerateContent?alt=sse", crate::search::encode(&model.id)), json!({"contents": contents}))
        }
        Maker::Router => {
            let messages: Vec<Value> = said
                .iter()
                .map(|x| {
                    if !x.mine {
                        return json!({"role": "assistant", "content": x.text});
                    }
                    let mut c: Vec<Value> = vec![];
                    if !x.text.trim().is_empty() {
                        c.push(json!({"type": "text", "text": x.text}));
                    }
                    c.extend(seen(x).into_iter().map(|(kind, data)| json!({"type": "image_url", "image_url": {"url": format!("data:{kind};base64,{data}")}})));
                    json!({"role": "user", "content": c})
                })
                .collect();
            (format!("{host}/api/v1/chat/completions"), json!({"model": model.id, "messages": messages, "stream": true}))
        }
    };
    (url, body.to_string().into_bytes())
}

/// No answer is longer, in bytes. What goes on for ever would fill the memory, and each new word is laid out with all the others.
pub const LONGEST: usize = 1 << 20;
/// What an answer may put on the screen and into the clipboard: letters, and nothing that steers a terminal or turns the
/// writing around.
pub fn clean(s: &str) -> String {
    s.chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control() && !crate::letter::unseen(*c)).collect()
}

/// Something out of the stream of an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Text(String),
    End(End),
}

/// Takes the stream apart into what was said. Pieces may end anywhere, even within a letter.
#[derive(Debug)]
pub struct Reader {
    maker: Maker,
    line: Vec<u8>,
    data: Vec<u8>,
    end: Option<End>,
    begun: bool,
    said: usize,
}
impl Reader {
    /// No event is longer. One that never ends must not fill the memory.
    const MOST: usize = 32 << 20;
    pub fn new(maker: Maker) -> Reader {
        Reader { maker, line: vec![], data: vec![], end: None, begun: false, said: 0 }
    }
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Said> {
        self.begun |= !bytes.is_empty();
        let mut out = vec![];
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            self.line.extend_from_slice(part);
            if self.line.last() != Some(&b'\n') {
                continue;
            }
            let line = std::mem::take(&mut self.line);
            let line = line.strip_suffix(b"\n").unwrap_or(&line);
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.is_empty() {
                let data = std::mem::take(&mut self.data);
                self.event(&data, &mut out);
            } else if let Some(d) = line.strip_prefix(b"data:") {
                self.data.extend_from_slice(d.strip_prefix(b" ").unwrap_or(d));
            }
        }
        if self.line.len() + self.data.len() > Self::MOST {
            (self.line, self.data) = Default::default();
            self.end = Some(End::Trouble(Trouble::Odd));
            out.push(Said::End(End::Trouble(Trouble::Odd)));
        }
        out
    }
    /// Whether anything has come at all.
    pub fn begun(&self) -> bool {
        self.begun
    }
    /// Nothing more comes.
    pub fn done(mut self) -> (Vec<Said>, End) {
        let mut out = self.feed(b"\n\n");
        out.retain(|s| matches!(s, Said::Text(_)));
        (out, self.end.unwrap_or(End::Trouble(Trouble::Lost)))
    }
    fn event(&mut self, data: &[u8], out: &mut Vec<Said>) {
        let Ok(v) = serde_json::from_slice::<Value>(data) else { return };
        let mut text = |s: &Value| {
            if let Some(s) = s.as_str().map(clean).filter(|s| !s.is_empty()) {
                self.said += s.len();
                out.push(Said::Text(s));
            }
        };
        let odd = |v: &Value| End::Trouble(trouble(self.maker, 500, None, v.to_string().as_bytes(), 0));
        let kind = v["type"].as_str().unwrap_or("");
        match (self.maker, kind) {
            (Maker::Claude, "content_block_delta") if v["delta"]["type"] == "text_delta" => text(&v["delta"]["text"]),
            // Between two pieces of text it may have thought again.
            (Maker::Claude, "message_delta") => match v["delta"]["stop_reason"].as_str() {
                Some("max_tokens" | "model_context_window_exceeded") => self.end = Some(End::Long),
                Some("refusal") => self.end = Some(End::Trouble(Trouble::Refused)),
                Some(_) => self.end = Some(End::Whole),
                None => {}
            },
            (Maker::Claude | Maker::ChatGpt, "error") => {
                let e = if v["error"].is_object() { v } else { json!({"error": v}) };
                self.end = Some(odd(&e));
            }
            (Maker::ChatGpt, "response.output_text.delta" | "response.refusal.delta") => text(&v["delta"]),
            (Maker::ChatGpt, "response.completed") => self.end = Some(End::Whole),
            (Maker::ChatGpt, "response.incomplete") => {
                let filtered = v["response"]["incomplete_details"]["reason"] == "content_filter";
                self.end = Some(if filtered { End::Trouble(Trouble::Refused) } else { End::Long });
            }
            (Maker::ChatGpt, "response.failed") => self.end = Some(odd(&v["response"])),
            (Maker::Gemini, _) => {
                if v["error"].is_object() {
                    self.end = Some(odd(&v));
                }
                let c = &v["candidates"][0];
                for p in c["content"]["parts"].as_array().into_iter().flatten().filter(|p| p["thought"] != true) {
                    text(&p["text"]);
                }
                match c["finishReason"].as_str() {
                    Some("STOP") => self.end = Some(End::Whole),
                    Some("MAX_TOKENS") => self.end = Some(End::Long),
                    Some("FINISH_REASON_UNSPECIFIED") | None => {}
                    Some(_) => self.end = Some(End::Trouble(Trouble::Refused)),
                }
                if v["promptFeedback"]["blockReason"].is_string() {
                    self.end = Some(End::Trouble(Trouble::Refused));
                }
            }
            (Maker::Router, _) => {
                let c = &v["choices"][0];
                text(&c["delta"]["content"]);
                match c["finish_reason"].as_str() {
                    _ if v["error"].is_object() => self.end = Some(odd(&v)),
                    Some("length") => self.end = Some(End::Long),
                    Some("content_filter") => self.end = Some(End::Trouble(Trouble::Refused)),
                    Some("error") => self.end = Some(End::Trouble(Trouble::Busy)),
                    Some(_) => self.end = Some(End::Whole),
                    None => {}
                }
            }
            _ => {}
        }
        if self.said > LONGEST {
            self.end = Some(End::Long);
        }
        if let Some(e) = self.end {
            out.push(Said::End(e));
        }
    }
}

/// Turns lumps into a flow. Words are let out at a speed that follows how many are waiting, so that it never runs dry between
/// two lumps and never falls far behind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pace {
    rate: f32,
    owed: f32,
}
impl Pace {
    /// So many seconds it is behind.
    const BEHIND: f32 = 0.7;
    /// Letters a second, at least.
    const SLOWEST: f32 = 45.0;
    /// How many letters may be let out now, `dt` seconds after the last time. `over`: all of it is here.
    pub fn step(&mut self, dt: f32, waiting: usize, over: bool) -> usize {
        if waiting == 0 {
            self.owed = 0.0;
            return 0;
        }
        let to = (waiting as f32 / if over { Self::BEHIND / 2.0 } else { Self::BEHIND }).max(Self::SLOWEST);
        // Quicker as soon as more is waiting, and slower only little by little.
        let how = if to > self.rate { 5.0 } else { 1.6 };
        self.rate = if self.rate == 0.0 { to.min(4.0 * Self::SLOWEST) } else { self.rate + (to - self.rate) * (1.0 - (-dt * how).exp()) };
        self.owed += self.rate * dt;
        let n = (self.owed as usize).min(waiting);
        self.owed -= n as f32;
        n
    }
    /// How far `text` shows when about `n` more letters may show after byte `from`: whole words only. `over` as above.
    pub fn cut(text: &str, from: usize, n: usize, over: bool) -> Range<usize> {
        let rest = &text[from..];
        if n == 0 || rest.is_empty() {
            return from..from;
        }
        let mut to = rest.char_indices().nth(n).map_or(rest.len(), |c| c.0);
        // On to the end of the word, but nobody waits for one that never ends, or for writing without gaps.
        let mut long = 0;
        for c in rest[to..].chars() {
            let before = rest[..to].chars().next_back();
            if c.is_whitespace() || before.is_some_and(|b| b.is_whitespace() || !b.is_ascii() && !b.is_alphabetic() || b as u32 >= 0x2e80) || long >= 24 {
                return from..from + to;
            }
            to += c.len_utf8();
            long += 1;
        }
        if over || rest[..to].ends_with(char::is_whitespace) || long >= 24 {
            return from..from + to;
        }
        // The last word may not be whole yet.
        from..from + rest[..to].rfind(char::is_whitespace).map_or(0, |i| i + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_out_of_many() {
        let one = |id: &str, name: &str, at: i64, price: &str, sees: &[&str]| {
            json!({"id": id, "name": name, "created": at, "context_length": 131072, "pricing": {"prompt": price, "completion": price},
                "architecture": {"input_modalities": sees, "output_modalities": ["text"]}})
        };
        let mut over = one("qwen/qwen-9:free", "Qwen: 9 (free)", 99, "0", &["text"]);
        over["expiration_date"] = json!("2026-12-01");
        let mut sings = one("google/lyria:free", "Lyria", 99, "0", &["text"]);
        sings["architecture"]["output_modalities"] = json!(["text", "audio"]);
        let list = json!({"data": [
            one("anthropic/claude-opus-5.6", "Anthropic: Claude Opus 5.6", 50, "0.000005", &["text", "image"]),
            one("anthropic/claude-opus-5", "Anthropic: Claude Opus 5", 20, "0.000005", &["text", "image"]),
            one("anthropic/claude-sonnet-5", "Anthropic: Claude Sonnet 5", 30, "0.000003", &["text", "image"]),
            one("anthropic/claude-opus-5.6:batch", "Batch", 60, "0.000001", &["text"]),
            one("~anthropic/claude-latest", "Latest", 60, "0.000001", &["text"]),
            one("tiny/lfm-3-1.7b:free", "Tiny: LFM (free)", 90, "0", &["text"]),
            one("scaledown/toolcall:free", "Tools", 95, "0", &["text"]),
            one("new/thing-1:free", "New: Thing 1 (free)", 80, "0", &["text"]),
            one("google/gemma-4-31b-it:free", "Google: Gemma 4 31B (free)", 40, "0", &["text", "image"]),
            one("z-ai/glm-5:free", "Z.ai: GLM 5 (free)", 10, "0", &["text"]),
            one("z-ai/glm-5.3:free", "Z.ai: GLM 5.3 (free)", 30, "0", &["text"]),
            over, sings,
        ]});
        let v = models(Maker::Router, &[list], "2026-12-28");
        let short: Vec<(&str, Option<bool>, bool, bool)> = v.iter().map(|m| (m.name.as_str(), m.paid, m.first, m.eyes)).collect();
        assert_eq!(
            short,
            [
                ("GLM 5.3", Some(false), true, false),
                ("Gemma 4 31B", Some(false), false, true),
                ("Thing 1", Some(false), false, false),
                ("Claude Opus 5.6", Some(true), false, true),
                ("Claude Sonnet 5", Some(true), false, true),
            ]
        );
        assert_eq!(chosen(&v, "gone").unwrap().name, "GLM 5.3");
        assert_eq!(chosen(&v[3..], "gone"), None, "one that costs money is never taken by itself");
        assert_eq!(chosen(&v[3..], "anthropic/claude-sonnet-5").unwrap().name, "Claude Sonnet 5");
    }
    #[test]
    fn what_openrouter_means() {
        let t = |status, body: Value| trouble(Maker::Router, status, None, body.to_string().as_bytes(), 1000);
        let e = |code: u32, m: &str| json!({"error": {"code": code, "message": m}});
        assert_eq!(t(401, e(401, "User not found.")), Trouble::SignIn);
        assert_eq!(t(402, e(402, "Insufficient credits")), Trouble::NoCredit);
        assert_eq!(t(404, e(404, "No endpoints found matching your data policy (Free model training)")), Trouble::Private);
        assert_eq!(t(404, e(404, "No endpoints found for x")), Trouble::NoModel);
        assert_eq!(t(429, e(429, "x is temporarily rate-limited upstream")), Trouble::Busy);
        let mut day = e(429, "Rate limit exceeded: free-models-per-day");
        assert_eq!(t(429, day.clone()), Trouble::Used(None));
        day["error"]["metadata"] = json!({"headers": {"X-RateLimit-Reset": "5000000"}});
        assert_eq!(t(429, day), Trouble::Used(Some(5000)));
        let hear = |events: &[Value]| {
            let mut r = Reader::new(Maker::Router);
            let all: String = events.iter().map(|e| format!(": OPENROUTER PROCESSING\n\ndata: {e}\n\n")).collect::<String>() + "data: [DONE]\n\n";
            r.feed(all.as_bytes())
        };
        let say = |s: &str| json!({"choices": [{"delta": {"content": s}, "finish_reason": null}]});
        assert_eq!(hear(&[say("O"), say("ui"), json!({"choices": [{"delta": {"content": ""}, "finish_reason": "stop"}]})]), [Said::Text("O".into()), Said::Text("ui".into()), Said::End(End::Whole)]);
        assert_eq!(hear(&[json!({"error": {"code": 502, "message": "x"}, "choices": [{"delta": {}, "finish_reason": "error"}]})]), [Said::End(End::Trouble(Trouble::Busy))]);
        let m = Model { id: "a/b:free".into(), ..Default::default() };
        let (url, body) = question(Maker::Router, &m, &[Message { mine: true, text: "Salut".into(), ..Default::default() }], |_| None);
        assert_eq!(url, "https://openrouter.ai/api/v1/chat/completions");
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"model": "a/b:free", "messages": [{"role": "user", "content": [{"type": "text", "text": "Salut"}]}], "stream": true}));
    }
    #[test]
    fn with_the_account_of_somebody() {
        let list = json!({"models": [{"slug": "gpt-6-sol", "display_name": "GPT-6 Sol", "visibility": "list"}, {"slug": "x", "visibility": "hide"}, {"slug": "gpt-6-luna", "visibility": "list"}]});
        let v = models(Maker::ChatGpt, &[list], "2026-12-28");
        assert_eq!(v.iter().map(|m| (m.name.as_str(), m.first)).collect::<Vec<_>>(), [("GPT-6 Sol", true), ("GPT-6 Luna", false)]);
        let t = |status, code: &str| trouble(Maker::ChatGpt, status, None, json!({"error": {"code": code}}).to_string().as_bytes(), 0);
        assert_eq!(t(429, "subscription_sharing_usage_limit_exceeded"), Trouble::Used(None));
        assert_eq!(t(403, "subscription_sharing_user_not_eligible"), Trouble::Plan);
        assert_eq!(t(503, "subscription_sharing_usage_unavailable"), Trouble::Busy);
        let mut r = Reader::new(Maker::ChatGpt);
        let failed = "data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"subscription_sharing_usage_limit_exceeded\"}}}\n\n";
        assert_eq!(r.feed(failed.as_bytes()), [Said::End(End::Trouble(Trouble::Used(None)))]);
    }
    #[test]
    fn somebody_is_called_by_name() {
        assert_eq!(called("demander à Claude pourquoi le ciel est bleu"), Some((Maker::Claude, "pourquoi le ciel est bleu")));
        assert_eq!(called("  Ask ChatGPT: why?"), Some((Maker::ChatGpt, "why?")));
        assert_eq!(called("chat gpt, bonjour"), Some((Maker::ChatGpt, "bonjour")));
        assert_eq!(called("GEMINI"), Some((Maker::Gemini, "")));
        for other in ["", "claudette", "Claude2", "demander", "demander à Paul", "é"] {
            assert_eq!(called(other), None, "{other}");
        }
        assert!(asks("il pleut ?") && asks("recette de tarte aux pommes") && !asks("bloc notes"));
    }

    fn ask(texts: &[&str]) -> Vec<Message> {
        texts.iter().enumerate().map(|(i, t)| Message { mine: i % 2 == 0, text: t.to_string(), ..Default::default() }).collect()
    }
    fn read(m: Maker, s: &str, by: usize) -> (String, End) {
        let mut r = Reader::new(m);
        let mut text = String::new();
        let mut all: Vec<Said> = s.as_bytes().chunks(by).flat_map(|c| r.feed(c)).collect();
        let (more, end) = r.done();
        all.extend(more);
        for x in all {
            if let Said::Text(t) = x {
                text += &t;
            }
        }
        (text, end)
    }

    #[test]
    fn questions_are_put_as_each_of_them_wants_it() {
        let mut m = ask(&["Bonjour", "Salut", "Et ça ?"]);
        m[2].pictures = vec![Picture { file: "a".into(), kind: "image/png".into(), w: 1, h: 1 }];
        let model = Model { id: "x-1".into(), eyes: true, room: 128_000, ..Default::default() };
        let of = |maker, model: &Model| -> (String, Value) {
            let (url, body) = question(maker, model, &m, |_| Some(vec![1, 2, 3, 4]));
            (url, serde_json::from_slice(&body).unwrap())
        };
        let (url, v) = of(Maker::Claude, &model);
        assert_eq!(url, "https://api.anthropic.com/v1/messages");
        assert_eq!((v["max_tokens"].as_u64(), v["stream"].as_bool(), v["messages"][1]["role"].as_str()), (Some(64_000), Some(true), Some("assistant")));
        assert_eq!(v["messages"][2]["content"][0]["source"], json!({"type": "base64", "media_type": "image/png", "data": "AQIDBA=="}));
        assert!(v.get("system").is_none(), "nothing is said that the user did not say");
        let (url, v) = of(Maker::ChatGpt, &model);
        assert_eq!(url, "https://api.openai.com/v1/responses");
        assert_eq!((v["store"].as_bool(), v["input"][2]["content"][0]["image_url"].as_str()), (Some(false), Some("data:image/png;base64,AQIDBA==")));
        let (url, v) = of(Maker::Gemini, &model);
        assert_eq!(url, "https://generativelanguage.googleapis.com/v1beta/models/x-1:streamGenerateContent?alt=sse");
        assert_eq!((v["contents"][1]["role"].as_str(), v["contents"][2]["parts"][1]["text"].as_str()), (Some("model"), Some("Et ça ?")));
        let blind = Model { eyes: false, ..model };
        assert_eq!(of(Maker::Claude, &blind).1["messages"][2]["content"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn answers_are_read_wherever_they_are_cut() {
        let claude = concat!(
            "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{}}\n\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"hm\"}}\n\n",
            "event: ping\ndata: {\"type\":\"ping\"}\n\n",
            "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Été \"}}\r\n\r\n",
            "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"🌿\"}}\n\n",
            "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\ndata: {\"type\":\"message_stop\"}\n\n"
        );
        let gpt = "data: {\"type\":\"response.created\"}\n\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"Été \"}\n\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"🌿\"}\n\ndata: {\"type\":\"response.completed\",\"response\":{}}\n\n";
        let gemini = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"hm\",\"thought\":true},{\"text\":\"Été \"}]}}]}\n\ndata: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"🌿\"}]},\"finishReason\":\"STOP\"}]}";
        for (m, s) in [(Maker::Claude, claude), (Maker::ChatGpt, gpt), (Maker::Gemini, gemini)] {
            for by in [1, 3, 7, 64, 100_000] {
                assert_eq!(read(m, s, by), ("Été 🌿".into(), End::Whole), "{m:?} by {by}");
            }
            // The line goes dead half way.
            assert_eq!(read(m, &s[..s.find("🌿").unwrap()], 9).1, End::Trouble(Trouble::Lost), "{m:?}");
        }
    }
    #[test]
    fn answers_that_end_badly() {
        let end = |m, s: &str| read(m, &format!("data: {s}\n\n"), 50).1;
        let bad = End::Trouble;
        assert_eq!(end(Maker::Claude, r#"{"type":"error","error":{"type":"overloaded_error","message":"x"}}"#), bad(Trouble::Busy));
        assert_eq!(end(Maker::Claude, r#"{"type":"message_delta","delta":{"stop_reason":"refusal"}}"#), bad(Trouble::Refused));
        assert_eq!(end(Maker::Claude, r#"{"type":"message_delta","delta":{"stop_reason":"max_tokens"}}"#), End::Long);
        assert_eq!(end(Maker::ChatGpt, r#"{"type":"response.failed","response":{"error":{"code":"insufficient_quota","message":"x"}}}"#), bad(Trouble::NoCredit));
        assert_eq!(end(Maker::ChatGpt, r#"{"type":"error","code":"rate_limit_exceeded","message":"x"}"#), bad(Trouble::Limit(None)));
        assert_eq!(end(Maker::ChatGpt, r#"{"type":"response.incomplete","response":{"incomplete_details":{"reason":"max_output_tokens"}}}"#), End::Long);
        assert_eq!(end(Maker::Gemini, r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#), bad(Trouble::Refused));
        assert_eq!(end(Maker::Gemini, r#"{"candidates":[{"finishReason":"MAX_TOKENS"}]}"#), End::Long);
        assert_eq!(end(Maker::Gemini, "not json"), bad(Trouble::Lost));
    }
    #[test]
    fn what_went_wrong() {
        use Trouble::*;
        let of = |m, code, wait, s: &str| trouble(m, code, wait, s.as_bytes(), 1000);
        assert_eq!(of(Maker::Claude, 401, None, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#), BadKey);
        assert_eq!(of(Maker::Claude, 429, Some(60), r#"{"type":"error","error":{"type":"rate_limit_error"}}"#), Limit(Some(1060)));
        assert_eq!(of(Maker::Claude, 400, None, r#"{"error":{"type":"invalid_request_error","message":"prompt is too long: 1 > 0"}}"#), TooLong);
        assert_eq!(of(Maker::Claude, 400, None, r#"{"error":{"type":"invalid_request_error","message":"Your credit balance is too low"}}"#), NoCredit);
        assert_eq!(of(Maker::Claude, 529, None, ""), Busy);
        assert_eq!(of(Maker::ChatGpt, 429, None, r#"{"error":{"type":"insufficient_quota","code":"credit_balance_exhausted"}}"#), NoCredit);
        assert_eq!(of(Maker::ChatGpt, 429, None, r#"{"error":{"code":"project_spend_limit_exceeded"}}"#), Spent);
        assert_eq!(of(Maker::ChatGpt, 404, None, r#"{"error":{"code":"model_not_found"}}"#), NoModel);
        let bad = r#"{"error":{"code":400,"status":"INVALID_ARGUMENT","message":"API key not valid.","details":[{"reason":"API_KEY_INVALID"}]}}"#;
        assert_eq!(of(Maker::Gemini, 400, None, bad), BadKey);
        assert_eq!(of(Maker::Gemini, 429, None, r#"[{"error":{"status":"RESOURCE_EXHAUSTED","details":[{"retryDelay":"33.4s"}]}}]"#), Limit(Some(1034)));
        assert_eq!(of(Maker::Gemini, 418, None, "<html>"), Odd);
        // All of them say something, and nothing is left to fill in.
        for t in [NoKey, BadKey, NotAllowed, NoCredit, Limit(None), Limit(Some(5)), Spent, Busy, Offline, Lost, TooLong, NoModel, Refused, SignIn, NoProgram, OldProgram, Odd] {
            let s = t.says(Maker::Gemini, |t| format!("at {t}"));
            assert!((s.contains("Gemini") || matches!(t, NoProgram | OldProgram)) && !s.contains('{'), "{s}");
        }
        for m in [Maker::ChatGpt, Maker::Router] {
            for t in [Used(None), Used(Some(5)), Plan, Private, SignIn] {
                let s = t.says(m, |t| format!("at {t}"));
                assert!(!s.contains('{') && (t != Used(Some(5)) || s.contains("at 5")), "{s}");
            }
        }
    }
    #[test]
    fn kept_troubles_are_read_again() {
        for t in [Trouble::Limit(Some(5)), Trouble::Limit(None), Trouble::NoKey] {
            assert_eq!(serde_json::from_str::<Trouble>(&serde_json::to_string(&t).unwrap()).unwrap(), t);
        }
        assert_eq!(serde_json::from_str::<Trouble>("\"from-a-newer-version\"").unwrap(), Trouble::Odd);
    }
    #[test]
    fn models_are_found_without_knowing_their_names() {
        let ids = |v: &[Model]| v.iter().map(|m| (m.id.clone(), m.first)).collect::<Vec<_>>();
        let id = |v: &[(&str, bool)]| v.iter().map(|x| (x.0.to_string(), x.1)).collect::<Vec<_>>();
        let list = |s: &[&str]| json!({"data": s.iter().map(|i| json!({"id": i})).collect::<Vec<_>>()});
        let v = models(
            Maker::ChatGpt,
            &[list(&["gpt-6-luna", "gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.2-cyber", "gpt-image-2.5-flare", "gpt-5.6-sol-2026-05-01", "text-embedding-3", "o4-mini", "gpt-audio-1.5", "gpt-6.1-sol"])],
            "2026-12-27",
        );
        assert_eq!(ids(&v), id(&[("gpt-6.3-astra", false), ("gpt-6.2-sol", true), ("gpt-6.1-sol", false), ("gpt-6-luna", false), ("o4-mini", false)]));
        assert_eq!(v.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["GPT-6.3 Astra", "GPT-6.2 Sol", "GPT-6.1 Sol", "GPT-6 Luna", "o4 mini"]);
        // One they will have named otherwise by then.
        assert_eq!(ids(&models(Maker::ChatGpt, &[list(&["gpt-8-x", "gpt-9-y"])], ""))[0], ("gpt-9-y".into(), true));
        let gone = json!({"data": [{"id": "gpt-5", "shutdown_date": "2026-12-01"}, {"id": "gpt-6", "shutdown_date": "2027-12-01"}]});
        assert_eq!(ids(&models(Maker::ChatGpt, &[gone], "2026-12-27")), id(&[("gpt-6", true)]));

        let a = json!({"data": [{"id": "claude-haiku-5-5", "display_name": "Claude Haiku 5.5", "created_at": "2026-12-01T00:00:00Z", "max_tokens": 64000}, {"id": "claude-opus-5-6", "display_name": "Claude Opus 5.6", "created_at": "2026-11-20T00:00:00Z", "capabilities": {"image_input": {"supported": true}}}], "has_more": true, "last_id": "b c"});
        let b = json!({"data": [{"id": "claude-opus-5-5", "display_name": "Claude Opus 5.5", "created_at": "2026-08-01T00:00:00Z"}], "has_more": false, "last_id": "x"});
        assert_eq!(list_next(Maker::Claude, &a).map(|n| list_url(Maker::Claude, Some(&n))).as_deref(), Some("https://api.anthropic.com/v1/models?limit=1000&after_id=b%20c"));
        assert_eq!(list_next(Maker::Claude, &b), None);
        let v = models(Maker::Claude, &[a, b], "");
        assert_eq!(ids(&v), id(&[("claude-haiku-5-5", false), ("claude-opus-5-6", true), ("claude-opus-5-5", false)]));
        assert_eq!((v[1].name.as_str(), v[0].room), ("Opus 5.6", 64000));

        let g = |n: &str| json!({"name": format!("models/{n}"), "displayName": crate::i18n::capital(&n.replace('-', " ")), "supportedGenerationMethods": ["generateContent"]});
        let v = json!({"models": [g("gemini-3.8-flash"), g("gemini-4-carbon"), g("gemini-helium"), g("gemini-3.8-flash-tts"), g("gemini-4-live"), g("gemini-3.1-pro-preview"), {"name": "models/gemini-embedding", "supportedGenerationMethods": ["embedContent"]}]});
        assert_eq!(ids(&models(Maker::Gemini, std::slice::from_ref(&v), "")), id(&[("gemini-helium", true), ("gemini-4-carbon", false), ("gemini-3.8-flash", false)]));
        assert_eq!(models(Maker::Gemini, &[v], "")[1].name, "4 carbon");
        assert_eq!(models(Maker::Gemini, &[json!({"error": 1})], ""), []);
        let some = [Model { id: "a".into(), ..Default::default() }, Model { id: "b".into(), first: true, ..Default::default() }];
        assert_eq!((chosen(&some, "a").unwrap().id.as_str(), chosen(&some, "gone").unwrap().id.as_str()), ("a", "b"));
    }
    #[test]
    fn a_conversation_goes_on_and_back() {
        let mut t = Talk::default();
        t.ask("  Pourquoi le ciel est-il bleu, et pourquoi devient-il rouge quand le soleil se couche ?", vec![], Maker::Claude, "Opus", 5);
        assert_eq!(t.title, "Pourquoi le ciel est-il bleu, et pourquoi devient-il rouge…");
        assert_eq!((t.messages.len(), t.said().count(), t.used), (2, 1, 5));
        t.messages[1].text = "Parce que.".into();
        t.ask("Et la mer ?", vec![], Maker::Gemini, "Helium", 9);
        assert!(t.title.starts_with("Pourquoi") && t.said().count() == 3);
        t.messages[3].end = End::Trouble(Trouble::Busy);
        assert!(t.again(Maker::Claude, "Opus", 10) && t.messages.len() == 4 && t.messages[3].end == End::Whole);
        assert_eq!(t.take_back().unwrap().text, "Et la mer ?");
        assert!(t.take_back().unwrap().text.starts_with("Pourquoi"));
        assert!(t.is_empty() && t.title.is_empty() && !t.again(Maker::Claude, "", 0));
        assert_eq!(title("# Aide"), "Aide");
        let back: Talk = serde_json::from_str(r#"{"id":"a","messages":[{"text":"x","new":1}]}"#).unwrap();
        assert_eq!(back.messages[0].text, "x");
    }
    #[test]
    fn conversations_are_found_by_what_was_said() {
        let t = |title: &str, text: &str| Talk { title: title.into(), messages: vec![Message { text: text.into(), ..Default::default() }], ..Default::default() };
        let all = [t("Vélo", "rien"), t("Autre", "un vélo électrique"), t("Velours", "")];
        assert_eq!(find(&all, "VELO"), [0, 2, 1]);
        assert_eq!(find(&all, "velo electrique"), [1]);
        assert_eq!((find(&all, " "), find(&all, "xyz")), (vec![0, 1, 2], vec![]));
    }
    #[test]
    fn keys_cannot_carry_anything_else() {
        assert!(sound("sk-ant-0123456789abcdef"));
        for bad in ["", "short", "sk-ant-0123456789\r\nHost: a", "sk ant 0123456789abc", "clé-0123456789abcdef"] {
            assert!(!sound(bad), "{bad}");
        }
        assert_eq!(["", "f", "fo", "foo", "foob"].map(|s| base64(s.as_bytes())), ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
    }
    #[test]
    fn lumps_become_a_flow() {
        let mut p = Pace::default();
        let (mut waiting, mut out) = (0usize, vec![]);
        // Every half second a hundred letters at once.
        for i in 0..100 {
            waiting += if i % 8 == 0 { 100 } else { 0 };
            let n = p.step(0.0625, waiting, false);
            waiting -= n;
            out.push(n as f32);
        }
        let calm = &out[24..];
        let mean = calm.iter().sum::<f32>() / calm.len() as f32;
        assert!((mean - 12.5).abs() < 1.5, "{mean}");
        assert!(calm.iter().all(|n| *n > mean * 0.5 && *n < mean * 1.7), "{calm:?}");
        assert!(waiting < 200);
        // Once all of it is here nobody waits long for the rest.
        let mut steps = 0;
        waiting = 3000;
        while waiting > 0 {
            waiting -= p.step(0.0625, waiting, true);
            steps += 1;
        }
        assert!(steps < 45, "{steps}");
    }
    #[test]
    fn only_whole_words_show() {
        let s = "Un très long mot, voilà";
        assert_eq!(&s[Pace::cut(s, 0, 4, false)], "Un très");
        assert_eq!(&s[Pace::cut(s, 0, 20, false)], "Un très long mot, ");
        assert_eq!(&s[Pace::cut(s, 0, 20, true)], s);
        assert_eq!(Pace::cut(s, s.len(), 5, true), s.len()..s.len());
        assert_eq!(&"天空为什么是蓝色的"[Pace::cut("天空为什么是蓝色的", 0, 3, false)], "天空为");
        let long = "a".repeat(200);
        assert!((25..60).contains(&Pace::cut(&long, 0, 5, false).len()));
    }
}
