//! What screen readers and other tools see: every screen is a small tree of groups with buttons,
//! switches, sliders and fields in them.
//!
//! The answers come from a copy of what is shown, made after every repaint, so a question never
//! has to wait for the program or look into it halfway through a change.
// The names of the constants come from Windows.
#![allow(non_upper_case_globals)]
use crate::app::App;
use crate::overlay::Slot;
use crate::state::{Act, Field, What};
use crate::surface::Place;
use crate::ui::{Role, Zone};
use crate::win::{self, Ev};
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::Rect;
use smooth_platform::util::{hwnd, id as handle};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

/// What somebody wants from a place.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Press,
    Focus,
    Value(f32),
    Text(String),
}

#[derive(Clone)]
struct Node {
    id: usize,
    /// The group it is in; 0 for groups.
    parent: usize,
    name: String,
    role: Option<Role>,
    /// In pixels of the window.
    r: Rect,
    value: f32,
    text: Option<String>,
    /// What it has unfolded.
    help: String,
    secret: bool,
    hidden: bool,
    enabled: bool,
}

#[derive(Default)]
struct Snap {
    /// For an ordinary window: what it is called.
    window: Option<String>,
    origin: (i32, i32),
    nodes: Vec<Node>,
    focus: usize,
}
impl Snap {
    fn node(&self, id: usize) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    fn kids(&self, id: usize) -> impl DoubleEndedIterator<Item = &Node> {
        self.nodes.iter().filter(move |n| n.parent == id)
    }
}

thread_local! {
    static SNAPS: RefCell<HashMap<isize, Rc<Snap>>> = RefCell::default();
    /// What was chosen in a list last time, so that a change is said once.
    static CHOSEN: RefCell<String> = RefCell::default();
}
fn snap(win: isize) -> Rc<Snap> {
    SNAPS.with_borrow(|s| s.get(&win).cloned().unwrap_or_default())
}

// Numbers for places: the surface, whether it is the scrolled part, and which one in it.
const GROUP: usize = 0x7ffff;
const OFFERS: usize = GROUP - 1;
/// Those of the finished downloads begin here.
const ARRIVALS: usize = 64;
fn surface_no(s: Slot) -> usize {
    match s {
        Slot::Menu => 1,
        Slot::Sheet => 2,
        Slot::Pop => 3,
        Slot::Centre => 6 + Island::ALL.len(),
        Slot::Table => 8 + Island::ALL.len(),
        Slot::Guise => 9 + Island::ALL.len(),
        Slot::Arrival(n) => ARRIVALS + n as usize,
        Slot::Bar(Island::Parcel) => 7 + Island::ALL.len(),
        Slot::Bar(i) => 4 + Island::ALL.iter().chain(&[Island::Start]).position(|x| *x == i).unwrap_or(Island::ALL.len() + 1),
    }
}
pub fn encode(s: Slot, p: Place) -> usize {
    let (body, n) = match p {
        Place::Chrome(n) => (0, n),
        Place::Body(n) => (1, n),
    };
    surface_no(s) << 20 | body << 19 | (n & 0x3ffff)
}
pub fn decode(id: usize) -> Option<(Slot, Place)> {
    let slot = match id >> 20 {
        1 => Slot::Menu,
        2 => Slot::Sheet,
        3 => Slot::Pop,
        n if n == 4 + Island::ALL.len() => Slot::Bar(Island::Start),
        n if n == 5 + Island::ALL.len() => Slot::Bar(Island::Tools),
        n if n == 6 + Island::ALL.len() => Slot::Centre,
        n if n == 7 + Island::ALL.len() => Slot::Bar(Island::Parcel),
        n if n == 8 + Island::ALL.len() => Slot::Table,
        n if n == 9 + Island::ALL.len() => Slot::Guise,
        n if (ARRIVALS..=ARRIVALS + smooth_core::arrivals::NUMBERS as usize).contains(&n) => Slot::Arrival((n - ARRIVALS) as u16),
        n => Slot::Bar(*Island::ALL.get(n.checked_sub(4)?)?),
    };
    let n = id & 0x3ffff;
    Some((slot, if id >> 19 & 1 == 1 { Place::Body(n) } else { Place::Chrome(n) }))
}

/// Copy what is shown now.
pub fn publish(a: &App) {
    let all = a.screens.all().map(|s| {
        let mut out = Snap { window: a.screens.is_own(s.input).then(|| a.st.app_name(crate::state::SETTINGS)), origin: (s.m.x, s.m.y), ..Default::default() };
        // The windows of Alt+Tab are there twice, and one of them is enough to hear about.
        let windows = if s.surface(Slot::Centre).is_some() { Slot::Centre } else { Slot::Sheet };
        let bar = s.bar.iter().map(|b| Slot::Bar(b.0)).chain(s.arrival_slots()).filter(|_| s.heard() && !s.is_turned());
        let slots = [Slot::Menu, Slot::Guise, windows, Slot::Pop, Slot::Table].into_iter().chain(bar);
        for slot in slots {
            let Some(f) = s.surface(slot).filter(|_| !matches!(slot, Slot::Bar(i) if !s.shows(i))) else { continue };
            let group = surface_no(slot) << 20 | GROUP;
            let px = |r: Rect| crate::surface::px(r, s.scale);
            let node = Node {
                id: group,
                parent: 0,
                name: crate::views::title(&a.st, &f.what),
                role: None,
                r: px(f.rect),
                value: 0.0,
                text: None,
                help: String::new(),
                secret: false,
                hidden: false,
                enabled: true,
            };
            out.nodes.push(node.clone());
            // The music has two parts that have nothing to do with each other.
            let offers = f.page.out.spots.iter().find(|s| s.zone == Zone::Offers).map(|s| px(s.r.offset(f.rect.x, f.rect.y)));
            if let (Some(r), Some(mine)) = (offers, out.nodes.last_mut()) {
                mine.name = tr("Now playing").into();
                mine.r.w = r.x - mine.r.x;
                out.nodes.push(Node { id: group & !GROUP | OFFERS, name: if a.st.lists { tr("Pinned playlists") } else { tr("Up next") }.into(), r, ..node.clone() });
            }
            for p in f.page.order() {
                let (Some(spot), Some(r)) = (f.page.spot(p), f.page.place(p)) else { continue };
                // What only catches clicks between buttons is nothing to talk about.
                if spot.label.is_empty() && matches!(spot.act, Act::None) {
                    continue;
                }
                let field = match spot.act {
                    Act::Field(x) => Some(x),
                    _ => None,
                };
                let id = encode(slot, p);
                if field.is_some() && field == a.st.field && a.screens.is_own(s.input) == a.in_window() {
                    out.focus = id;
                }
                let hidden = matches!(p, Place::Body(_)) && !f.page.in_view(r);
                out.nodes.push(Node {
                    id,
                    parent: if spot.zone == Zone::Offers { group & !GROUP | OFFERS } else { group },
                    name: if spot.detail.is_empty() { spot.label.clone() } else { format!("{}, {}", spot.label, spot.detail) },
                    role: Some(spot.role),
                    r: px(r.offset(f.rect.x, f.rect.y)),
                    value: spot.value,
                    text: field.map(|x| if x.secret() { String::new() } else { a.st.draft(x).to_string() }),
                    help: spot.help.clone(),
                    secret: field.is_some_and(Field::secret),
                    hidden,
                    enabled: !spot.off,
                });
            }
        }
        if let Some((_, slot, p)) = a.focus.filter(|f| f.0 == s.input) {
            out.focus = encode(slot, p);
        }
        (s.input, Rc::new(out))
    });
    let all: HashMap<_, _> = all.collect();
    let was = SNAPS.replace(all);
    turned(a, &was);
    // The keyboard stays in the field while the arrows move through a list: say what is chosen.
    let chosen = match a.panel() {
        Some(What::Start) => a.st.results.get(a.st.selected).map(|h| format!("{}, {}", h.title, h.kind)),
        Some(What::Clips) if a.st.emoji.on => a.st.emoji.cells.get(a.st.emoji.at).map(|c| c.name.clone()),
        Some(What::Clips) => a.st.clips.get(a.st.selected).and_then(|id| a.st.stash.get(*id)).map(crate::views::clips::title),
        Some(What::Switch) => a.st.switch.get(a.st.selected).map(|h| crate::views::switcher::spoken(&a.st, a.shown.panel.as_ref().map_or(0, |p| p.monitor), *h)),
        _ => None,
    };
    let chosen = chosen.unwrap_or_default();
    if CHOSEN.with_borrow(|c| *c != chosen) {
        announce(a, &chosen);
        CHOSEN.set(chosen);
    }
}
/// Something was unfolded or folded up: say which, and what came out of it.
fn turned(a: &App, was: &HashMap<isize, Rc<Snap>>) {
    let folds = |s: &Snap| -> Vec<Node> { s.nodes.iter().filter(|n| matches!(n.role, Some(Role::Fold(_)))).cloned().collect() };
    for (win, now) in SNAPS.with_borrow(|s| s.iter().map(|(w, s)| (*w, folds(s))).collect::<Vec<_>>()) {
        let old = was.get(&win).map(|s| folds(s)).unwrap_or_default();
        for n in now {
            // On another page the same place is another thing, and none of them is open there.
            let Some(Some(before)) = old.iter().find(|o| (o.id, &o.name) == (n.id, &n.name)).map(|o| o.role) else { continue };
            if n.role == Some(before) {
                continue;
            }
            let it: IRawElementProviderSimple = Item { win, id: n.id }.into();
            unsafe {
                let _ = UiaRaiseAutomationPropertyChangedEvent(&it, UIA_ExpandCollapseExpandCollapseStatePropertyId, &VARIANT::from(folded(before).0), &VARIANT::from(folded(n.role.unwrap()).0));
            }
            announce(a, &n.help);
        }
    }
}
fn folded(r: Role) -> ExpandCollapseState {
    if r == Role::Fold(true) {
        ExpandCollapseState_Expanded
    } else {
        ExpandCollapseState_Collapsed
    }
}
/// Say something that has no place of its own, such as a notification.
pub fn announce(a: &App, text: &str) {
    if text.is_empty() || !listening() {
        return;
    }
    let own = a.screens.own.as_ref().filter(|_| a.in_window());
    if let Some(s) = own.or_else(|| a.screens.iter().find(|s| s.m.id == a.st.monitor)) {
        let root: IRawElementProviderSimple = Root { win: s.input }.into();
        unsafe {
            let _ = UiaRaiseNotificationEvent(&root, NotificationKind_Other, NotificationProcessing_ImportantMostRecent, &BSTR::from(text), &BSTR::from("ButterSmooth"));
        }
    }
}
/// What a screen reader finds on this screen, group by group.
#[cfg(test)]
pub fn found(win: isize) -> Vec<(Slot, Vec<String>)> {
    let s = snap(win);
    let groups: Vec<_> = s.kids(0).collect();
    let slot = |g: &Node| decode(g.id).unwrap().0;
    groups.iter().map(|g| (slot(g), s.kids(g.id).map(|n| n.name.clone()).collect())).collect()
}
fn listening() -> bool {
    unsafe { UiaClientsAreListening().as_bool() }
}
/// Something has moved without being painted.
pub fn moved(a: &App) {
    if listening() {
        publish(a);
    }
}
/// The keyboard is somewhere else now.
pub fn focused(a: &App) {
    let Some((win, slot, p)) = a.focus else { return };
    if listening() {
        publish(a);
        let it: IRawElementProviderSimple = Item { win, id: encode(slot, p) }.into();
        unsafe {
            let _ = UiaRaiseAutomationEvent(&it, UIA_AutomationFocusChangedEventId);
        }
    }
}
/// The window is about to go.
pub fn forget(win: isize) {
    if SNAPS.with_borrow_mut(|s| s.remove(&win)).is_some() {
        unsafe {
            UiaReturnRawElementProvider(hwnd(win), WPARAM(0), LPARAM(0), None);
        }
    }
}

pub fn answer(h: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    let win = handle(h);
    if l.0 as i32 != UiaRootObjectId || !SNAPS.with_borrow(|s| s.contains_key(&win)) {
        return None;
    }
    let root: IRawElementProviderSimple = Root { win }.into();
    Some(unsafe { UiaReturnRawElementProvider(h, w, l, &root) })
}

fn missing() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}
/// "There is none" is not an error, but this is how it is said.
fn nothing<T>() -> Result<T> {
    Err(Error::empty())
}
fn on_screen(win: isize, r: Rect) -> UiaRect {
    let s = snap(win);
    // An ordinary window may have been moved since it was painted.
    let (x, y) = if s.window.is_some() {
        let w = win::client(win);
        (w.x, w.y)
    } else {
        (s.origin.0 as f32, s.origin.1 as f32)
    };
    UiaRect { left: (x + r.x) as f64, top: (y + r.y) as f64, width: r.w as f64, height: r.h as f64 }
}
fn ask(win: isize, id: usize, a: Ask) {
    win::push(Ev::Ask(win, id, a));
    // The question may have come in the middle of waiting; look at the list again.
    win::nudge(win);
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root {
    win: isize,
}
impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match p {
            UIA_NamePropertyId => VARIANT::from(snap(self.win).window.as_deref().unwrap_or(smooth_core::NAME)),
            UIA_ControlTypePropertyId => VARIANT::from(if snap(self.win).window.is_some() { UIA_WindowControlTypeId } else { UIA_PaneControlTypeId }.0),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(true),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(hwnd(self.win)) }
    }
}
impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let s = snap(self.win);
        let to = match d {
            NavigateDirection_FirstChild => s.kids(0).next(),
            NavigateDirection_LastChild => s.kids(0).next_back(),
            _ => None,
        };
        to.map(|n| Item { win: self.win, id: n.id }.into()).ok_or(Error::empty())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let mut w = RECT::default();
        unsafe { GetWindowRect(hwnd(self.win), &mut w)? };
        Ok(UiaRect { left: w.left as f64, top: w.top as f64, width: (w.right - w.left) as f64, height: (w.bottom - w.top) as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { win: self.win }.into())
    }
}
impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let zero = on_screen(self.win, Rect::default());
        let (x, y) = ((x - zero.left) as f32, (y - zero.top) as f32);
        let s = snap(self.win);
        // The groups come from the top layer down, and later places lie above earlier ones.
        let group = s.kids(0).find(|g| g.r.contains(x, y));
        let hit = group.map(|g| s.kids(g.id).rfind(|n| !n.hidden && n.r.contains(x, y)).unwrap_or(g));
        hit.map(|n| Item { win: self.win, id: n.id }.into()).ok_or(Error::empty())
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let s = snap(self.win);
        s.node(s.focus).map(|n| Item { win: self.win, id: n.id }.into()).ok_or(Error::empty())
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, IToggleProvider, ISelectionItemProvider, IRangeValueProvider, IValueProvider, IExpandCollapseProvider)]
struct Item {
    win: isize,
    id: usize,
}
impl Item {
    fn get<T>(&self, f: impl FnOnce(&Node) -> T) -> Result<T> {
        snap(self.win).node(self.id).map(f).ok_or_else(missing)
    }
    fn again(&self) -> Item {
        Item { win: self.win, id: self.id }
    }
    fn press(&self) -> Result<()> {
        self.get(|_| ())?;
        ask(self.win, self.id, Ask::Press);
        Ok(())
    }
}
impl IRawElementProviderSimple_Impl for Item_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        let role = self.get(|n| n.role)?;
        match (p, role) {
            (UIA_InvokePatternId, Some(Role::Button | Role::Radio(_) | Role::Link)) => IInvokeProvider::from(self.again()).cast(),
            (UIA_TogglePatternId, Some(Role::Toggle(_))) => IToggleProvider::from(self.again()).cast(),
            (UIA_SelectionItemPatternId, Some(Role::Radio(_))) => ISelectionItemProvider::from(self.again()).cast(),
            (UIA_RangeValuePatternId, Some(Role::Slider)) => IRangeValueProvider::from(self.again()).cast(),
            (UIA_ValuePatternId, Some(Role::Field)) => IValueProvider::from(self.again()).cast(),
            (UIA_ExpandCollapsePatternId, Some(Role::Fold(_))) => IExpandCollapseProvider::from(self.again()).cast(),
            _ => nothing(),
        }
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let focus = snap(self.win).focus == self.id;
        self.get(|n| match p {
            UIA_NamePropertyId => VARIANT::from(n.name.as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(
                match n.role {
                    None => UIA_GroupControlTypeId,
                    Some(Role::Button | Role::Fold(_)) => UIA_ButtonControlTypeId,
                    Some(Role::Toggle(_)) => UIA_CheckBoxControlTypeId,
                    Some(Role::Radio(_)) => UIA_RadioButtonControlTypeId,
                    Some(Role::Slider) => UIA_SliderControlTypeId,
                    Some(Role::Field) => UIA_EditControlTypeId,
                    Some(Role::Link) => UIA_HyperlinkControlTypeId,
                    Some(Role::Text) => UIA_TextControlTypeId,
                }
                .0,
            ),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(n.role.is_some_and(|r| r != Role::Text)),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(focus),
            UIA_IsEnabledPropertyId => VARIANT::from(n.enabled),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
            UIA_IsOffscreenPropertyId => VARIANT::from(n.hidden),
            UIA_IsPasswordPropertyId => VARIANT::from(n.secret),
            UIA_HelpTextPropertyId if !n.help.is_empty() => VARIANT::from(n.help.as_str()),
            UIA_AutomationIdPropertyId => VARIANT::from(format!("{:x}", n.id).as_str()),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}
impl IRawElementProviderFragment_Impl for Item_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let s = snap(self.win);
        let me = s.node(self.id).ok_or_else(missing)?;
        let near = |by: isize| {
            let all: Vec<&Node> = s.kids(me.parent).collect();
            let i = all.iter().position(|n| n.id == me.id)?;
            all.get(i.checked_add_signed(by)?).copied()
        };
        let to = match d {
            NavigateDirection_Parent if me.parent == 0 => return Ok(Root { win: self.win }.into()),
            NavigateDirection_Parent => s.node(me.parent),
            NavigateDirection_NextSibling => near(1),
            NavigateDirection_PreviousSibling => near(-1),
            NavigateDirection_FirstChild => s.kids(me.id).next(),
            NavigateDirection_LastChild => s.kids(me.id).next_back(),
            _ => None,
        };
        to.map(|n| Item { win: self.win, id: n.id }.into()).ok_or(Error::empty())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            for (i, v) in [UiaAppendRuntimeId as i32, self.id as i32].iter().enumerate() {
                SafeArrayPutElement(a, &(i as i32), v as *const i32 as _)?;
            }
            Ok(a)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        self.get(|n| on_screen(self.win, n.r))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        ask(self.win, self.id, Ask::Focus);
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { win: self.win }.into())
    }
}
impl IInvokeProvider_Impl for Item_Impl {
    fn Invoke(&self) -> Result<()> {
        self.press()
    }
}
impl IToggleProvider_Impl for Item_Impl {
    fn Toggle(&self) -> Result<()> {
        self.press()
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        self.get(|n| if n.role == Some(Role::Toggle(true)) { ToggleState_On } else { ToggleState_Off })
    }
}
impl IExpandCollapseProvider_Impl for Item_Impl {
    fn Expand(&self) -> Result<()> {
        if self.ExpandCollapseState()? == ExpandCollapseState_Expanded {
            return Ok(());
        }
        self.press()
    }
    fn Collapse(&self) -> Result<()> {
        if self.ExpandCollapseState()? == ExpandCollapseState_Collapsed {
            return Ok(());
        }
        self.press()
    }
    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        self.get(|n| n.role.map_or(ExpandCollapseState_LeafNode, folded))
    }
}
impl ISelectionItemProvider_Impl for Item_Impl {
    fn Select(&self) -> Result<()> {
        self.press()
    }
    fn AddToSelection(&self) -> Result<()> {
        self.press()
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Ok(())
    }
    fn IsSelected(&self) -> Result<BOOL> {
        self.get(|n| BOOL::from(n.role == Some(Role::Radio(true))))
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}
impl IRangeValueProvider_Impl for Item_Impl {
    fn SetValue(&self, v: f64) -> Result<()> {
        ask(self.win, self.id, Ask::Value((v / 100.0).clamp(0.0, 1.0) as f32));
        Ok(())
    }
    fn Value(&self) -> Result<f64> {
        self.get(|n| (n.value as f64 * 100.0).round())
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
    fn Maximum(&self) -> Result<f64> {
        Ok(100.0)
    }
    fn Minimum(&self) -> Result<f64> {
        Ok(0.0)
    }
    fn LargeChange(&self) -> Result<f64> {
        Ok(10.0)
    }
    fn SmallChange(&self) -> Result<f64> {
        Ok(5.0)
    }
}
impl IValueProvider_Impl for Item_Impl {
    fn SetValue(&self, v: &PCWSTR) -> Result<()> {
        ask(self.win, self.id, Ask::Text(unsafe { v.to_string()? }));
        Ok(())
    }
    fn Value(&self) -> Result<BSTR> {
        self.get(|n| BSTR::from(n.text.as_deref().unwrap_or_default()))
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_lead_back_to_places() {
        let slots = [Slot::Menu, Slot::Sheet, Slot::Pop, Slot::Centre, Slot::Arrival(1), Slot::Arrival(999)]
            .into_iter()
            .chain(Island::ALL.iter().chain(&[Island::Start, Island::Tools, Island::Parcel]).map(|i| Slot::Bar(*i)));
        for s in slots {
            for p in [Place::Chrome(0), Place::Chrome(7), Place::Body(0), Place::Body(900)] {
                assert_eq!(decode(encode(s, p)), Some((s, p)));
            }
        }
        assert_eq!(decode(0), None);
    }
}
