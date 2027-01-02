// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The bar as something else for a while: the tools of a screenshot, or a few words of what became of it. What is in the bar steps
//! back, and all of it is there again afterwards.
//!
//! The tools for drawing on a picture are not in the bar: they lie right below the picture, and the bar stays what it is.
//!
//! Another tool that wants the bar adds a `Guise`, its size and its picture in `views/guise.rs`, and what its keys do in
//! `App::guise_key`. How the bar turns into it and back is in `overlay/guise.rs`, and is the same for all.
use crate::app::App;
use crate::state::*;
use crate::views::topic;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guise {
    /// What of the screen is to be taken.
    Pick,
    /// The screenshot is touched up.
    Edit,
    /// What became of it, for a moment.
    Say,
    Dictate(crate::dictation::Face),
}
impl Guise {
    /// It does not take the place of the bar, but lies below the picture somebody draws on.
    pub fn is_below(self) -> bool {
        self == Guise::Edit
    }
}

impl State {
    pub fn guise_on(&self, monitor: isize) -> Option<Guise> {
        self.guise.filter(|g| g.0 == monitor).map(|g| g.1)
    }
    /// The bar itself is that now.
    pub fn turned(&self, monitor: isize) -> Option<Guise> {
        self.guise_on(monitor).filter(|g| !g.is_below())
    }
}

impl App {
    /// The bar of this screen turns into that; `None`: it is itself again. The keyboard stays with whoever has it.
    pub fn turn_into(&mut self, monitor: isize, g: Option<Guise>) {
        let to = g.map(|g| (monitor, g));
        if self.st.guise == to || g.is_none() && self.st.guise.is_none_or(|g| g.0 != monitor) {
            return;
        }
        self.hide_tip();
        let was = std::mem::replace(&mut self.st.guise, to);
        // Whatever takes the bar from a dictation: nobody listens where nobody can see it.
        if matches!(was, Some((_, Guise::Dictate(_)))) && !matches!(g, Some(Guise::Dictate(_))) {
            self.forget_dictation();
        }
        self.focus = None;
        self.dirty |= topic::VIEW;
        self.aside();
    }
}
