//! How much of an AI plan is used up, read from what the tools leave on this PC.
use crate::config::{Ai, Number, Seat};
use crate::date::{Date, DAY};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// What is limited, when it is not simply everything: a model, a feature.
    pub label: String,
    /// Per cent.
    pub used: f32,
    /// Unix seconds; 0 when nobody said.
    pub resets_at: i64,
    pub length: i64,
}

/// One account somewhere.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// Stays the same from one reading to the next, whoever did the reading.
    pub id: String,
    pub name: String,
    /// Whose service it is; may be the same as the name.
    pub maker: String,
    /// What was paid for, if the names of the limits say so: "Go".
    pub tier: String,
    pub windows: Vec<Window>,
    /// When the numbers were written, Unix seconds.
    pub seen: i64,
    /// How often a limit can still be reset by hand.
    pub spare: u32,
    pub access: Access,
}

/// Whether whoever reads the numbers of an account still gets them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Access {
    #[default]
    Fine,
    SignedOut,
    /// It was asked and did not answer.
    Silent,
}

/// What somebody wants to know first about an account: whether it can be used now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    /// Yes, but not for long.
    Low,
    Fine,
    /// Not before a limit is back.
    Out,
    /// Nobody can say.
    Unknown,
}
/// Numbers older than this say nothing about how fast it goes right now.
pub const STALE: i64 = 1800;
/// From here on little is left, in per cent.
pub const LITTLE: f32 = 80.0;
/// So much used is all of it: nobody sees half a per cent.
const ALL: f32 = 99.5;

/// Something worth telling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    NearlyOut,
    Fresh,
}
const NEARLY: f32 = 90.0;

/// How a limit has moved between two readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Somebody uses it.
    Spent,
    /// It is back, and there was something to bring back.
    Renewed,
}
pub fn moved(was: f32, is: f32) -> Option<Move> {
    match is - was {
        d if d > 0.05 => Some(Move::Spent),
        d if d <= -20.0 => Some(Move::Renewed),
        _ => None,
    }
}

/// What happened between two readings of the same limit, in per cent.
pub fn turn(was: f32, is: f32) -> Option<Turn> {
    match (was >= NEARLY, is >= NEARLY) {
        (false, true) => Some(Turn::NearlyOut),
        (true, false) if is < was / 2.0 => Some(Turn::Fresh),
        _ => None,
    }
}

impl Window {
    /// The window as of `now`: after its reset nothing is used.
    pub fn current(&self, now: i64) -> Window {
        let over = self.resets_at > 0 && now >= self.resets_at;
        Window { used: if over { 0.0 } else { self.used }, ..self.clone() }
    }
    /// How much of its time has gone by, 0–1.
    pub fn gone(&self, now: i64) -> Option<f32> {
        let left = self.resets_at - now;
        (self.length > 0 && left > 0 && left <= self.length).then_some(1.0 - left as f32 / self.length as f32)
    }
    pub fn empty(&self) -> bool {
        self.used >= ALL
    }
    /// It runs out well before it is back, and enough of it is gone to be sure of that. A busy first hour proves nothing.
    pub fn hurries(&self, now: i64) -> bool {
        self.used >= 50.0 && self.runs_out(now).is_some_and(|s| self.resets_at - now - s >= self.length / 8)
    }
    /// In how many seconds it will be used up, if things go on like this and that is before the reset.
    pub fn runs_out(&self, now: i64) -> Option<i64> {
        let left = self.resets_at - now;
        let gone = self.length - left;
        // The first moments of a window say little about the rest.
        if left <= 0 || gone <= self.length / 20 || self.used <= 1.0 {
            return None;
        }
        let empty = ((100.0 - self.used) * gone as f32 / self.used) as i64;
        (empty < left).then_some(empty.max(0))
    }
}

impl Plan {
    /// The limits as of `now` that decide whether it can be used: those on everything, or all if there are none.
    fn deciding(&self, now: i64) -> (bool, Vec<Window>) {
        let whole = self.windows.iter().any(|w| w.label.is_empty());
        (whole, self.windows.iter().filter(|w| !whole || w.label.is_empty()).map(|w| w.current(now)).collect())
    }
    pub fn stale(&self, now: i64) -> bool {
        now - self.seen > STALE
    }
    pub fn standing(&self, now: i64) -> Standing {
        let (whole, all) = self.deciding(now);
        if all.is_empty() || self.access == Access::SignedOut {
            return Standing::Unknown;
        }
        // One limit on everything is enough to stop; of those on single models all have to be used up.
        if if whole { all.iter().any(Window::empty) } else { all.iter().all(Window::empty) } {
            return Standing::Out;
        }
        let low = |w: &Window| w.used >= LITTLE || !self.stale(now) && w.hurries(now);
        if all.iter().any(low) {
            Standing::Low
        } else {
            Standing::Fine
        }
    }
    /// The limit its standing is about: the one with least left, or else the one that runs out first.
    pub fn tight(&self, now: i64) -> Option<Window> {
        let (_, all) = self.deciding(now);
        let most = all.iter().max_by(|a, b| a.used.total_cmp(&b.used))?;
        if most.used >= LITTLE {
            return Some(most.clone());
        }
        let first = all.iter().filter(|w| w.hurries(now)).min_by_key(|w| w.runs_out(now));
        Some(first.unwrap_or(most).clone())
    }
    /// In how many seconds an account that is out can be used again, if anybody said.
    pub fn back(&self, now: i64) -> Option<i64> {
        let (whole, all) = self.deciding(now);
        let ends = all.iter().filter(|w| w.empty()).map(|w| w.resets_at);
        let at = if whole { ends.max() } else { ends.min() }?;
        (at > now).then_some(at - now)
    }
    /// The one number that stands for the whole plan.
    pub fn main(&self, which: Number, now: i64) -> Option<Window> {
        // A limit on everything says more than one on a single model.
        let whole: Vec<_> = self.windows.iter().filter(|w| w.label.is_empty()).collect();
        let from = if whole.is_empty() { self.windows.iter().collect() } else { whole };
        let from = from.into_iter().map(|w| w.current(now));
        match which {
            Number::Fullest => from.max_by(|a, b| a.used.total_cmp(&b.used)),
            Number::Session => from.min_by_key(|w| w.length),
            Number::Week => from.min_by_key(|w| (w.length - 7 * DAY).abs()),
        }
    }
}

/// Where each account is shown. Unless told otherwise, the first account of each of the first three
/// services is on the bar.
pub fn seats(cfg: &Ai, plans: &[Plan]) -> Vec<Seat> {
    let mut makers: Vec<&str> = vec![];
    plans
        .iter()
        .map(|p| {
            // One without numbers takes no place there.
            let first = !p.windows.is_empty() && !makers.contains(&p.maker.as_str());
            if first {
                makers.push(&p.maker);
            }
            cfg.accounts.get(&p.id).copied().unwrap_or(if first && makers.len() <= 3 { Seat::Bar } else { Seat::Panel })
        })
        .collect()
}

/// The accounts as they are shown: what needs attention first, then what can be used, what cannot, and what nobody knows
/// about. Within that, the order stays as it was.
pub fn sorted<'a>(plans: impl Iterator<Item = &'a Plan>, now: i64) -> Vec<(Standing, &'a Plan)> {
    let mut v: Vec<_> = plans.map(|p| (p.standing(now), p)).collect();
    v.sort_by_key(|x| x.0);
    v
}

/// The same account can be read in more than one way: keep the newest numbers, in the order of first sight. Whoever has
/// numbers knows more than whoever has none. When a limit starts over is as true as before if only an older reading says it.
pub fn merge(all: Vec<Plan>) -> Vec<Plan> {
    let mut out: Vec<Plan> = vec![];
    for p in all {
        match out.iter_mut().find(|o| o.id == p.id) {
            Some(o) => {
                let newer = (!p.windows.is_empty(), p.seen) > (!o.windows.is_empty(), o.seen);
                let old = if newer { std::mem::replace(o, p) } else { p };
                for w in o.windows.iter_mut().filter(|w| w.resets_at == 0) {
                    let same = old.windows.iter().find(|x| x.label == w.label && x.length == w.length && x.resets_at > o.seen);
                    w.resets_at = same.map_or(0, |x| x.resets_at);
                }
            }
            None => out.push(p),
        }
    }
    out
}

/// What somebody pays for once, however many programs tell about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Subscription {
    /// The first of them, with the newest numbers.
    pub plan: Plan,
    pub ids: Vec<String>,
    /// How they are called, each name once.
    pub names: Vec<String>,
}
impl Plan {
    /// Whether both can only be the same subscription: the same limits of the same service, used just as far and back at
    /// the same moment. Accounts nobody has used yet all look the same, so that proves nothing.
    fn twin(&self, other: &Plan, now: i64) -> bool {
        // Each reading rounds the moment in its own way.
        let same = |a: &Window, b: &Window| (&a.label, a.length) == (&b.label, b.length) && (a.used - b.used).abs() < 0.05 && (a.resets_at - b.resets_at).abs() <= 60;
        self.maker == other.maker
            && self.tier == other.tier
            && self.access != Access::SignedOut
            && other.access != Access::SignedOut
            && self.windows.len() == other.windows.len()
            && self.windows.iter().zip(&other.windows).all(|(a, b)| same(a, b))
            && self.windows.iter().any(|w| w.used > 0.0 && w.resets_at > now)
    }
}
/// The accounts with each subscription once, in the order of first sight. They part again as soon as anything differs.
pub fn subscriptions<'a>(plans: impl Iterator<Item = &'a Plan>, now: i64) -> Vec<Subscription> {
    let mut all: Vec<Subscription> = vec![];
    for p in plans {
        match all.iter_mut().find(|s| s.plan.twin(p, now)) {
            Some(s) => {
                (s.plan.seen, s.plan.spare) = (s.plan.seen.max(p.seen), s.plan.spare.max(p.spare));
                s.ids.push(p.id.clone());
                if !s.names.contains(&p.name) {
                    s.names.push(p.name.clone());
                }
            }
            None => all.push(Subscription { plan: p.clone(), ids: vec![p.id.clone()], names: vec![p.name.clone()] }),
        }
    }
    all
}
/// "Go session", "Go weekly" and "Go monthly" are the limits of one plan on everything, called "Go". Its name is taken off
/// them and returned: how long each of them lasts says the rest.
pub fn tier(windows: &mut [Window]) -> String {
    let of = |w: &Window| {
        let time = |s: &str| ["session", "daily", "weekly", "monthly"].contains(&s.to_lowercase().as_str());
        let name = match (w.label.rsplit_once(' ')?, w.label.split_once(' ')?) {
            ((name, last), _) if time(last) => name,
            (_, (first, name)) if time(first) => name,
            _ => return None,
        };
        (w.length > 0).then(|| name.trim().to_string())
    };
    let names: Vec<_> = windows.iter().map(of).collect();
    // Two of the same length would be hard to tell apart without their names.
    let apart = windows.iter().enumerate().all(|(i, w)| windows[..i].iter().all(|o| o.length != w.length));
    match &names[..] {
        [Some(first), rest @ ..] if apart && !rest.is_empty() && rest.iter().all(|n| n.as_ref() == Some(first)) => {
            windows.iter_mut().for_each(|w| w.label.clear());
            first.clone()
        }
        // Here the names tell them apart, and only the time is said already.
        _ => {
            for (w, name) in windows.iter_mut().zip(names) {
                w.label = name.unwrap_or(std::mem::take(&mut w.label));
            }
            String::new()
        }
    }
}

fn num(v: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|k| v.get(k)).and_then(|x| x.as_f64().or_else(|| x.as_str()?.parse().ok())).filter(|n| n.is_finite())
}

/// Percentages are drawn as f32; a finite f64 can still overflow that type.
fn percentage(v: &Value, keys: &[&str]) -> Option<f32> {
    num(v, keys).map(|n| n as f32).filter(|n| n.is_finite())
}
/// Whole seconds, within reason: what is read may be anything.
fn secs(n: f64) -> i64 {
    n.clamp(0.0, 1e11) as i64
}
fn length(minutes: Option<f64>) -> i64 {
    secs(minutes.unwrap_or(0.0) * 60.0)
}
/// A moment as Unix seconds, or written out: `2026-12-26T17:50:51.000Z`.
fn moment(v: &Value) -> Option<i64> {
    if let Some(n) = v.as_f64() {
        // Some count in thousandths.
        return Some(secs(if n > 1e11 { n / 1000.0 } else { n }));
    }
    let s = v.as_str()?;
    let day = Date::parse(s.get(..10)?)?;
    let part = |r: std::ops::Range<usize>| s.get(r).and_then(|x| x.parse::<i64>().ok());
    let mut t = day.days() * DAY;
    if s.len() > 10 {
        // In 12:30+05:30 the digits at 17..19 belong to the offset.
        let seconds = if s.as_bytes().get(16) == Some(&b':') { part(17..19)? } else { 0 };
        t += part(11..13)? * 3600 + part(14..16)? * 60 + seconds;
    }
    // `+02:00` at the end.
    let zone = s.len().checked_sub(6).and_then(|i| s.get(i..)).filter(|z| s.len() > 19 && z.starts_with(['+', '-']) && z.as_bytes()[3] == b':');
    if let Some(z) = zone {
        let away = z.get(1..3)?.parse::<i64>().ok()? * 3600 + z.get(4..6)?.parse::<i64>().ok()? * 60;
        t -= if z.starts_with('-') { -away } else { away };
    }
    Some(t)
}

/// What Claude Code passes to a status line command on stdin.
pub fn claude(json: &str, seen: i64) -> Option<Plan> {
    let v: Value = serde_json::from_str(json).ok()?;
    let limits = v.get("rate_limits")?;
    let win = |k: &str, length: i64| {
        let w = limits.get(k)?;
        Some(Window { label: String::new(), used: percentage(w, &["used_percentage"])?, resets_at: secs(num(w, &["resets_at"])?), length })
    };
    let windows: Vec<_> = [win("five_hour", 5 * 3600), win("seven_day", 7 * DAY)].into_iter().flatten().collect();
    (!windows.is_empty()).then(|| Plan { id: "claude".into(), name: "Claude".into(), maker: "Claude".into(), windows, seen, ..Default::default() })
}

/// The time of a session file says little: what was written last can be about something else, and Windows may still show an
/// older time than what is in it already. So the readings themselves are compared.
pub fn newest_codex<T>(files: &[(i64, T)], signed_in: Option<i64>, read: impl Fn(&T) -> Option<Vec<u8>>) -> Option<Plan> {
    let mut best: Option<Plan> = None;
    for (at, file) in files {
        let Some(bytes) = read(file) else { continue };
        // File timestamps alone cannot establish which side of a sign-in a reading belongs to.
        let fallback = if signed_in.is_some() { 0 } else { *at };
        let Some(plan) = codex(&String::from_utf8_lossy(&bytes), fallback) else { continue };
        if signed_in.is_some_and(|t| plan.seen <= t) {
            continue;
        }
        if best.as_ref().is_none_or(|p| p.seen < plan.seen) {
            best = Some(plan);
        }
    }
    best
}
/// The history the Claude app keeps of the limits of the plan. It does not say when they start over, so a limit counts as over once all
/// of its time has gone by since.
pub fn claude_app(json: &str, now: i64) -> Option<Plan> {
    let v: Value = serde_json::from_str(json).ok()?;
    let (seen, last) = v.get("samples")?.as_array()?.iter().filter_map(|s| Some((secs(num(s, &["t"])? / 1000.0), s.get("u")?))).max_by_key(|s| s.0)?;
    let win = |k: &str, length: i64| {
        let used = num(last, &[k])?.clamp(0.0, 100.0) as f32;
        Some(Window { label: String::new(), used: if now - seen >= length { 0.0 } else { used }, resets_at: 0, length })
    };
    let windows: Vec<_> = [win("fh", 5 * 3600), win("sd", 7 * DAY)].into_iter().flatten().collect();
    (!windows.is_empty()).then(|| Plan { id: "claude".into(), name: "Claude".into(), maker: "Claude".into(), windows, seen, ..Default::default() })
}

/// The last limits recorded in a Codex session file (one JSON object per line).
pub fn codex(jsonl: &str, seen: i64) -> Option<Plan> {
    jsonl.lines().rev().filter(|l| l.contains("rate_limits")).find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        if v.get("type").is_some_and(|t| t != "event_msg") || v.pointer("/payload/type").is_some_and(|t| t != "token_count") {
            return None;
        }
        let limits = v.pointer("/payload/rate_limits").or_else(|| v.get("rate_limits"))?;
        // Extra limits (for example, a single model) can follow the plan in the same session.
        if limits.get("limit_id").and_then(Value::as_str).is_some_and(|id| !id.is_empty() && id != "codex") {
            return None;
        }
        // Later writes to the session do not make this reading newer.
        let seen = v.get("timestamp").and_then(moment).unwrap_or(seen);
        let mut windows = vec![];
        for k in ["primary", "secondary"] {
            let Some(w) = limits.get(k).filter(|w| w.is_object()) else { continue };
            let long = num(w, &["window_minutes"]).map(|m| length(Some(m))).unwrap_or(if k == "primary" { 5 * 3600 } else { 7 * DAY });
            let resets_at = num(w, &["resets_at", "resetsAt", "reset_at"]).map(secs).or_else(|| num(w, &["resets_in_seconds"]).map(|t| seen + secs(t))).unwrap_or(0);
            windows.push(Window { label: String::new(), used: percentage(w, &["used_percent", "usedPercent"])?, resets_at, length: long });
        }
        (!windows.is_empty()).then(|| Plan { id: "codex".into(), name: "Codex".into(), maker: "Codex".into(), windows, seen, ..Default::default() })
    })
}

/// One of the files in which T3 Code keeps what it knows about a provider.
pub fn t3(json: &str) -> Option<Plan> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    if ["enabled", "installed"].iter().any(|k| v.get(k).and_then(Value::as_bool) == Some(false)) {
        return None;
    }
    let limits = v.get("usageLimits")?;
    let said = |path: &str| v.pointer(path).and_then(Value::as_str);
    let access = match (said("/auth/status"), said("/usageLimits/unavailable/reason")) {
        (Some("unauthenticated"), _) => Access::SignedOut,
        (_, Some("probeFailed")) => Access::Silent,
        _ => Access::Fine,
    };
    let mut windows: Vec<_> = limits
        .get("windows")?
        .as_array()?
        .iter()
        .filter_map(|w| {
            let label = w.get("label").and_then(Value::as_str).unwrap_or_default();
            Some(Window {
                label: if ["", "Session", "Weekly", "Monthly", "Overall"].contains(&label) { String::new() } else { label.into() },
                used: percentage(w, &["usedPercent"])?,
                resets_at: w.get("resetsAt").and_then(moment).unwrap_or(0),
                length: length(num(w, &["windowDurationMins"])),
            })
        })
        .collect();
    let tier = tier(&mut windows);
    let (driver, instance) = (text("driver"), text("instanceId"));
    let maker = match driver {
        "claudeAgent" => "Claude".into(),
        "opencode" => "OpenCode".into(),
        "copilot" | "githubCopilot" => "GitHub Copilot".into(),
        d => crate::i18n::capital(d),
    };
    let id = match instance {
        "claudeAgent" => "claude",
        "" => driver,
        i => i,
    };
    if id.is_empty() || windows.is_empty() && access == Access::Fine {
        return None;
    }
    Some(Plan {
        id: id.into(),
        name: if text("displayName").is_empty() { maker.clone() } else { text("displayName").into() },
        maker,
        tier,
        windows,
        seen: limits.get("checkedAt").and_then(moment).unwrap_or(0),
        spare: limits.pointer("/resetCredits/availableCount").and_then(Value::as_u64).unwrap_or(0) as u32,
        access,
    })
}

/// Numbers somebody writes down for us: one account, a list of them, or `{"accounts": […]}`.
/// `{"name": "…", "windows": [{"label": "…", "used": 42, "of": 100, "resets_at": …, "minutes": 10080}]}`
pub fn own(json: &str, from: &str, seen: i64) -> Vec<Plan> {
    if let Some(p) = t3(json) {
        return vec![p];
    }
    let Ok(v) = serde_json::from_str::<Value>(json) else { return vec![] };
    let list = match v.get("accounts").unwrap_or(&v) {
        Value::Array(a) => a.clone(),
        one => vec![one.clone()],
    };
    let plan = |v: &Value| {
        let name = v.get("name")?.as_str()?.to_string();
        let one = |w: &Value| {
            let of = num(w, &["of"]).filter(|o| *o > 0.0).unwrap_or(100.0);
            Some(Window {
                label: w.get("label").and_then(Value::as_str).unwrap_or_default().into(),
                used: (num(w, &["used"])? / of * 100.0).clamp(0.0, 100.0) as f32,
                resets_at: w.get("resets_at").and_then(moment).unwrap_or(0),
                length: length(num(w, &["minutes"])),
            })
        };
        let windows: Vec<_> = v.get("windows")?.as_array()?.iter().filter_map(one).collect();
        let seen = v.get("seen").and_then(moment).unwrap_or(seen);
        (!windows.is_empty()).then(|| Plan { id: format!("{from}#{name}"), maker: name.clone(), name, windows, seen, ..Default::default() })
    };
    list.iter().filter_map(plan).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn win(used: f32, resets_at: i64, length: i64) -> Window {
        Window { label: String::new(), used, resets_at, length }
    }
    #[test]
    fn ignores_nonfinite_custom_usage() {
        let json = r#"{"accounts":[{"name":"Phone","windows":[{"label":"Broken","used":"NaN"},{"label":"Battery","used":"42.5"}]},{"name":"Broken","windows":[{"used":"inf"},{"used":"-Infinity"}]}]}"#;
        let plans = own(json, "local.json", 100);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].name, "Phone");
        assert_eq!(plans[0].windows.len(), 1);
        assert_eq!(plans[0].windows[0].used, 42.5);
        assert_eq!(plans[0].main(Number::Fullest, 100).unwrap().used, 42.5);
    }
    #[test]
    fn ignores_unrepresentable_provider_usage() {
        let claude_json = r#"{"rate_limits":{"five_hour":{"used_percentage":"NaN","resets_at":1000},"seven_day":{"used_percentage":1e100,"resets_at":2000}}}"#;
        assert_eq!(claude(claude_json, 100), None);
        let codex_old = r#"{"payload":{"rate_limits":{"primary":{"used_percent":"12.5","resets_at":400}}}}"#;
        let codex_new = r#"{"payload":{"rate_limits":{"primary":{"used_percent":"inf","resets_at":600}}}}"#;
        assert_eq!(codex(&format!("{codex_old}\n{codex_new}"), 100).unwrap().windows, [win(12.5, 400, 18000)]);
        let t3_json = r#"{"driver":"cursor","usageLimits":{"windows":[{"label":"Weekly","usedPercent":1e100},{"label":"Session","usedPercent":"20"}]}}"#;
        let p = t3(t3_json).unwrap();
        assert_eq!(p.windows.len(), 1);
        assert_eq!(p.windows[0].used, 20.0);
    }
    #[test]
    fn reads_claude() {
        let p = claude(r#"{"model":{},"rate_limits":{"five_hour":{"used_percentage":34,"resets_at":1000},"seven_day":{"used_percentage":58.5,"resets_at":2000}}}"#, 5).unwrap();
        assert_eq!(p.windows, [win(34.0, 1000, 18000), win(58.5, 2000, 7 * DAY)]);
        assert_eq!(claude(r#"{"rate_limits":{}}"#, 0), None);
        assert_eq!(claude("nope", 0), None);
    }
    const APP: &str = r#"{"version":2,"samples":[{"t":100000000,"org":"a","u":{"fh":9,"sd":28}},{"t":101000000,"org":"a","u":{"fh":12,"sd":28}},{"t":99000000,"u":{}}]}"#;
    #[test]
    fn reads_the_claude_app() {
        let used = |now| claude_app(APP, now).unwrap().windows.iter().map(|w| w.used).collect::<Vec<_>>();
        let p = claude_app(APP, 101_000).unwrap();
        assert_eq!((p.id.as_str(), p.seen), ("claude", 101_000));
        assert_eq!(p.windows, [win(12.0, 0, 18000), win(28.0, 0, 7 * DAY)]);
        assert_eq!((used(101_000 + 17_999), used(101_000 + 18_000), used(101_000 + 7 * DAY)), (vec![12.0, 28.0], vec![0.0, 28.0], vec![0.0, 0.0]));
        for bad in ["", "[]", "{}", r#"{"samples":[]}"#, r#"{"samples":[{"t":1,"u":{}}]}"#, r#"{"samples":[{"t":"x","u":{"fh":1}}]}"#] {
            assert_eq!(claude_app(bad, 0), None, "{bad}");
        }
    }
    #[test]
    fn an_older_reading_can_know_when_it_starts_over() {
        let line = |resets: i64, seen| claude(&format!(r#"{{"rate_limits":{{"five_hour":{{"used_percentage":5,"resets_at":{resets}}}}}}}"#), seen).unwrap();
        let app = || claude_app(APP, 101_000).unwrap();
        for all in [vec![line(110_000, 95_000), app()], vec![app(), line(110_000, 95_000)]] {
            let m = merge(all);
            assert_eq!((m.len(), &m[0].windows[..]), (1, &[win(12.0, 110_000, 18000), win(28.0, 0, 7 * DAY)][..]));
        }
        assert_eq!(merge(vec![line(100_500, 95_000), app()])[0].windows[0].resets_at, 0, "that one was over before");
        assert_eq!(merge(vec![app(), line(120_000, 102_000)])[0].windows, [win(5.0, 120_000, 18000)], "a newer one counts whole");
    }
    #[test]
    fn reads_the_last_codex_line() {
        let f = "{\"payload\":{\"type\":\"token_count\",\"rate_limits\":{\"primary\":{\"used_percent\":10.0,\"window_minutes\":300,\"resets_at\":50}}}}\n{\"x\":1}\n{\"payload\":{\"rate_limits\":{\"primary\":{\"used_percent\":46.0,\"window_minutes\":300,\"resets_at\":99},\"secondary\":{\"used_percent\":61.0,\"window_minutes\":10080,\"resets_in_seconds\":10}}}}\nbroken rate_limits";
        assert_eq!(codex(f, 100).unwrap().windows, [win(46.0, 99, 18000), win(61.0, 110, 7 * DAY)]);
    }
    #[test]
    fn a_newer_reading_counts_even_in_a_file_that_looks_older() {
        let line = |at: i64, used: i64| format!(r#"{{"timestamp":{at},"payload":{{"type":"token_count","rate_limits":{{"primary":{{"used_percent":{used},"resets_at":700}}}}}}}}"#);
        let files = [(300, line(100, 10)), (50, line(200, 20))];
        for signed_in in [None, Some(150)] {
            let p = newest_codex(&files, signed_in, |s| Some(s.clone().into_bytes())).unwrap();
            assert_eq!((p.seen, p.windows[0].used), (200, 20.0));
        }
    }
    #[test]
    fn switching_accounts_waits_for_a_new_reading() {
        let line = r#"{"timestamp":90,"payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":99,"resets_at":700}}}}"#;
        let files = [(130, line), (119, line)];
        let read = |s: &&str| Some(s.as_bytes().to_vec());
        assert_eq!(newest_codex(&files, None, read).unwrap().seen, 90);
        assert_eq!(newest_codex(&files, Some(100), read), None);
        assert_eq!(newest_codex(&files, Some(90), read), None);
        let missing = line.replace(r#""timestamp":90,"#, "");
        assert_eq!(newest_codex(&[(130, missing.as_str())], Some(100), read), None);
        let fresh =
            r#"{"timestamp":115,"type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":53,"resets_at":700},"secondary":{"used_percent":8,"resets_at":800}}}}"#;
        let plan = newest_codex(&[(130, line), (119, fresh)], Some(100), read).unwrap();
        assert_eq!(plan.seen, 115);
        let ai = Ai::default();
        let left = |which| (ai.shown(plan.main(which, 120).unwrap().used / 100.0) * 100.0).round() as i32;
        assert_eq!((left(Number::Session), left(Number::Week)), (47, 92));
    }
    #[test]
    fn unrelated_session_events_are_not_usage_readings() {
        let quoted = r#"{"type":"response_item","payload":{"rate_limits":{"primary":{"used_percent":1,"resets_at":900}}}}"#;
        assert_eq!(codex(quoted, 135), None);
    }
    #[test]
    fn a_separate_limit_is_not_the_codex_plan() {
        let plan = r#"{"payload":{"rate_limits":{"limit_id":"codex","primary":{"used_percent":46,"resets_at":600}}}}"#;
        let other = r#"{"payload":{"rate_limits":{"limit_id":"codex_other","primary":{"used_percent":98,"resets_at":700}}}}"#;
        assert_eq!(codex(&format!("{plan}\n{other}"), 100).unwrap().windows, [win(46.0, 600, 18000)]);
        assert_eq!(codex(other, 100), None);
    }
    #[test]
    fn writing_to_a_session_does_not_refresh_its_limits() {
        let line = r#"{"timestamp":"1970-01-01T00:01:00.500Z","payload":{"rate_limits":{"primary":{"used_percent":80,"resets_in_seconds":30}}}}"#;
        let p = codex(line, 120).unwrap();
        assert_eq!(p.seen, 60);
        assert_eq!(p.windows, [win(80.0, 90, 18000)]);
        let files = [(120, Some(line.to_string())), (100, None), (80, Some(line.replace("01:00", "01:15"))), (70, None)];
        let newest = newest_codex(&files, None, |file| Some(file.as_ref()?.as_bytes().to_vec())).unwrap();
        assert_eq!((newest.seen, newest.windows[0].resets_at), (75, 105));
    }
    const T3: &str = r#"{"displayName":"Work","driver":"cursor","instanceId":"cursor_work","enabled":true,"auth":{"x":1},"usageLimits":{"checkedAt":"1970-01-02T00:00:10.500Z","windows":[
        {"id":"a","kind":"monthly","label":"Other Models","usedPercent":100,"resetsAt":"1970-01-03T01:00:00.000Z","windowDurationMins":44640},
        {"id":"t","kind":"monthly","label":"Overall","usedPercent":66.6,"resetsAt":"1970-01-03T01:00:00.000Z","windowDurationMins":44640}],"resetCredits":{"availableCount":2}}}"#;
    #[test]
    fn reads_t3_code() {
        let p = t3(T3).unwrap();
        assert_eq!((p.id.as_str(), p.name.as_str(), p.maker.as_str(), p.seen, p.spare), ("cursor_work", "Work", "Cursor", DAY + 10, 2));
        assert_eq!(p.windows[1], win(66.6, 2 * DAY + 3600, 44640 * 60));
        assert_eq!(p.main(Number::Fullest, 0).unwrap().used, 66.6, "one model being used up is not the whole plan");
        assert_eq!(t3(r#"{"driver":"claudeAgent","instanceId":"claudeAgent","usageLimits":{"windows":[{"label":"Weekly","usedPercent":3}]}}"#).unwrap().id, "claude");
        for bad in ["", "[]", "{}", r#"{"driver":"x","usageLimits":{"windows":[],"unavailable":{}}}"#, &T3.replace("true", "false")] {
            assert_eq!(t3(bad), None, "{bad}");
        }
    }
    #[test]
    fn reads_what_people_write() {
        let p = own(r#"[{"name":"Budget","windows":[{"label":"Tokens","used":5,"of":20,"resets_at":"1970-01-02","minutes":60}]},{"name":"empty","windows":[]},7]"#, "f", 9);
        assert_eq!((p.len(), p[0].id.as_str(), p[0].windows[0].used, p[0].windows[0].resets_at, p[0].seen), (1, "f#Budget", 25.0, DAY, 9));
        assert_eq!(own(r#"{"accounts":[{"name":"A","windows":[{"used":300}]}]}"#, "f", 0)[0].windows[0].used, 100.0);
        assert_eq!(own(T3, "f", 0)[0].id, "cursor_work");
        assert!(own("{", "f", 0).is_empty() && own("{}", "f", 0).is_empty());
    }
    #[test]
    fn knows_moments() {
        let m = |s: &str| moment(&Value::String(s.into()));
        assert_eq!(m("1970-01-01T02:00:00+02:00"), Some(0));
        assert_eq!(m("1970-01-01T05:30+05:30"), Some(0));
        assert_eq!(m("1969-12-31T16:00-08:00"), Some(0));
        assert_eq!(m("1970-01-01T05:30:07+05:30"), Some(7));
        assert_eq!(m("1970-01-01T00:01Z"), Some(60));
        assert_eq!(m("1970-01-01T00:00:05.250Z"), Some(5));
        assert_eq!(moment(&serde_json::json!(1_700_000_000_000i64)), Some(1_700_000_000));
        assert_eq!((m("soon"), m("1970-01-01T"), m("ąęśćżźółnń")), (None, None, None));
    }
    #[test]
    fn an_account_nobody_gets_numbers_of_is_still_there() {
        let of = |auth: &str, limits: &str| t3(&format!(r#"{{"driver":"cursor","auth":{{"status":"{auth}"}},"usageLimits":{limits}}}"#));
        let old = r#"{"windows":[{"label":"Weekly","usedPercent":3}],"unavailable":{"reason":"probeFailed"}}"#;
        assert_eq!(of("unauthenticated", r#"{"windows":[]}"#).unwrap().access, Access::SignedOut);
        assert_eq!(of("authenticated", old).map(|p| (p.access, p.windows.len())), Some((Access::Silent, 1)));
        assert_eq!(of("authenticated", r#"{"windows":[]}"#), None, "one that has no limits has nothing to say here");
        assert_eq!(t3(r#"{"driver":"cursor","installed":false,"auth":{"status":"unauthenticated"},"usageLimits":{"windows":[]}}"#), None);
        // It takes no place on the bar, and nothing from a reading that has numbers.
        let (none, some) = (of("unauthenticated", r#"{"windows":[]}"#).unwrap(), of("authenticated", old).unwrap());
        assert_eq!(seats(&Ai::default(), &[none.clone(), some.clone()]), [Seat::Panel, Seat::Bar]);
        assert_eq!(merge(vec![some.clone(), Plan { seen: 99, ..none }]), [some]);
    }
    #[test]
    fn limits_say_their_plan_once() {
        let of = |all: &[(&str, i64)]| {
            let windows: Vec<_> = all.iter().map(|(l, m)| format!(r#"{{"label":"{l}","usedPercent":4,"windowDurationMins":{m}}}"#)).collect();
            let p = t3(&format!(r#"{{"driver":"opencode","usageLimits":{{"windows":[{}]}}}}"#, windows.join(","))).unwrap();
            (p.tier.clone(), p.windows.iter().map(|w| w.label.clone()).collect::<Vec<_>>().join("|"))
        };
        let is = |tier: &str, labels: &str| (tier.to_string(), labels.to_string());
        assert_eq!(of(&[("Go session", 300), ("Go weekly", 10080), ("Go monthly", 43200)]), is("Go", "||"));
        assert_eq!(of(&[("Session", 300), ("Weekly", 10080), ("Fable", 10080)]), is("", "||Fable"));
        // Each has a model of its own, so the names have to stay.
        assert_eq!(of(&[("Gemini weekly", 10080), ("Claude weekly", 10080)]), is("", "Gemini|Claude"));
        assert_eq!(of(&[("Gemini weekly", 10080), ("Gemini weekly", 10080)]), is("", "Gemini|Gemini"));
        assert_eq!(of(&[("Monthly", 43200), ("Monthly chat", 43200)]), is("", "|chat"));
        assert_eq!(of(&[("Go weekly", 0)]), is("", "Go weekly"), "nothing else would say how long it is");
    }
    #[test]
    fn one_subscription_shows_once() {
        let at = |id: &str, session: f32, week: f32| {
            let windows = vec![win(session, if session > 0.0 { 9000 } else { 0 }, 18000), win(week, if week > 0.0 { DAY } else { 0 }, 7 * DAY)];
            Plan { id: id.into(), name: id.into(), maker: "OpenCode".into(), windows, ..Default::default() }
        };
        let of = |all: &[Plan]| subscriptions(all.iter(), 0).iter().map(|s| s.names.join("+")).collect::<Vec<_>>().join(" ");
        assert_eq!(of(&[at("a", 4.0, 75.0), at("x", 9.0, 75.0), at("b", 4.0, 75.0), at("c", 4.0, 75.0)]), "a+b+c x");
        // Anything that differs parts them.
        assert_eq!(of(&[at("a", 4.0, 75.0), at("b", 4.0, 76.0)]), "a b");
        let change = |f: fn(&mut Plan)| {
            let mut b = at("b", 4.0, 75.0);
            f(&mut b);
            of(&[at("a", 4.0, 75.0), b])
        };
        assert_eq!(change(|p| p.windows[1].resets_at += 61), "a b");
        assert_eq!(change(|p| p.windows[1].resets_at += 2), "a+b", "one of them was rounded");
        assert_eq!(change(|p| p.maker = "Claude".into()), "a b");
        assert_eq!(change(|p| p.windows[1].label = "Fable".into()), "a b");
        assert_eq!(change(|p| _ = p.windows.pop()), "a b");
        assert_eq!(change(|p| p.access = Access::SignedOut), "a b");
        // All that is known of these is that nobody has used them, or did so before the last reset.
        assert_eq!(of(&[at("a", 0.0, 0.0), at("b", 0.0, 0.0)]), "a b");
        assert_eq!(subscriptions([at("a", 4.0, 75.0), at("b", 4.0, 75.0)].iter(), 2 * DAY).len(), 2);
        let old = Plan { seen: 5, ..at("a", 4.0, 75.0) };
        let new = Plan { seen: 9, spare: 1, ..at("b", 4.0, 75.0) };
        let one = subscriptions([old, new].iter(), 0).remove(0);
        assert_eq!((one.plan.id.as_str(), one.plan.seen, one.plan.spare, one.ids.len()), ("a", 9, 1, 2), "the newest reading counts");
    }
    #[test]
    fn knows_which_account_can_be_used() {
        let day = |used, left: i64| win(used, left * DAY, 7 * DAY);
        let only = |label: &str, used| Window { label: label.into(), ..day(used, 2) };
        let p = |windows| Plan { windows, ..Default::default() };
        let is = |windows| p(windows).standing(0);
        assert_eq!([is(vec![day(10.0, 2)]), is(vec![day(80.0, 2)]), is(vec![day(100.0, 2)]), is(vec![])], [Standing::Fine, Standing::Low, Standing::Out, Standing::Unknown]);
        // Half of it in two days of seven is too fast; a tenth in the first hours is no reason to warn yet.
        assert_eq!([is(vec![day(55.0, 5)]), is(vec![win(10.0, 6 * DAY + DAY / 2, 7 * DAY)]), is(vec![day(55.0, 3)])], [Standing::Low, Standing::Fine, Standing::Fine]);
        assert_eq!(Plan { seen: -STALE - 1, ..p(vec![day(55.0, 5)]) }.standing(0), Standing::Fine, "old numbers know no pace");
        // A single model that is used up does not stop the account, unless there is nothing else.
        assert_eq!(
            [is(vec![day(10.0, 2), only("Fable", 100.0)]), is(vec![only("A", 100.0), only("B", 5.0)]), is(vec![only("A", 100.0), only("B", 100.0)])],
            [Standing::Fine, Standing::Low, Standing::Out]
        );
        assert_eq!(Plan { access: Access::SignedOut, ..p(vec![day(10.0, 2)]) }.standing(0), Standing::Unknown);
        // After the reset it is there again.
        assert_eq!(p(vec![day(100.0, 2)]).standing(2 * DAY), Standing::Fine);
    }
    #[test]
    fn knows_when_it_is_back() {
        let p = |windows| Plan { windows, ..Default::default() };
        let of = |used, at, label: &str| Window { label: label.into(), ..win(used, at, 7 * DAY) };
        assert_eq!(p(vec![of(100.0, 50, ""), of(100.0, 90, ""), of(5.0, 200, "")]).back(0), Some(90), "all of them have to be back");
        assert_eq!(p(vec![of(100.0, 50, "A"), of(100.0, 90, "B")]).back(0), Some(50), "one model is enough to go on");
        assert_eq!((p(vec![of(100.0, 0, "")]).back(5), p(vec![of(5.0, 9, "")]).back(0)), (None, None));
        assert_eq!(p(vec![of(30.0, 50, ""), of(90.0, 90, "")]).tight(0).unwrap().used, 90.0);
        // Two of seven days gone: the second runs out, though less of it is used.
        let two = p(vec![win(62.0, 1, 5), win(55.0, 5 * DAY, 7 * DAY)]);
        assert_eq!(two.tight(0).unwrap().used, 55.0);
    }
    #[test]
    fn what_needs_attention_comes_first() {
        let p = |id: &str, used| Plan { id: id.into(), windows: vec![win(used, 0, 0)], ..Default::default() };
        let all = [p("a", 5.0), p("out", 100.0), p("b", 50.0), p("low", 92.0)];
        assert_eq!(sorted(all.iter(), 0).iter().map(|x| x.1.id.as_str()).collect::<Vec<_>>(), ["low", "a", "b", "out"]);
    }
    #[test]
    fn notices_use_and_resets() {
        assert_eq!([moved(10.0, 10.0), moved(10.0, 11.0), moved(60.0, 0.0), moved(3.0, 0.0)], [None, Some(Move::Spent), Some(Move::Renewed), None]);
    }
    #[test]
    fn the_newest_reading_counts() {
        let p = |id: &str, seen| Plan { id: id.into(), seen, ..Default::default() };
        let m = merge(vec![p("a", 1), p("b", 5), p("a", 3), p("b", 2)]);
        assert_eq!(m.iter().map(|p| (p.id.as_str(), p.seen)).collect::<Vec<_>>(), [("a", 3), ("b", 5)]);
    }
    #[test]
    fn one_account_of_each_service_is_on_the_bar() {
        let p = |id: &str, maker: &str| Plan { id: id.into(), maker: maker.into(), windows: vec![win(1.0, 0, 0)], ..Default::default() };
        let all = [p("a", "A"), p("a2", "A"), p("b", "B"), p("c", "C"), p("d", "D")];
        let mut cfg = Ai::default();
        assert_eq!(seats(&cfg, &all), [Seat::Bar, Seat::Panel, Seat::Bar, Seat::Bar, Seat::Panel]);
        cfg.accounts = [("a".to_string(), Seat::Hidden), ("a2".to_string(), Seat::Bar)].into();
        assert_eq!(seats(&cfg, &all)[..2], [Seat::Hidden, Seat::Bar]);
    }
    #[test]
    fn predicts() {
        let w = win(80.0, 18000, 18000);
        assert!(w.runs_out(9000).is_some_and(|s| (s - 2250).abs() < 3));
        assert_eq!((w.current(18000).used, win(80.0, 0, 0).current(5).used), (0.0, 80.0));
        assert_eq!((w.gone(9000), w.gone(-1), w.gone(18000)), (Some(0.5), None, None));
        assert_eq!((win(30.0, 7 * DAY, 7 * DAY).runs_out(5 * DAY), win(9.0, 18000, 18000).runs_out(10), win(50.0, 0, 0).runs_out(5)), (None, None, None));
    }
    #[test]
    fn codex_keeps_usage_without_reset_time() {
        let older = r#"{"payload":{"rate_limits":{"primary":{"used_percent":12,"resets_at":400},"secondary":{"used_percent":22,"resets_at":800}}}}"#;
        let latest = r#"{"payload":{"rate_limits":{"primary":{"used_percent":91,"window_minutes":300,"resets_at":null},"secondary":{"used_percent":53,"window_minutes":10080,"resets_at":900}}}}"#;
        let plan = codex(&format!("{older}\n{latest}"), 100).unwrap();
        assert_eq!(plan.windows, [win(91.0, 0, 18000), win(53.0, 900, 7 * DAY)]);
        assert_eq!(plan.windows[0].current(1000).used, 91.0);
        assert_eq!(plan.windows[0].runs_out(100), None);
    }
    #[test]
    fn says_it_once() {
        assert_eq!([turn(89.0, 91.0), turn(91.0, 95.0), turn(95.0, 89.0), turn(95.0, 0.0), turn(0.0, 10.0)], [Some(Turn::NearlyOut), None, None, Some(Turn::Fresh), None]);
    }
}
