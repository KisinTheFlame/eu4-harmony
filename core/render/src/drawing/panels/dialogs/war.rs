use super::*;
pub(super) mod strip;
use crate::drawing::publication::HoverContent;
use eu4_harmony_core_native::objects::{GuiListBox, GuiManager};
use eu4_harmony_core_world::Tag;
use eu4_harmony_core_world::{
    domain::dialogs::war::{Battle, Forces, Overview, Participant},
    economy::GameText,
};
use panels::{
    actions::ApplyOutcome,
    lists::ManagedList,
    local_actions::{self, PublishedLocalAction},
    tooltips,
};
use std::{cmp::Ordering, ffi::CStr};

const WAR_VIEW: usize = 0x10b8;
const WINDOW: usize = 0x30;
const HISTORY_WINDOW: usize = 0x40;
const ENEMY: usize = 0x48;

pub(super) fn points() -> Vec<Point> {
    let mut points = strip::points();
    points.extend([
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
    targets: BTreeMap<DisplayedObjectId, (Tag, PublishedLocalAction)>,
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

fn invalidate() {
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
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

fn draw(page: &mut Page, w: &WidgetPass, idler: usize, overview: &Overview, lease: &PublicationLease<'_>) -> Result<()> {
    let root = page.host.addr();
    let Some(manager) = GuiManager::current(w.m)? else { return Ok(()) };
    let mut tips = BTreeMap::new();
    let mut targets = BTreeMap::new();
    if let Some(button) = w.button(root, c"goto_peace_view")? {
        let leader = overview.them.first().filter(|_| lease.root().viewer.acting_country().is_some());
        w.enabled(button, leader.is_some())?;
        if let Some(p) = leader {
            targets.insert(DisplayedObjectId::from_addr(button.0), p.tag);
        }
    }
    label(w, root, c"nameofwar", overview.name.as_bytes())?;
    label(w, root, c"startofwar", overview.start_year.to_string().as_bytes())?;
    label(w, root, c"war_goal", overview.goal.as_bytes())?;
    if let Some(icon) = w.icon(root, c"ticking_war_score")? {
        w.frame(panels::widgets::FrameTarget::Icon(icon), overview.tick_frame)?;
        let value = GameText::from_bytes(format!("{:+.2}", overview.ticking as f64 / 1000.)).map_err(|_| "ticking score too long")?;
        tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(overview.goal.clone(), value));
    }
    if let Some(field) = w.label(root, c"waroverview_value")? {
        w.text(field, format!("{}%", overview.score).as_bytes())?;
        tips.insert(DisplayedObjectId::from_addr(field.0), HoverContent::new(overview.breakdown.clone(), GameText::empty()));
    }
    for (i, (name, side)) in [(b"us".as_slice(), &overview.us), (b"them".as_slice(), &overview.them)].into_iter().enumerate() {
        let f = Forces::total(side);
        for (ours, theirs, count) in [
            (c"ourinf", c"enemyinf", f.infantry),
            (c"ourcav", c"enemycav", f.cavalry),
            (c"ourart", c"enemyart", f.artillery),
            (c"ourbig", c"enemybig", f.heavy),
            (c"oursmall", c"enemysmall", f.light),
            (c"ourgal", c"enemygal", f.galleys),
            (c"ourtrans", c"enemytrans", f.transports),
        ] {
            label(w, root, if i == 0 { ours } else { theirs }, count.to_string().as_bytes())?;
        }
        let at = w.listbox(root, name)?;
        let Some(list) = GuiListBox::from_addr(at) else { continue };
        let mut ordered = side.iter().collect::<Vec<_>>();
        ordered.sort_by(|a, b| page.sorts[i].participant(a, b));
        let keys = ordered.iter().map(|p| p.tag.0).collect::<Vec<_>>();
        let rows = page.lists.entry(at).or_insert_with(|| ManagedList::new(list)).update(w, manager, b"waroverview_countryItem", &keys)?;
        for (row, p) in rows.iter().zip(ordered) {
            let window = row.root.addr();
            label(w, window, c"CountryName", p.name.as_bytes())?;
            if let Some(field) = w.row_label(window, c"warCapacityValue")? {
                w.text(field, p.rating.as_bytes())?;
                let score = GameText::from_bytes(p.enthusiasm.to_string()).map_err(|_| "war enthusiasm too long")?;
                tips.insert(DisplayedObjectId::from_addr(field.0), HoverContent::new(p.rating.clone(), score));
            }
            for (field, value) in [
                (c"warExhaustionValue", format!("{:.1}", p.exhaustion as f64 / 1000.)),
                (c"StabilityValue", p.stability.to_string()),
                (c"economyValue", format!("{:.2}", p.balance as f64 / 1000.)),
                (c"participationValue", format!("{:.0}%", p.participation as f64 / 10.)),
            ] {
                label(w, window, field, value.as_bytes())?;
            }
            if let Some(shield) = w.button(window, c"shield")? {
                w.country_shield(idler, shield, p.tag, true)?;
                if i == 1 && lease.root().viewer.acting_country().is_some() {
                    targets.insert(DisplayedObjectId::from_addr(shield.0), p.tag);
                }
                tips.insert(DisplayedObjectId::from_addr(shield.0), HoverContent::new(p.name.clone(), p.strength.clone()));
            }
            if let Some(icon) = w.icon(window, c"leader")? {
                w.visible(icon.0, p.leader)?;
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
                && super::peace::open(m, idler, tag)?
            {
                WidgetPass::new(m, &active).window(root, false)?;
                invalidate();
                return Ok(ApplyOutcome::Rebuild);
            }
            Ok(ApplyOutcome::Handled)
        })
        .ok_or("war negotiation receiver capacity")?;
        page.targets.insert(id, (tag, action));
    }
    let battles = w.m.ptr(page.owner + HISTORY_WINDOW)?;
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
                label(w, window, c"battlescore", format!("{:+.2}", b.score as f64 / 1000.).as_bytes())?;
                label(w, window, c"WinOrLoose", &eu4_harmony_core_native::game_string::unformatted(w.m, if b.won { "WON" } else { "LOST" })?)?;
                for (name, show) in [(c"land_battle", b.land), (c"naval_battle", !b.land)] {
                    if let Some(icon) = w.icon(window, name)? {
                        w.visible(icon.0, show)?;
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
                pass.window(root, false)?;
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
