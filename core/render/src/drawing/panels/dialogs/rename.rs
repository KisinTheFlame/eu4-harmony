//! Keep the original text until the province window commits or changes target.
//! The map owns a stable contiguous array. Only its bounds are needed here.
use super::*;
use crate::drawing::publication::OrderedCommand;
use eu4_harmony_core_native::objects::{GuiEditBox, Map, Province};
use eu4_harmony_core_world::{
    domain::{
        dialogs::rename::{Place, Rename, Subunit, UnitChange},
        MapUnitId, ProvinceId,
    },
    economy::GameText,
    MAX_PROVINCES,
};

use eu4_harmony_core_world::domain::CheckedCall;
static REFRESH: CheckedCall<1> = CheckedCall::direct(0x1465466, "e8 45 f7 0c 00", "refresh edit box text");
const SET_TEXT: usize = 0x80;
const UNIT_TEXT: usize = 0x1465485;
const ROW_TEXT: usize = 0x144c62d;
const ROOT: usize = 0xa0;
const NAME_EDITOR: usize = 0x26a8;
const CITY_EDITOR: usize = 0x26b0;
const ROW_OBJECT: usize = 0x60;
const LOOKUP: usize = 0x144c72d;
const RELEASE: usize = 0x144c91f;
const ROW_UNIT: usize = 0x58;
const LOAD_NAME: usize = 0x1464ece;
const FINISH_NAME: usize = 0x1465058;

pub(super) fn points() -> Vec<Point> {
    vec![
        REFRESH.point(),
        Point::keep(0x1465446, "48 8b 99 80 00 00 00", "set the editor text").uses(&[SET_TEXT]),
        Point::mid_hook(0x146547e, "49 8b 86 c8 00 00 00", "bind the unit editor", &BIND_UNIT).uses(&[GuiEditBox::EDITOR]),
        Point::keep(UNIT_TEXT, "48 8d 96 58 09 00 00", "unit editor signal"),
        Point::mid_hook(0x144c627, "48 8b 07 48 8b cf", "bind the regiment or ship editor", &BIND_ROW),
        Point::keep(ROW_TEXT, "ff 90 c0 00 00 00", "row editor focus"),
        Point::mid_hook(0x1464ec9, "90 48 8b 4e 58", "commit army or fleet name", &UNIT).uses(&[ROW_UNIT]),
        Point::keep(LOAD_NAME, "48 8b 11 ff 52 40", "read the army or fleet name"),
        Point::keep(FINISH_NAME, "49 8b 06 49 8b ce ff 90 c0 00 00 00", "release army or fleet editor focus"),
        Point::mid_hook(0x144c724, "4d 85 db 0f 84 f2 01 00 00", "commit regiment or ship name before releasing its row", &ROW),
        Point::keep(LOOKUP, "48 83 c1 60 e8 fa 2f 08 00", "row regiment or ship identity").uses(&[ROW_OBJECT]),
        Point::keep(RELEASE, "48 8b cf 4c 8d 5c 24 60", "destroy the subunit window holder"),
        Point::keep(0x134a97f, "48 8b 81 a0 00 00 00", "province rename window").uses(&[ROOT]),
        Point::keep(0x134a993, "48 83 b9 a8 26 00 00 00 0f 84 43 03 00 00 4c 8b 91 b0 26 00 00", "province and capital editors")
            .uses(&[NAME_EDITOR, CITY_EDITOR]),
        Point::replace_hook(0x134a930, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "commit province names", &COMMIT),
    ]
}

struct Focus {
    context: PublicationRoot,
    before: GameText,
    field: Field,
    row: Option<Row>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Place(Place),
    Unit,
    Subunit,
}
impl Field {
    fn named(name: &[u8]) -> Option<Self> {
        match name {
            b"provincename" => Some(Self::Place(Place::Province)),
            b"capitalname" => Some(Self::Place(Place::Capital)),
            b"unitname" => Some(Self::Unit),
            b"subunit_name" => Some(Self::Subunit),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Unit { holder: usize, id: MapUnitId },
    Subunit { holder: usize, id: u64 },
}
impl Row {
    fn unit(self, owner: usize) -> Option<MapUnitId> {
        match self {
            Self::Unit { holder, id } if holder == owner => Some(id),
            _ => None,
        }
    }
}

// Capture the initial text together with its row, before the editor
// can receive input. A reused editor always retires its previous row.
fn bind(m: &Memory, at: usize, holder: usize, field: Field) -> Result<()> {
    FOCUS.with_borrow_mut(|fields| fields.remove(&at));
    let Some(context) = panels::pass::ordered_root() else { return Ok(()) };
    let Some(editor) = GuiEditBox::from_addr(at) else { return Ok(()) };
    let Some(before) = value(m, editor)? else { return Ok(()) };
    let row = match field {
        // Only the native selection mirror owns this pointer. Never
        // resolve it in a display turn or after the card was built.
        Field::Unit if panels::world_executor().main_owns() => {
            let Some(unit) = eu4_harmony_core_native::objects::Unit::from_addr(m.ptr(holder + ROW_UNIT)?) else { return Ok(()) };
            let Some(id) = eu4_harmony_core_world::commands::movement::identity(m, unit).ok().flatten() else { return Ok(()) };
            Row::Unit { holder, id }
        }
        Field::Subunit => Row::Subunit { holder, id: m.u64(holder + ROW_OBJECT)? },
        _ => return Ok(()),
    };
    remember(at, Focus { context, before, field, row: Some(row) });
    Ok(())
}

mid_hook! { BIND_UNIT(ctx)->Native=UNIT_TEXT=>{
    let m=&eu4_harmony_core_native::hooked_memory();
    ctx.rax=m.ptr(ctx.r14+GuiEditBox::EDITOR).unwrap_or_default();
    if active() {if let Err(e)=bind(m,ctx.r14,ctx.rsi,Field::Unit){log_once!("drawing: cannot bind unit name: {e}");}}
    Exit::Native
}}
mid_hook! { BIND_ROW(ctx)->Native=ROW_TEXT=>{
    let m=&eu4_harmony_core_native::hooked_memory();
    ctx.rax=m.ptr(ctx.rdi).unwrap_or_default();
    ctx.rcx=ctx.rdi;
    if active() {if let Err(e)=bind(m,ctx.rdi,ctx.r14,Field::Subunit){log_once!("drawing: cannot bind regiment or ship name: {e}");}}
    Exit::Native
}}

fn remember(key: usize, focus: Focus) {
    FOCUS.with_borrow_mut(|fields| {
        if fields.len() >= 4096 && !fields.contains_key(&key) {
            fields.pop_first();
        }
        fields.insert(key, focus);
    });
}
thread_local! {
    static FOCUS: RefCell<BTreeMap<usize,Focus>>=const{RefCell::new(BTreeMap::new())};
}

pub(super) fn reset() {
    FOCUS.take();
}

fn value(m: &Memory, editor: GuiEditBox) -> Result<Option<GameText>> {
    if editor.password(m)? {
        return Ok(None);
    }
    let text = editor.editor().text();
    if text.len(m)? > Rename::MAX_BYTES {
        return Ok(None);
    }
    Ok(GameText::from_vec(text.read(m)?).ok())
}

pub(super) fn track(m: &Memory) -> Result<()> {
    let Some(context) = panels::pass::ordered_root() else { return Ok(()) };
    let Some(editor) = super::input::focused(m)? else { return Ok(()) };
    let key = editor.addr();
    use eu4_harmony_core_native::{game_string, objects::GuiElement};
    let name = m.call(m.vslot(key, GuiElement::NAME)?, &[key])?;
    if name == 0 || m.u64(name + game_string::SIZE)? > 32 {
        return Ok(());
    }
    let Some(field) = Field::named(&game_string::read(m, name)?) else { return Ok(()) };
    if !matches!(field, Field::Place(_)) {
        return Ok(());
    }
    if FOCUS.with_borrow(|fields| fields.get(&key).is_some_and(|e| e.context.same_context(&context) && e.field == field)) {
        return Ok(());
    }
    if let Some(before) = value(m, editor)? {
        remember(key, Focus { context, before, field, row: None });
    }
    Ok(())
}

pub(super) fn cancel(m: &Memory, editor: GuiEditBox) -> Result<()> {
    let original = FOCUS.with_borrow(|fields| fields.get(&editor.addr()).map(|f| (f.context, f.before.clone())));
    if let Some((_, text)) = original.filter(|(root, _)| panels::pass::ordered_root().is_some_and(|r| root.same_context(&r))) {
        let inner = editor.editor();
        eu4_harmony_core_native::game_string::with_string(m, text.as_bytes(), |s| m.call(inner.vslot(m, SET_TEXT)?, &[inner.addr(), s]))?;
        REFRESH.target().call(m, [editor.addr()])?;
    }
    Ok(())
}

fn index(first: usize, end: usize, selected: usize) -> Option<ProvinceId> {
    let offset = selected.checked_sub(first)?;
    if first == 0 || selected >= end || !offset.is_multiple_of(Province::SIZE) {
        return None;
    }
    let id = offset / Province::SIZE;
    if id > MAX_PROVINCES {
        return None;
    }
    ProvinceId::new(id as u32)
}

pub(super) fn province(m: &Memory, selected: usize) -> Result<Option<ProvinceId>> {
    let Some(map) = Map::current(m)? else { return Ok(None) };
    let (first, end) = map.provinces().bounds(m)?;
    Ok(index(first, end, selected))
}

fn commit(m: &Memory, view: usize) -> Result<()> {
    let Some(root) = panels::pass::ordered_root() else { return Ok(()) };
    let Some(actor) = root.viewer.acting_country() else { return Ok(()) };
    let window = m.ptr(view + ROOT)?;
    let selected = m.ptr(view + panels::scripted::STATE_WINDOW_PROVINCE_PTR)?;
    let mut batch = Vec::new();
    for (field, place) in [(CITY_EDITOR, Place::Capital), (NAME_EDITOR, Place::Province)] {
        let at = m.ptr(view + field)?;
        let Some(original) = FOCUS.with_borrow_mut(|fields| fields.remove(&at)) else { continue };
        if original.field != Field::Place(place) || !original.context.same_context(&root) || window == 0 || m.u8(window + GuiWindow::OPEN)? == 0 {
            continue;
        }
        let Some(editor) = GuiEditBox::from_addr(at) else { continue };
        let Some(after) = value(m, editor)? else { continue };
        let Some(province) = province(m, selected)? else { continue };
        let change = Rename { province, place, before: original.before, after };
        if change.changed() {
            batch.push(OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Dialogs(Command::Rename(change)) });
        }
    }
    if !batch.is_empty() {
        panels::map_prompts::submit(root, batch).map_err(|e| format!("province rename refused: {e:?}"))?;
    }
    Ok(())
}

replace_hook! {COMMIT(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original;}
    if panels::on_gui_thread(){
        if let Err(e)=commit(&eu4_harmony_core_native::hooked_memory(),ctx.rcx){log_once!("drawing: cannot commit province edits: {e}");}
    }
    ctx.rax=0;
    Replace::Return
}}

fn unit(m: &Memory, at: usize, holder: usize) -> Result<()> {
    let Some(root) = panels::pass::ordered_root() else { return Ok(()) };
    let Some(original) = FOCUS.with_borrow_mut(|fields| fields.remove(&at)) else { return Ok(()) };
    let Some(id) = original.row.and_then(|r| r.unit(holder)).filter(|_| original.context.same_context(&root)) else { return Ok(()) };
    let Some(editor) = GuiEditBox::from_addr(at) else { return Ok(()) };
    let Some(after) = value(m, editor)? else { return Ok(()) };
    if after == original.before || after.as_bytes().is_empty() {
        return Ok(());
    }
    let command = DomainCommand::Dialogs(Command::RenameUnit(UnitChange { id, before: original.before, after }));
    panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: root.viewer.acting_country(), command }])
        .map_err(|e| format!("unit rename refused: {e:?}"))?;
    Ok(())
}

mid_hook! {
    UNIT(ctx)->Native=LOAD_NAME,Finish=FINISH_NAME=>{
        if !panels::uses_ordered_inputs(){
            ctx.rcx=eu4_harmony_core_native::hooked_memory().ptr(ctx.rsi+ROW_UNIT).unwrap_or_default();
            return Exit::Native;
        }
        if panels::on_gui_thread(){
            if let Err(e)=unit(&eu4_harmony_core_native::hooked_memory(),ctx.r14,ctx.rsi){log_once!("drawing: cannot commit unit name: {e}");}
        }
        Exit::Finish
    }
}

fn subunit(m: &Memory, holder: usize, window: usize) -> Result<()> {
    let Some(root) = panels::pass::ordered_root() else { return Ok(()) };
    let Some(actor) = root.viewer.acting_country() else { return Ok(()) };
    let at = functions::FIND_EDIT_BOX.call(m, [window, c"subunit_name".as_ptr() as usize])?;
    let Some(editor) = GuiEditBox::from_addr(at) else { return Ok(()) };
    let Some(original) = FOCUS.with_borrow_mut(|fields| fields.remove(&at)) else { return Ok(()) };
    if original.row != Some(Row::Subunit { holder, id: m.u64(holder + ROW_OBJECT)? }) || !original.context.same_context(&root) {
        return Ok(());
    }
    let Some(after) = value(m, editor)? else { return Ok(()) };
    let change = Subunit { id: m.u64(holder + ROW_OBJECT)?, before: original.before, after };
    if change.changed() {
        let command = DomainCommand::Dialogs(Command::RenameSubunit(change));
        panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: Some(actor), command }]).map_err(|e| format!("subunit rename refused: {e:?}"))?;
    }
    Ok(())
}

// R11 holds the row window. The original null branch runs the common
// epilogue, including the base destructor. Both paths still do that.
mid_hook! {
    ROW(ctx)->Native=LOOKUP,Release=RELEASE=>{
        if ctx.r11==0{return Exit::Release;}
        if !panels::uses_ordered_inputs(){return Exit::Native;}
        if panels::on_gui_thread(){
            if let Err(e)=subunit(&eu4_harmony_core_native::hooked_memory(),ctx.rdi,ctx.r11){
                log_once!("drawing: cannot commit regiment or ship name: {e}");
            }
        }
        Exit::Release
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_and_filter_edits_cannot_become_renames() {
        assert_eq!(Field::named(b"goto_edit"), None);
        assert_eq!(Field::named(b"filter"), None);
        assert_eq!(Field::named(b"provincename"), Some(Field::Place(Place::Province)));
        assert_eq!(Field::named(b"capitalname"), Some(Field::Place(Place::Capital)));
        assert_eq!(Field::named(b"unitname"), Some(Field::Unit));
        assert_eq!(Field::named(b"subunit_name"), Some(Field::Subunit));
    }
    #[test]
    fn identical_names_still_select_the_bound_army_or_fleet() {
        let id = MapUnitId { kind: panels::MapUnitKind::Army, id: 7 };
        let a = Row::Unit { holder: 1, id };
        let b = Row::Unit { holder: 2, id: MapUnitId { id: 8, ..id } };
        assert_eq!(a.unit(1), Some(id));
        assert_eq!(b.unit(2).unwrap().id, 8);
        assert_eq!(a.unit(2), None);
        assert_ne!(Row::Subunit { holder: 1, id: 7 }, Row::Subunit { holder: 1, id: 8 });
    }
    #[test]
    fn an_editor_can_only_name_an_exact_map_slot() {
        let first = 100;
        let at = first + Province::SIZE * 183;
        let end = at + Province::SIZE;
        assert_eq!(index(first, end, at), ProvinceId::new(183));
        for other in [0, first, at - 1, end, end + 1] {
            assert_eq!(index(first, end, other), None);
        }
    }
}
