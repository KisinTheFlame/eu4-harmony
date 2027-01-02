//! The country and the catalog belong to simulation. The editors and the
//! original (pre-preview) flag belong to one particular open dialog.
use super::*;
use crate::{
    gui_queue,
    publication::{DemandUnavailable, GameText, OrderedCommand, ProvinceId},
};
use eu4_harmony_core_domain::{
    dialogs::customize::{self, Catalog, Change, Flag},
    Tag,
};
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::classes, GuiButton, GuiEditBox},
};
use panels::{actions::ApplyOutcome, map_prompts};
use std::{
    ffi::CStr,
    time::{SystemTime, UNIX_EPOCH},
};

struct Selector {
    left: &'static CStr,
    right: &'static CStr,
    counter: &'static CStr,
}

const SELECTORS: [Selector; 6] = [
    Selector { left: c"color_left", right: c"color_right", counter: c"map_color_numbers" },
    Selector { left: c"symbol_left", right: c"symbol_right", counter: c"emblem_numbers" },
    Selector { left: c"background_left", right: c"background_right", counter: c"template_numbers" },
    Selector { left: c"flag_color_0_left", right: c"flag_color_0_right", counter: c"color1_number" },
    Selector { left: c"flag_color_1_left", right: c"flag_color_1_right", counter: c"color2_number" },
    Selector { left: c"flag_color_2_left", right: c"flag_color_2_right", counter: c"color3_number" },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Step { index: usize, right: bool },
    Random,
    Capital(ProvinceId),
    Accept(Flag),
    Cancel,
}

#[derive(Clone, Copy)]
struct Request {
    root: PublicationRoot,
    target: Tag,
    is_new: bool,
}

impl Request {
    fn demand(self, flag: Option<Flag>) -> Result<()> {
        let key = customize::Query { target: self.target, is_new: self.is_new, flag };
        DEMANDS
            .request(self.target, self.root, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(Query::Customize(key))))
            .map_err(|e| format!("country customization demand: {e:?}"))?;
        Ok(())
    }

    fn submit(self, flag: Flag, names: Option<Names>) -> Result<()> {
        let preview_only = names.is_none();
        let Names { name, adjective } = names.unwrap_or_default();
        let change = Change { target: self.target, is_new: self.is_new, name, adjective, flag, preview_only };
        let command = DomainCommand::Dialogs(Command::Customize(Box::new(change)));
        map_prompts::submit(self.root, [OrderedCommand::Domain { actor: self.root.viewer.acting_country(), command }])
            .map_err(|e| format!("country customization refused: {e:?}"))?;
        Ok(())
    }
}

#[derive(Default)]
struct Names {
    name: GameText,
    adjective: GameText,
}

impl Names {
    fn valid(&self) -> bool {
        customize::trimmed(&self.name).is_some() && customize::trimmed(&self.adjective).is_some()
    }
}

fn editor(w: &WidgetPass, root: usize, key: &CStr) -> Result<GuiEditBox> {
    let at = w.call(root, GuiWindow::FIND_EDIT_BOX, &[root, key.as_ptr() as usize])?;
    GuiEditBox::from_addr(at).filter(|_| w.m.ptr(at) == Ok(w.m.at(classes::EDIT_BOX))).ok_or_else(|| "missing country editor".into())
}

fn names(w: &WidgetPass, root: usize) -> Result<Names> {
    let read = |key: &CStr| -> Result<GameText> {
        let text = editor(w, root, key)?.editor().text().read(w.m)?;
        GameText::from_vec(text).map_err(|_| "country name exceeds capacity".into())
    };
    Ok(Names { name: read(c"state_name")?, adjective: read(c"state_adjective")? })
}

struct Form {
    dialog: GuiDialog,
    window: GuiWindow,
    shield_name: GameText,
    original: Flag,
    current: Flag,
    unique: bool,
    capital: Option<ProvinceId>,
    catalog: Catalog,
    canvas: HostReconciler<Action>,
}

struct Page {
    request: Request,
    form: Option<Form>,
}

thread_local! {
    static PAGES: RefCell<BTreeMap<Tag, Page>> = const { RefCell::new(BTreeMap::new()) };
}
static DEMANDS: PageDemands<Tag> = PageDemands::new();

pub(super) fn reset() {
    for page in PAGES.take().into_values() {
        page.discard();
    }
    DEMANDS.reset();
}

pub(super) fn is_managed_dialog(dialog: GuiDialog) -> bool {
    PAGES.with_borrow(|pages| pages.values().any(|page| page.form.as_ref().is_some_and(|form| form.dialog == dialog)))
}

#[cfg(test)]
pub(super) fn store_test_dialog(dialog: GuiDialog) {
    let actor = Tag(0x0100_0001_0041_5246);
    let target = Tag(0x0102_0002_0030_304b);
    let root = panels::panel_bus().install_world(true, crate::publication::SessionId::FIRST, crate::publication::Viewer::Player(actor)).unwrap().root();
    Page {
        request: Request { root, target, is_new: true },
        form: Some(Form {
            dialog,
            window: GuiWindow::from_addr(dialog.addr()).unwrap(),
            shield_name: GameText::empty(),
            original: Flag::default(),
            current: Flag::default(),
            unique: true,
            capital: None,
            catalog: Catalog::default(),
            canvas: HostReconciler::default(),
        }),
    }
    .store();
}

pub fn open(target: Tag, is_new: bool) -> Result<()> {
    let Some(root) = panels::ordered_root().filter(|r| active() && r.viewer.acting_country().is_some() && target.normal()) else { return Ok(()) };
    if PAGES.with_borrow(|pages| pages.get(&target).is_some_and(|p| p.request.root.same_context(&root))) {
        return Ok(());
    }
    let request = Request { root, target, is_new };
    request.demand(None)?;
    Page { request, form: None }.store();
    invalidate();
    Ok(())
}

impl Form {
    fn attached(&self, m: &Memory, dialogs: &[GuiDialog]) -> Result<bool> {
        Ok(dialogs.contains(&self.dialog) && !self.dialog.done(m)? && self.dialog.window(m)? == Some(self.window) && !self.window.dead(m)?)
    }

    fn create(w: &WidgetPass, idler: usize, request: Request, data: &customize::Snapshot) -> Result<Self> {
        let template = if request.target.kind() == 1 { b"CustomizeColony".as_slice() } else { b"ConfirmCreateClientState" };
        let m = w.m;
        let mut opened = None;
        let result = game_string::with_string(m, template, |name| {
            let empty = [0usize; 8];
            gui_queue::construct(
                m,
                idler,
                map_prompts::SIZE,
                |at| crate::layout::MAKE.call(m, [at, idler, name, empty.as_ptr() as usize, empty.as_ptr() as usize]),
                |at| {
                    crate::layout::install_non_exclusive_dialog_vtable(m, at)?;
                    let dialog = GuiDialog::from_addr(at).ok_or("missing customization dialog")?;
                    let window = dialog.window(m)?.ok_or("missing customization window")?;
                    map_prompts::passive_background(w, window.addr())?;
                    let mut form = Self {
                        dialog,
                        window,
                        shield_name: data.name.clone(),
                        original: data.flag,
                        current: data.flag,
                        unique: data.unique,
                        capital: data.capital,
                        catalog: data.catalog.clone(),
                        canvas: HostReconciler::default(),
                    };
                    form.draw(w, idler, request, Some(data))?;
                    opened = Some(form);
                    Ok(())
                },
            )
        });
        if let Err(error) = result {
            // The native queue can reject a fully populated window.
            if let Some(mut form) = opened {
                form.canvas.discard();
            }
            return Err(error);
        }
        panels::scene_changed();
        opened.ok_or_else(|| "missing country customization form".into())
    }

    fn draw(&mut self, w: &WidgetPass, idler: usize, request: Request, initial: Option<&customize::Snapshot>) -> Result<()> {
        let root = self.window.addr();
        let host = HostWindowId::from_addr(root);
        let target = request.target;
        self.canvas.attach(w.m, host, request.root);
        let mut view = self.canvas.begin_pass(w, IdlerId::from_addr(idler))?;
        // Once opened, the native editors own both the draft and the caret.
        if let Some(data) = initial {
            view.label(c"Title", &data.title)?;
            view.label(c"Description", &data.description)?;
            for (key, value) in [(c"state_name", &data.name), (c"state_adjective", &data.adjective)] {
                let edit = editor(w, root, key)?;
                view.seed_editor(edit, value, input::EditorRefresh::NameAndCaret)?;
            }
        }
        let shield = ButtonNode::new(c"LeftShield", Click::Inactive, &self.shield_name).shield(Some(target), true).keep_receiver();
        view.paint_button(shield, |w, shield| {
            for slot in [GuiButton::SET_LEFT_CLICK, GuiButton::SET_RIGHT_CLICK] {
                w.set(shield.0, slot, &[shield.0, 0])?;
            }
            Ok(())
        })?;
        control(&mut view, c"GotoButton", self.capital.map(Action::Capital), true)?;
        control(&mut view, c"DeclineButton", Some(Action::Cancel), !request.is_new)?;
        let valid = self.unique && names(w, root)?.valid();
        control(&mut view, c"AgreeButton", valid.then_some(Action::Accept(self.current)), true)?;
        if target.kind() != 1 {
            control(&mut view, c"random_flag", Some(Action::Random), true)?;
            for (index, field) in SELECTORS.iter().enumerate() {
                for (key, right) in [(field.left, false), (field.right, true)] {
                    control(&mut view, key, Some(Action::Step { index, right }), true)?;
                }
                view.field(LabelNode::new(field.counter, Some(&self.catalog.counter(self.current, index)), TipSpec::Empty))?;
            }
        }
        self.canvas.commit_controls(None, |button, action| button.local(move |m, idler| choose(m, idler.addr(), target, host, action)))
    }
}

fn control(view: &mut Scope<Action>, name: &CStr, action: Option<Action>, show: bool) -> Result<()> {
    let click = match action {
        Some(intent) => Click::Action { enabled: true, intent },
        None => Click::Decorative { enabled: false },
    };
    view.button(ButtonNode::new(name, click, TipSpec::Empty).show(Visibility::Scripted(show))).map(drop)
}

fn choose(m: &Memory, idler: usize, target: Tag, host: HostWindowId, action: Action) -> Result<ApplyOutcome> {
    let Some(idler) = InGameIdler::from_addr(idler) else { return Ok(ApplyOutcome::Handled) };
    let Some(mut page) = PAGES.with_borrow_mut(|pages| pages.remove(&target)) else { return Ok(ApplyOutcome::Handled) };
    let request = page.request;
    let current = || panels::ordered_root().is_some_and(|root| root.same_context(&request.root));
    let mut run = || -> Result<bool> {
        let Some(form) = page.form.as_mut() else { return Ok(false) };
        if !current() || form.window.addr() != host.addr() || !form.attached(m, &open_popup_dialogs(m, idler)?)? {
            return Ok(false);
        }
        match action {
            Action::Capital(id) => crate::host().center(m, idler.addr(), id)?,
            Action::Cancel if !request.is_new => {
                if form.current != form.original {
                    request.submit(form.original, None)?;
                }
                form.dialog.set_done(m, true)?;
                return Ok(true);
            }
            Action::Accept(flag) if flag == form.current && form.unique => {
                let names = names(&WidgetPass::new(m, &current), host.addr())?;
                if names.valid() {
                    request.submit(flag, Some(names))?;
                    form.dialog.set_done(m, true)?;
                    return Ok(true);
                }
            }
            Action::Step { .. } | Action::Random if target.kind() != 1 => {
                let next = if let Action::Step { index, right } = action {
                    form.catalog.step(form.current, index, right)
                } else {
                    let seed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                    form.catalog.random(form.current, seed)
                };
                if next != form.current {
                    request.submit(next, None)?;
                    form.current = next;
                    // A verdict for the previous draft cannot authorize this one.
                    form.unique = false;
                    request.demand(Some(next))?;
                }
            }
            _ => {}
        }
        Ok(false)
    };
    let result = run();
    if matches!(result, Ok(true)) {
        page.discard();
        DEMANDS.remove(&target);
    } else if current() {
        page.store();
    } else {
        page.discard();
    }
    result?;
    Ok(ApplyOutcome::Rebuild)
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    if PAGES.with_borrow(BTreeMap::is_empty) {
        return Ok(());
    }
    let dialogs = open_popup_dialogs(m, idler)?;
    let w = WidgetPass::new(m, valid);
    let targets = PAGES.with_borrow(|pages| pages.keys().copied().collect::<Vec<_>>());
    for target in targets {
        let Some(mut page) = PAGES.with_borrow_mut(|pages| pages.remove(&target)) else { continue };
        // Native widget setters can reenter the GUI. Hold no RefCell borrow
        // across them and preserve all live editors on a transient failure.
        let result = page.refresh(&w, idler, &dialogs, lease);
        if matches!(result, Ok(false)) {
            page.discard();
            DEMANDS.remove(&target);
        } else if panels::ordered_root().is_some_and(|root| root.same_context(&page.request.root)) {
            PAGES.with_borrow_mut(|pages| match pages.entry(target) {
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert(page);
                }
                std::collections::btree_map::Entry::Occupied(_) => page.discard(),
            });
        } else {
            page.discard();
        }
        result?;
        w.check()?;
    }
    Ok(())
}

impl Page {
    fn store(self) {
        if let Some(old) = PAGES.with_borrow_mut(|pages| pages.insert(self.request.target, self)) {
            old.discard();
        }
    }

    fn discard(self) {
        if let Some(mut form) = self.form {
            form.canvas.discard();
        }
    }

    fn refresh(&mut self, w: &WidgetPass, idler: InGameIdler, dialogs: &[GuiDialog], lease: &PublicationLease<'_>) -> Result<bool> {
        let m = w.m;
        let request = self.request;
        let target = request.target;
        let stale = !request.root.same_context(&lease.root());
        if let Some(form) = &self.form {
            if !form.attached(m, dialogs)? {
                return Ok(false);
            }
            if stale {
                form.dialog.set_done(m, true)?;
            }
        }
        if stale {
            return Ok(false);
        }
        let data = match DEMANDS.read(&target, lease) {
            Some(ResolvedDemand::Dialogs(snapshot)) => match snapshot.as_ref() {
                Snapshot::Customize(data) => Some(data.as_ref()),
                _ => None,
            },
            Some(ResolvedDemand::Unavailable(DemandUnavailable::MissingTarget | DemandUnavailable::MissingDefinition)) => {
                if let Some(form) = &self.form {
                    form.dialog.set_done(m, true)?;
                }
                return Ok(false);
            }
            _ => None,
        };
        if let Some(form) = &mut self.form {
            if let Some(data) = data {
                form.capital = data.capital;
                form.catalog.clone_from(&data.catalog);
                form.unique = data.flag == form.current && data.unique;
            } else {
                form.unique = false;
                request.demand(Some(form.current))?;
            }
            form.draw(w, idler.addr(), request, None)?;
        } else if let Some(data) = data {
            self.form = Some(Form::create(w, idler.addr(), request, data)?);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_requires_both_nonblank_game_strings() {
        let mut names = Names::default();
        assert!(!names.valid());
        names.name = GameText::from_bytes(b"\xe9").unwrap();
        for invalid in [b"  \t".as_slice(), b"a\0b"] {
            names.adjective = GameText::from_bytes(invalid).unwrap();
            assert!(!names.valid());
        }
        names.adjective = GameText::from_bytes(b"\xc9").unwrap();
        assert!(names.valid());
    }

    #[test]
    fn a_preview_and_an_edited_pair_of_names_are_ordered_and_bound_to_one_viewer() {
        use crate::publication::{InputPayload, SessionId, Viewer};
        use eu4_harmony_core_native::{
            objects::GuiEditor,
            test_image::{Image, Object},
        };
        extern "C" fn find(window: usize, key: *const std::ffi::c_char) -> usize {
            match unsafe { CStr::from_ptr(key) }.to_bytes() {
                b"state_name" => window + 0x200,
                b"state_adjective" => window + 0x500,
                _ => 0,
            }
        }
        let _guard = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
        let actor = Tag(0x0100_0001_0041_5246);
        let target = Tag(0x0102_0002_0030_304b);
        let bus = panels::panel_bus();
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
        let image = Image::new();
        let m = image.memory();
        let text = GuiEditBox::EDITOR + GuiEditor::TEXT;
        let window = Object::new(0x800)
            .points_to(0, Object::new(0xc0).u64(GuiWindow::FIND_EDIT_BOX, find as *const () as u64))
            .u64(0x200, m.at(classes::EDIT_BOX) as u64)
            .string(0x200 + text, "Burgundy")
            .u64(0x500, m.at(classes::EDIT_BOX) as u64)
            .string(0x500 + text, "Burgundian");
        let w = WidgetPass::new(m, &|| true);
        let request = Request { root, target, is_new: true };
        let flag = Flag::default();
        request.submit(flag, None).unwrap();
        window.set(0x200 + text, b"BURGUNDY");
        request.submit(flag, Some(names(&w, window.at()).unwrap())).unwrap();
        let batch = bus.take_inputs();
        assert_eq!(batch.inputs.len(), 2);
        for (i, item) in batch.inputs.iter().enumerate() {
            let InputPayload::Command {
                command: OrderedCommand::Domain { actor: sender, command: DomainCommand::Dialogs(Command::Customize(change)) }, ..
            } = &item.payload
            else {
                panic!()
            };
            assert_eq!(*sender, Some(actor));
            assert_eq!(change.target, target);
            assert!(change.is_new);
            assert_eq!(change.preview_only, i == 0);
            if i == 1 {
                assert_eq!(change.name.as_bytes(), b"BURGUNDY");
                assert_eq!(change.adjective.as_bytes(), b"Burgundian");
            }
        }
        bus.reset_world(true);
        bus.install_world(true, SessionId::FIRST, Viewer::Player(target)).unwrap();
        assert!(request.submit(flag, None).is_err());
    }
}
