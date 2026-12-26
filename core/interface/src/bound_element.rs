//! A game element the framework has bound, in a vanilla window that hosts an
//! extension's elements (`crate::ui`) or in an extension window or pop-up
//! (`crate::windows`): how the framework makes it show what is wanted of it,
//! and how it hears the element's clicks.
//!
//! What it shows is set only where it differs from what was set before, each
//! of the element's methods checked first to be the one the framework knows
//! for its look, and a fault or a method it does not know is an error. Window
//! text boxes hide by showing no text, while independent floating numbers on
//! the panel button strip use text-box show and hide (`windows::entries`). The
//! tooltip is kept, and given to the game by [`crate::tooltips`] at its native
//! presentation seam. A clicked button is heard into a bounded queue of its
//! owner's ([`Hears`]), with the keys held down with the click, and taken up
//! at the next frame.
use super::native_gui::{self, FlagOutcome, Subscription};
use eu4_harmony_core_base::{called_by_game, Result};
use eu4_harmony_core_native::{
    game_text,
    layout::NativeObject,
    memory::Memory,
    objects::{gui::functions, GuiButton, GuiElement, GuiListBox, GuiTextBox},
};
use eu4_harmony_lua::Property;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// What kind of game element it is, which says which methods it is set
/// with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// A text box: its text, which is empty while it is hidden.
    Text,
    /// A button: shown, enabled, its frame, its tooltip.
    Button,
    /// A flag, a button of the game's: shown, its frame, its country.
    Flag,
    /// An icon or a progress bar: shown, its frame, a progress bar's value.
    Icon,
    /// An element the framework only hears or reads, such as a window's
    /// close button: nothing is set on it.
    Plain,
    /// A list's visual interface is separate from its row-container interface.
    List,
}

/// What is wanted of an element: each property, or none for what is left as
/// it is. Text is game text.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Shown {
    pub visible: Option<bool>,
    pub enabled: Option<bool>,
    pub text: Option<Vec<u8>>,
    pub tooltip: Option<Vec<u8>>,
    pub frame: Option<u32>,
    /// A progress bar's, from 0 to 1.
    pub value: Option<f64>,
    /// A flag's country, by its tag; empty for none.
    pub country: Option<String>,
}

impl Shown {
    /// What a game widget's properties, as an extension sets them, want.
    pub fn of(properties: &BTreeMap<&'static str, Property>) -> Self {
        let mut shown = Self::default();
        for property in properties.values() {
            match property {
                Property::Visible(on) => shown.visible = Some(*on),
                Property::Enabled(on) => shown.enabled = Some(*on),
                Property::Text(words) => shown.text = Some(game_text::from_str(&words.resolve(|_| None))),
                Property::Tooltip(words) => shown.tooltip = Some(game_text::from_str(&words.resolve(|_| None))),
                Property::Frame(frame) => shown.frame = Some(*frame),
                Property::Value(value) => shown.value = Some(*value),
                Property::Number(_) => {}
                Property::Country(tag) => shown.country = Some(tag.clone()),
            }
        }
        shown
    }

    /// The text a text box is to show, if any: none while it is hidden.
    pub fn text_box(&self) -> Option<Vec<u8>> {
        if self.visible == Some(false) {
            Some(Vec::new())
        } else {
            self.text.clone()
        }
    }
}

/// Whose queue a bound button's clicks are heard into: the elements spliced
/// into vanilla windows' (`crate::ui`), or the extension windows' and
/// pop-ups' (`crate::windows`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hears {
    Panels = 0,
    Windows = 1,
}

/// A click the game reported: the callback's context, the button, whether
/// it was a right click, and the keys held down with it
/// ([`native_gui::modifiers`]), read as it came, while they still are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clicked {
    pub context: usize,
    pub button: usize,
    pub right: bool,
    pub modifiers: u32,
}

/// The most clicks a queue keeps until they are taken up; more are lost.
const CLICKS: usize = 64;

/// The clicks heard since they were last taken up, by [`Hears`]. The game
/// calls back while the framework may hold its owner's lock further up the
/// thread, so a click is only put here.
static CLICKED: [Mutex<Vec<Clicked>>; 2] = [Mutex::new(Vec::new()), Mutex::new(Vec::new())];

fn heard<const Q: usize>(context: usize, button: usize, right: bool) {
    let mut clicked = CLICKED[Q].lock().unwrap_or_else(|e| e.into_inner());
    if clicked.len() < CLICKS {
        clicked.push(Clicked { context, button, right, modifiers: native_gui::modifiers() });
    }
}

#[called_by_game]
extern "system" fn left_click<const Q: usize>(context: usize, button: usize) {
    // The button takes the input whatever the listeners do, so the click
    // does not go on to the map.
    heard::<Q>(context, button, false)
}

#[called_by_game]
extern "system" fn right_click<const Q: usize>(context: usize, button: usize) {
    heard::<Q>(context, button, true)
}

pub fn has_clicks(hears: Hears) -> bool {
    !CLICKED[hears as usize].lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}

/// The clicks `hears` heard since they were last taken.
pub fn take_clicks(hears: Hears) -> Vec<Clicked> {
    std::mem::take(&mut *CLICKED[hears as usize].lock().unwrap_or_else(|e| e.into_inner()))
}

/// A listener on the button `object`'s clicks, which hears them into the
/// queue of `hears`; not yet subscribed.
fn listener(m: &Memory, object: usize, hears: Hears) -> Result<Subscription> {
    let button = GuiButton::from_addr(object).ok_or("unexpected click signal")?;
    let (left, right) = match hears {
        Hears::Panels => (left_click::<0> as *const () as usize, right_click::<0> as *const () as usize),
        Hears::Windows => (left_click::<1> as *const () as usize, right_click::<1> as *const () as usize),
    };
    Subscription::new(m, button.addr(), left, right)
}

/// A game element the framework has bound.
pub struct BoundElement {
    pub object: usize,
    look: Look,
    /// For a button: the listener on its clicks.
    subscription: Option<Subscription>,
    /// What was set on it, as [`Shown`] says it; a text box's text as it
    /// shows it.
    applied: Shown,
    deferred_country: bool,
    /// Its tooltip, game text; empty for none.
    tooltip: Vec<u8>,
}

fn purge_clicks(context: usize) {
    for queue in &CLICKED {
        queue.lock().unwrap_or_else(|e| e.into_inner()).retain(|click| click.context != context);
    }
}

impl Drop for BoundElement {
    fn drop(&mut self) {
        if let Some(subscription) = &self.subscription {
            purge_clicks(subscription.context());
        }
    }
}

impl BoundElement {
    /// The element `object`, of `look`, which nothing was set on yet.
    pub fn new(object: usize, look: Look) -> Self {
        Self { object, look, subscription: None, applied: Shown::default(), deferred_country: false, tooltip: Vec::new() }
    }

    /// [`BoundElement::new`], hearing its clicks into the queue of `hears`
    /// once [`BoundElement::link`]ed.
    pub fn listening(m: &Memory, object: usize, look: Look, hears: Hears) -> Result<Self> {
        let mut element = Self::new(object, look);
        element.subscription = Some(listener(m, object, hears)?);
        Ok(element)
    }

    #[cfg(test)]
    pub fn test_listening(object: usize, look: Look) -> Self {
        let mut element = Self::new(object, look);
        element.subscription = Some(Subscription::for_test(object));
        element
    }

    #[cfg(test)]
    pub fn set_linked_for_test(&mut self, linked: bool) {
        if let Some(sub) = &mut self.subscription {
            sub.set_linked_for_test(linked).unwrap();
        }
    }

    #[cfg(test)]
    pub(super) fn claim_for_test(&mut self) -> Result<()> {
        self.subscription.as_mut().expect("listening button").set_linked_for_test(true)
    }

    #[cfg(test)]
    pub(super) fn linked_for_test(&self) -> bool {
        self.subscription.as_ref().is_some_and(Subscription::linked)
    }

    #[cfg(test)]
    pub fn context_for_test(&self) -> Option<usize> {
        self.subscription.as_ref().map(Subscription::context)
    }

    /// Subscribes its listener, if it has one.
    pub fn link(&mut self, m: &Memory) -> Result<()> {
        self.subscription.as_mut().map_or(Ok(()), |s| s.link(m))
    }

    /// Unsubscribes its listener while the element is still alive.
    pub fn unlink(&mut self, m: &Memory) -> Result<()> {
        let Some(subscription) = &mut self.subscription else { return Ok(()) };
        let result = subscription.unlink(m);
        purge_clicks(subscription.context());
        result
    }

    /// Whether `clicked` is a click it heard.
    pub fn heard(&self, clicked: &Clicked) -> bool {
        self.applied.visible != Some(false)
            && self.applied.enabled != Some(false)
            && clicked.button == self.object
            && self.subscription.as_ref().is_some_and(|s| s.linked() && s.context() == clicked.context)
    }

    pub fn subscribed(&self, m: &Memory) -> Result<bool> {
        self.subscription.as_ref().map_or(Ok(false), |s| s.subscribed(m))
    }

    /// Whether it is shown now, as the game has it.
    pub fn visible(&self, m: &Memory) -> Result<bool> {
        self.native_element()?.visible(m)
    }

    pub fn wanted_visible(&self) -> bool {
        self.applied.visible != Some(false)
    }

    /// Its tooltip, if it has one.
    pub fn tooltip(&self) -> Option<&[u8]> {
        Some(self.tooltip.as_slice()).filter(|t| !t.is_empty() && self.applied.visible != Some(false))
    }

    #[cfg(test)]
    pub fn record_for_test(&mut self, want: &Shown) {
        if let Some(tooltip) = &want.tooltip {
            self.tooltip.clone_from(tooltip);
        }
        if let Some(visible) = want.visible {
            self.applied.visible = Some(visible);
        }
        if let Some(enabled) = want.enabled {
            self.applied.enabled = Some(enabled);
        }
        if let Some(frame) = want.frame {
            self.applied.frame = Some(frame);
        }
    }

    pub fn has_deferred_country(&self) -> bool {
        self.deferred_country
    }

    pub(super) fn apply_country(&mut self, want: &Shown, set: impl FnOnce(usize, &str) -> Result<FlagOutcome>) -> Result<()> {
        let Some(tag) = want.country.as_ref().filter(|_| self.look == Look::Flag && self.applied.country != want.country) else {
            self.deferred_country = false;
            return Ok(());
        };
        match set(self.object, tag)? {
            FlagOutcome::Applied => {}
            FlagOutcome::Rejected(message) => log!("windows: flag: {message}"),
            FlagOutcome::Deferred => {
                self.deferred_country = true;
                return Ok(());
            }
        }
        // A rejected request is final too. Report it once until the tag changes.
        self.deferred_country = false;
        self.applied.country = Some(tag.clone());
        Ok(())
    }

    /// Makes it show `want`: what differs from what was set before, and
    /// whether it is shown where the game shows it otherwise.
    pub fn apply(&mut self, m: &Memory, want: &Shown) -> Result<()> {
        if let Some(tooltip) = &want.tooltip {
            if self.tooltip != *tooltip {
                self.tooltip.clone_from(tooltip);
            }
        }
        if let Some(visible) = want.visible {
            self.applied.visible = Some(visible);
        }
        match self.look {
            Look::Plain => Ok(()),
            Look::List => {
                if let Some(visible) = want.visible {
                    if self.visible(m)? != visible {
                        let (slot, known) = if visible { (GuiElement::SHOW, GuiListBox::SHOW) } else { (GuiElement::HIDE, GuiListBox::HIDE) };
                        self.call(m, slot, &[known], &[])?;
                    }
                }
                Ok(())
            }
            Look::Text => {
                if let Some(text) = want.text_box() {
                    if self.applied.text.as_ref() != Some(&text) {
                        let text_box = GuiTextBox::from_addr(self.object).ok_or("null text box")?;
                        native_gui::write_text(m, text_box, &text)?;
                        self.applied.text = Some(text);
                    }
                }
                if let Some(visible) = want.visible {
                    self.applied.visible = Some(visible);
                }
                Ok(())
            }
            Look::Button | Look::Flag | Look::Icon => {
                self.apply_country(want, |object, tag| native_gui::set_country(m, object, tag))?;
                if let Some(on) = want.enabled.filter(|_| self.look == Look::Button) {
                    if self.applied.enabled != Some(on) {
                        self.call(m, GuiElement::ENABLE, &[native_gui::SET_ENABLED.rva()], &[on as usize])?;
                        self.applied.enabled = Some(on);
                    }
                }
                if let Some(frame) = want.frame {
                    if self.applied.frame != Some(frame) {
                        let known: &[usize] = if self.look == Look::Icon { &functions::ICON_FRAMES } else { &[functions::BUTTON_FRAME] };
                        self.call(m, GuiElement::FRAME, known, &[frame as usize])?;
                        self.applied.frame = Some(frame);
                    }
                }
                if let Some(value) = want.value.filter(|_| self.look == Look::Icon) {
                    if self.applied.value != Some(value) {
                        self.call(m, GuiElement::FRAME, &functions::ICON_FRAMES, &[(value.clamp(0.0, 1.0) * 100.0) as usize])?;
                        self.applied.value = Some(value);
                    }
                }
                if let Some(on) = want.visible {
                    if self.visible(m)? != on {
                        let known: &[usize] = match (on, self.look == Look::Icon) {
                            (true, false) => &[native_gui::SHOW],
                            (false, false) => &[native_gui::HIDE],
                            (true, true) => &functions::ICON_SHOWS,
                            (false, true) => &functions::ICON_HIDES,
                        };
                        self.call(m, if on { GuiElement::SHOW } else { GuiElement::HIDE }, known, &[])?;
                    }
                }
                Ok(())
            }
        }
    }

    fn native_element(&self) -> Result<GuiElement> {
        let addr = match self.look {
            Look::List => GuiListBox::from_addr(self.object).ok_or("null list box")?.element_addr(),
            _ => self.object,
        };
        GuiElement::from_addr(addr).ok_or_else(|| "null GUI element".into())
    }

    /// Calls its method in `slot` with `args`, when it is one of `known`.
    fn call(&self, m: &Memory, slot: usize, known: &[usize], args: &[usize]) -> Result<()> {
        let element = self.native_element()?;
        let at = element.vslot(m, slot)?;
        if !known.iter().any(|&k| m.at(k) == at) {
            return Err(format!("an element's method at {slot:#x} is not one the framework knows"));
        }
        let mut all = vec![element.addr()];
        all.extend_from_slice(args);
        m.call(at, &all).map(|_| ())
    }
}

/// Shared bound-element native operations used across host-window binding
/// (`ui`), extension windows/pop-ups (`windows::lifecycle`), and panel button
/// strip entries (`windows::entries`).
pub(super) trait ElementOps {
    fn listener(&mut self, object: usize, look: Look) -> Result<BoundElement>;
    fn subscribed(&mut self, element: &BoundElement) -> bool;
    fn link(&mut self, element: &mut BoundElement) -> Result<()>;
    fn unlink(&mut self, element: &mut BoundElement) -> Result<()>;
    fn apply(&mut self, element: &mut BoundElement, shown: &Shown) -> Result<()>;
}

/// Live [`ElementOps`] adapter over game memory for one click queue (`Hears`).
pub(super) struct LiveElements<'a>(pub &'a Memory, pub Hears);

impl ElementOps for LiveElements<'_> {
    fn listener(&mut self, object: usize, look: Look) -> Result<BoundElement> {
        BoundElement::listening(self.0, object, look, self.1)
    }

    fn subscribed(&mut self, element: &BoundElement) -> bool {
        element.subscribed(self.0).unwrap_or(false)
    }

    fn link(&mut self, element: &mut BoundElement) -> Result<()> {
        element.link(self.0)
    }

    fn unlink(&mut self, element: &mut BoundElement) -> Result<()> {
        element.unlink(self.0)
    }

    fn apply(&mut self, element: &mut BoundElement, shown: &Shown) -> Result<()> {
        element.apply(self.0, shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::game_string;
    use eu4_harmony_core_native::test_image::{Image, Object};
    use eu4_harmony_core_render::drawing::panels::test_publication_lock;
    use std::cell::RefCell;

    thread_local! {
        /// What the test's functions were called with: which, and the
        /// argument after the element.
        static CALLED: RefCell<Vec<(&'static str, usize)>> = const { RefCell::new(Vec::new()) };
    }

    fn called(what: &'static str, arg: usize) -> usize {
        CALLED.with(|c| c.borrow_mut().push((what, arg)));
        0
    }

    fn taken() -> Vec<(&'static str, usize)> {
        CALLED.with(|c| std::mem::take(&mut *c.borrow_mut()))
    }

    extern "C" fn show(_: usize) -> usize {
        called("show", 0)
    }
    extern "C" fn hide(_: usize) -> usize {
        called("hide", 0)
    }
    extern "C" fn enable(_: usize, on: usize) -> usize {
        called("enable", on)
    }
    extern "C" fn frame(_: usize, n: usize) -> usize {
        called("frame", n)
    }
    extern "C" fn text_set(_: usize, string: usize, _: usize) -> usize {
        // The text given, as its size: none is the empty string.
        called("text", unsafe { *((string + game_string::SIZE) as *const usize) })
    }
    extern "C" fn destroy(_: usize) -> usize {
        called("destroy", 0)
    }

    /// The game's image with the element methods the framework knows, and an
    /// element of `look`'s whose methods are those.
    struct Game {
        image: Image,
        vtable: Object,
        element: Object,
    }

    impl Game {
        fn new(look: Look) -> Self {
            let image = Image::new();
            let m = image.memory();
            let (shows, hides, frames): (usize, usize, usize) = match look {
                Look::Icon => (functions::ICON_SHOWS[0], functions::ICON_HIDES[0], functions::ICON_FRAMES[0]),
                _ => (native_gui::SHOW, native_gui::HIDE, functions::BUTTON_FRAME),
            };
            image
                .function(shows, show as *const ())
                .function(hides, hide as *const ())
                .function(native_gui::SET_ENABLED.rva(), enable as *const ())
                .function(frames, frame as *const ())
                .function(native_gui::TEXT_SET.rva(), text_set as *const ())
                .function(game_string::DESTROY_AT.rva(), destroy as *const ());
            let vtable = Object::new(0x300)
                .u64(GuiElement::SHOW, m.at(shows) as u64)
                .u64(GuiElement::HIDE, m.at(hides) as u64)
                .u64(GuiElement::ENABLE, m.at(native_gui::SET_ENABLED.rva()) as u64)
                .u64(GuiElement::FRAME, m.at(frames) as u64);
            let element = Object::new(0x200).u64(0, vtable.at() as u64).u8(GuiElement::VISIBLE, 1);
            taken();
            Self { image, vtable, element }
        }

        fn bound(&self, look: Look) -> BoundElement {
            BoundElement::new(self.element.at(), look)
        }
    }

    #[test]
    fn flags_reject_bad_tags_but_propagate_native_setter_failures() {
        use crate::tests::{publish, FRA};
        use eu4_harmony_core_render::drawing::panels::{world_executor, SessionId, Viewer};
        let _guard = test_publication_lock();
        let game = Game::new(Look::Flag);
        let m = game.image.memory();
        let mut flag = game.bound(Look::Flag);
        let want = |tag: &str| Shown { country: Some(tag.into()), ..Shown::default() };
        let viewer = Viewer::Player(FRA);
        world_executor().install_world(true, SessionId::FIRST, viewer).unwrap();
        flag.apply(m, &want("F!A")).unwrap();
        assert!(!flag.has_deferred_country());
        flag.apply(m, &want("CAS")).unwrap();
        assert!(flag.has_deferred_country());
        publish(1, viewer, &[FRA]);
        flag.apply(m, &want("CAS")).unwrap();
        assert!(!flag.has_deferred_country());
        assert_eq!(flag.applied.country.as_deref(), Some("CAS"));
        assert!(flag.apply(m, &want("FRA")).unwrap_err().contains("flag's method"));
        assert_eq!(flag.applied.country.as_deref(), Some("CAS"));
    }

    #[test]
    fn what_is_set_again_is_not_set_twice_and_shown_is_read_from_the_game() {
        let game = Game::new(Look::Button);
        let m = game.image.memory();
        let mut b = game.bound(Look::Button);
        let want = Shown { visible: Some(false), enabled: Some(false), frame: Some(2), ..Shown::default() };
        b.apply(m, &want).unwrap();
        assert_eq!(taken(), [("enable", 0), ("frame", 2), ("hide", 0)]);
        // The hide is the game's own here; what the game shows is what counts.
        game.element.set(GuiElement::VISIBLE, &[0]);
        b.apply(m, &want).unwrap();
        assert_eq!(taken(), [], "nothing differs");
        game.element.set(GuiElement::VISIBLE, &[1]);
        b.apply(m, &want).unwrap();
        assert_eq!(taken(), [("hide", 0)], "the game showed it again");
        b.apply(m, &Shown { enabled: Some(true), ..want }).unwrap();
        assert_eq!(taken(), [("enable", 1), ("hide", 0)]);
    }

    #[test]
    fn a_method_the_framework_does_not_know_is_not_called() {
        let game = Game::new(Look::Button);
        let m = game.image.memory();
        game.vtable.set(GuiElement::HIDE, &(m.at(native_gui::SHOW) as u64).to_le_bytes());
        let mut b = game.bound(Look::Button);
        assert!(b.apply(m, &Shown { visible: Some(false), ..Shown::default() }).unwrap_err().contains("not one the framework knows"));
        assert_eq!(taken(), []);
        // An icon is set with the icons' methods, not the buttons'.
        let game = Game::new(Look::Button);
        let mut icon = game.bound(Look::Icon);
        assert!(icon.apply(game.image.memory(), &Shown { frame: Some(3), ..Shown::default() }).is_err());
        let game = Game::new(Look::Icon);
        let mut icon = game.bound(Look::Icon);
        icon.apply(game.image.memory(), &Shown { frame: Some(3), value: Some(0.5), visible: Some(false), enabled: Some(false), ..Shown::default() }).unwrap();
        assert_eq!(taken(), [("frame", 3), ("frame", 50), ("hide", 0)], "an icon is not enabled");
    }

    #[test]
    fn a_hidden_text_box_shows_no_text_and_its_string_is_let_go() {
        let game = Game::new(Look::Text);
        let m = game.image.memory();
        let mut b = game.bound(Look::Text);
        b.apply(m, &Shown { visible: Some(true), ..Shown::default() }).unwrap();
        assert_eq!(taken(), [], "nothing asked, nothing written");
        b.apply(m, &Shown { visible: Some(false), text: Some(b"12".to_vec()), ..Shown::default() }).unwrap();
        assert_eq!(taken(), [("text", 0), ("destroy", 0)]);
        b.apply(m, &Shown { visible: Some(false), text: Some(b"34".to_vec()), ..Shown::default() }).unwrap();
        assert_eq!(taken(), [], "still hidden, still empty");
        b.apply(m, &Shown { tooltip: Some(b"Why".to_vec()), ..Shown::default() }).unwrap();
        assert_eq!(b.tooltip(), None, "hidden text must not supply a tooltip, even after a tooltip-only update");
        b.apply(m, &Shown { visible: Some(true), ..Shown::default() }).unwrap();
        assert_eq!(b.tooltip(), Some(&b"Why"[..]), "showing the text restores its retained tooltip");
        assert_eq!(taken(), [], "a visibility-only update retains the tooltip without another text write");
    }

    #[test]
    fn a_tooltip_is_kept_and_a_plain_element_is_left_as_it_is() {
        let game = Game::new(Look::Button);
        let m = game.image.memory();
        let mut b = game.bound(Look::Plain);
        b.apply(m, &Shown { visible: Some(false), tooltip: Some(b"Why".to_vec()), ..Shown::default() }).unwrap();
        assert_eq!(taken(), []);
        assert_eq!(b.tooltip(), None, "a hidden managed element does not supply its retained tooltip");
        b.apply(m, &Shown { visible: Some(true), ..Shown::default() }).unwrap();
        assert_eq!(b.tooltip(), Some(&b"Why"[..]));
        b.apply(m, &Shown { tooltip: Some(Vec::new()), ..Shown::default() }).unwrap();
        assert_eq!(b.tooltip(), None);
    }

    #[test]
    fn properties_are_what_is_shown() {
        let set = BTreeMap::from([
            ("visible", Property::Visible(true)),
            ("text", Property::Text("Done".into())),
            ("value", Property::Value(0.25)),
            ("country", Property::Country("FRA".into())),
        ]);
        let shown = Shown::of(&set);
        assert_eq!(shown, Shown { visible: Some(true), text: Some(b"Done".to_vec()), value: Some(0.25), country: Some("FRA".into()), ..Shown::default() });
        assert_eq!(Shown { visible: Some(false), ..shown }.text_box(), Some(Vec::new()));
    }

    #[test]
    fn world_reset_discards_queued_window_clicks() {
        let _guard = test_publication_lock();
        heard::<1>(usize::MAX, 42, false);
        crate::windows::world_reset();
        assert!(take_clicks(Hears::Windows).is_empty());
    }

    #[test]
    fn a_rebound_button_ignores_old_clicks_even_when_the_wrapper_address_is_reused() {
        let _guard = test_publication_lock();
        let button = 42;
        let mut old = BoundElement::test_listening(button, Look::Button);
        old.set_linked_for_test(true);
        let context = old.context_for_test().unwrap();
        assert_ne!(context, 0);
        heard::<1>(context, button, false);
        // A batch already taken for delivery cannot be purged.
        let stale = take_clicks(Hears::Windows).pop().unwrap();
        assert!(old.heard(&stale));
        heard::<1>(context, button, true);
        old.set_linked_for_test(false);
        old.unlink(Image::new().memory()).unwrap();
        assert!(take_clicks(Hears::Windows).is_empty());
        heard::<0>(context, button, false);
        let mut storage = old.subscription.as_mut().unwrap().wrapper_for_test().clone();
        drop(old);
        assert!(take_clicks(Hears::Panels).is_empty());

        // Place the new callback in the exact same allocation, independently
        // of the allocator's free list.
        let mut rebound = BoundElement::test_listening(button, Look::Button);
        let wrapper = rebound.subscription.as_mut().unwrap().wrapper_for_test();
        *std::sync::Arc::get_mut(&mut storage).unwrap() = **wrapper;
        *wrapper = storage;
        rebound.set_linked_for_test(true);
        let fresh = rebound.context_for_test().unwrap();
        assert!(fresh > context);
        assert!(!rebound.heard(&stale));
        assert!(rebound.heard(&Clicked { context: fresh, ..stale }));
        rebound.set_linked_for_test(false);
    }

    #[test]
    fn a_queue_keeps_so_many_clicks_until_they_are_taken() {
        let _guard = test_publication_lock();
        take_clicks(Hears::Windows);
        for n in 0..CLICKS + 3 {
            heard::<1>(usize::MAX, n, n % 2 == 0);
        }
        assert!(take_clicks(Hears::Panels).iter().all(|c| c.context != usize::MAX), "the other owner's queue");
        let clicks = take_clicks(Hears::Windows);
        assert_eq!(clicks.len(), CLICKS);
        assert_eq!((clicks[0].button, clicks[0].right, clicks[1].right), (0, true, false));
        assert!(take_clicks(Hears::Windows).is_empty());
    }
}
