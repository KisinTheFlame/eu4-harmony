use super::*;
pub(in crate::drawing::panels) mod strip;
use crate::input::GuiPos;
use eu4_harmony_core_native::objects::{GuiElement, GuiListBox, GuiManager};
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::positions, war_peace as formatting},
    points::GameFunction,
};
use eu4_harmony_core_world::domain::dialogs::war::{Battle, Overview, Participant};
use eu4_harmony_core_world::Tag;
use formatting::{ALLIES, ENEMY, OFFER, OPPONENTS};
use panels::{
    actions::ApplyOutcome,
    lists::ManagedList,
    local_actions::{self, PublishedLocalAction},
    tooltips,
};
use std::{cmp::Ordering, ffi::CStr};

pub(in crate::drawing::panels) const WAR_VIEW: usize = 0x10b8;
pub(in crate::drawing::panels) const WINDOW: usize = 0x30;
pub(in crate::drawing::panels) const HISTORY_WINDOW: usize = 0x40;
const LOSSES: usize = 0x38;
const SEND_WINDOW: GameFunction<3> = GameFunction::at(0xf0acd0);

pub(super) fn points() -> Vec<Point> {
    let mut points = strip::points();
    points.extend([
        Point::replace_hook(0x1492610, "48 89 5c 24 10 57 48 83 ec 20 48 8b f9", "open war overview", &OPEN_WAR),
        Point::replace_hook(0x148fb60, "40 53 48 83 ec 20 48 8b d9 48 8b 49 30", "close war overview", &CLOSE_WAR),
        Point::replace_hook(0x1492c40, "40 53 48 83 ec 20 48 8b 51 48 48 8b d9", "negotiate peace", &NEGOTIATE),
        Point::replace_hook(0x1492db0, "48 89 5c 24 10 48 89 74 24 18 55 57 41 56", "surrender from war overview", &SURRENDER),
        Point::replace_hook(0x1492c90, "40 57 48 83 ec 20 48 83 b9 b8 03 00 00 00", "claim war leadership", &LEAD),
        Point::replace_hook(formatting::WAR_HOVER, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56", "war overview tooltip", &WAR_HOVER),

        Point::keep(0x14906cd, "4c 8b 81 88 02 00 00", "war score icon position").uses(&[0x288]),
        Point::keep(0x149071e, "4c 8b 89 60 02 00 00", "war score label position").uses(&[0x260]),
        Point::keep(0x1492620, "48 8b 89 98 03 00 00", "old war peace offer").uses(&[OFFER]),
        Point::keep(0x1492648, "48 8b 87 c0 03 00 00 48 89 87 c8 03 00 00 48 8b 87 d8 03 00 00 48 89 87 e0 03 00 00 48 8b 87 f0 03 00 00 48 89 87 f8 03 00 00 48 c7 87 34 01 00 00 ff ff ff ff c7 87 3c 01 00 00 ff ff ff ff", "reset war lists and counts").uses(&[OPPONENTS, ALLIES, formatting::BATTLES, 0x134, 0x13c]),
        Point::keep(SEND_WINDOW, "48 89 5c 24 18 48 89 74 24 20 55 57 41 54 41 56", "open a diplomatic offer"),
        Point::keep(0x1492eba, "48 8d 05 4f 83 7e 00", "unconditional surrender class").uses(&[formatting::SURRENDER_CLASS]),
        Point::keep(0x833ad5, "48 8b 8f b8 10 00 00", "daily war overview owner").uses(&[WAR_VIEW]),
        Point::keep(0x1492770, "48 8b 41 30 48 85 c0", "war overview root").uses(&[WINDOW]),
        Point::keep(0x1492375, "49 8b 7e 40", "battle window").uses(&[HISTORY_WINDOW]),
        Point::keep(0x1492641, "48 89 5f 48", "war overview opponent").uses(&[ENEMY]),
        Point::replace_hook(0x1490320, "48 8b c4 55 53 56 57 41 54 41 55 41 56 41 57", "war overview refresh", &REFRESH),
        Point::replace_hook(0x148fba0, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20", "war overview frame", &FRAME),
        Point::replace_hook(0x1492790, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "participant sort click", &COUNTRIES),
        Point::replace_hook(0x1492ab0, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 48 8b fa", "battle sort click", &BATTLES),
    ]);
    points
}

#[derive(Clone, Copy, Default)]
struct Sort {
    column: usize,
    reverse: bool,
}
impl Sort {
    fn click(&mut self, column: usize) {
        if self.column == column {
            self.reverse = !self.reverse
        }
        self.column = column;
    }
    fn direction(self, ord: Ordering) -> Ordering {
        if self.reverse {
            ord.reverse()
        } else {
            ord
        }
    }
    fn participant(self, a: &Participant, b: &Participant) -> Ordering {
        let primary = match self.column {
            1 => b.enthusiasm.cmp(&a.enthusiasm),
            2 => b.exhaustion.cmp(&a.exhaustion),
            3 => b.stability.cmp(&a.stability),
            4 => b.balance.cmp(&a.balance),
            5 => b.participation.cmp(&a.participation),
            _ => a.name.cmp(&b.name),
        };
        b.leader
            .cmp(&a.leader)
            .then(self.direction(primary))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.tag.index().cmp(&b.tag.index()))
            .then_with(|| a.tag.0.cmp(&b.tag.0))
    }
    fn battle(self, a: &Battle, b: &Battle) -> Ordering {
        let primary = match self.column {
            1 => b.land.cmp(&a.land),
            2 => a.name.cmp(&b.name),
            3 => a.numbers.cmp(&b.numbers),
            4 => b.score.cmp(&a.score),
            5 => b.won.cmp(&a.won),
            _ => a.index.cmp(&b.index),
        };
        self.direction(primary).then_with(|| a.index.cmp(&b.index))
    }
}
const US: [&CStr; 6] =
    [c"sort_us_name", c"sort_us_war_capacity", c"sort_us_war_exhaustion", c"sort_us_stability", c"sort_us_economy", c"sort_us_participation"];
const THEM: [&CStr; 6] =
    [c"sort_them_name", c"sort_them_war_capacity", c"sort_them_war_exhaustion", c"sort_them_stability", c"sort_them_economy", c"sort_them_participation"];
const HISTORY: [&CStr; 5] = [c"sort_type", c"sort_name", c"sort_winloose", c"sort_score", c"sort_win"];
struct Page {
    enemy: u64,
    targets: BTreeMap<DisplayedObjectId, (Choice, PublishedLocalAction)>,
    context: PublicationRoot,
    host: HostWindowId,
    owner: usize,
    sorts: [Sort; 3],
    lists: BTreeMap<usize, ManagedList<u64>>,
}
static DEMAND: PageDemands<()> = PageDemands::new();
thread_local! {static PAGE:RefCell<Option<Page>>=const{RefCell::new(None)};}

pub(super) fn reset() {
    if let Some(old) = PAGE.take() {
        tooltips::retire_host(old.host);
    }
    DEMAND.reset();
}

fn open(m: &Memory, owner: usize, enemy: Tag) -> Result<()> {
    let root = m.ptr(owner + WINDOW)?;
    if root == 0 {
        return Ok(());
    }
    let old = m.ptr(owner + OFFER)?;
    if old != 0 {
        m.call(m.vslot(old, 0)?, &[old, 1])?;
        m.write(owner + OFFER, &0usize.to_le_bytes())?;
    }
    m.write(owner + ENEMY, &enemy.0.to_le_bytes())?;
    for offset in [OPPONENTS, ALLIES, formatting::BATTLES] {
        m.write(owner + offset + 8, &m.ptr(owner + offset)?.to_le_bytes())?;
    }
    m.write(owner + 0x134, &[255; 12])?;
    reset();
    let w = WidgetPass::new(m, &active);
    w.set(root, GuiWindow::RAISE_NODE, &[root])?;
    w.window(root, true)?;
    reserve_pause(m, owner)?;
    invalidate();
    Ok(())
}

fn close(m: &Memory, owner: usize) -> Result<()> {
    let root = m.ptr(owner + WINDOW)?;
    WidgetPass::new(m, &active).window(root, false)?;
    panels::defer_native_pause_removal(HostWindowId::from_addr(owner));
    reset();
    invalidate();
    Ok(())
}

pub(in crate::drawing::panels) fn close_on_transition(m: &Memory, idler: usize) -> Result<()> {
    let owner = m.ptr(idler + WAR_VIEW)?;
    if owner != 0 && active() {
        close(m, owner)?;
    }
    Ok(())
}

replace_hook! {WAR_HOVER(ctx)=>{
    if !panels::uses_ordered_inputs()||eu4_harmony_core_world::domain::dialogs::formatting::formatting(ctx.rcx,ctx.r8){return Replace::Original}
    ctx.rax=tooltips::owner_hover(ctx.rcx,WINDOW,ctx.rdx,ctx.r8,None);
    Replace::Return
}}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Close,
    Peace(Tag),
    Diplomacy(Tag),
    Surrender(Tag, Tag, i32),
    Lead(Tag),
    Sort { table: usize, column: usize },
}
fn choose(m: &Memory, idler: usize, owner: usize, choice: Choice) -> Result<ApplyOutcome> {
    if !active() || idler == 0 || m.ptr(idler + WAR_VIEW)? != owner {
        return Ok(ApplyOutcome::Handled);
    }
    let window = m.ptr(owner + WINDOW)?;
    if window == 0 || m.u8(window + GuiWindow::OPEN)? == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    match choice {
        Choice::Close => close(m, owner)?,
        Choice::Peace(enemy) => {
            if super::peace::open(m, idler, enemy)? {
                close(m, owner)?;
            }
        }
        Choice::Diplomacy(tag) => panels::open_diplomacy(m, idler, tag)?,
        Choice::Surrender(actor, enemy, date) => {
            close(m, owner)?;
            panels::open_diplomacy(m, idler, enemy)?;
            let view = m.ptr(panels::pages(m, idler)? + 4 * 8)?;
            if view != 0 {
                let offer = [
                    m.at(formatting::SURRENDER_CLASS) as u64,
                    0x165,
                    actor.0,
                    actor.0,
                    enemy.0,
                    u64::from(date as u32) * 0x1_0000_0001,
                    u64::from(u32::MAX),
                    1,
                ];
                SEND_WINDOW.call(m, [view, offer.as_ptr() as usize, 0])?;
            }
        }
        Choice::Lead(enemy) => {
            let Some(root) = panels::ordered_root() else { return Ok(ApplyOutcome::Handled) };
            let command = DomainCommand::Dialogs(Command::AssumeWarLeadership { enemy });
            panels::map_prompts::submit(root, [crate::drawing::publication::OrderedCommand::Domain { actor: root.viewer.acting_country(), command }])
                .map_err(|e| format!("war leadership refused: {e:?}"))?;
        }
        Choice::Sort { table, column } => {
            PAGE.with_borrow_mut(|page| {
                if let Some(page) = page.as_mut().filter(|p| p.owner == owner) {
                    page.sorts[table].click(column);
                }
            });
            invalidate();
        }
    }
    Ok(ApplyOutcome::Rebuild)
}
fn from_native(owner: usize, name: &CStr) {
    let m = hooked_memory();
    let Some(choice) = PAGE.with_borrow(|p| {
        let p = p.as_ref().filter(|p| p.owner == owner)?;
        let b = WidgetPass::new(&m, &active).button(p.host.addr(), name).ok()??;
        Some(p.targets.get(&DisplayedObjectId::from_addr(b.0))?.0)
    }) else {
        return;
    };
    if let Err(e) = choose(&m, panels::gui_idler_addr(), owner, choice) {
        log_once!("drawing: war choice failed: {e}");
    }
}

fn click(m: &Memory, owner: usize, button: usize, battle: bool) -> Result<()> {
    let pass = WidgetPass::new(m, &active);
    for (i, headers) in [US.as_slice(), THEM.as_slice(), HISTORY.as_slice()].into_iter().enumerate() {
        if (i == 2) != battle {
            continue;
        }
        let root = m.ptr(owner + if battle { HISTORY_WINDOW } else { WINDOW })?;
        if root == 0 {
            continue;
        }
        for (j, name) in headers.iter().enumerate() {
            if pass.button(root, name)?.is_some_and(|b| b.0 == button) {
                PAGE.with_borrow_mut(|page| {
                    if let Some(page) = page.as_mut().filter(|p| p.owner == owner) {
                        page.sorts[i].click(j + usize::from(battle));
                    }
                });
                invalidate();
                return Ok(());
            }
        }
    }
    Ok(())
}

macro_rules! handler {
    ($name:ident,$body:expr) => {
        replace_hook! {$name(ctx)=>{
            if !panels::uses_ordered_inputs(){return Replace::Original;}
            if panels::on_gui_thread(){($body)(ctx.rcx,ctx.rdx);}
            ctx.rax=0;
            Replace::Return
        }}
    };
}
handler!(OPEN_WAR, |owner, tag: usize| {
    if let Err(e) = open(&hooked_memory(), owner, Tag(tag as u64)) {
        log_once!("drawing: war open failed: {e}");
    }
});
handler!(CLOSE_WAR, |owner, _| {
    if let Err(e) = close(&hooked_memory(), owner) {
        log_once!("drawing: war close failed: {e}");
    }
});
handler!(NEGOTIATE, |owner, _| from_native(owner, c"goto_peace_view"));
handler!(SURRENDER, |owner, _| from_native(owner, c"goto_unconditional_surrender"));
handler!(LEAD, |owner, _| from_native(owner, c"assume_leadership_button"));
handler!(COUNTRIES, |owner, button| {
    let _ = click(&eu4_harmony_core_native::hooked_memory(), owner, button, false);
});
handler!(BATTLES, |owner, button| {
    let _ = click(&eu4_harmony_core_native::hooked_memory(), owner, button, true);
});
handler!(REFRESH, |_, _| invalidate());
handler!(FRAME, |_, _| {});

fn label(w: &WidgetPass, window: usize, name: &CStr, bytes: &[u8]) -> Result<()> {
    if let Some(l) = w.row_label(window, name)? {
        w.text(l, bytes)?;
    }
    Ok(())
}

fn battle_score(n: i32) -> String {
    let value = n.unsigned_abs();
    format!("{}{}.{:02}", if n < 0 { "-" } else { "" }, value / 1000, value % 1000 / 10)
}
fn score_place(anchor: GuiPos, score: i32, max: i32) -> GuiPos {
    let [x, y] = anchor.xy();
    let dx = ((score as f32 * 100. / max.max(1) as f32 + 100.) / 200. * 450.) as i32;
    GuiPos::new(x + 24 + dx, y + 375)
}
fn position_score(w: &WidgetPass, manager: GuiManager, root: usize, view: &Overview) -> Result<()> {
    let db = manager.definitions_addr();
    let position = |key: &[u8], fallback: GuiPos| -> Result<usize> {
        let at = game_string::with_string(w.m, key, |s| w.call(db, positions::FIND, &[db, s]))?;
        let anchor = if at == 0 {
            fallback
        } else {
            let n = w.m.u64(at + positions::VALUE)?;
            GuiPos::new(n as i32, (n >> 32) as i32)
        };
        let [x, y] = score_place(anchor, view.score, view.max_score).xy();
        Ok((x as u32 as usize) | ((y as usize) << 32))
    };
    if let Some(icon) = w.icon(root, c"waroverview_icon")? {
        w.set(icon.0, 0x288, &[icon.0, position(b"waroverview_icon_offset", GuiPos::new(112, 49))?])?;
    }
    if let Some(field) = w.row_label(root, c"waroverview_value")? {
        let place = position(b"waroverview_value_offset", GuiPos::new(123, 54))?;
        w.set(field.0, 0x260, &[field.0, std::ptr::from_ref(&place) as usize])?;
    }
    Ok(())
}

fn draw(page: &mut Page, w: &WidgetPass, idler: usize, overview: &Overview, lease: &PublicationLease<'_>) -> Result<()> {
    let root = page.host.addr();
    let Some(manager) = GuiManager::current(w.m)? else { return Ok(()) };
    let mut tips = BTreeMap::new();
    let mut targets = BTreeMap::new();
    let actor = lease.root().viewer.acting_country();
    let leader = overview.them[0].tag;
    let battles = w.m.ptr(page.owner + HISTORY_WINDOW)?;
    let losses = w.m.ptr(page.owner + LOSSES)?;
    w.window(losses, overview.losses)?;
    let lookup = |key: &CStr| overview.tips.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
    for (key, enabled, choice) in [
        (c"goto_peace_view", overview.can_offer, Choice::Peace(leader)),
        (c"goto_unconditional_surrender", overview.surrender, Choice::Surrender(actor.unwrap_or_default(), leader, overview.date)),
        (c"assume_leadership_button", overview.leadership, Choice::Lead(leader)),
    ] {
        if let Some(b) = w.button(root, key)? {
            w.enabled(b, enabled)?;
            if enabled {
                targets.insert(DisplayedObjectId::from_addr(b.0), choice);
            }
            if let Some(t) = lookup(key) {
                tip(&mut tips, b.0, t);
            }
        }
    }
    for (i, key) in US.iter().enumerate() {
        for (table, name) in [(0, *key), (1, THEM[i])] {
            if let Some(b) = w.button(root, name)? {
                targets.insert(DisplayedObjectId::from_addr(b.0), Choice::Sort { table, column: i });
                if let Some(value) = lookup(key) {
                    tip(&mut tips, b.0, value);
                }
            }
        }
    }
    if battles != 0 {
        for (j, name) in HISTORY.iter().enumerate() {
            if let Some(b) = w.button(battles, name)? {
                targets.insert(DisplayedObjectId::from_addr(b.0), Choice::Sort { table: 2, column: j + 1 });
            }
        }
        if let Some(b) = w.button(battles, c"close")? {
            targets.insert(DisplayedObjectId::from_addr(b.0), Choice::Close);
            if let Some(value) = lookup(c"close") {
                tip(&mut tips, b.0, value);
            }
        }
        if let (Some(b), Some(t)) = (w.row_label(battles, c"BattlesHeader")?, lookup(c"BattlesHeader")) {
            tip(&mut tips, b.0, t);
        }
    }
    sprite(w, root, c"war_cb_icon", overview.cb.as_bytes())?;
    label(w, root, c"nameofwar", overview.name.as_bytes())?;
    label(w, root, c"startofwar", overview.started.as_bytes())?;
    label(w, root, c"war_goal", overview.goal.as_bytes())?;
    label(w, root, c"waroverview_value", format!("{}%", overview.score).as_bytes())?;
    position_score(w, manager, root, overview)?;
    for (key, source) in
        [(c"war_goal", c"war_goal"), (c"war_goal_title", c"war_goal"), (c"nameofwar", c"nameofwar"), (c"waroverview_value", c"waroverview_value")]
    {
        if let (Some(f), Some(value)) = (w.row_label(root, key)?, lookup(source)) {
            tip(&mut tips, f.0, value);
        }
    }
    for (key, source) in [
        (c"ticking_war_score", c"ticking_war_score"),
        (c"ticking_war_score_icon", c"ticking_war_score"),
        (c"war_goal_progress", c"war_goal"),
        (c"war_goal_progress_frame", c"war_goal"),
        (c"waroverview_icon", c"waroverview_value"),
        (c"war_cb_icon", c"war_cb_icon"),
    ] {
        if let Some(icon) = w.icon(root, key)? {
            if key == c"war_goal_progress" {
                w.scripted(icon.0, overview.progress.is_some())?;
                if let Some(n) = overview.progress {
                    w.frame(panels::widgets::FrameTarget::Icon(icon), n)?;
                }
            }
            if key == c"ticking_war_score" {
                w.frame(panels::widgets::FrameTarget::Icon(icon), overview.tick_frame)?;
            }
            if let Some(value) = lookup(source) {
                tip(&mut tips, icon.0, value);
            }
        }
    }
    for (name, count, value) in &overview.counts {
        let window = if name.to_bytes().contains(&b'_') { losses } else { root };
        if window == 0 {
            continue;
        }
        if let Some(f) = w.row_label(window, name)? {
            w.text(f, count.as_bytes())?;
            tip(&mut tips, f.0, value);
        }
        let key = std::ffi::CString::new([name.to_bytes(), b"_icon"].concat()).unwrap();
        if let Some(icon) = w.icon(window, &key)? {
            tip(&mut tips, icon.0, value);
        }
    }
    for (i, (name, side)) in [(b"us".as_slice(), &overview.us), (b"them".as_slice(), &overview.them)].into_iter().enumerate() {
        let at = w.listbox(root, name)?;
        let Some(list) = GuiListBox::from_addr(at) else { continue };
        let mut ordered = side.iter().collect::<Vec<_>>();
        ordered.sort_by(|a, b| page.sorts[i].participant(a, b));
        let keys = ordered.iter().map(|p| p.tag.0).collect::<Vec<_>>();
        let rows = page.lists.entry(at).or_insert_with(|| ManagedList::new(list)).update(w, manager, b"waroverview_countryItem", &keys)?;
        for (row, p) in rows.iter().zip(ordered) {
            let window = row.root.addr();
            label(w, window, c"CountryName", &[b" ".as_slice(), p.name.as_bytes()].concat())?;
            for (key, v) in [
                (c"warCapacityValue", &p.rating),
                (c"warExhaustionValue", &p.exhaustion_text),
                (c"StabilityValue", &p.stability_text),
                (c"economyValue", &p.balance_text),
                (c"participationValue", &p.participation_text),
            ] {
                label(w, window, key, v.as_bytes())?;
            }
            if let Some(b) = w.button(window, c"shield")? {
                w.country_shield(idler, b, p.tag, true)?;
                w.set(b.0, GuiElement::INDEX, &[b.0, p.tag.index() as i32 as usize])?;
                let choice = if i == 1 && actor.is_some() && !p.no_peace { Choice::Peace(p.tag) } else { Choice::Diplomacy(p.tag) };
                targets.insert(DisplayedObjectId::from_addr(b.0), choice);
            }
            for (key, show) in [(c"leader", p.leader), (c"no_demand", false), (c"no_full_ally", p.no_full_ally), (c"no_peace", p.no_peace)] {
                if let Some(icon) = w.icon(window, key)? {
                    w.row_scripted(window, icon.0, show)?;
                }
            }
            for (key, value) in &p.tips {
                let at = if *key == c"shield" {
                    w.button(window, key)?.map(|v| v.0)
                } else if *key == c"leader" || key.to_bytes().starts_with(b"no_") {
                    w.icon(window, key)?.map(|v| v.0)
                } else {
                    w.row_label(window, key)?.map(|v| v.0)
                };
                if let Some(at) = at {
                    tip(&mut tips, at, value);
                }
            }
        }
    }
    page.targets.retain(|id, (tag, _)| {
        if targets.get(id) == Some(tag) && panels::actions::published(*id).is_some() {
            targets.remove(id);
            true
        } else {
            false
        }
    });
    let enemy = page.enemy;
    let owner = page.owner;
    for (id, tag) in targets {
        let action = local_actions::register(page.host, id, move |m, current| {
            if active()
                && current.addr() == idler
                && m.ptr(idler + WAR_VIEW)? == owner
                && m.ptr(owner + WINDOW)? == root
                && m.u64(owner + ENEMY)? == enemy
                && m.u8(root + GuiWindow::OPEN)? != 0
            {
                return choose(m, idler, owner, tag);
            }
            Ok(ApplyOutcome::Handled)
        })
        .ok_or("war negotiation receiver capacity")?;
        page.targets.insert(id, (tag, action));
    }

    if battles != 0 {
        let at = w.listbox(battles, b"battles")?;
        if let Some(list) = GuiListBox::from_addr(at) {
            let mut ordered = overview.battles.iter().collect::<Vec<_>>();
            ordered.sort_by(|a, b| page.sorts[2].battle(a, b));
            let keys = ordered.iter().map(|b| b.index as u64).collect::<Vec<_>>();
            let rows = page.lists.entry(at).or_insert_with(|| ManagedList::new(list)).update(w, manager, b"waroverview_battleItem", &keys)?;
            for (row, b) in rows.iter().zip(ordered) {
                let window = row.root.addr();
                label(w, window, c"BattleName", b.name.as_bytes())?;
                label(w, window, c"Numbers", b.numbers.as_bytes())?;
                label(w, window, c"battlescore", battle_score(b.score).as_bytes())?;
                label(w, window, c"WinOrLoose", b.outcome.as_bytes())?;
                for (key, value) in &b.tips {
                    let at = if key.to_bytes().ends_with(b"_battle") { w.icon(window, key)?.map(|v| v.0) } else { w.row_label(window, key)?.map(|v| v.0) };
                    if let Some(at) = at {
                        tip(&mut tips, at, value);
                    }
                }
                for (name, show) in [(c"land_battle", b.land), (c"naval_battle", !b.land)] {
                    if let Some(icon) = w.icon(window, name)? {
                        w.row_scripted(window, icon.0, show)?;
                    }
                }
            }
        }
    }
    if !tooltips::publish_host(page.host, lease.sequence(), tips) {
        return Err("war tooltip capacity".into());
    }
    w.check()
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    strip::project(m, idler, lease, valid)?;
    let owner = m.ptr(idler.addr() + WAR_VIEW)?;
    if owner == 0 {
        reset();
        return Ok(());
    }
    let root = m.ptr(owner + WINDOW)?;
    if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 || m.u8(root + GuiWindow::OPEN)? == 0 {
        reset();
        return Ok(());
    }
    let enemy = m.u64(owner + ENEMY)?;
    let current = || {
        valid()
            && m.ptr(idler.addr() + WAR_VIEW) == Ok(owner)
            && m.ptr(owner + WINDOW) == Ok(root)
            && m.u64(owner + ENEMY) == Ok(enemy)
            && m.u8(root + GuiWindow::DEAD) == Ok(0)
    };
    let pass = WidgetPass::new(m, &current);
    pass.check()?;
    let host = HostWindowId::from_addr(root);
    let context = lease.root();
    let mut page = match PAGE.take() {
        Some(page) if page.context.same_context(&context) && page.host == host && page.owner == owner && page.enemy == enemy => page,
        old => {
            if let Some(old) = old {
                tooltips::retire_host(old.host);
            }
            Page { context, host, owner, enemy, targets: BTreeMap::new(), sorts: Default::default(), lists: BTreeMap::new() }
        }
    };
    DEMAND.request((), context, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(Query::War { enemy }))).map_err(|e| format!("war demand: {e:?}"))?;
    if let Some(ResolvedDemand::Dialogs(data)) = DEMAND.read(&(), lease) {
        if let Snapshot::War(overview) = data.as_ref() {
            if overview.us.is_empty() {
                close(m, owner)?;
                tooltips::retire_host(host);
                DEMAND.reset();
                return Ok(());
            }
            draw(&mut page, &pass, idler.addr(), overview, lease)?;
        }
    }
    if current() {
        PAGE.set(Some(page));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_world::Tag;
    #[test]
    fn score_uses_each_anchor_and_truncates() {
        assert_eq!(score_place(GuiPos::new(112, 49), 86, 100).xy(), [554, 424]);
        assert_eq!(score_place(GuiPos::new(123, 54), 86, 100).xy(), [565, 429]);
        assert_eq!(score_place(GuiPos::new(-4, 5), -50, 50).xy(), [20, 380]);
        assert_eq!(battle_score(10589), "10.58");
        assert_eq!(battle_score(-59), "-0.05");
    }
    #[test]
    fn both_directions_keep_leaders_first_and_ties_in_total_order() {
        assert_eq!(THEM[2], c"sort_them_war_exhaustion");
        let member = |tag, leader| Participant { tag: Tag(tag), leader, ..Default::default() };
        let mut rows = [member(7, false), member(3, false), member(9, true)];
        let mut battles = [Battle { index: 9, ..Default::default() }, Battle { index: 4, ..Default::default() }];
        for column in 0..6 {
            for reverse in [false, true] {
                let sort = Sort { column, reverse };
                rows.sort_by(|a, b| sort.participant(a, b));
                assert_eq!(rows.each_ref().map(|p| p.tag.0), [9, 3, 7]);
                battles.sort_by(|a, b| sort.battle(a, b));
                assert_eq!(battles[0].index, if column == 0 && reverse { 9 } else { 4 });
            }
        }
        let mut sort = Sort::default();
        rows[2].exhaustion = 9000;
        sort.click(2);
        assert_eq!(sort.participant(&rows[2], &rows[1]), Ordering::Less);
        sort.click(2);
        assert_eq!(sort.participant(&rows[2], &rows[1]), Ordering::Greater);
    }
}
