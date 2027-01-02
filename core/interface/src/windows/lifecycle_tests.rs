use super::*;
use crate::native_gui::{retired_callbacks, FlagOutcome};
use crate::tests::{publish, ENG, FRA, OBSERVE};
use crate::windows::{live::PopupOrigin, Windows};
use eu4_harmony_core_native::test_image::Image;
use eu4_harmony_core_render::drawing::panels::{test_publication_lock, world_executor, SessionId, Viewer};
use eu4_harmony_lua::{windows::Wanted, Popup};
use serde_json::json;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Default)]
struct OrderingCalls {
    held: usize,
    requested: Vec<BTreeSet<Identity>>,
    bound: Vec<Vec<(Identity, GuiWindow, u64)>>,
    phases: Vec<&'static str>,
}

struct OrderingGuard(Rc<RefCell<OrderingCalls>>);
impl Drop for OrderingGuard {
    fn drop(&mut self) {
        let mut ordering = self.0.borrow_mut();
        assert_eq!(ordering.held, 1);
        ordering.held -= 1;
        ordering.phases.push("release");
    }
}

#[derive(Default)]
struct Recording {
    next: usize,
    session: Option<&'static Memory>,
    countries: Vec<(usize, Tag)>,
    // Every object is owned by a root, a list, or another row window.
    owners: HashMap<usize, usize>,
    alive: HashSet<usize>,
    linked: HashSet<usize>,
    found: HashMap<(GuiWindow, String), usize>,
    positions: HashMap<GuiWindow, (i32, i32)>,
    applied: HashMap<usize, Shown>,
    calls: Vec<(&'static str, usize)>,
    fail: Option<usize>,
    deferred_flag: Option<&'static str>,
    fail_shield: Option<&'static str>,
    fail_named: Option<&'static str>,
    destroy_on_link: bool,
    available: bool,
    rows: HashSet<usize>,
    fail_row_apply: bool,
    ordering: Rc<RefCell<OrderingCalls>>,
}
impl Recording {
    fn new() -> Self {
        Self { available: true, ..Self::default() }
    }
    fn call(&mut self, what: &'static str, object: usize) -> Result<()> {
        self.calls.push((what, object));
        if self.fail_shield.is_some_and(|failure| failure == what || (failure == "unlink" && what == "link"))
            && self.found.get(&(GuiWindow::from_addr(1).unwrap(), gui::SHIELDS[0].to_string())) == Some(&object)
        {
            return Err(format!("injected {what}"));
        }
        if self.fail == Some(self.calls.len()) || self.fail_named == Some(what) {
            self.fail = None;
            self.fail_named = None;
            Err(format!("injected {what}"))
        } else {
            Ok(())
        }
    }
    fn allocate(&mut self, parent: usize) -> usize {
        self.next += 1;
        let object = self.next;
        self.owners.insert(object, parent);
        self.alive.insert(object);
        object
    }
    fn beneath(&self, mut object: usize, ancestor: usize) -> bool {
        loop {
            if object == ancestor {
                return true;
            }
            object = self.owners.get(&object).copied().unwrap_or(0);
            if object == 0 {
                return false;
            }
        }
    }
    fn destroy(&mut self, root: usize, include_root: bool) {
        let objects: Vec<_> = self.alive.iter().copied().filter(|&object| self.beneath(object, root) && (include_root || object != root)).collect();
        for object in objects {
            assert!(!self.linked.contains(&object), "destroyed a subscribed object {object}");
            self.alive.remove(&object);
            native_gui::button_destroyed(object);
        }
    }
    fn destroy_button(&mut self, button: usize) {
        assert!(self.alive.remove(&button));
        if self.linked.remove(&button) {
            assert!(native_gui::has_retired_callback(button));
        }
        native_gui::button_destroyed(button);
    }
    fn occurrences(&self, what: &str) -> usize {
        self.calls.iter().filter(|(name, _)| *name == what).count()
    }
}
impl ElementOps for Recording {
    fn listener(&mut self, object: usize, look: Look) -> Result<BoundElement> {
        self.call("listener", object)?;
        Ok(BoundElement::test_listening(object, look))
    }
    fn subscribed(&mut self, element: &BoundElement) -> bool {
        element.linked_for_test() && self.linked.contains(&element.object)
    }
    fn link(&mut self, element: &mut BoundElement) -> Result<()> {
        assert!(self.alive.contains(&element.object));
        // A native call can retain the callback and then fail.
        element.claim_for_test()?;
        assert!(self.linked.insert(element.object));
        if self.destroy_on_link {
            self.linked.remove(&element.object);
            self.destroy(element.object, true);
            return Err("destroyed during link".into());
        }
        self.call("link", element.object)
    }
    fn unlink(&mut self, element: &mut BoundElement) -> Result<()> {
        if !element.linked_for_test() {
            return Ok(());
        }
        self.call("unlink", element.object)?;
        assert!(self.alive.contains(&element.object), "unsubscribed after native destruction");
        element.set_linked_for_test(false);
        assert!(self.linked.remove(&element.object));
        Ok(())
    }
    fn apply(&mut self, element: &mut BoundElement, want: &Shown) -> Result<()> {
        assert!(self.alive.contains(&element.object));
        self.call("apply", element.object)?;
        if self.fail_row_apply && self.owners.get(&element.object).is_some_and(|parent| self.rows.contains(parent)) {
            self.fail_row_apply = false;
            return Err("injected row apply".into());
        }
        element.apply_country(want, |object, tag| {
            self.call("resolve flag", object)?;
            if self.deferred_flag == Some(tag) {
                return Ok(FlagOutcome::Deferred);
            }
            let country = match (self.session, tag) {
                (_, "") => return Ok(FlagOutcome::Applied),
                (Some(m), _) => match crate::resolve_shield_country(m, Some(tag)) {
                    Ok(ShieldResolution::Resolved(tag)) => tag,
                    Ok(ShieldResolution::Deferred) => return Ok(FlagOutcome::Deferred),
                    Ok(ShieldResolution::NoActor) => return Ok(FlagOutcome::Rejected(format!("no country {tag}"))),
                    Err(e) => return Ok(FlagOutcome::Rejected(e)),
                },
                (None, "FRA") => FRA,
                (None, "ENG") => ENG,
                _ => return Ok(FlagOutcome::Rejected(format!("no country {tag}"))),
            };
            self.country(object, country)?;
            Ok(FlagOutcome::Applied)
        })?;
        element.record_for_test(want);
        self.applied.insert(element.object, want.clone());
        Ok(())
    }
}

impl Native for Recording {
    type Reconciliation = OrderingGuard;
    fn begin_ordering(&mut self, wanted: &BTreeSet<Identity>) -> Self::Reconciliation {
        let mut ordering = self.ordering.borrow_mut();
        assert_eq!(ordering.held, 0);
        ordering.held += 1;
        ordering.requested.push(wanted.clone());
        ordering.phases.push("begin");
        OrderingGuard(self.ordering.clone())
    }
    fn bind_ordering(&mut self, seen: &[Owned]) -> Result<()> {
        {
            let mut ordering = self.ordering.borrow_mut();
            assert_eq!(ordering.held, 1);
            for owned in seen {
                assert!(self.alive.contains(&owned.root.addr()));
            }
            ordering.bound.push(seen.iter().map(|owned| (owned.identity.clone(), owned.root, owned.appearance)).collect());
            ordering.phases.push("bind");
        }
        self.call("bind order", 0)
    }
    fn flush_ordering(&mut self) -> Result<()> {
        {
            let mut ordering = self.ordering.borrow_mut();
            assert_eq!(ordering.held, 0);
            ordering.phases.push("flush");
        }
        self.call("flush order", 0)
    }
    fn available(&mut self) -> Result<bool> {
        self.call("available", 0)?;
        Ok(self.available)
    }
    fn screen(&mut self) -> Result<(i32, i32)> {
        self.call("screen", 0)?;
        Ok((1200, 900))
    }
    fn read(&mut self, path: &str, _: String) -> Result<()> {
        self.call(if path == live::WINDOWS_FILE { "definitions" } else { "popup definitions" }, 0)
    }
    fn create(&mut self, _: &str) -> Result<GuiWindow> {
        self.call("create", 0)?;
        Ok(GuiWindow::from_addr(self.allocate(0)).unwrap())
    }
    fn close_panels(&mut self) -> Result<()> {
        self.call("close panels", 0)
    }
    fn position(&mut self, root: GuiWindow, at: (i32, i32)) -> Result<()> {
        self.call("position", root.addr())?;
        self.positions.insert(root, at);
        Ok(())
    }
    fn placed(&mut self, root: GuiWindow) -> Result<(i32, i32)> {
        self.call("placed", root.addr())?;
        Ok(self.positions[&root])
    }
    fn find(&mut self, root: GuiWindow, _: Option<&Kind>, name: &str) -> Result<usize> {
        self.call("find", root.addr())?;
        if self.fail_shield == Some("find") && root.addr() == 1 && name == gui::SHIELDS[0] {
            return Err("injected find".into());
        }
        assert!(self.alive.contains(&root.addr()));
        let key = (root, name.to_string());
        if let Some(&object) = self.found.get(&key).filter(|object| self.alive.contains(object)) {
            return Ok(object);
        }
        let object = self.allocate(root.addr());
        self.found.insert(key, object);
        Ok(object)
    }
    fn keep_still(&mut self, root: GuiWindow) -> Result<()> {
        self.call("keep still", root.addr())
    }
    fn show(&mut self, root: GuiWindow, shown: bool) -> Result<()> {
        assert!(self.alive.contains(&root.addr()));
        self.call(if shown { "show" } else { "hide" }, root.addr())
    }
    fn kill(&mut self, root: GuiWindow) -> Kill {
        if let Err(e) = self.call("kill check", root.addr()) {
            return Kill::NotCalled(e);
        }
        let result = self.call("kill", root.addr());
        // A failed return does not prove that the root survived. Model the
        // native side effect happening before the fault and the sweep.
        self.destroy(root.addr(), true);
        Kill::Attempted(result)
    }
    fn clear_rows(&mut self, list: GuiListBox) -> Result<()> {
        self.call("clear rows", list.addr())?;
        self.destroy(list.addr(), false);
        Ok(())
    }
    fn row(&mut self, list: GuiListBox, _: &str) -> Result<GuiWindow> {
        self.call("row", list.addr())?;
        let row = self.allocate(list.addr());
        self.rows.insert(row);
        Ok(GuiWindow::from_addr(row).unwrap())
    }
    fn popup_text(&mut self, root: GuiWindow, _: &str) -> Result<()> {
        self.call("popup text", root.addr())
    }
    fn resolve_shield(&mut self, named: Option<&str>) -> Result<ShieldResolution> {
        self.call("resolve shield", 0)?;
        match self.session {
            Some(m) => crate::resolve_shield_country(m, named),
            None => Ok(ShieldResolution::Resolved(FRA)),
        }
    }
    fn country(&mut self, object: usize, tag: Tag) -> Result<()> {
        self.call("country", object)?;
        self.countries.push((object, tag));
        Ok(())
    }
}

fn wants() -> Wants {
    let dictionary = BTreeMap::from([
        ("PRESS".to_string(), "Press".to_string()),
        ("ROW".to_string(), "Row".to_string()),
        ("LABEL".to_string(), "Default $N$".to_string()),
        ("WHY".to_string(), "Reason".to_string()),
    ]);
    let windows = layout::read(
        &json!({ "tools": { "size": [400, 300], "panel": true, "items": [
            { "type": "button", "name": "press", "at": [5, 5], "size": [80, 20], "text": "PRESS" },
            { "type": "list", "name": "results", "at": [5, 40], "size": [300, 120], "row": { "size": [280, 40], "items": [
                { "type": "button", "name": "row_press", "size": [80, 20], "text": "ROW" },
                { "type": "text", "name": "label", "at": [90, 0], "size": [160, 20], "text": { "key": "LABEL", "values": { "N": 2 } }, "tooltip": "WHY" }
            ]}}
        ]}}),
        &|_| true,
    )
    .unwrap();
    let wanted =
        Wanted { open: true, rows: BTreeMap::from([("results".into(), vec![vec![("label".into(), Property::Text("First".into()))]])]), ..Wanted::default() };
    Wants {
        generation: 1,
        revision: 1,
        definitions: vec!["definition".into()],
        windows: vec![WantWindow {
            extension: 4,
            type_name: "tools_1".into(),
            layout: windows[0].clone(),
            words: std::sync::Arc::new(move |key| dictionary.get(key).cloned()),
            wanted,
        }],
        popups: vec![],
        appearances: BTreeMap::new(),
    }
}
fn want_popup(number: u32) -> WantPopup {
    WantPopup { number, popup: popup(), origin: PopupOrigin::capture() }
}

fn popup() -> Popup {
    Popup { header: None, title: "Title".into(), text: "Text".into(), buttons: vec!["Yes".into(), "No".into()], shields: [Some("FRA".into()), None] }
}

#[test]
fn repeated_frames_keep_objects_and_localized_rows_then_replace_them_before_destroying() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    wants.windows[0].wanted.rows.get_mut("results").unwrap().push(vec![]);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let root = live.built[0].root;
    let creates = native.occurrences("create");
    let clears = native.occurrences("clear rows");
    let row = live.built[0].elements.iter().find(|e| e.name == "label").unwrap();
    assert_eq!(native.applied[&row.element.object].text.as_deref(), Some(b"First".as_slice()));
    assert_eq!(native.applied[&row.element.object].tooltip.as_deref(), Some(b"Reason".as_slice()));
    let old_row = row.element.object;
    let default = live.built[0].elements.iter().find(|e| e.name == "label" && e.row.as_ref().is_some_and(|(_, number)| *number == 2)).unwrap();
    assert_eq!(native.applied[&default.element.object].text.as_deref(), Some(b"Default 2".as_slice()));
    assert_eq!(native.applied[&default.element.object].tooltip.as_deref(), Some(b"Reason".as_slice()));
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_eq!(native.occurrences("create"), creates);
    assert_eq!(native.occurrences("clear rows"), clears);
    wants.windows[0].wanted.rows.insert("results".into(), vec![vec![("label".into(), Property::Text("Second".into()))]]);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_eq!(live.built[0].root, root);
    assert!(!native.alive.contains(&old_row));
    assert!(live.built[0].elements.iter().all(|e| e.element.object != old_row));
    assert_eq!(native.occurrences("clear rows"), clears + 1);
    end_session(&mut native, &mut live).unwrap();
    assert!(native.alive.is_empty());
    assert!(native.linked.is_empty());
}

#[test]
fn window_row_and_popup_churn_releases_all_unlinked_callbacks() {
    let _guard = test_publication_lock();
    let (mut native, mut live) = (Recording::new(), Live::default());
    for number in 1..=12 {
        let mut wants = wants();
        wants.popups.push(want_popup(number));
        wants.appearances.insert(number, 1);
        reconcile(&mut native, &mut live, &wants).1.unwrap();
        assert_eq!(live.built.len(), 2);
        assert!(!native.linked.is_empty());
        wants.windows[0].wanted.rows.get_mut("results").unwrap().push(vec![]);
        reconcile(&mut native, &mut live, &wants).1.unwrap();
        assert!(retired_callbacks().is_empty());
        if number % 2 == 0 {
            end_session(&mut native, &mut live).unwrap();
        } else {
            wants.windows.clear();
            wants.popups.clear();
            reconcile(&mut native, &mut live, &wants).1.unwrap();
        }
        assert!(retired_callbacks().is_empty());
        assert!(live.popup_shields.is_empty());
        assert!(native.linked.is_empty());
        assert!(native.alive.is_empty());
    }
}

#[test]
fn only_buttons_that_may_still_reference_a_callback_keep_it_until_destruction() {
    let _guard = test_publication_lock();
    let mut native = Recording::new();
    let button = native.allocate(0);
    drop(native.listener(button, Look::Button).unwrap());
    assert!(retired_callbacks().is_empty());
    let mut first = native.listener(button, Look::Button).unwrap();
    native.fail_named = Some("link");
    native.link(&mut first).unwrap_err();
    drop(first);
    let other = native.allocate(0);
    let mut second = native.listener(other, Look::Button).unwrap();
    native.link(&mut second).unwrap();
    native.fail_named = Some("unlink");
    native.unlink(&mut second).unwrap_err();
    drop(second);
    assert_eq!(retired_callbacks().len(), 2);
    native.destroy_button(other);
    assert_eq!(retired_callbacks().len(), 1);
    assert_eq!(retired_callbacks()[0].0, button);
    native.destroy_button(button);
    assert!(retired_callbacks().is_empty());
}

#[test]
fn two_widgets_resolving_to_one_button_can_retire_only_one_callback() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    let layout = &mut wants.windows[0].layout;
    layout.close = false;
    let mut first = layout.widgets.remove(0);
    layout.widgets.clear();
    first.name = None;
    let mut second = first.clone();
    second.name = Some("0".into());
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let built = &mut live.built[0];
    let root = built.root;
    let error = bind(&mut native, built, root, &[first, second], None).unwrap_err();
    let button = native.found[&(root, "w_0".into())];
    assert_eq!(error, "button already holds a callback");
    assert_eq!(native.occurrences("link"), 1);
    let context = built.elements[0].element.context_for_test().unwrap();
    native.fail_named = Some("unlink");
    unbind(&mut native, &mut built.elements).unwrap_err();
    assert_eq!(native.occurrences("unlink"), 1);
    assert_eq!(retired_callbacks(), [(button, context)]);
    for _ in 0..3 {
        let mut retry = native.listener(button, Look::Button).unwrap();
        native.link(&mut retry).unwrap_err();
        native.unlink(&mut retry).unwrap();
    }
    assert_eq!(native.occurrences("link"), 1);
    assert_eq!(retired_callbacks(), [(button, context)]);
    native.destroy_button(button);
    assert!(retired_callbacks().is_empty());
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn destruction_during_reconciliation_reclaims_only_the_old_button_at_a_reused_address() {
    let _guard = test_publication_lock();
    let listener = || {
        let mut element = BoundElement::test_listening(42, Look::Button);
        element.set_linked_for_test(true);
        element
    };
    live::with_live(|_| {
        drop(listener());
        native_gui::button_destroyed(42);
        let replacement = listener();
        let context = replacement.context_for_test().unwrap();
        drop(replacement);
        assert_eq!(retired_callbacks(), [(42, context)]);
        native_gui::button_destroyed(42);
    });
    assert!(retired_callbacks().is_empty());
}

#[test]
fn destruction_inside_link_skips_unlink_and_leaves_no_retired_callback() {
    live::with_live(|_| {
        let mut native = Recording::new();
        let button = native.allocate(0);
        let mut element = native.listener(button, Look::Button).unwrap();
        native.destroy_on_link = true;
        assert_eq!(native.link(&mut element).unwrap_err(), "destroyed during link");
        native.unlink(&mut element).unwrap();
        assert_eq!(native.occurrences("unlink"), 0);
        drop(element);
        assert!(retired_callbacks().is_empty());
    });
}

#[test]
fn repeated_pop_up_failures_are_bounded_and_forgotten_at_session_end() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    wants.windows.clear();
    for number in 1..=2 * live::MAX_REPORTED as u32 {
        wants.popups = vec![want_popup(number)];
        wants.appearances.insert(number, number as u64);
        native.fail_named = Some("create");
        let (events, result) = reconcile(&mut native, &mut live, &wants);
        result.unwrap();
        assert_eq!(events.lost_popups, [number]);
    }
    assert_eq!(live.reported.len(), live::MAX_REPORTED);
    end_session(&mut native, &mut live).unwrap();
    assert!(live.reported.is_empty());
}

#[test]
fn every_fallible_window_build_step_preserves_ownership_and_can_be_cleaned() {
    let _guard = test_publication_lock();
    let wants = wants();
    let (mut baseline, mut live) = (Recording::new(), Live::default());
    reconcile(&mut baseline, &mut live, &wants).1.unwrap();
    let operations = baseline.calls.clone();
    end_session(&mut baseline, &mut live).unwrap();
    for (index, (operation, _)) in operations.iter().enumerate() {
        let (mut native, mut live) = (Recording::new(), Live::default());
        native.fail = Some(index + 1);
        let _ = reconcile(&mut native, &mut live, &wants);
        assert!(native.fail.is_none(), "{operation} was not reached");
        end_session(&mut native, &mut live).unwrap();
        assert!(native.alive.is_empty(), "objects after failed {operation}");
        assert!(native.linked.is_empty(), "subscriptions after failed {operation}");
    }
}

#[test]
fn a_failed_row_update_is_not_committed_and_the_earlier_contents_can_be_requested_again() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let original = wants.windows[0].wanted.rows.clone();
    wants.windows[0].wanted.rows.insert("results".into(), vec![vec![("label".into(), Property::Text("Changed".into()))]]);
    // Fail after the replacement row has been allocated and subscribed.
    let row_calls = native.occurrences("row");
    native.fail_row_apply = true;
    assert!(reconcile(&mut native, &mut live, &wants).1.is_err());
    assert!(!native.fail_row_apply);
    assert!(!live.built[0].rows.contains_key("results"));
    assert!(live.built[0].elements.iter().all(|e| e.row.is_none()));
    wants.windows[0].wanted.rows = original;
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(native.occurrences("row") > row_calls);
    let row = live.built[0].elements.iter().find(|e| e.name == "label").unwrap();
    assert_eq!(native.applied[&row.element.object].text.as_deref(), Some(b"First".as_slice()));
    end_session(&mut native, &mut live).unwrap();
    assert!(native.alive.is_empty());
}

#[test]
fn definition_failures_are_retried_and_a_new_generation_retires_old_roots() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    native.fail_named = Some("definitions");
    assert!(reconcile(&mut native, &mut live, &wants).1.is_err());
    assert_eq!(live.read, None);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let old = live.built[0].root;
    wants.generation = 2;
    wants.windows[0].type_name = "tools_2".into();
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(!native.alive.contains(&old.addr()));
    assert_ne!(live.built[0].root, old);
    assert_eq!(live.read, Some(2));
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn a_failed_build_waits_for_fresh_definitions_and_session_end_forgets_failure() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    native.fail_named = Some("create");
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.built.is_empty());
    let attempted = native.occurrences("create");
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_eq!(native.occurrences("create"), attempted);
    wants.generation += 1;
    wants.windows[0].type_name = "tools_2".into();
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_eq!(live.built.len(), 1);
    end_session(&mut native, &mut live).unwrap();
    assert!(live.failed.is_empty());
    assert!(live.popups_read.is_empty());
    assert_eq!(live.read, None);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_eq!(live.built.len(), 1);
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn native_destruction_is_distinct_from_ours_and_duplicate_notifications_are_harmless() {
    let _guard = test_publication_lock();
    let (mut native, mut live, wants) = (Recording::new(), Live::default(), wants());
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let root = live.built[0].root;
    native_killed(&mut native, &mut live, root).unwrap();
    assert!(live.built.is_empty());
    let calls = native.calls.len();
    native_killed(&mut native, &mut live, root).unwrap();
    assert_eq!(native.calls.len(), calls);
    assert_eq!(native.occurrences("kill"), 0, "the game's own Kill must not be called recursively");
    native.destroy(root.addr(), true);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_ne!(live.built[0].root, root);
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn a_request_before_install_accepts_only_the_first_uninterrupted_install() {
    let _guard = test_publication_lock();
    let bus = world_executor();
    let viewer = Viewer::Player(ENG);
    let image = Image::new();
    for reset in [false, true] {
        bus.reset_world(true);
        let mut state = Windows::default();
        let number = state.popup(4, popup(), true).unwrap();
        let mut native = Recording::new();
        native.session = Some(image.memory());
        let mut live = Live::default();
        let wants = state.snapshot(None, &|_| unreachable!());
        reconcile(&mut native, &mut live, &wants).1.unwrap();
        assert!(!live.is_steady(wants.applied()));
        if reset {
            bus.reset_world(true);
        }
        bus.install_world(true, SessionId::FIRST, viewer).unwrap();
        publish(1, viewer, &[FRA, ENG]);
        let wants = state.snapshot(live.read, &|_| unreachable!());
        reconcile(&mut native, &mut live, &wants).1.unwrap();
        assert!(live.is_steady(wants.applied()));
        assert_eq!(native.occurrences("create"), if reset { 2 } else { 1 });
        assert_eq!(native.occurrences("kill"), usize::from(reset));
        if reset {
            assert_eq!(live.built[0].shields, [Shield::Empty; 2]);
            assert!(native.countries.is_empty());
        } else {
            assert_eq!(live.displayed_shield(number, 0), Some(FRA));
            assert_eq!(live.displayed_shield(number, 1), Some(ENG));
        }
        end_session(&mut native, &mut live).unwrap();
    }
}

#[test]
fn rebuilding_a_native_popup_after_reset_keeps_the_request_origin() {
    let _guard = test_publication_lock();
    let bus = world_executor();
    let viewer = Viewer::Player(ENG);
    bus.install_world(true, SessionId::FIRST, viewer).unwrap();
    publish(1, viewer, &[FRA, ENG]);
    let mut state = Windows::default();
    let number = state.popup(4, popup(), true).unwrap();
    let image = Image::new();
    let mut native = Recording::new();
    native.session = Some(image.memory());
    let mut live = Live::default();
    reconcile(&mut native, &mut live, &state.snapshot(None, &|_| unreachable!())).1.unwrap();
    assert_eq!(live.displayed_shield(number, 1), Some(ENG));
    let root = live.built[0].root;
    native_killed(&mut native, &mut live, root).unwrap();
    native.destroy(root.addr(), true);
    bus.reset_world(true);
    bus.install_world(true, SessionId::FIRST, viewer).unwrap();
    publish(1, viewer, &[FRA, ENG]);
    let wants = state.snapshot(live.read, &|_| unreachable!());
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_ne!(live.built[0].root, root);
    assert_eq!(live.built[0].shields, [Shield::Empty; 2]);
    assert_eq!(live.displayed_shield(number, 1), None);
    assert_eq!(native.occurrences("resolve shield"), 2);
    assert_eq!(native.occurrences("country"), 2);
    assert!(live.is_steady(wants.applied()));
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn the_interface_reset_alone_revokes_shields_without_an_executor_world() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    wants.windows.clear();
    wants.popups.push(want_popup(1));
    wants.appearances.insert(1, 1);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_eq!(live.displayed_shield(1, 0), Some(FRA));
    crate::windows::world_reset();
    assert!(!live.is_steady(wants.applied()));
    assert_eq!(live.displayed_shield(1, 0), None);
    assert!(PopupOrigin::capture().is_current());
    end_session(&mut native, &mut live).unwrap();
}

fn wants_flags(country: &str, row_country: &str) -> Wants {
    let mut wants = wants();
    let layout = layout::read(
        &json!({ "flags": { "size": [400, 380], "items": [
            { "type": "flag", "name": "country", "country": country },
            { "type": "list", "name": "results", "at": [5, 96], "size": [300, 200], "row": { "size": [280, 96], "items": [
                { "type": "flag", "name": "flag", "country": "ENG" },
                { "type": "button", "name": "press", "at": [100, 0], "text": "PRESS" }
            ]}}
        ]}}),
        &|_| true,
    )
    .unwrap()
    .remove(0);
    let rows = vec![vec![("flag".into(), Property::Country(row_country.into()))], vec![]];
    wants.windows.insert(
        0,
        WantWindow {
            extension: 4,
            type_name: "flags_1".into(),
            layout,
            words: std::sync::Arc::new(|_| None),
            wanted: Wanted { open: true, rows: BTreeMap::from([("results".into(), rows)]), ..Wanted::default() },
        },
    );
    wants.popups.push(want_popup(1));
    wants.appearances.insert(1, 1);
    wants
}

#[test]
fn native_world_reset_kills_windows_and_popups_before_the_next_frame() {
    let _guard = test_publication_lock();
    let (mut native, mut live, wants) = (Recording::new(), Live::default(), wants_flags("ENG", "FRA"));
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));
    assert_eq!(live.built.len(), 3);
    assert_eq!(live.displayed_shield(1, 0), Some(FRA));

    native_world_reset(&mut native, &mut live).unwrap();
    assert_eq!(native.occurrences("kill"), 3);
    assert!(native.alive.is_empty() && native.linked.is_empty());
    assert!(live.built.is_empty() && live.popup_shields.is_empty());
    assert!(live.world_origin.is_none() && live.applied.is_none());
}

#[test]
fn same_session_reset_rebuilds_native_buttons_and_only_rebinds_extension_flags() {
    let _guard = test_publication_lock();
    let bus = world_executor();
    let viewer = Viewer::Player(ENG);
    bus.install_world(true, SessionId::FIRST, viewer).unwrap();
    publish(1, viewer, &[FRA, ENG]);
    let image = Image::new();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants_flags("FRA", "ENG"));
    native.session = Some(image.memory());
    wants.windows.truncate(1);
    wants.windows[0].wanted.rows.clear();
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));
    let window = live.built[0].root;
    let popup = live.built[1].root;
    let flag = native.found[&(window, "w_country".into())];
    let shields = gui::SHIELDS.map(|name| native.found[&(popup, name.into())]);
    assert_eq!(native.countries, [(flag, FRA), (shields[0], FRA), (shields[1], ENG)]);
    assert!(shields.iter().all(|id| native.linked.contains(id)));

    bus.reset_world(true);
    assert!(!live.is_steady(wants.applied()));
    bus.install_world(true, SessionId::FIRST, viewer).unwrap();
    let new_fra = Tag(0x0100_0003_0041_5246);
    publish(1, viewer, &[new_fra, ENG]);
    assert!(!live.is_steady(wants.applied()));
    native.countries.clear();
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));
    for root in [window, popup] {
        assert!(native.calls.contains(&("kill", root.addr())));
        assert!(!native.alive.contains(&root.addr()));
    }
    assert!(shields.iter().all(|id| !native.alive.contains(id) && !native.linked.contains(id)));
    let new_flag = native.found[&(live.built[0].root, "w_country".into())];
    assert_ne!(flag, new_flag);
    assert_eq!(native.countries, [(new_flag, new_fra)]);
    let rebuilt = &live.built[1];
    assert_ne!(rebuilt.root, popup);
    assert_eq!(rebuilt.shields, [Shield::Empty; 2]);
    assert!(gui::SHIELDS.iter().all(|name| !native.found.contains_key(&(rebuilt.root, name.to_string()))));
    end_session(&mut native, &mut live).unwrap();
    assert!(live.world_origin.is_none());
}

#[test]
fn a_failed_country_setter_does_not_block_later_windows_or_popups() {
    let _guard = test_publication_lock();
    let (mut native, mut live, wants) = (Recording::new(), Live::default(), wants_flags("ENG", "FRA"));
    native.fail_named = Some("country");
    assert_eq!(reconcile(&mut native, &mut live, &wants).1.unwrap_err(), "injected country");
    assert!(!live.is_steady(wants.applied()));
    let tools = live.built.iter().find(|b| b.key == Key::Window(4, "tools".into())).unwrap();
    assert_eq!(tools.rows["results"], wants.windows[1].wanted.rows["results"]);
    assert_eq!(live.displayed_shield(1, 0), Some(FRA));

    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));
    assert_eq!(native.occurrences("create"), 3);
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn a_failed_popup_definition_preserves_earlier_errors_and_allows_the_next_popup() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants_flags("ENG", "FRA"));
    wants.popups.push(want_popup(2));
    wants.appearances.insert(2, 2);
    native.fail_row_apply = true;
    native.fail_named = Some("popup definitions");
    assert_eq!(reconcile(&mut native, &mut live, &wants).1.unwrap_err(), "injected row apply; injected popup definitions");
    assert!(!live.popups_read.contains(&1));
    assert_eq!(live.displayed_shield(2, 0), Some(FRA));
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn unknown_window_and_row_flags_do_not_block_later_windows_or_popups() {
    let _guard = test_publication_lock();
    for wants in [wants_flags("ZZZ", "FRA"), wants_flags("ENG", "ZZZ")] {
        let (mut native, mut live) = (Recording::new(), Live::default());
        for _ in 0..3 {
            reconcile(&mut native, &mut live, &wants).1.unwrap();
            assert!(live.is_steady(wants.applied()));
            assert_eq!(live.built.len(), 3);
            assert_eq!(live.built.iter().filter(|built| built.rows.contains_key("results")).count(), 2);
            assert_eq!(live.displayed_shield(1, 0), Some(FRA));
            assert_eq!(native.occurrences("resolve flag"), 3);
            assert_eq!(native.occurrences("row"), 3);
            assert_eq!(native.occurrences("country"), 4);
        }
        end_session(&mut native, &mut live).unwrap();
    }
}

#[test]
fn flags_retry_in_place_without_blocking_rows_windows_or_popups() {
    let _guard = test_publication_lock();
    for deferred in ["ENG", "FRA"] {
        let (mut native, mut live, wants) = (Recording::new(), Live::default(), wants_flags("ENG", "FRA"));
        native.deferred_flag = Some(deferred);
        reconcile(&mut native, &mut live, &wants).1.unwrap();
        assert!(!live.is_steady(wants.applied()));
        assert_eq!(live.built.len(), 3);
        assert!(live.built[1].rows.contains_key("results"));
        assert_eq!(live.displayed_shield(1, 0), Some(FRA));
        let flags: Vec<_> = live.built[0].elements.iter().filter(|b| b.name == "country" || b.name == "flag").collect();
        let objects: Vec<_> = flags.iter().map(|b| b.element.object).collect();
        assert_eq!(flags.len(), 3);
        assert_eq!(flags[0].element.has_deferred_country(), deferred == "ENG");
        assert_eq!(flags[1].element.has_deferred_country(), deferred == "FRA");
        assert_eq!(flags[2].element.has_deferred_country(), deferred == "ENG");
        let linked = native.linked.clone();
        reconcile(&mut native, &mut live, &wants).1.unwrap();
        assert!(!live.is_steady(wants.applied()));
        native.deferred_flag = None;
        reconcile(&mut native, &mut live, &wants).1.unwrap();
        assert!(live.is_steady(wants.applied()));
        assert_eq!(native.linked, linked);
        assert!(retired_callbacks().is_empty());
        assert_eq!(native.occurrences("row"), 3);
        for (object, tag) in objects.into_iter().zip([ENG, FRA, ENG]) {
            assert_eq!(native.countries.iter().filter(|&&(id, country)| id == object && country == tag).count(), 1);
        }
        end_session(&mut native, &mut live).unwrap();
    }
}

#[test]
fn a_deferred_row_flag_retries_after_the_native_country_setter_fails() {
    let _guard = test_publication_lock();
    let viewer = Viewer::Player(ENG);
    world_executor().install_world(true, SessionId::FIRST, viewer).unwrap();
    let image = Image::new();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants_flags("ENG", "FRA"));
    native.session = Some(image.memory());
    wants.windows.truncate(1);
    wants.windows[0].layout.widgets.remove(0);
    wants.windows[0].wanted.rows.get_mut("results").unwrap().truncate(1);
    wants.popups.clear();
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let row_flag = live.built[0].elements.iter().find(|b| b.name == "flag").unwrap();
    assert!(row_flag.element.has_deferred_country());
    let object = row_flag.element.object;
    assert!(!live.is_steady(wants.applied()));

    publish(1, viewer, &[FRA, ENG]);
    native.fail_named = Some("country");
    assert_eq!(reconcile(&mut native, &mut live, &wants).1.unwrap_err(), "injected country");
    assert!(!live.is_steady(wants.applied()));
    assert!(live.built[0].elements.iter().any(|b| b.element.object == object && b.element.has_deferred_country()));
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_eq!(native.countries, [(object, FRA)]);
    assert_eq!(native.occurrences("row"), 1);
    assert!(live.is_steady(wants.applied()));
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn a_flag_can_defer_before_publication_and_revert_to_its_applied_country() {
    let _guard = test_publication_lock();
    let image = Image::new();
    let mut element = BoundElement::new(0, Look::Flag);
    let empty = Shown { country: Some(String::new()), ..Shown::default() };
    let flag = Shown { country: Some("FRA".into()), ..Shown::default() };
    element.apply(image.memory(), &empty).unwrap();
    element.apply(image.memory(), &flag).unwrap();
    assert!(element.has_deferred_country());
    element.apply(image.memory(), &flag).unwrap();
    assert!(element.has_deferred_country());
    element.apply(image.memory(), &empty).unwrap();
    assert!(!element.has_deferred_country());
}

fn deferred_popup(image: &Image, viewer: Viewer) -> (Recording, Live, Wants) {
    world_executor().install_world(true, SessionId::FIRST, viewer).unwrap();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    native.session = Some(image.memory());
    wants.windows.clear();
    wants.popups.push(want_popup(1));
    wants.appearances.insert(1, 1);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(!live.is_steady(wants.applied()));
    (native, live, wants)
}

#[test]
fn popup_shields_wait_for_the_first_publication_and_bind_once_on_the_original_window() {
    let _guard = test_publication_lock();
    let viewer = Viewer::Player(ENG);
    let image = Image::new();
    let (mut native, mut live, wants) = deferred_popup(&image, viewer);
    let root = live.built[0].root;
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(!live.is_steady(wants.applied()));
    assert!(native.countries.is_empty());
    assert!(live.reported.is_empty());

    publish(1, viewer, &[FRA, ENG]);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));
    assert_eq!(native.occurrences("create"), 1);
    let shields = gui::SHIELDS.map(|name| native.found[&(root, name.to_string())]);
    assert_eq!(native.countries, [(shields[0], FRA), (shields[1], ENG)]);
    assert!(shields.iter().all(|id| native.linked.contains(id)));
    reconcile_steady(&mut native, &mut live).1.unwrap();
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_eq!(native.occurrences("resolve shield"), 6);
    assert_eq!(native.occurrences("country"), 2);
    end_session(&mut native, &mut live).unwrap();
    assert!(native.linked.is_empty());
}

#[test]
fn clicking_the_default_shield_after_a_viewer_switch_opens_the_displayed_country() {
    let _guard = test_publication_lock();
    let watching = |tag| Viewer::Observe { session_sender: OBSERVE, country_in_view: Some(tag) };
    let image = Image::new();
    let (mut native, mut live, wants) = deferred_popup(&image, watching(FRA));
    publish(1, watching(FRA), &[FRA, ENG]);
    reconcile(&mut native, &mut live, &wants).1.unwrap();

    world_executor().switch_viewer(true, watching(ENG)).unwrap();
    publish(2, watching(ENG), &[FRA, ENG]);
    assert_eq!(crate::resolve_shield_country(image.memory(), None), Ok(ShieldResolution::Resolved(ENG)));
    let shield = live.built[0].elements.iter().find(|b| b.name == gui::SHIELDS[1]).unwrap();
    let click =
        crate::bound_element::Clicked { button: shield.element.object, context: shield.element.context_for_test().unwrap(), right: false, modifiers: 0 };
    let routed = live.classify_clicks(vec![click]);
    let mut windows = Windows::default();
    assert_eq!(windows.popup(4, popup(), true).unwrap(), 1);
    let clicks = windows.apply_clicks(routed);
    assert_eq!(clicks, [(1, 1)]);
    let (number, side) = clicks[0];
    assert_eq!(live.displayed_shield(number, side), Some(FRA));
    windows.wanted.close_popup(4, number);
    assert!(windows.apply_clicks(live.classify_clicks(vec![click])).is_empty());
    world_executor().reset_world(true);
    assert_eq!(live.displayed_shield(number, side), None);
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn a_rebuilt_popup_rebinds_the_country_displayed_before_a_viewer_switch() {
    let _guard = test_publication_lock();
    let watching = |tag| Viewer::Observe { session_sender: OBSERVE, country_in_view: Some(tag) };
    let image = Image::new();
    let (mut native, mut live, wants) = deferred_popup(&image, watching(FRA));
    publish(1, watching(FRA), &[FRA, ENG]);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let root = live.built[0].root;
    assert_eq!(live.displayed_shield(1, 1), Some(FRA));
    world_executor().switch_viewer(true, watching(ENG)).unwrap();
    publish(2, watching(ENG), &[FRA, ENG]);
    native_killed(&mut native, &mut live, root).unwrap();
    native.destroy(root.addr(), true);
    let resolutions = native.occurrences("resolve shield");
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let rebuilt = live.built[0].root;
    assert_ne!(rebuilt, root);
    let shield = native.found[&(rebuilt, gui::SHIELDS[1].into())];
    assert!(native.linked.contains(&shield));
    assert!(native.countries.contains(&(shield, FRA)));
    assert_eq!(live.displayed_shield(1, 1), Some(FRA));
    assert_eq!(native.occurrences("resolve shield"), resolutions);
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn same_session_world_reset_discards_both_deferred_shields() {
    let _guard = test_publication_lock();
    let viewer = Viewer::Player(ENG);
    let image = Image::new();
    let (mut native, mut live, wants) = deferred_popup(&image, viewer);
    let buttons = native.linked.clone();
    let bus = world_executor();
    bus.reset_world(true);
    bus.install_world(true, SessionId::FIRST, viewer).unwrap();
    publish(1, viewer, &[FRA, ENG]);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));
    assert_eq!(native.occurrences("resolve shield"), 2);
    assert!(native.countries.is_empty());
    assert_eq!(native.linked.len(), buttons.len());
    assert!(native.linked.is_disjoint(&buttons));
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn persistent_shield_failures_are_local_and_retire_at_most_one_callback() {
    let _guard = test_publication_lock();
    let viewer = Viewer::Player(ENG);
    let image = Image::new();
    for failure in ["find", "country", "listener", "link", "unlink"] {
        let (mut native, mut live, mut wants) = deferred_popup(&image, viewer);
        wants.popups.push(want_popup(2));
        wants.appearances.insert(2, 2);
        publish(1, viewer, &[FRA, ENG]);
        native.fail_shield = Some(failure);
        for _ in 0..10 {
            let (events, result) = reconcile(&mut native, &mut live, &wants);
            result.unwrap();
            assert!(events.lost_popups.is_empty());
            assert!(live.is_steady(wants.applied()));
            assert_eq!(live.built[0].shields, [Shield::Empty, Shield::Displayed(ENG)]);
            assert!(live.built[0].elements.iter().all(|b| b.name != gui::SHIELDS[0]));
            assert_eq!(live.built[1].shields, [Shield::Displayed(FRA), Shield::Displayed(ENG)]);
            assert!(live.reported.iter().any(|s| s.contains(&format!("injected {failure}"))));
            assert_eq!(native.occurrences("resolve shield"), 6);
            assert_eq!(retired_callbacks().len(), usize::from(failure == "unlink"));
        }
        for (index, side) in [(0, 1), (1, 0), (1, 1)] {
            let object = native.found[&(live.built[index].root, gui::SHIELDS[side].to_string())];
            assert!(native.linked.contains(&object));
        }
        if failure == "unlink" {
            // The game still holds the retired callback until destruction.
            let button = native.found[&(live.built[0].root, gui::SHIELDS[0].to_string())];
            assert!(native.linked.contains(&button));
            native.destroy_button(button);
            assert!(retired_callbacks().is_empty());
        }
        end_session(&mut native, &mut live).unwrap();
        assert!(retired_callbacks().is_empty());
    }
}

#[test]
fn deferred_shields_stop_retrying_after_a_missing_country_or_no_actor() {
    let _guard = test_publication_lock();
    let viewer = Viewer::Observe { session_sender: OBSERVE, country_in_view: None };
    world_executor().install_world(true, SessionId::FIRST, viewer).unwrap();
    let image = Image::new();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    native.session = Some(image.memory());
    wants.windows.clear();
    wants.popups.push(WantPopup { popup: Popup { shields: [Some("CAS".into()), None], ..popup() }, ..want_popup(1) });
    wants.appearances.insert(1, 1);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(!live.is_steady(wants.applied()));

    publish(1, viewer, &[FRA]);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));
    assert_eq!(live.reported.len(), 1);
    assert!(live.reported.contains("pop-up 1's shield CAS: no country CAS"));
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_eq!(native.occurrences("resolve shield"), 4);
    assert!(native.countries.is_empty());
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn popup_definitions_commit_only_after_reading_and_every_build_stage_rolls_back() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    wants.windows.clear();
    wants.popups.push(want_popup(1));
    wants.appearances.insert(1, 1);
    native.fail_named = Some("popup definitions");
    assert!(reconcile(&mut native, &mut live, &wants).1.is_err());
    assert!(!live.popups_read.contains(&1));
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.popups_read.contains(&1));
    assert_eq!(live.built.len(), 1);
    let calls = native.calls.clone();
    end_session(&mut native, &mut live).unwrap();
    let (mut baseline, mut baseline_live) = (Recording::new(), Live::default());
    reconcile(&mut baseline, &mut baseline_live, &wants).1.unwrap();
    let operations = baseline.calls.clone();
    end_session(&mut baseline, &mut baseline_live).unwrap();
    for (index, operation) in operations.iter().enumerate() {
        let (mut native, mut live) = (Recording::new(), Live::default());
        native.fail = Some(index + 1);
        let _ = reconcile(&mut native, &mut live, &wants);
        end_session(&mut native, &mut live).unwrap();
        assert!(native.alive.is_empty(), "objects after {operation:?}");
        assert!(native.linked.is_empty());
    }
    assert!(calls.iter().any(|(name, _)| *name == "popup text"));
}

#[test]
fn dragged_position_errors_keep_ownership_and_only_an_uncalled_kill_may_be_retried() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    wants.windows[0].layout.moveable = true;
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let root = live.built[0].root;
    native.positions.insert(root, (25, 35));
    let (events, result) = reconcile(&mut native, &mut live, &wants);
    result.unwrap();
    assert_eq!(events.dragged, [(4, "tools".into(), (25, 35))]);
    native.fail_named = Some("placed");
    assert!(reconcile(&mut native, &mut live, &wants).1.is_err());
    assert_eq!(live.built[0].root, root);
    native.fail_named = Some("kill check");
    assert!(end_session(&mut native, &mut live).is_err());
    assert_eq!(live.closing.len(), 1);
    assert!(native.alive.contains(&root.addr()));
    end_session(&mut native, &mut live).unwrap();
    assert!(live.closing.is_empty());
    assert!(native.alive.is_empty());
}

#[test]
fn an_entered_kill_is_never_retried_even_if_its_failure_already_freed_the_root() {
    let _guard = test_publication_lock();
    let (mut native, mut live, wants) = (Recording::new(), Live::default(), wants());
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let old_root = live.built[0].root;
    native.fail_named = Some("kill");
    remove(&mut native, &mut live, |_| true).unwrap();
    assert!(live.built.is_empty());
    assert!(live.closing.is_empty());
    assert!(!native.alive.contains(&old_root.addr()));
    assert!(live.reported.iter().any(|message| message.contains("ownership is uncertain")));
    let after_fault = native.calls.len();
    end_session(&mut native, &mut live).unwrap();
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert_ne!(live.built[0].root, old_root);
    assert!(native.calls[after_fault..].iter().all(|(_, object)| *object != old_root.addr()));
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn ordering_keeps_identity_and_appearance_through_technical_reconstruction() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    wants.windows[0].wanted.appearance = 17;
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let first = live.built[0].root;
    wants.generation += 1;
    wants.windows[0].type_name = "tools_2".into();
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    let second = live.built[0].root;
    assert_ne!(first, second);
    {
        let ordering = native.ordering.borrow();
        let identity = Identity::Window(4, "tools".into());
        assert_eq!(ordering.requested, vec![BTreeSet::from([identity.clone()]); 2]);
        assert_eq!(ordering.bound, vec![vec![(identity.clone(), first, 17)], vec![(identity, second, 17)]]);
        assert_eq!(ordering.phases, ["begin", "bind", "release", "flush", "begin", "bind", "release", "flush"]);
    }
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn ordering_binds_surviving_roots_and_releases_reconstruction_on_error() {
    let _guard = test_publication_lock();
    for failure in ["apply", "bind order", "flush order"] {
        let (mut native, mut live, wants) = (Recording::new(), Live::default(), wants());
        native.fail_named = Some(failure);
        assert!(reconcile(&mut native, &mut live, &wants).1.unwrap_err().contains(failure));
        assert_eq!(live.built.len(), 1);
        {
            let ordering = native.ordering.borrow();
            assert_eq!(ordering.bound[0][0].1, live.built[0].root);
            assert_eq!(ordering.held, 0);
            assert_eq!(ordering.phases, ["begin", "bind", "release", "flush"]);
        }
        end_session(&mut native, &mut live).unwrap();
    }
}

#[test]
fn closing_identity_is_removed_even_when_native_cleanup_must_be_retried() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    wants.windows[0].wanted.open = false;
    native.fail_named = Some("kill check");
    assert!(reconcile(&mut native, &mut live, &wants).1.is_err());
    assert_eq!(live.closing.len(), 1);
    {
        let ordering = native.ordering.borrow();
        assert!(ordering.requested.last().unwrap().is_empty());
        assert!(ordering.bound.last().unwrap().is_empty(), "closing roots must not be registered again");
        assert_eq!(ordering.held, 0);
    }
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.closing.is_empty());
    assert!(native.alive.is_empty());
}

#[test]
fn windows_and_popups_pass_their_shared_appearance_order_to_native_binding() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    wants.windows[0].wanted.appearance = 20;
    wants.popups.push(want_popup(7));
    wants.appearances.insert(7, 10);
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    {
        let ordering = native.ordering.borrow();
        let appearances: BTreeMap<_, _> = ordering.bound[0].iter().map(|(identity, _, appearance)| (identity.clone(), *appearance)).collect();
        assert_eq!(appearances, BTreeMap::from([(Identity::Window(4, "tools".into()), 20), (Identity::Popup(7), 10)]));
        assert_eq!(ordering.requested[0], appearances.keys().cloned().collect());
    }
    end_session(&mut native, &mut live).unwrap();
}

#[test]
fn opening_suppression_is_nested_and_is_restored_after_a_failure() {
    assert!(!live::OPENING.load(std::sync::atomic::Ordering::Relaxed));
    {
        let _opening = Opening::new();
        assert!(live::OPENING.load(std::sync::atomic::Ordering::Relaxed));
        {
            let _nested = Opening::new();
        }
        assert!(live::OPENING.load(std::sync::atomic::Ordering::Relaxed));
    }
    assert!(!live::OPENING.load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn steady_fast_path_tracks_drags_flushes_ordering_and_invalidates_on_kill_or_unavailable() {
    let _guard = test_publication_lock();
    let (mut native, mut live, mut wants) = (Recording::new(), Live::default(), wants());
    wants.windows[0].layout.moveable = true;

    // While the GUI manager is unavailable, reconciliation must not mark state steady.
    native.available = false;
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(!live.is_steady(wants.applied()));

    // Once available, clean reconciliation marks this (generation, revision) steady.
    native.available = true;
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));
    assert!(!live.is_steady(live::Applied { generation: wants.generation, revision: wants.revision + 1 }));

    // Steady-state frame detects player drag and flushes ordering without re-applying elements.
    let root = live.built[0].root;
    let applies_before = native.occurrences("apply");
    let flushes_before = native.occurrences("flush order");
    native.positions.insert(root, (321, 123));
    let (events, result) = reconcile_steady(&mut native, &mut live);
    result.unwrap();
    assert_eq!(events.dragged, vec![(4, "tools".into(), (321, 123))]);
    assert_eq!(native.occurrences("apply"), applies_before);
    assert_eq!(native.occurrences("flush order"), flushes_before + 1);
    assert!(live.is_steady(wants.applied()));

    // Killing an unrelated native root preserves steady state; killing a managed root invalidates it.
    native_killed(&mut native, &mut live, GuiWindow::from_addr(999_999).unwrap()).unwrap();
    assert!(live.is_steady(wants.applied()));
    native_killed(&mut native, &mut live, root).unwrap();
    assert!(!live.is_steady(wants.applied()));

    // Rebuilding restores steady state, and ending the session clears it again.
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));

    // Becoming unavailable after steady clears steady without probing placed().
    let placed_before = native.occurrences("placed");
    native.available = false;
    reconcile_steady(&mut native, &mut live).1.unwrap();
    assert!(!live.is_steady(wants.applied()));
    assert_eq!(native.occurrences("placed"), placed_before);

    // Steady-state errors clear steady while preserving drags observed before the error.
    native.available = true;
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));
    let root = live.built[0].root;
    native.positions.insert(root, (444, 555));
    native.fail_named = Some("flush order");
    let (events, result) = reconcile_steady(&mut native, &mut live);
    assert!(result.is_err());
    assert_eq!(events.dragged, vec![(4, "tools".into(), (444, 555))]);
    assert!(!live.is_steady(wants.applied()));

    // Non-empty closing list or lost pop-ups prevent marking state steady.
    reconcile(&mut native, &mut live, &wants).1.unwrap();
    assert!(live.is_steady(wants.applied()));
    let mut closing_wants = self::wants();
    closing_wants.windows[0].wanted.open = false;
    closing_wants.revision = 2;
    native.fail_named = Some("kill check");
    assert!(reconcile(&mut native, &mut live, &closing_wants).1.is_err());
    assert!(!live.closing.is_empty() && !live.is_steady(closing_wants.applied()));
    reconcile(&mut native, &mut live, &closing_wants).1.unwrap();
    assert!(live.is_steady(closing_wants.applied()));

    let mut popup_wants = self::wants();
    popup_wants.windows.clear();
    popup_wants.popups.push(want_popup(9));
    popup_wants.appearances.insert(9, 1);
    popup_wants.revision = 3;
    native.fail_named = Some("create");
    let (events, result) = reconcile(&mut native, &mut live, &popup_wants);
    result.unwrap();
    assert_eq!(events.lost_popups, vec![9]);
    assert!(!live.is_steady(popup_wants.applied()));

    end_session(&mut native, &mut live).unwrap();
    assert!(!live.is_steady(wants.applied()));
}
