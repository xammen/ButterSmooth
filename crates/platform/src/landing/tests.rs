// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What is written where, against a desk that is made up.
use super::*;
use std::cell::{Cell, RefCell};

const TEXTS: Field = Field { text: true, fixed: false, password: false };
struct Made {
    front: Cell<bool>,
    comes_back: bool,
    /// How often it is asked until the last key is let go of.
    held: Cell<usize>,
    field: Field,
    /// Where the cursor is, one answer after the other. The last one stays.
    places: RefCell<Vec<Place>>,
    /// So long it takes until something answers.
    slow: u64,
    takes: usize,
    typed: RefCell<String>,
    /// What comes of giving it in one block, and what it got that way.
    gives: Given,
    given: RefCell<Vec<String>>,
    ready: Cell<usize>,
    /// The cross is clicked while a key is held.
    stop: Option<Arc<AtomicBool>>,
}
fn place(id: i32, name: &str) -> Place {
    Place { id: vec![42, id], name: Told::Is(name.into()), title: Told::Is("Chat".into()), page: Told::Nothing, shell: false }
}
fn made(places: Vec<Place>) -> Made {
    Made {
        front: Cell::new(true),
        comes_back: true,
        held: Cell::new(0),
        field: TEXTS,
        places: RefCell::new(places),
        slow: 0,
        takes: usize::MAX,
        typed: Default::default(),
        gives: Given::Nothing,
        given: Default::default(),
        ready: Cell::new(0),
        stop: None,
    }
}
impl Made {
    fn next(&self) -> Place {
        let mut p = self.places.borrow_mut();
        if p.len() > 1 {
            p.remove(0)
        } else {
            p[0].clone()
        }
    }
}
impl Desk for Made {
    fn come_back(&self) {
        if self.comes_back {
            self.front.set(true);
        }
    }
    fn stands(&self) -> bool {
        self.front.get()
    }
    fn rights(&self) -> bool {
        true
    }
    fn busy(&self) -> bool {
        if let Some(s) = &self.stop {
            s.store(true, SeqCst);
        }
        let n = self.held.get();
        self.held.set(n.saturating_sub(1));
        n > 0
    }
    fn look(&self) -> Option<(Field, Place)> {
        std::thread::sleep(Duration::from_millis(self.slow));
        Some((self.field, self.next()))
    }
    fn glance(&self) -> Option<Place> {
        Some(self.next())
    }
    fn prepare(&self, _: &str) {
        self.ready.set(self.ready.get() + 1);
    }
    fn give(&self, text: &str, _: &AtomicBool) -> Given {
        if self.gives != Given::Nothing {
            self.given.borrow_mut().push(text.into());
        }
        self.gives
    }
    fn write(&self, text: &str) -> usize {
        self.typed.borrow_mut().extend(text.chars().take(self.takes));
        text.chars().count().min(self.takes)
    }
}
fn go(d: &Made, was: Option<&Place>, here: bool) -> Option<Result<(), Left>> {
    deliver(d, was, "One.\nTwo.", here, &AtomicBool::new(false))
}
fn why(r: Option<Result<(), Left>>) -> Stays {
    r.unwrap().unwrap_err().why
}

#[test]
fn it_lands_in_the_field_it_was_meant_for() {
    let anna = place(1, "Message Anna");
    let d = made(vec![anna.clone()]);
    d.front.set(false);
    assert_eq!(go(&d, Some(&anna), false), Some(Ok(())));
    assert_eq!(*d.typed.borrow(), "One. Two.");
}
#[test]
fn another_field_gets_nothing_until_somebody_says_so() {
    let anna = place(1, "Message Anna");
    // The next conversation in the same field, one in another field, and a field nobody could recognise at the click.
    for (was, now) in [(Some(&anna), place(1, "Message Ben")), (Some(&anna), place(2, "Message Anna")), (None, anna.clone())] {
        let d = made(vec![now]);
        assert_eq!(go(&d, was, false), Some(Err(Left { why: Stays::Changed, rest: "One. Two.".into() })));
        assert_eq!(*d.typed.borrow(), "");
        assert_eq!(go(&d, was, true), Some(Ok(())));
        assert_eq!(*d.typed.borrow(), "One. Two.");
    }
}
#[test]
fn a_field_that_changes_at_the_last_moment_gets_nothing_either() {
    let (anna, ben) = (place(1, "Message Anna"), place(1, "Message Ben"));
    for here in [false, true] {
        let d = made(vec![anna.clone(), ben.clone()]);
        assert_eq!(why(go(&d, Some(&anna), here)), Stays::Changed);
        assert_eq!(*d.typed.borrow(), "");
    }
}
#[test]
fn who_says_here_means_the_window_they_see() {
    // Another one is in front: it is the first one that comes back, and there the question is asked again.
    let d = made(vec![place(2, "Message Ben")]);
    d.front.set(false);
    assert_eq!(why(go(&d, Some(&place(1, "Message Anna")), true)), Stays::Changed);
    // And a password stays one.
    let d = Made { field: Field { password: true, ..TEXTS }, ..made(vec![place(2, "")]) };
    assert_eq!(why(go(&d, None, true)), Stays::Password);
    let d = Made { comes_back: false, ..made(vec![place(1, "")]) };
    d.front.set(false);
    assert_eq!(why(go(&d, Some(&place(1, "")), false)), Stays::Elsewhere);
    assert_eq!(*d.typed.borrow(), "");
}
#[test]
fn who_calls_it_back_while_a_key_is_held_gets_nothing() {
    let anna = place(1, "Message Anna");
    let stop = Arc::new(AtomicBool::new(false));
    let d = Made { held: Cell::new(3), stop: Some(stop.clone()), ..made(vec![anna.clone()]) };
    assert_eq!(deliver(&d, Some(&anna), "One.", false, &stop), None);
    assert_eq!(*d.typed.borrow(), "");
    // Without that it waits for the key, but not for ever.
    let d = Made { held: Cell::new(3), ..made(vec![anna.clone()]) };
    assert_eq!(go(&d, Some(&anna), false), Some(Ok(())));
    let d = Made { held: Cell::new(1000), ..made(vec![anna.clone()]) };
    assert_eq!(why(go(&d, Some(&anna), false)), Stays::Keys);
    assert_eq!(*d.typed.borrow(), "");
}
#[test]
fn what_is_written_already_is_not_written_again() {
    let anna = place(1, "Message Anna");
    let mut d = made(vec![anna.clone()]);
    d.takes = 5;
    let Some(Err(left)) = go(&d, Some(&anna), false) else { panic!("it took all of it") };
    assert_eq!(left, Left { why: Stays::Halfway, rest: "Two.".into() });
    d.takes = usize::MAX;
    assert_eq!(deliver(&d, Some(&anna), &left.rest, false, &AtomicBool::new(false)), Some(Ok(())));
    assert_eq!(*d.typed.borrow(), "One. Two.");
    // Nothing at all: that is Windows saying no.
    let d = Made { takes: 0, ..made(vec![anna.clone()]) };
    assert_eq!(go(&d, Some(&anna), false), Some(Err(Left { why: Stays::Rights, rest: "One. Two.".into() })));
}
#[test]
fn a_space_between_what_was_written_and_the_rest_stays() {
    let anna = place(1, "Message Anna");
    let mut d = made(vec![anna.clone()]);
    d.takes = 4;
    let Some(Err(left)) = go(&d, Some(&anna), false) else { panic!("it took all of it") };
    d.takes = usize::MAX;
    assert_eq!(deliver(&d, Some(&anna), &left.rest, false, &AtomicBool::new(false)), Some(Ok(())));
    assert_eq!(*d.typed.borrow(), "One. Two.");
}
#[test]
fn only_an_answer_of_the_moment_of_the_click_counts() {
    let (anna, ben) = (place(1, "Message Anna"), place(1, "Message Ben"));
    let chat = Told::Is("Chat".into());
    let of = |d: Made, title: &Told<String>| first(&d, title, Instant::now());
    assert!(of(made(vec![anna.clone()]), &chat).is_some_and(|p| p.is(&anna)));
    // It answers after the time in which nobody can have gone anywhere: whose field it is by then, nobody knows.
    assert!(of(Made { slow: 200, ..made(vec![ben.clone()]) }, &chat).is_none());
    // The window was called something else at the click, or the field changes while it is being read.
    assert!(of(made(vec![ben.clone()]), &Told::Is("Anna".into())).is_none());
    assert!(of(made(vec![ben.clone()]), &Told::Unread).is_none());
    assert!(of(made(vec![anna.clone(), ben.clone()]), &chat).is_none());
    // Something else had the keyboard, or the window never comes back.
    assert!(of(Made { field: Field { text: false, ..TEXTS }, ..made(vec![anna.clone()]) }, &chat).is_none());
    let d = made(vec![anna.clone()]);
    d.front.set(false);
    assert!(of(d, &chat).is_none());
}
#[test]
fn what_cannot_be_read_is_asked_about_and_still_written_when_somebody_insists() {
    for unread in [Place { name: Told::Unread, ..place(1, "") }, Place { page: Told::Unread, ..place(1, "a") }] {
        let d = made(vec![unread.clone()]);
        assert_eq!(why(go(&d, Some(&unread), false)), Stays::Changed);
        assert_eq!(*d.typed.borrow(), "");
        assert_eq!(go(&d, None, true), Some(Ok(())));
    }
}
#[test]
fn it_comes_in_one_block_or_in_letters_and_never_both() {
    let (anna, ben) = (place(1, "Message Anna"), place(1, "Message Ben"));
    let d = Made { gives: Given::Whole, ..made(vec![anna.clone()]) };
    assert_eq!(go(&d, Some(&anna), false), Some(Ok(())));
    assert!(*d.given.borrow() == ["One. Two."] && d.typed.borrow().is_empty());
    let d = Made { gives: Given::CalledBack, ..made(vec![anna.clone()]) };
    assert_eq!(go(&d, Some(&anna), false), None);
    assert!(d.typed.borrow().is_empty());
    // Not taken. Until that is known the field may have changed, and then nothing is typed either.
    let d = made(vec![anna.clone(), anna.clone(), ben.clone()]);
    assert_eq!(why(go(&d, Some(&anna), false)), Stays::Changed);
    assert!(d.typed.borrow().is_empty());
    // Where nothing may be written, the clipboard is not even touched.
    let d = Made { gives: Given::Whole, ..made(vec![ben]) };
    assert_eq!(why(go(&d, Some(&anna), false)), Stays::Changed);
    assert!(d.given.borrow().is_empty() && d.ready.get() == 0);
}
#[test]
fn what_may_still_come_is_not_written_another_time() {
    let anna = place(1, "Message Anna");
    let d = Made { gives: Given::Open, ..made(vec![anna.clone()]) };
    assert_eq!(go(&d, Some(&anna), false), Some(Err(Left { why: Stays::Open, rest: "One. Two.".into() })));
    assert!(d.typed.borrow().is_empty());
}
/// A field that takes a text, that hangs when it is to take it, that is gone by then, or that hangs from the beginning.
#[test]
fn a_field_that_hangs_is_not_one_that_is_gone() {
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LRESULT};
    extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        const EM_REPLACESEL: u32 = 0xc2;
        let kind = unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) };
        match m {
            WM_GETTEXTLENGTH if kind == 3 => std::thread::sleep(Duration::from_millis(2500)),
            WM_GETTEXTLENGTH => {}
            0xd5 => {
                if kind == 2 {
                    unsafe { DestroyWindow(h).unwrap() };
                }
                return LRESULT(30_000);
            }
            EM_REPLACESEL if kind == 1 => std::thread::sleep(Duration::from_millis(2500)),
            EM_REPLACESEL => {}
            _ => return unsafe { DefWindowProcW(h, m, w, l) },
        }
        LRESULT(0)
    }
    unsafe { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("ButterSmoothField"), ..Default::default() }) };
    let try_out = |kind: isize| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let h = CreateWindowExW(Default::default(), w!("ButterSmoothField"), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap();
            SetWindowLongPtrW(h, GWLP_USERDATA, kind);
            tx.send(crate::util::id(h)).unwrap();
            let mut m = MSG::default();
            while IsWindow(Some(h)).as_bool() && GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        let h = rx.recv().unwrap();
        std::thread::spawn(move || replace(h, "butter"))
    };
    let all = [0, 1, 2, 3].map(try_out).map(|t| t.join().unwrap());
    assert_eq!(all, [Given::Whole, Given::Open, Given::Nothing, Given::Open]);
    assert_eq!(replace(0x7fff_fff0, "butter"), Given::Nothing);
}
#[test]
fn only_fields_of_windows_take_it_directly() {
    for c in ["Edit", "RICHEDIT50W", "WindowsForms10.EDIT.app.0.141b42a_r6_ad1", "WindowsForms10.RichEdit20W.app.0.141b42a_r6_ad1"] {
        assert!(is_plain(c), "{c}");
    }
    for c in ["RichEditD2DPT", "Chrome_RenderWidgetHostHWND", "Scintilla", "", "WindowsForms10.BUTTON.app", "_WwG", "TermControl"] {
        assert!(!is_plain(c), "{c}");
    }
}
