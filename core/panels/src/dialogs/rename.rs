//! The published name and its identity travel together until blur.
//! Only an editor supplied by the GUI may be read, never a saved address.
use super::*;
use crate::publication::OrderedCommand;
use eu4_harmony_core_domain::{
    economy::GameText,
    {
        dialogs::rename::{Place, Rename, Subunit, UnitChange},
        MapUnitId, ProvinceId,
    },
};
use eu4_harmony_core_native::objects::gui::edit_box_view;
use eu4_harmony_core_native::points::CheckedCall;
use eu4_harmony_core_native::{hooks::Call, objects::GuiEditBox};

pub(crate) static REFRESH: CheckedCall<1> = CheckedCall::direct(0x1465466, "e8 45 f7 0c 00", "refresh edit box text");
const ROW_OBJECT: usize = 0x60;
const LOOKUP: usize = 0x144c72d;
const RELEASE: usize = 0x144c91f;
const ROW_UNIT: usize = 0x58;
const LOAD_NAME: usize = 0x1464ed1;
const FINISH_NAME: usize = 0x1465058;

pub(super) fn points() -> Vec<Point> {
    vec![
        REFRESH.point(),
        edit_box_view::observe_blur(Some(before_blur), None),
        edit_box_view::observe_destroy(before_destroy),
        Point::mid_hook_after_call(0x1464ec9, "90 48 8b 4e 58 48 8b 11", "commit army or fleet name", &UNIT).uses(&[ROW_UNIT]),
        Point::keep(LOAD_NAME, "ff 52 40", "read the army or fleet name"),
        Point::keep(FINISH_NAME, "49 8b 06 49 8b ce ff 90 c0 00 00 00", "release army or fleet editor focus"),
        Point::mid_hook(0x144c724, "4d 85 db 0f 84 f2 01 00 00", "release the subunit row without resolving a live unit", &ROW),
        Point::keep(LOOKUP, "48 83 c1 60 e8 fa 2f 08 00", "row regiment or ship identity").uses(&[ROW_OBJECT]),
        Point::keep(RELEASE, "48 8b cf 4c 8d 5c 24 60", "destroy the subunit window holder"),
        Point::replace_hook(0x134a930, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "commit province names", &COMMIT),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Place(ProvinceId, Place),
    Unit(MapUnitId),
    Reorganize(MapUnitId),
    Subunit(MapUnitId, u64),
}

struct Binding {
    context: PublicationRoot,
    target: Target,
    before: GameText,
}
impl Binding {
    fn command(self, root: PublicationRoot, after: GameText) -> Option<Command> {
        if !self.context.same_context(&root) || self.before == after || after.is_empty() {
            return None;
        }
        let before = self.before;
        match self.target {
            Target::Place(province, place) => {
                let change = Rename { province, place, before, after };
                change.changed().then_some(Command::Rename(change))
            }
            Target::Unit(id) | Target::Reorganize(id) => Some(Command::RenameUnit(UnitChange { id, before, after })),
            Target::Subunit(unit, id) => {
                let change = Subunit { unit, id, before, after };
                change.changed().then_some(Command::RenameSubunit(change))
            }
        }
    }
}
thread_local! {
    static BINDINGS: RefCell<BTreeMap<usize,Binding>>=const{RefCell::new(BTreeMap::new())};
}
pub(super) fn reset() {
    BINDINGS.take();
}

impl<I> Scope<'_, '_, I> {
    pub(crate) fn rename_at(&self, editor: GuiEditBox, target: Target, name: &GameText) -> Result<()> {
        use super::input::EditorRefresh;
        if bind(self.widgets(), editor, target, name)? {
            let refresh = match target {
                Target::Place(..) => EditorRefresh::NameAndCaret,
                Target::Unit(_) | Target::Reorganize(_) | Target::Subunit(..) => EditorRefresh::Unit,
            };
            self.seed_editor(editor, name, refresh)?;
        }
        Ok(())
    }
}

pub(crate) fn bind(w: &WidgetPass, editor: GuiEditBox, target: Target, name: &GameText) -> Result<bool> {
    w.check()?;
    let Some(context) = panels::pass::ordered_root() else { return Ok(false) };
    let at = editor.addr();
    if editor.focused(w.m)? {
        let same = BINDINGS.with_borrow(|b| b.get(&at).is_some_and(|old| old.context.same_context(&context) && old.target == target));
        if same {
            return Ok(false);
        }
        enter(w.m, editor)?;
        w.check()?;
    }
    BINDINGS.with_borrow_mut(|b| b.insert(at, Binding { context, target, before: name.clone() }));
    Ok(true)
}

fn commit(m: &Memory, at: usize) -> Result<()> {
    let Some(binding) = BINDINGS.with_borrow_mut(|b| b.remove(&at)) else { return Ok(()) };
    let Some(root) = panels::pass::ordered_root() else { return Ok(()) };
    let Some(actor) = root.viewer.acting_country() else { return Ok(()) };
    let Some(editor) = GuiEditBox::from_addr(at) else { return Ok(()) };
    if editor.password(m)? {
        return Ok(());
    }
    let text = editor.editor().text();
    if text.len(m)? > Rename::MAX_BYTES {
        return Ok(());
    }
    let bytes = text.read(m)?;
    let content = |b: &u8| !matches!(b, b' ' | b'\r' | b'\n' | b'\t');
    let Some(first) = bytes.iter().position(content) else { return Ok(()) };
    let last = bytes.iter().rposition(content).unwrap();
    let Ok(after) = GameText::from_bytes(&bytes[first..=last]) else { return Ok(()) };
    let Some(command) = binding.command(root, after) else { return Ok(()) };
    panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Dialogs(command) }])
        .map_err(|e| format!("rename refused: {e:?}"))?;
    Ok(())
}

pub(super) fn enter(m: &Memory, editor: GuiEditBox) -> Result<()> {
    let at = editor.addr();
    if BINDINGS.with_borrow(|b| b.contains_key(&at)) {
        commit(m, at)?;
        m.call(editor.vslot(m, GuiEditBox::BLUR)?, &[at])?;
    }
    Ok(())
}

// Flush while the manager still owns the editor, before a list may
// destroy a row. Inactive editors have already committed on blur.
pub(crate) fn retire(m: &Memory, remove: impl Fn(Target) -> bool) -> Result<()> {
    if BINDINGS.with_borrow(|b| b.is_empty()) {
        return Ok(());
    }
    if let Some(editor) = super::input::focused(m)? {
        if BINDINGS.with_borrow(|b| b.get(&editor.addr()).is_some_and(|f| remove(f.target))) {
            enter(m, editor)?;
        }
    }
    BINDINGS.with_borrow_mut(|b| b.retain(|_, f| !remove(f.target)));
    Ok(())
}
// Unit rows are projected anew below. Test membership only for the
// focused row so the redraw stays linear in the number of regiments.
pub(crate) fn prepare_units(m: &Memory, present: impl Fn(Target) -> bool) -> Result<()> {
    let focused = super::input::focused(m)?.map(|e| e.addr());
    BINDINGS.with_borrow_mut(|b| b.retain(|&at, f| Some(at) == focused || matches!(f.target, Target::Place(..))));
    retire(m, |t| !present(t))
}

pub(crate) fn flush_places(m: &Memory) -> Result<()> {
    retire(m, |t| matches!(t, Target::Place(..)))
}
fn before_blur(call: &mut Call) {
    let at = call.arg(0);
    if active() && BINDINGS.with_borrow(|b| b.contains_key(&at)) {
        let m = call.memory();
        if m.u8(at + GuiEditBox::FOCUSED) == Ok(1) {
            if let Err(e) = commit(&m, at) {
                log_once!("drawing: cannot commit name on blur: {e}");
            }
        }
    }
}

fn before_destroy(call: &mut Call) {
    before_blur(call);
    BINDINGS.with_borrow_mut(|b| b.remove(&call.arg(0)));
}

replace_hook! {COMMIT(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original;}
    if panels::on_gui_thread(){
        if let Err(e)=flush_places(&eu4_harmony_core_native::hooked_memory()){log_once!("drawing: cannot commit province edits: {e}");}
    }
    ctx.rax=0;
    Replace::Return
}}

mid_hook! {
    UNIT(ctx)->Native=LOAD_NAME,Finish=FINISH_NAME=>{
        if !panels::uses_ordered_inputs(){
            let m=eu4_harmony_core_native::hooked_memory();
            ctx.rcx=m.ptr(ctx.rsi+ROW_UNIT).unwrap_or_default();
            ctx.rdx=m.ptr(ctx.rcx).unwrap_or_default();
            return Exit::Native;
        }
        if panels::on_gui_thread(){
            if let Err(e)=commit(&eu4_harmony_core_native::hooked_memory(),ctx.r14){log_once!("drawing: cannot commit unit name: {e}");}
        }
        Exit::Finish
    }
}

// R11 holds the row window. The original null branch runs the common
// epilogue, including the base destructor. Both paths still do that.
mid_hook! {
    ROW(ctx)->Native=LOOKUP,Release=RELEASE=>{
        if ctx.r11==0{return Exit::Release;}
        if !panels::uses_ordered_inputs(){return Exit::Native;}
        Exit::Release
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::publication::{InputPayload, SessionId, Viewer};
    use eu4_harmony_core_native::{
        objects::GuiEditor,
        test_image::{Image, Object},
    };

    #[test]
    fn switching_places_and_retiring_rows_submit_the_original_binding_once() {
        extern "C" fn blur(at: usize) -> usize {
            Memory { base: 0 }.write(at + GuiEditBox::FOCUSED, &[0]).unwrap();
            0
        }
        let _serial = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
        let bus = panels::panel_bus();
        let actor = panels::Tag(0x0100_0001_0041_5246);
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
        let image = Image::new();
        let m = image.memory();
        let (editor, _gui) = super::super::input::editor_with_focus(
            &image,
            Object::new(GuiEditBox::PASSWORD + 1)
                .points_to(0, Object::new(GuiEditBox::BLUR + 8).u64(GuiEditBox::BLUR, blur as *const () as u64))
                .string(GuiEditBox::EDITOR + GuiEditor::TEXT, " New  "),
        );
        editor.set(GuiEditBox::FOCUSED, &[0]);
        let w = WidgetPass::new(m, &|| true);
        let at = GuiEditBox::from_addr(editor.at()).unwrap();
        let province = ProvinceId::new(183).unwrap();
        let unit = MapUnitId { kind: panels::MapUnitKind::Army, id: 7 };
        let before = GameText::from_bytes(b"Old").unwrap();
        let after = GameText::from_bytes(b"New").unwrap();
        for target in [Target::Place(province, Place::Capital), Target::Place(province, Place::Province), Target::Unit(unit), Target::Subunit(unit, 11)] {
            assert!(bind(&w, at, target, &before).unwrap());
            editor.set(GuiEditBox::FOCUSED, &[1]);
            assert!(!bind(&w, at, target, &after).unwrap());
            match target {
                Target::Place(..) => flush_places(m).unwrap(),
                Target::Unit(_) => enter(m, at).unwrap(),
                _ => prepare_units(m, |_| false).unwrap(),
            }
            commit(m, editor.at()).unwrap();
            assert!(!at.focused(m).unwrap());
        }
        assert_eq!(bus.metrics().pending_ordered_inputs, 4);
        let batch = bus.take_inputs();
        let actual: Vec<_> = batch
            .inputs
            .iter()
            .map(|item| match &item.payload {
                InputPayload::Command { command: OrderedCommand::Domain { command: DomainCommand::Dialogs(c), .. }, .. } => c.clone(),
                _ => panic!(),
            })
            .collect();
        assert_eq!(
            actual,
            [
                Command::Rename(Rename { province, place: Place::Capital, before: before.clone(), after: after.clone() }),
                Command::Rename(Rename { province, place: Place::Province, before: before.clone(), after: after.clone() }),
                Command::RenameUnit(UnitChange { id: unit, before: before.clone(), after: after.clone() }),
                Command::RenameSubunit(Subunit { unit, id: 11, before: before.clone(), after: after.clone() })
            ]
        );
        bus.reset_world(true);
        let other = bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
        assert!(Binding { context: root, target: Target::Unit(unit), before }.command(other, after).is_none());
    }
}
