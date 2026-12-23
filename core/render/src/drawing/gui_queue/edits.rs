//! Naming windows keep their original audience and targets until destruction.
use super::{
    combat::{HEAD, MAX_PARAMETERS, NEXT, PARSE, VALUE},
    messages, panels,
};
use crate::drawing::{actions, WORLD_EXECUTOR};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    memory::Memory,
    objects::{campaign::globals::WORLD, Country, CountryManager, GuiDialog, GuiEditBox},
    points::{GameFunction, Point},
};
use eu4_harmony_core_world::{
    domain::{
        dialogs::{
            self,
            names::{self, Rename},
        },
        CheckedCall, ProvinceId,
    },
    Tag,
};
use panels::{DomainCommand, GameText, HostWindowId, OrderedCommand, PublicationRoot};
use std::{
    collections::BTreeMap,
    ffi::CStr,
    sync::{Arc, Mutex},
};

const MAX_NAMING_WINDOWS: usize = 256;
use eu4_harmony_core_native::objects::campaign::functions::STEP_RNG;
const SUBJECT: usize = 0x28;
const FEMALE: usize = 0x74;
const EDIT_BOX: usize = 0xb8;
const READ_TEXT: usize = 0x98;
const SET_TEXT: usize = 0x80;
const SELECTED: usize = 0x460;
const REGIONS: usize = 0x478;
const REGION_NAME: usize = 0x18;
const EMPTY_ACTION: usize = 0x1cb89f8;
const SAMPLE: GameFunction<6> = GameFunction::at(0x3146f0);
const REGION_ENTRY: GameFunction<3> = GameFunction::at(0x8d25c0);
static PREPARE: CheckedCall<1> = CheckedCall::direct(0x8c61b7, "e8 e4 f6 c6 00", "Prepare the heir name editor");
static REFRESH: CheckedCall<1> = CheckedCall::direct(0x8d1d45, "e8 66 2e c6 00", "Refresh the heir name editor");

pub(super) type Names = Option<Arc<Source>>;
pub(super) struct Source {
    root: PublicationRoot,
    target: Target,
}
enum Target {
    Colony(ProvinceId),
    Subject { subject: Tag, colonial: bool },
    Heir { initial: GameText },
}

fn province(m: &Memory, message: usize) -> Result<Option<ProvinceId>> {
    let mut param = m.ptr(message + HEAD)?;
    let mut province = None;
    for _ in 0..MAX_PARAMETERS {
        if param == 0 {
            return Ok(province);
        }
        if game_string::read(m, param)? == b"PROVINCE_ID" {
            let value = game_string::text_address(m, param + VALUE)?;
            province = ProvinceId::new(PARSE.call(m, [value])? as u32);
        }
        param = m.ptr(param + NEXT)?;
    }
    Err("too many colony parameters".into())
}

fn text(bytes: Vec<u8>) -> Result<GameText> {
    GameText::from_vec(bytes).map_err(|_| "name exceeds game text capacity".into())
}

fn heir(m: &Memory, viewer: Tag) -> Result<Option<Target>> {
    let manager = CountryManager::current(m)?.ok_or("missing country manager")?;
    let index = i32::from(viewer.index());
    if !(0..manager.count(m)?).contains(&index) {
        return Ok(None);
    }
    let country = manager.list(m)?.ok_or("missing country list")?.get(m, index as usize)?.ok_or("missing country")?;
    let Some(_) = country.heir(m)? else { return Ok(None) };
    let initial = text(names::heir_name(m, country).map_err(|e| format!("cannot read heir name: {e:?}"))?)?;
    Ok(Some(Target::Heir { initial }))
}

fn draw(current: &GameText, mut next: impl FnMut() -> Result<Vec<u8>>) -> Result<GameText> {
    for attempt in 0..=0x31 {
        let candidate = next()?;
        if candidate != current.as_bytes() || attempt == 0x31 {
            return text(candidate);
        }
    }
    unreachable!()
}

pub(in crate::drawing) fn sample(m: &Memory, ctx: &eu4_harmony_core_world::World, current: &GameText) -> Result<GameText> {
    let country = eu4_harmony_core_world::country(m, ctx, ctx.player.seen_as()).map_err(|e| e.message)?;
    let person = country.heir(m)?.ok_or("missing heir")?;
    let female = usize::from(m.u8(person.addr() + FEMALE)?);
    draw(current, || {
        let seed = STEP_RNG.call(m, [ctx.world.addr() + 0x80])? as u32;
        let (_, candidate) = game_string::written(m, |out| SAMPLE.call(m, [country.addr(), out, seed as usize, female, 0, 1]))?;
        Ok(candidate)
    })
}

pub(super) fn resolve(m: &Memory, msg: usize, kind: i32, viewer: Tag, foreign_colony: bool) -> Result<Names> {
    let target = match kind {
        3 if !foreign_colony => province(m, msg)?.map(Target::Colony),
        4 | 5 => {
            let subject = Tag(m.u64(msg + SUBJECT)?);
            subject.valid().then_some(Target::Subject { subject, colonial: kind == 4 })
        }
        6 => heir(m, viewer)?,
        _ => None,
    };
    let Some(target) = target else { return Ok(None) };
    let Some(root) = WORLD_EXECUTOR.active_context().map(|c| c.root()).filter(|r| r.viewer.seen_as() == viewer) else { return Ok(None) };
    Ok(Some(Arc::new(Source { root, target })))
}

static WINDOWS: Mutex<BTreeMap<HostWindowId, Arc<Source>>> = Mutex::new(BTreeMap::new());

pub(super) fn remember(window: usize, names: &Names) -> Result<()> {
    let Some(source) = names else { return Ok(()) };
    if !panels::ordered_root().is_some_and(|r| r.same_context(&source.root)) {
        return Err("expired naming context".into());
    }
    let mut windows = WINDOWS.lock().unwrap();
    if windows.len() >= MAX_NAMING_WINDOWS {
        return Err("too many naming windows".into());
    }
    windows.insert(HostWindowId::from_addr(window), source.clone());
    Ok(())
}

pub(super) fn clear() {
    WINDOWS.lock().unwrap().clear();
}

fn edit_box(m: &Memory, at: usize, label: &CStr) -> Result<GuiEditBox> {
    let window = m.ptr(at + GuiDialog::WINDOW)?;
    let field = m.call(m.vslot(window, EDIT_BOX)?, &[window, label.as_ptr() as usize])?;
    GuiEditBox::from_addr(field).ok_or_else(|| "missing name editor".into())
}

fn read(m: &Memory, field: GuiEditBox) -> Result<GameText> {
    let editor = field.editor().addr();
    text(game_string::read(m, m.call(m.vslot(editor, READ_TEXT)?, &[editor])?)?)
}

fn set(m: &Memory, field: GuiEditBox, name: &GameText) -> Result<()> {
    let editor = field.editor().addr();
    game_string::with_string(m, name.as_bytes(), |s| m.call(m.vslot(editor, SET_TEXT)?, &[editor, s]))?;
    REFRESH.target().call(m, [field.addr()])?;
    Ok(())
}

fn region(m: &Memory, window: usize) -> Result<GameText> {
    let selected = m.u64(window + SELECTED)?;
    let mut entry = [0usize; 2];
    REGION_ENTRY.call(m, [window + REGIONS, entry.as_mut_ptr() as usize, std::ptr::from_ref(&selected) as usize])?;
    if entry[0] == 0 || entry[1] != 0 {
        return Ok(GameText::empty());
    }
    text(game_string::read(m, entry[0] + REGION_NAME)?)
}

pub(in crate::drawing) fn apply_sample(m: &Memory, window: HostWindowId, root: PublicationRoot, name: &GameText) -> Result<()> {
    if WINDOWS.lock().unwrap().get(&window).is_some_and(|s| matches!(s.target, Target::Heir { .. }) && s.root.same_context(&root)) {
        set(m, edit_box(m, window.addr(), c"Line3")?, name)?;
        panels::scene_changed();
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Request {
    Place,
    Region,
    Heir,
    Sample,
}

fn handle(m: &Memory, at: usize, request: Request) -> Result<()> {
    let id = HostWindowId::from_addr(at);
    let Some(source) = WINDOWS.lock().unwrap().get(&id).cloned() else { return Ok(()) };
    let root = source.root;
    if !panels::ordered_root().is_some_and(|r| root.same_context(&r)) {
        return Ok(());
    }
    let read_name = |key| read(m, edit_box(m, at, key)?);
    let change = match (request, &source.target) {
        (Request::Place, Target::Colony(province)) => Rename::Colony { province: *province, name: read_name(c"Title")? },
        (Request::Place, Target::Subject { subject, .. }) => Rename::Subject { subject: *subject, name: read_name(c"Line2")? },
        // The native destructor gates this call on the expansion and kind.
        (Request::Region, Target::Subject { subject, colonial: true }) => Rename::Region { subject: *subject, name: region(m, at)? },
        (Request::Heir, Target::Heir { .. }) => Rename::Heir { name: read_name(c"Line3")? },
        (Request::Sample, Target::Heir { .. }) => {
            return panels::submit_input(root, panels::InputPayload::SampleHeirName { window: id, current: read_name(c"Line3")? })
        }
        _ => return Ok(()),
    };
    let Some(actor) = root.viewer.acting_country() else { return Ok(()) };
    if change.valid() {
        let command = DomainCommand::Dialogs(dialogs::Command::Name(change));
        panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: Some(actor), command }]).map_err(|e| format!("name refused: {e:?}"))?;
    }
    Ok(())
}

macro_rules! request {
    ($name:ident, $request:ident) => {
        replace_hook! { $name(ctx) => {
            // Destruction may follow revocation of the display context.
            // The native colony handler would dereference the cleared pointer.
            if !panels::ordered_mode() {
                return Replace::Original;
            }
            if panels::on_gui_thread() {
                if let Err(e) = handle(&hooked_memory(), ctx.rcx, Request::$request) {
                    log_once!("drawing: cannot use message name: {e}");
                }
            }
            Replace::Return
        }}
    };
}
request!(PLACE, Place);
request!(REGION, Region);
request!(HEIR, Heir);
request!(RANDOM_NAME, Sample);

mid_hook! {
    SUBJECT_VIEWER(ctx) -> Native = 0x8c2af4, Compare = 0x8c2b16 => {
        if let Some(viewer) = messages::active(|v| v.viewer) {
            ctx.rcx = viewer.0 as usize;
            Exit::Compare
        } else {
            let m = hooked_memory();
            ctx.rcx = m.ptr(m.at(WORLD)).unwrap_or_default();
            Exit::Native
        }
    }
}
mid_hook! {
    COLONY(ctx) -> Native = 0x8cc6d8, Store = 0x8cc6fb => {
        if messages::active(|_| ()).is_some() {
            ctx.rax = 0;
            Exit::Store
        } else {
            let m = hooked_memory();
            ctx.rsi = m.ptr(m.at(WORLD)).unwrap_or_default();
            Exit::Native
        }
    }
}
mid_hook! {
    INITIAL_NAME(ctx) -> Native = 0x8c6159, Continue = 0x8c62a2 => {
        let m = hooked_memory();
        if let Some(name) = messages::active(|v| match v.names.as_ref().map(|s| &s.target) {
            Some(Target::Heir { initial, .. }) => initial.clone(),
            _ => GameText::empty(),
        }) {
            let result = edit_box(&m, ctx.r12, c"Line3").and_then(|field| {
                PREPARE.target().call(&m, [field.addr()])?;
                set(&m, field, &name)
            });
            if let Err(e) = result {
                log_once!("drawing: cannot show heir name: {e}");
            }
            Exit::Continue
        } else {
            ctx.rax = m.ptr(m.at(WORLD)).unwrap_or_default();
            Exit::Native
        }
    }
}
mid_hook! {
    DESTROY(ctx) -> Continue = 0x8cc270 => {
        ctx.rsi = hooked_memory().at(EMPTY_ACTION);
        let id = HostWindowId::from_addr(ctx.rbx);
        super::stored::forget_window(id);
        WINDOWS.lock().unwrap().remove(&id);
        if panels::uses_ordered_inputs() {
            actions::release_window_pause_hold(id);
        }
        Exit::Continue
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0x8d1310, "48 89 5c 24 18 48 89 74 24 20 55 57 41 54 41 56", "Submit colony and subject names", &PLACE),
        Point::replace_hook(0x8d1690, "48 89 5c 24 08 48 89 6c 24 20 56 57 41 56 48 83 ec 50", "Submit colonial region names", &REGION),
        Point::replace_hook(0x8d18a0, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "Submit heir names", &HEIR),
        Point::replace_hook(0x8d1b80, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Order a new heir name", &RANDOM_NAME),
        Point::mid_hook_after_call(0x8cc269, "48 8d 35 88 c7 3e 01", "Retire message window state", &DESTROY).uses(&[EMPTY_ACTION]),
        Point::keep(0x8cc270, "48 89 b3 30 05 00 00", "Release message window actions"),
        Point::mid_hook_after_call(0x8c6152, "48 8b 05 1f 9d a7 01", "Fill the heir name from the message", &INITIAL_NAME).uses(&[WORLD]),
        Point::keep(0x8c6159, "80 b8 66 1e 00 00 07", "Native heir viewer"),
        Point::keep(0x8c62a2, "49 8b 94 24 c8 01 00 00", "Continue after setting the heir name"),
        Point::mid_hook_after_call(0x8c2aed, "48 8b 0d 84 d3 a7 01", "Use the viewer of the subject message", &SUBJECT_VIEWER).uses(&[WORLD]),
        Point::keep(0x8c2af4, "80 b9 66 1e 00 00 07", "Native subject viewer"),
        Point::keep(0x8c2b16, "48 8b 86 f0 01 00 00", "Compare the subject message recipient"),
        Point::mid_hook_after_call(0x8cc6d1, "48 8b 35 a0 37 a7 01", "Keep the colony identity outside the window", &COLONY).uses(&[WORLD]),
        Point::keep(0x8cc6d8, "48 83 7f 18 10", "Native colony lookup"),
        Point::keep(0x8cc6fb, "49 89 86 a8 05 00 00", "Clear the colony pointer").uses(&[0x5a8]),
        Point::keep(0x8d1bef, "48 8b 85 98 12 00 00 44 0f b6 70 74", "Heir and sex for names").uses(&[Country::HEIR, FEMALE]),
        Point::keep(0x8d1bfb, "49 8b 48 08 48 8b 01 48 8d 15 4f f0 3e 01 ff 90 b8 00 00 00", "Name editor lookup").uses(&[GuiDialog::WINDOW, EDIT_BOX]),
        Point::keep(0x8d1ce0, "48 8d 8e c8 00 00 00 48 8b 01 ff 90 98 00 00 00", "Read the name editor").uses(&[GuiEditBox::EDITOR, READ_TEXT]),
        Point::keep(0x8d1d2d, "48 8d 8e c8 00 00 00 48 8b 01 48 8d 54 24 30 ff 90 80 00 00 00", "Set the name editor").uses(&[GuiEditBox::EDITOR, SET_TEXT]),
        Point::keep(
            0x8d1709,
            "48 8b 87 60 04 00 00 48 89 44 24 78 48 8d 8f 78 04 00 00 4c 8d 44 24 78 48 8d 54 24 20 e8 95 0e 00 00 48 8b 10 48 83 c2 18",
            "Selected colonial region and its name",
        )
        .uses(&[SELECTED, REGIONS, REGION_NAME]),
        Point::keep(REGION_ENTRY, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Find the selected colonial region"),
        Point::keep(0x8d2694, "49 89 06 41 c6 46 08 00", "Existing colonial region entry").uses(&[8]),
        Point::keep(STEP_RNG, "48 89 5c 24 08 8b 91 c0 09 00 00 48 8b d9 85 d2", "Step the world generator"),
        Point::keep(0x8d1c37, "48 83 e9 80 e8 70 55 bf 00", "World generator for an heir name"),
        Point::keep(0x8d1d22, "ff c7 83 ff 32 0f 8c 03 ff ff ff", "Retry up to fifty draws"),
        Point::keep(SAMPLE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "Choose an heir name using a supplied seed"),
        Point::keep(0x8d1c40, "c6 44 24 28 01 45 0f b6 ce 44 8b c0 48 8d 54 24 50 48 8b cd e8 97 2a a4 ff", "Country name selection arguments"),
        PREPARE.point(),
        REFRESH.point(),
        Point::keep(0x8c0bae, "49 8b 55 10", "Message parameter list").uses(&[HEAD]),
        Point::keep(0x8cc6e5, "e8 ee c8 17 01", "Parse the colony number").uses(const { &[PARSE.rva()] }),
        Point::keep(0x8c0bc4, "49 8b 4d 28", "Message subject").uses(&[SUBJECT]),
        Point::keep(0x8cdbd1, "48 8b 5b 60 48 85 db", "Next colony parameter").uses(&[NEXT]),
        Point::keep(0x8cc676, "48 8d 7b 20", "Colony parameter value").uses(&[VALUE]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn heir_draws_stop_at_the_first_difference_or_the_fiftieth_equal_name() {
        let current = GameText::from_bytes(b"Anne").unwrap();
        for first in [1, 4, 50, 51] {
            let mut count = 0;
            let name = draw(&current, || {
                count += 1;
                Ok(if first == count { b"Mary" } else { b"Anne" }.to_vec())
            })
            .unwrap();
            assert_eq!(count, first.min(50));
            assert_eq!(name.as_bytes(), if first <= 50 { b"Mary" } else { b"Anne" });
        }
    }
}
