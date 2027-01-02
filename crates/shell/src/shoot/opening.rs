// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How long it takes from the click until the screens stand still, step by step. It is written down if somebody wants to know, see
//! `trace`: numbers only.
use std::time::Instant;

/// Moments, all but the first counted in milliseconds from it.
#[derive(Clone, Debug)]
pub struct Opening {
    pub begun: Instant,
    /// How long the click had been waiting for us by then.
    pub late: u32,
    /// The bar has become that of the tool.
    pub bar: Option<f32>,
    /// The bar has asked for the keyboard.
    pub keys: f32,
    /// It is known which windows there are.
    pub panes: f32,
    /// What Windows was asked for before the pictures: what the bar hides is copied, the bar is marked, no picture has it any more.
    pub before: [f32; 3],
    /// A screen each: it gets dark.
    pub dark: Vec<f32>,
    /// A screen each: its picture is there, the thread of the interface has got it, and it stands still for everybody to see.
    pub screens: Vec<[f32; 3]>,
    pub over: Option<f32>,
}
impl Opening {
    pub fn new(late: u32) -> Opening {
        Opening { begun: Instant::now(), late, bar: None, keys: 0.0, panes: 0.0, before: [0.0; 3], dark: vec![], screens: vec![], over: None }
    }
    pub fn at(&self, t: Instant) -> f32 {
        t.saturating_duration_since(self.begun).as_secs_f32() * 1000.0
    }
    pub fn now(&self) -> f32 {
        self.at(Instant::now())
    }
    pub fn line(&self) -> String {
        let all = |n: usize| self.screens.iter().map(|s| format!("{:.0}", s[n])).collect::<Vec<_>>().join("/");
        let [strips, marked, waited] = self.before;
        format!(
            "screenshot: the click had waited {} ms; bar {:.0}, keyboard {:.0}, dark {}, windows {:.0}, behind the bar {strips:.0}, bar marked {marked:.0}, bar gone {waited:.0}, copied {}, handed over {}, on show {}, all {:.0}",
            self.late,
            self.bar.unwrap_or(-1.0),
            self.keys,
            self.dark.iter().map(|t| format!("{t:.0}")).collect::<Vec<_>>().join("/"),
            self.panes,
            all(0),
            all(1),
            all(2),
            self.over.unwrap_or(-1.0)
        )
    }
}
