//! GUI-only list ownership. Native buckets own their entries and detach the
//! list before deleting them. Projected entries belong to the list itself.
mod recall;
mod rows;
use super::lists::{self, DETACH, ENTRY_INTERFACE, HIDE_ENTRY, SCROLLBAR, SLIDER, VALUE};
use super::{gui_idler_addr, next_input_serial, on_gui_thread, uses_ordered_inputs, widgets::WidgetPass, with_interface_session};
use crate::{
    drawing::{
        alerts,
        publication::{
            world_executor, AlertAction, BindingLifetime, GameText, InputPayload, OrderedCommand, OrderedInput, OutlinerRowKey, PressStamp, Publication,
            PublicationRoot,
        },
        TooltipContent,
    },
    input::GuiPos,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    hooked_memory,
    memory::Memory,
    mid_hook,
    objects::{campaign::globals::WORLD, gui::functions, list, GuiListBox, GuiWindow},
    points::{GameFunction, Point},
    replace_hook,
};

use eu4_harmony_core_world::domain::outliner::{Open, OutlinerCategory, Row, Target, CATEGORIES};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
};

const MAX_HEIGHT: usize = 8;
const FOOTER: usize = 0x4a8;
const LIST: usize = 0x4b0;
const ENTRY_SIZE: usize = 0x28;
const LIST_POSITION: usize = 0x98;
const REFRESH_FOOTER: usize = 0x108;
const CONTENT_SIZE: GameFunction<2> = GameFunction::at(0x10c0320);
const RESIZE: GameFunction<2> = GameFunction::at(0x6ed370);
const MOVE_FOOTER: GameFunction<2> = GameFunction::at(0x1585d10);
pub(super) const OUTLINER: usize = 0x1418;
const MANAGER: usize = 0x58;

const RIGHT_CLICK: usize = eu4_harmony_core_native::objects::gui::GuiButton::RIGHT_CLICK;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Identity {
    Header(OutlinerCategory),
    Item(OutlinerRowKey),
}

struct Entry {
    native: usize,
    root: usize,
    identity: Identity,
    position: usize,
    button: usize,

    lifetime: BindingLifetime,
    text: Option<GameText>,
    value: Option<GameText>,
    frame: Option<u8>,
    action: Option<Open>,
}
#[derive(Default)]
struct Display {
    root: Option<PublicationRoot>,
    list: usize,
    entries: Vec<Entry>,
}

// DETACH invalidates native entries and presses, but the game's buckets
// keep their order across viewers until the world is replaced.
struct History {
    root: PublicationRoot,
    headers: Vec<OutlinerCategory>,
    estates: Vec<Identity>,
}

impl History {
    fn next(root: PublicationRoot, enabled: Vec<OutlinerCategory>, estate_ids: &[Identity], relink: bool) -> Self {
        HISTORY.with_borrow(|history| {
            let old = history.as_ref().filter(|h| h.root.incarnation == root.incarnation);
            let (headers, estates) = match old {
                _ if relink => (enabled, Vec::new()),
                Some(h) => {
                    let switched = h.root.viewer != root.viewer;
                    let keep_estates = enabled.contains(&OutlinerCategory::Estates)
                        && (!switched || (!h.estates.is_empty() && estate_ids.iter().any(|id| h.estates.contains(id))));
                    let estates = if keep_estates { h.estates.clone() } else { Vec::new() };
                    (display_order(&enabled, h.headers.clone(), switched, keep_estates), estates)
                }
                None => (display_order(&enabled, Vec::new(), false, false), Vec::new()),
            };
            Self { root, headers, estates }
        })
    }
}
#[derive(Clone, Copy)]
pub(super) struct Held {
    stamp: PressStamp,
    button: usize,
    right: bool,
    key: OutlinerRowKey,
}

thread_local! {
    static RELINK_PENDING: Cell<bool> = const { Cell::new(false) };
    static DISPLAY: RefCell<Display> = RefCell::new(Display::default());
    static HISTORY: RefCell<Option<History>> = const { RefCell::new(None) };
    static HELD: Cell<Option<Held>> = const { Cell::new(None) };
}
// The repair observer can detach the view during world teardown.
static OWNED: AtomicUsize = AtomicUsize::new(0);

fn ordered() -> bool {
    on_gui_thread() && uses_ordered_inputs()
}

pub(super) fn reset() {
    HISTORY.take();
    clear_display();
}

fn clear_display() {
    // EMPTY still needs OWNED to retire the list's native rows.
    DISPLAY.take();
    RELINK_PENDING.set(false);
    HELD.take();
}

fn retire(m: &Memory, list: usize) -> Result<bool> {
    if list == 0 || OWNED.compare_exchange(list, 0, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return Ok(false);
    }
    clear_display();
    functions::LIST_CLEAR.call(m, [list])?;
    Ok(true)
}

replace_hook! {
    EMPTY(ctx) => {
        if retire(&hooked_memory(), ctx.rcx).unwrap_or(false) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

replace_hook! {
    REFRESH(ctx) => {
        let m = hooked_memory();
        if !ordered() {
            if let Ok(list) = m.ptr(ctx.rcx + LIST) {
                let _ = retire(&m, list);
            }
            return Replace::Original;
        }
        let owner = ctx.rcx;
        with_interface_session(
            |p| {
                if let Err(e) = project(&m, owner, p) {
                    log_once!("drawing: outliner projection failed: {e}");
                }
            },
            || (),
        );
        Replace::Return
    }
}
replace_hook! {
    RELINK(ctx) => {
        if ordered() {
            RELINK_PENDING.set(true);
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

mid_hook! {
    REMOVE_MP(ctx) -> Native = 0x1290476, Remove = 0x129047f => {
        if ordered() {
            return Exit::Remove;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    OMIT_MP(ctx) -> Native = 0x12904fe, Skip = 0x12905b8 => {
        if ordered() {
            return Exit::Skip;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    CHECKBOX(ctx) -> Native = 0x128be3f, Local = 0x128be46 => {
        let idler = gui_idler_addr();
        if ordered() && idler != 0 {
            ctx.rdx = idler;
            return Exit::Local;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    HEADER(ctx) -> Native = 0x12ad96a, Local = 0x12ad971 => {
        let idler = gui_idler_addr();
        if ordered() && idler != 0 {
            ctx.rdx = idler;
            return Exit::Local;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}

struct Desired<'a> {
    identity: Identity,
    position: usize,
    title: &'a GameText,
    row: Option<&'a Row>,
}
pub(in crate::drawing) fn prepare(m: &Memory, idler: usize, p: &Publication) -> Result<()> {
    let owner = m.ptr(idler + OUTLINER)?;
    if owner != 0 {
        project(m, owner, p)?;
    }
    Ok(())
}

pub(in crate::drawing) fn bound(binding: BindingLifetime) -> bool {
    DISPLAY.with_borrow(|d| d.list == OWNED.load(Ordering::Acquire) && d.entries.iter().any(|e| e.lifetime == binding))
}

fn project(m: &Memory, owner: usize, p: &Publication) -> Result<()> {
    let idler = gui_idler_addr();
    if idler == 0 || m.ptr(idler + OUTLINER)? != owner || m.u8(m.ptr(owner)? + GuiWindow::OPEN)? == 0 {
        return Ok(());
    }
    let list = m.ptr(owner + LIST)?;
    let manager = m.ptr(idler + MANAGER)?;
    if list == 0
        || manager == 0
        || m.vslot(list, GuiListBox::ADD)? != m.at(functions::LIST_ADD)
        || m.vslot(list, GuiListBox::CLEAR)? != m.at(functions::LIST_CLEAR)
        || m.vslot(list, 0x48)? != m.at(DETACH)
    {
        return Ok(());
    }
    let mut wanted = Vec::new();
    let mut history = None;
    if let Some(out) = p.outliner.as_deref() {
        let mut enabled = Vec::new();
        for i in 0..0x1a {
            let at = owner + i * 0x28;
            if m.u8(at + 0x39)? == 0 {
                continue;
            }
            let id = m.u8(at + 0x18)?;
            let Some(&category) = CATEGORIES.iter().find(|&&c| c as u8 == id) else {
                continue;
            };
            if !out.get(category).rows.is_empty() && !enabled.contains(&category) {
                enabled.push(category);
            }
        }
        let estate_ids: Vec<Identity> = out.get(OutlinerCategory::Estates).rows.iter().map(|r| Identity::Item(r.key)).collect();
        let mut next = History::next(p.root(), enabled, &estate_ids, RELINK_PENDING.take());
        let previous = std::mem::take(&mut next.estates);
        for &category in &next.headers {
            let bucket = out.get(category);
            wanted.push(Desired { position: 0, identity: Identity::Header(category), title: &bucket.title, row: None });
            let start = wanted.len();
            for (position, row) in bucket.rows.iter().enumerate() {
                wanted.push(Desired { position, identity: Identity::Item(row.key), title: &row.label, row: Some(row) });
            }
            if category == OutlinerCategory::Estates {
                retain_estates(&previous, &mut wanted[start..]);
                next.estates.extend(wanted[start..].iter().map(|row| row.identity));
            }
        }
        history = Some(next);
    } else if p.root().viewer.acting_country().is_none() {
        // An observer without a country has no published outliner. A missing
        // capture for a player, however, must not discard the last order.
        history = Some(History::next(p.root(), Vec::new(), &[], false));
    }
    rows::apply(m, owner, list, manager, p.root(), wanted)?;
    if history.is_some() {
        HISTORY.set(history);
    }
    Ok(())
}

// Changing only the localized name updates the text in place. A membership
// change triggers a new sort. Keep the publication index for live hit tests.
fn retain_estates(previous: &[Identity], wanted: &mut [Desired<'_>]) {
    if previous.len() != wanted.len() || previous.iter().zip(wanted.iter()).all(|(old, row)| *old == row.identity) {
        return;
    }
    let slots: HashMap<_, _> = previous.iter().copied().enumerate().map(|(i, id)| (id, i)).collect();
    if wanted.iter().all(|row| slots.contains_key(&row.identity)) {
        wanted.sort_by_key(|row| slots[&row.identity]);
    }
}

// The regular refresh short-circuits on the first changed province bucket.
// It then processes the country buckets in the same pass. Later passes
// append each newly populated bucket after the existing headers. A full
// relink, by contrast, walks the configuration slots in order.
fn display_order(enabled: &[OutlinerCategory], mut previous: Vec<OutlinerCategory>, switched: bool, keep_estates: bool) -> Vec<OutlinerCategory> {
    use OutlinerCategory::*;
    const PROVINCE_PASS: &[OutlinerCategory] = &[
        Provinces,
        Sieges,
        EnemySieges,
        Combats,
        NavalCombat,
        ArmyRecruitments,
        NavyRecruitments,
        Colonies,
        ColonistsEnroute,
        BuildingConstructions,
        MissionaryConstructions,
        CultureConstructions,
        CoreConstructions,
        CentralizeState,
        GreatProjects,
    ];
    let first_change = PROVINCE_PASS.iter().find(|c| previous.contains(c) != enabled.contains(c)).copied();
    previous.retain(|c| enabled.contains(c) && (!switched || (*c == Estates && keep_estates)));
    for c in first_change.into_iter().chain(enabled.iter().copied().filter(|c| !PROVINCE_PASS.contains(c))).chain(PROVINCE_PASS.iter().copied()) {
        if enabled.contains(&c) && !previous.contains(&c) {
            previous.push(c);
        }
    }
    previous
}

pub(in crate::drawing) fn press(button: usize, right: bool) {
    HELD.set(capture(button, right));
}

pub(super) fn capture(button: usize, right: bool) -> Option<Held> {
    DISPLAY.with_borrow(|d| {
        if button == 0 || d.list != OWNED.load(Ordering::Acquire) {
            return None;
        }
        let entry = d.entries.iter().find(|e| e.button == button)?;
        let Identity::Item(key) = entry.identity else {
            return None;
        };
        let stamp = world_executor().capture_press(entry.lifetime)?;
        Some(Held { button, right, key, stamp })
    })
}

fn live<'a>(p: &'a Publication, d: &Display, e: &Entry) -> Option<&'a Row> {
    if d.list != OWNED.load(Ordering::Acquire) || !d.root?.same_context(&p.root()) {
        return None;
    }
    let Identity::Item(key) = e.identity else {
        return None;
    };
    let bucket = p.outliner.as_ref()?.get(key.category);
    bucket.rows.get(e.position).filter(|row| row.key == key && Some(row.left) == e.action)
}

fn release(m: &Memory, button: usize, right: bool) {
    if !ordered() {
        return;
    }
    if let Some(held) = HELD.take() {
        release_held(m, button, right, held);
    }
}

pub(super) fn release_held(m: &Memory, button: usize, right: bool, held: Held) {
    if held.button != button || held.right != right {
        return;
    }
    with_interface_session(
        |p| {
            let Some((row, binding)) = DISPLAY.with_borrow(|d| {
                let entry = d.entries.iter().find(|e| e.button == button)?;
                if entry.identity != Identity::Item(held.key) || !world_executor().validate_press(held.stamp, entry.lifetime) {
                    return None;
                }
                Some((live(p, d, entry)?, entry.lifetime))
            }) else {
                return;
            };
            let Some(actor) = p.player().actor_country else {
                return;
            };
            if right {
                let Some(order) = row.right else {
                    return;
                };
                let root = p.root();
                let command = OrderedCommand::Outliner { actor, key: row.key, order };
                if let Some(prompt) = &row.confirmation {
                    if let Err(error) = recall::show(m, root, command, prompt) {
                        log_once!("drawing: cannot show diplomat recall: {error}");
                    }
                    return;
                }
                let payload = InputPayload::Command { binding, command };
                let input = OrderedInput::new(next_input_serial(), root.session, root.incarnation, root.viewer_serial, payload).with_press(held.stamp);
                let retry = input.clone();
                if let Err(e) = super::GuiInputs::submit(
                    root,
                    input.serial,
                    || world_executor().submit(input),
                    move |_, _, _| {
                        let valid = with_interface_session(
                            |p| {
                                DISPLAY.with_borrow(|d| {
                                    d.entries
                                        .iter()
                                        .find(|e| e.lifetime == binding && e.button == button)
                                        .and_then(|e| live(p, d, e))
                                        .is_some_and(|row| row.key == held.key && row.right == Some(order))
                                })
                            },
                            || false,
                        );
                        if !bound(binding) || valid != Some(true) {
                            return Err(super::SubmitRefusal::Expired);
                        }
                        world_executor().submit(retry.clone()).map(drop)
                    },
                ) {
                    log_once!("drawing: outliner command skipped: {e:?}");
                }
                return;
            }
            let idler = gui_idler_addr();
            let action = match row.left {
                Open::Province(id) => AlertAction::SelectProvince(id),
                Open::Center(id) => AlertAction::CenterProvince(id),
                Open::Trade(id) => AlertAction::OpenTradeNode(id),
                Open::Unit(id) => AlertAction::CycleUnits(Box::new([id])),
                Open::Diplomacy(tag) => AlertAction::Diplomacy(tag),
                Open::Page(page) => AlertAction::CountryPage(page),
                Open::Enable(slot) => {
                    if let Err(e) = alerts::enable(m, idler, slot) {
                        log_once!("drawing: cannot restore alert: {e}");
                    }
                    return;
                }
            };
            if let (Target::Diplomat { province, .. }, Open::Diplomacy(_)) = (row.key.target, row.left) {
                alerts::dispatch(m, idler, held.stamp, AlertAction::CenterProvince(province));
            }
            alerts::dispatch(m, idler, held.stamp, action);
            if let (Target::Envoy { province, .. } | Target::Available { province, .. }, Open::Trade(_)) = (row.key.target, row.left) {
                alerts::dispatch(m, idler, held.stamp, AlertAction::CenterProvince(province));
            }
        },
        || (),
    );
}

replace_hook! {
    LEFT(ctx) => {
        let m = hooked_memory();
        if let Ok(button) = m.ptr(ctx.rdx) {
            if super::actions::panel_signal(super::DisplayedObjectId::from_addr(button)) {
                return Replace::Return;
            }
            if HELD.get().is_some() {
                release(&m, button, false);
            }
        }
        Replace::Original
    }
}
replace_hook! {
    RIGHT(ctx) => {
        if HELD.get().is_some() {
            release(&hooked_memory(), ctx.rdx, true);
        }
        Replace::Original
    }
}

pub(in crate::drawing) fn owns_button(hit: usize) -> bool {
    DISPLAY.with_borrow(|d| d.entries.iter().any(|e| e.button == hit))
}

pub(in crate::drawing) fn tooltips(p: &Publication, only: Option<usize>, mut add: impl FnMut(usize, TooltipContent)) {
    DISPLAY.with_borrow(|d| {
        for entry in &d.entries {
            if entry.button == 0 || only.is_some_and(|hit| entry.button != hit) {
                continue;
            }
            if let Some(row) = live(p, d, entry) {
                add(
                    entry.button,
                    TooltipContent {
                        main: row.tooltip.as_bytes().to_vec(),
                        delayed: row.delayed.as_bytes().to_vec(),
                        flags: [0; 4],
                        position: GuiPos::new(0, 0),
                    },
                );
            }
        }
    });
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x152df2c, "48 8b 01 ba 01 00 00 00 ff 10", "Destroy the detached list entry"),
        Point::keep(0x1290bab, "48 8b 43 38 48 8d 4b 38 48 8d 54 24 58 ff 50 28", "Measure an outliner entry").uses(&[ENTRY_INTERFACE, ENTRY_SIZE]),
        Point::keep(0x15319a7, "4c 8b 37", "Read the row interface from the list node"),
        Point::keep(0x15319c5, "49 8b 06 49 8b ce ff 50 60 48 8b 7f 10", "Hide a row and advance to the next node").uses(&[HIDE_ENTRY, list::NEXT]),
        Point::keep(CONTENT_SIZE, "40 55 57 41 56 48 83 ec 20 33 ff 4c 8b f2 48 8b e9", "Measure list contents"),
        Point::keep(RESIZE, "48 89 5c 24 18 48 89 54 24 10 57 48 83 ec 30", "Resize the list and update its scroll range"),
        Point::keep(MOVE_FOOTER, "48 89 54 24 10 53 48 83 ec 20 8b 44 24 38 48 8b d9", "Position the outliner footer"),
        Point::keep(0x1290c48, "48 8b 9e a8 04 00 00 48 83 c1 08 48 8b 01 ff 90 98 00 00 00", "Read the footer and list position").uses(&[
            FOOTER,
            GuiListBox::ELEMENT,
            LIST_POSITION,
        ]),
        Point::keep(0x1290c95, "8b 46 08 83 c0 fa 03 d0", "Inset the footer by six at maximum height").uses(&[MAX_HEIGHT]),
        Point::keep(0x1290ca9, "48 8b 8e a8 04 00 00 48 8b 01 ff 90 08 01 00 00", "Refresh the repositioned footer").uses(&[FOOTER, REFRESH_FOOTER]),
        Point::method(eu4_harmony_core_native::objects::gui::classes::LIST_BOX, 0x48, DETACH.rva(), "Detach outliner entries without destroying them"),
        Point::replace_hook(0x128cd30, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "Project the published outliner", &REFRESH),
        Point::replace_hook(0x1290aa0, "48 89 5c 24 20 55 56 57 41 56 41 57 48 83 ec 20", "Keep native buckets out of the projected list", &RELINK),
        Point::replace_hook(DETACH, "48 89 74 24 10 57 48 83 ec 20 48 8b f9 33 f6", "Release owned entries before the native list detaches", &EMPTY),
        Point::mid_hook(0x129046f, "48 8b 05 02 fa 0a 01", "Omit existing multiplayer configuration rows", &REMOVE_MP),
        Point::keep(0x1290476, "83 b8 60 0a 00 00 01", "Native multiplayer configuration test"),
        Point::keep(0x129047f, "48 8b 06 48 8b ce", "Remove the multiplayer entry"),
        Point::mid_hook(0x12904f7, "48 8b 05 7a f9 0a 01", "Skip the multiplayer category in single player", &OMIT_MP),
        Point::keep(0x12904fe, "83 b8 60 0a 00 00 01", "Native multiplayer category test"),
        Point::keep(0x12905b8, "ff c3 83 fb 1a", "Advance the configuration iterator"),
        Point::mid_hook(0x128be38, "48 8b 05 39 40 0b 01", "Use the GUI manager to create a checkbox", &CHECKBOX),
        Point::keep(0x128be3f, "48 8b 90 00 1e 00 00", "Native checkbox owner"),
        Point::keep(0x128be46, "4c 8d 45 17", "Checkbox template"),
        Point::mid_hook(0x12ad963, "48 8b 05 0e 25 09 01", "Use the GUI manager to create a header", &HEADER),
        Point::keep(0x12ad96a, "48 8b 90 00 1e 00 00", "Native header owner"),
        Point::keep(0x12ad971, "4c 8d 44 24 20", "Header template"),
        Point::keep(0x12ad976, "48 8b 52 58", "Outliner GUI manager").uses(&[MANAGER]),
        Point::replace_hook(0x1593260, "48 89 5c 24 08 57 48 83 ec 60 48 8b da 48 8b f9 48 8b 49 20", "Dispatch a projected row click", &LEFT),
        Point::replace_hook(0x15935b0, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 48 8b fa", "Dispatch a projected row right click", &RIGHT),
        Point::keep(0x1592db3, "80 bf 61 01 00 00 00", "Button accepts right clicks").uses(&[RIGHT_CLICK]),
        Point::keep(0x1592eac, "e8 ff 06 00 00", "Dispatch the released right button"),
        Point::keep(0x159327f, "48 8b 13", "Read the button from the click record"),
        Point::keep(0x1592f9e, "e8 bd 02 00 00", "Dispatch a button shortcut"),
        Point::keep(0x1593e1c, "e8 3f f4 ff ff", "Dispatch the released left button"),
        Point::keep(0x814af0, "e8 3b 82 a7 00", "Regular outliner refresh"),
        Point::keep(0x1290a4e, "e9 dd c2 ff ff", "Outliner refresh on open"),
        Point::keep(0x1298b80, "48 89 54 24 10 55 57 41 56 41 57 48 83 ec 28", "Append a native category and header"),
        Point::keep(0x1298fc0, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 20", "Native bucket sort"),
        Point::keep(
            0x1437940,
            "40 53 48 83 ec 20 48 8b 99 48 06 00 00 80 bb d7 11 00 00 00 0f 94 c1 88 8b d7 11 00 00 48 8b 05 84 44 ff 00 88 88 88 02 00 00",
            "Local outliner toggle and settings",
        )
        .uses(&[0x11d7, 0x288]),
        Point::keep(0x1437976, "48 8b 83 18 14 00 00", "GUI outliner").uses(&[OUTLINER]),
        Point::keep(0x128cd8c, "44 38 a0 f5 00 00 00", "Outliner visibility").uses(&[GuiWindow::OPEN]),
        Point::keep(0x128cd7f, "48 8b 89 b0 04 00 00", "Outliner list").uses(&[LIST]),
        Point::keep(0x1290af4, "48 8d 0c 80 48 8d 1c cd 00 00 00 00", "Outliner category stride"),
        Point::keep(0x128c19a, "c6 44 d0 39 01", "Requested category visibility").uses(&[0x39]),
        Point::keep(0x1290b00, "44 38 7c 33 38", "Category enabled").uses(&[0x38]),
        Point::keep(0x1290b0b, "0f b6 44 33 18", "Category identity").uses(&[0x18]),
        Point::keep(0x1290c04, "41 83 fe 1a", "Number of categories").uses(&[0x1a]),
        Point::keep(0x1290543, "48 8b 80 00 02 00 00", "Local outliner checkboxes").uses(&[0x200]),
        Point::keep(0x1290550, "38 18 74 0c 48 8b 48 10 48 8b c1", "Find a configured category"),
        Point::keep(0x1290577, "41 b1 01", "Enabled category checkbox"),
        Point::keep(0x153185c, "48 8b 89 e8 01 00 00", "Scrollbar of a list").uses(&[SCROLLBAR]),
        Point::keep(0x15318ae, "48 81 c1 c8 00 00 00 48 8b 01 ff 50 30", "Scrollbar range interface").uses(&[SLIDER]),
        Point::keep(0x15554a0, "f3 0f 10 81 24 04 00 00 c3", "Read scrollbar value").uses(&[VALUE]),
        Point::keep(
            0x15554ba,
            "f3 0f 5c 89 24 04 00 00 48 8d 99 38 ff ff ff 48 8b f9 45 0f b6 c1 48 8b cb e8 b8 00 00 00",
            "Set scrollbar value with optional notification",
        )
        .uses(&[VALUE]),
        Point::keep(0x152df00, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 48 8b 09", "Delete entries owned by the list"),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn detaching_rows_keeps_header_order_only_within_the_same_world() {
        use crate::drawing::panels::{self, SessionId, Viewer};
        use eu4_harmony_core_native::{
            objects::campaign::Tag,
            points::register_checked,
            test_image::{Image, Object},
        };
        use OutlinerCategory::*;

        extern "C" fn clear(_: usize) {}
        let _guard = panels::test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(functions::LIST_CLEAR.rva(), clear as *const ());
        let list = Object::new(8);
        let player = |index: u64| Viewer::Player(Tag(0x0100_0000_0000_0000 | (index << 32)));
        let root = world_executor().install_world(true, SessionId::FIRST, player(1)).unwrap().root();
        let estate = |id| Identity::Item(OutlinerRowKey { category: Estates, target: Target::Estate(id) });
        let project = |viewer, enabled: &[OutlinerCategory], estates: &[Identity]| {
            let root = PublicationRoot { viewer, ..root };
            let mut next = History::next(root, enabled.to_vec(), estates, false);
            let order = next.headers.clone();
            if enabled.contains(&Estates) {
                next.estates = estates.to_vec();
            }
            HISTORY.set(Some(next));
            OWNED.store(list.at(), Ordering::Release);
            DISPLAY.set(Display { root: Some(root), list: list.at(), entries: Vec::new() });
            order
        };
        let detach = || {
            assert!(retire(image.memory(), list.at()).unwrap());
            assert!(DISPLAY.with_borrow(|display| display.root.is_none()));
        };
        let shared = [estate(1)];
        let england = [DiplomacyConstructions, MerchantConstructions, Armies, Navies, Estates];
        assert_eq!(project(player(1), &england, &shared), england);
        detach();
        let aztec = [DiplomacyConstructions, MerchantConstructions, Armies, Estates];
        assert_eq!(project(player(2), &aztec, &shared), [Estates, DiplomacyConstructions, MerchantConstructions, Armies]);
        detach();
        let same_world_tag_switch = PublicationRoot { session: root.session.next(), viewer: player(1), ..root };
        assert_eq!(
            History::next(same_world_tag_switch, england.to_vec(), &shared, false).headers,
            [Estates, DiplomacyConstructions, MerchantConstructions, Armies, Navies]
        );
        assert_eq!(History::next(same_world_tag_switch, england.to_vec(), &[estate(9)], false).headers, england);
        let new_world = PublicationRoot { session: root.session.next(), incarnation: root.incarnation.next(), ..root };
        assert_eq!(History::next(new_world, england.to_vec(), &shared, false).headers, england);
        reset();
        assert!(HISTORY.with_borrow(Option::is_none));
        let observer = Viewer::Observe { session_sender: Tag::NONE, country_in_view: None };
        assert!(project(observer, &[], &[]).is_empty());
        let castile = [Sieges, ColonistsEnroute, BuildingConstructions, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Colonies, Estates];
        assert_eq!(
            project(player(3), &castile, &shared),
            [Sieges, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Estates, Colonies, ColonistsEnroute, BuildingConstructions]
        );
        detach();
        assert_eq!(
            project(player(4), &castile[1..], &shared),
            [Estates, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Colonies, ColonistsEnroute, BuildingConstructions]
        );
        detach();
        reset();
    }

    #[test]
    fn initial_refresh_and_country_switches_preserve_native_header_order() {
        use OutlinerCategory::*;
        let england = [DiplomacyConstructions, MerchantConstructions, Armies, Navies, Estates];
        assert_eq!(display_order(&england, vec![], false, false), england);
        let aztec = [DiplomacyConstructions, MerchantConstructions, Armies, Estates];
        assert_eq!(display_order(&aztec, england.to_vec(), true, true), [Estates, DiplomacyConstructions, MerchantConstructions, Armies]);
        assert_eq!(display_order(&aztec, england.to_vec(), true, false), [DiplomacyConstructions, MerchantConstructions, Armies, Estates]);
        let late = [
            Sieges,
            EnemySieges,
            ArmyRecruitments,
            ColonistsEnroute,
            CoreConstructions,
            DiplomacyConstructions,
            MerchantConstructions,
            Armies,
            Navies,
            Colonies,
            RebelFactions,
            Estates,
            CentralizeState,
        ];
        assert_eq!(
            display_order(&late, vec![], false, false),
            [
                Sieges,
                DiplomacyConstructions,
                MerchantConstructions,
                Armies,
                Navies,
                RebelFactions,
                Estates,
                EnemySieges,
                ArmyRecruitments,
                Colonies,
                ColonistsEnroute,
                CoreConstructions,
                CentralizeState
            ]
        );
        let spain = [
            Sieges,
            ColonistsEnroute,
            BuildingConstructions,
            DiplomacyConstructions,
            MerchantConstructions,
            Armies,
            Navies,
            Colonies,
            RebelFactions,
            SubjectsRebelFactions,
            Estates,
            GreatProjects,
        ];
        let initial = display_order(&spain, vec![], false, false);
        assert_eq!(
            initial,
            [
                Sieges,
                DiplomacyConstructions,
                MerchantConstructions,
                Armies,
                Navies,
                RebelFactions,
                SubjectsRebelFactions,
                Estates,
                Colonies,
                ColonistsEnroute,
                BuildingConstructions,
                GreatProjects
            ]
        );
        let sweden = [ColonistsEnroute, BuildingConstructions, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Colonies, Estates];
        let next = display_order(&sweden, initial, true, true);
        assert_eq!(next, [Estates, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Colonies, ColonistsEnroute, BuildingConstructions]);
        assert!(display_order(&[], next, true, false).is_empty());
    }

    use super::*;
    use eu4_harmony_core_world::domain::{outliner::Target, ProvinceId};

    fn province_row(id: u32) -> Row {
        let province = ProvinceId::new(id).unwrap();
        Row {
            key: OutlinerRowKey { category: OutlinerCategory::Provinces, target: Target::Province(province) },
            label: GameText::empty(),
            info: GameText::empty(),
            tooltip: GameText::from_bytes("Siege").unwrap(),
            delayed: GameText::empty(),
            confirmation: None,
            progress: None,
            frame: 1,
            left: Open::Province(province),
            right: None,
        }
    }

    fn bound_entry(button: usize, row: &Row) -> Entry {
        Entry {
            native: 0,
            root: 0,
            identity: Identity::Item(row.key),
            position: 0,
            button,
            lifetime: world_executor().next_binding_lifetime(),
            text: None,
            value: None,
            frame: None,
            action: Some(row.left),
        }
    }

    #[test]
    fn renaming_an_estate_preserves_its_slot_and_publication_index() {
        let estate = |id| Identity::Item(OutlinerRowKey { category: OutlinerCategory::Estates, target: Target::Estate(id) });
        let title = GameText::empty();
        let mut wanted = [(2, 0), (1, 1)].map(|(id, position)| Desired { identity: estate(id), position, title: &title, row: None });
        retain_estates(&[estate(1), estate(3)], &mut wanted);
        assert_eq!(wanted[0].position, 0);
        retain_estates(&[estate(1), estate(2)], &mut wanted);
        assert_eq!(wanted[0].identity, estate(1));
        assert_eq!(wanted[0].position, 1);
    }

    #[test]
    fn switching_country_sessions_within_one_world_retains_only_estates() {
        use crate::drawing::{
            panels::{SessionId, Viewer},
            publication::{Revision, ViewerSerial, WorldIncarnation},
        };
        use eu4_harmony_core_native::objects::campaign::Tag;
        use OutlinerCategory::*;
        reset();
        let root = |session, world, tag| PublicationRoot {
            session: SessionId::new(session).unwrap(),
            incarnation: WorldIncarnation::new(world),
            viewer: Viewer::Player(Tag(tag)),
            viewer_serial: ViewerSerial::new(session),
            revision: Revision::new(1),
        };
        let estate = |id| Identity::Item(OutlinerRowKey { category: Estates, target: Target::Estate(id) });
        let mut first = History::next(root(2, 5, 1), vec![Estates, Armies, Navies], &[estate(2), estate(1), estate(0)], false);
        assert_eq!(first.headers, vec![Estates, Armies, Navies]);
        first.estates = vec![estate(2), estate(1), estate(0)];
        HISTORY.set(Some(first));

        let switched = History::next(root(3, 5, 2), vec![Armies, DiplomacyConstructions, Estates], &[estate(1)], false);
        assert_eq!(switched.headers, vec![Estates, Armies, DiplomacyConstructions]);
        assert_eq!(switched.estates, vec![estate(2), estate(1), estate(0)]);
        HISTORY.set(Some(switched));

        let observed = History::next(
            PublicationRoot { viewer: Viewer::Observe { session_sender: Tag::NONE, country_in_view: None }, ..root(4, 5, 0) },
            Vec::new(),
            &[],
            false,
        );
        assert!(observed.headers.is_empty());
        assert!(observed.estates.is_empty());
        HISTORY.set(Some(observed));

        let after_observe = History::next(root(5, 5, 3), vec![Armies, Estates], &[estate(1)], false);
        assert_eq!(after_observe.headers, vec![Armies, Estates]);
        assert!(after_observe.estates.is_empty());
        HISTORY.set(Some(after_observe));

        let fresh = History::next(root(6, 6, 3), vec![Armies, Estates], &[estate(1)], false);
        assert_eq!(fresh.headers, vec![Armies, Estates]);
        reset();
    }

    #[test]
    fn row_categories_select_their_native_child_controls() {
        use OutlinerCategory::*;
        let mut key = province_row(183).key;
        for (category, template) in [
            (Estates, &b"outliner_standard_entry"[..]),
            (DiplomacyConstructions, b"outliner_standard_entry"),
            (MerchantConstructions, b"outliner_merchant_entry"),
            (Sieges, b"outliner_siege_entry"),
            (EnemySieges, b"outliner_siege_entry"),
            (Armies, b"outliner_unit_entry"),
            (Navies, b"outliner_unit_entry"),
            (ColonistsEnroute, b"outliner_buildcolony_entry"),
            (Colonies, b"outliner_province_entry"),
            (ArmyRecruitments, b"outliner_buildarmy_entry"),
            (NavyRecruitments, b"outliner_buildnavy_entry"),
        ] {
            key.category = category;
            assert_eq!(Identity::Item(key).template(), template);
        }
    }

    #[test]
    fn both_hover_paths_take_the_bound_row_before_its_control_name() {
        use crate::drawing::{
            panels,
            publication::{PublishedOutliner, Revision},
            tooltip::assert_projected_hover,
        };
        use eu4_harmony_core_native::{
            objects::{campaign::Tag, gui::classes, GuiButton, InGameIdler},
            test_image::{Image, Object},
        };
        let _guard = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let idler = Object::new(InGameIdler::SELECTION + 8);
        let button = Object::new(GuiButton::KEY + 8).u64(0, m.at(classes::BUTTON) as u64);
        let bus = world_executor();
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap();
        let row = province_row(183);
        let entry = bound_entry(button.at(), &row);
        let root = bus
            .publish_initial(Revision::new(1), |b| {
                b.set_panels(None, Some(Box::new(PublishedOutliner::for_test(row))))?;
                Ok(())
            })
            .unwrap();
        let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
        OWNED.store(1, Ordering::Release);
        DISPLAY.set(Display { list: 1, root: Some(root), entries: vec![entry] });
        assert_projected_hover(m, button.at(), TooltipContent { main: b"Siege".to_vec(), delayed: Vec::new(), flags: [0; 4], position: GuiPos::new(0, 0) });
        DISPLAY.with_borrow_mut(|d| d.entries[0].identity = Identity::Item(province_row(1).key));
        assert_eq!(panels::snapshot_hover(m, panels::DisplayedObjectId::from_addr(button.at())).unwrap(), panels::SnapshotHover::Dismiss);
        OWNED.store(0, Ordering::Release);
        reset();
    }

    #[test]
    fn reusing_a_button_for_another_province_invalidates_the_press() {
        use crate::drawing::panels::{self, DisplayedObjectId, PanelPress};
        use eu4_harmony_core_native::objects::campaign::Tag;
        let _guard = panels::test_publication_lock();
        let bus = world_executor();
        let root = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap().root();
        let m = Memory { base: 0 };
        let first = province_row(1);
        let next = province_row(183);
        let button = DisplayedObjectId::from_addr(1);
        let entry = bound_entry(button.addr(), &first);
        let held = entry.lifetime;
        let list = 1;
        OWNED.store(list, Ordering::Release);
        DISPLAY.set(Display { list, root: Some(root), entries: vec![entry] });
        let local = PanelPress::capture(button, false).unwrap();
        assert!(local.matches(button, false));
        assert!(!local.matches(button, true));
        assert!(HELD.get().is_none());
        let mut entry = DISPLAY.take().entries.pop().unwrap();
        entry.button = 0;
        for row in [&first, &next] {
            let want = Desired { position: 0, identity: Identity::Item(row.key), title: &row.label, row: Some(row) };
            entry.update(&WidgetPass::new(&m, &|| true), &want).unwrap();
            assert_eq!(entry.lifetime == held, row.key == first.key);
        }
        let super::super::PanelTarget::Row(press) = local.target else { panic!() };
        assert!(!bus.validate_press(press.stamp, entry.lifetime));
        OWNED.store(0, Ordering::Release);
        reset();
    }
}
