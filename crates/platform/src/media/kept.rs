// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What a player last said about itself, as plain values.
//!
//! `Windows.Media.MediaControl.dll` keeps one object for how something is played and one for where it is, and replaces both without a
//! lock whenever the player says something. `GetPlaybackInfo` and `GetTimelineProperties` hand them out without a lock too. Whoever asks
//! at that moment gets an object that has just been freed, frees it a second time, and Windows ends the program with 0xC0000374.
//!
//! It replaces the one, tells about it and only then goes on to the next thing, one after the other for each player. So inside of its
//! own event nothing can be replaced, and that is where they are read. Nobody else may call these two.
use super::{Cmd, Mode, Repeat, Session};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;

/// How it is played, and which buttons there are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    pub playing: bool,
    pub can_toggle: bool,
    pub can_play: bool,
    pub can_pause: bool,
    pub can_prev: bool,
    pub can_next: bool,
    pub can_seek: bool,
    pub can_repeat: bool,
    pub can_shuffle: bool,
    pub repeat: Repeat,
    pub shuffled: bool,
    pub rate: Option<f64>,
}
impl Playback {
    fn read(s: &Session) -> Result<Self> {
        let i = s.GetPlaybackInfo()?;
        let c = i.Controls()?;
        Ok(Self {
            playing: i.PlaybackStatus()? == Status::Playing,
            can_toggle: c.IsPlayPauseToggleEnabled()?,
            can_play: c.IsPlayEnabled()?,
            can_pause: c.IsPauseEnabled()?,
            can_prev: c.IsPreviousEnabled()?,
            can_next: c.IsNextEnabled()?,
            can_seek: c.IsPlaybackPositionEnabled()?,
            can_repeat: c.IsRepeatEnabled().unwrap_or(false),
            can_shuffle: c.IsShuffleEnabled().unwrap_or(false),
            repeat: match i.AutoRepeatMode().and_then(|m| m.Value()) {
                Ok(Mode::List) => Repeat::All,
                Ok(Mode::Track) => Repeat::One,
                _ => Repeat::Off,
            },
            shuffled: i.IsShuffleActive().and_then(|m| m.Value()).unwrap_or(false),
            rate: i.PlaybackRate().and_then(|r| r.Value()).ok(),
        })
    }
}

/// Where it is, in the ticks of Windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub start: i64,
    pub end: i64,
    pub position: i64,
    /// When that was so.
    pub stamp: i64,
}
impl Line {
    fn read(s: &Session) -> Result<Self> {
        let t = s.GetTimelineProperties()?;
        Ok(Self { start: t.StartTime()?.Duration, end: t.EndTime()?.Duration, position: t.Position()?.Duration, stamp: t.LastUpdatedTime()?.UniversalTime })
    }
}

/// Listens to one player for as long as it is there.
pub struct Kept {
    session: Session,
    tokens: [i64; 2],
    playback: Arc<Mutex<Option<Playback>>>,
    line: Arc<Mutex<Option<Line>>>,
    watched: Arc<AtomicU32>,
}
impl Kept {
    /// Whoever hears `Players` or `Changed` finds the new values here already.
    pub fn new(session: &Session, tx: &Sender<Cmd>) -> Result<Kept> {
        let mut k = Kept { session: session.clone(), tokens: [0; 2], playback: Arc::default(), line: Arc::default(), watched: Arc::default() };
        let changed = || {
            let (tx, watched) = (tx.clone(), k.watched.clone());
            move || {
                if watched.load(Relaxed) > 0 {
                    let _ = tx.send(Cmd::Changed);
                }
            }
        };
        let (to, all, one) = (k.playback.clone(), tx.clone(), changed());
        k.tokens[0] = session.PlaybackInfoChanged(&TypedEventHandler::new(move |s: Ref<Session>, _| {
            hear(&to, s.as_ref(), Playback::read);
            let _ = all.send(Cmd::Players);
            one();
            Ok(())
        }))?;
        let (to, one) = (k.line.clone(), changed());
        k.tokens[1] = session.TimelinePropertiesChanged(&TypedEventHandler::new(move |s: Ref<Session>, _| {
            hear(&to, s.as_ref(), Line::read);
            one();
            Ok(())
        }))?;
        // One that was there before us may say nothing for a long time, so it has to be asked, once, and at a moment that is not its own.
        first(&k.playback, || Playback::read(session));
        first(&k.line, || Line::read(session));
        Ok(k)
    }
    /// An error if it has never said anything.
    pub fn playback(&self) -> Result<Playback> {
        self.playback.lock().unwrap().ok_or_else(Error::empty)
    }
    /// Only of the one that is shown every change is told, with `Changed`.
    pub fn watch(&self, on: bool) {
        if on {
            self.watched.fetch_add(1, Relaxed);
        } else {
            self.watched.fetch_sub(1, Relaxed);
        }
    }
    pub fn line(&self) -> Result<Line> {
        self.line.lock().unwrap().ok_or_else(Error::empty)
    }
}
impl Drop for Kept {
    fn drop(&mut self) {
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[0]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[1]);
    }
}
fn hear<T>(to: &Mutex<Option<T>>, s: Option<&Session>, read: fn(&Session) -> Result<T>) {
    let new = s.and_then(|s| read(s).ok());
    *to.lock().unwrap() = new;
}
/// Whatever the player has said itself in the meantime is newer, and then it is not even asked.
fn first<T>(to: &Mutex<Option<T>>, read: impl FnOnce() -> Result<T>) {
    if to.lock().unwrap().is_some() {
        return;
    }
    let new = read().ok();
    let mut to = to.lock().unwrap();
    if to.is_none() {
        *to = new;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_a_player_says_itself_is_newer_than_the_first_answer() {
        let to = Mutex::new(None);
        first(&to, || {
            *to.lock().unwrap() = Some(2);
            Ok(1)
        });
        assert_eq!(*to.lock().unwrap(), Some(2));
        first(&to, || panic!("it has said something already"));
        let none = Mutex::new(None::<u8>);
        first(&none, || Err(Error::empty()));
        assert!(none.lock().unwrap().is_none());
        first(&none, || Ok(3));
        assert_eq!(*none.lock().unwrap(), Some(3));
    }
    /// Each of the two is called in one place, which only this file reaches.
    #[test]
    fn nobody_else_asks_windows() {
        let (get, line) = (concat!(".GetPlayback", "Info("), concat!(".GetTimeline", "Properties("));
        let mut all = vec![];
        let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()];
        while let Some(d) = folders.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    folders.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&p).unwrap();
                    all.extend([get, line].iter().flat_map(|w| text.matches(w).map(|_| p.file_name().unwrap().to_owned())));
                }
            }
        }
        assert_eq!(all, ["kept.rs", "kept.rs"], "they may only be read inside of their own events");
    }
}
