use super::*;
mod overview;
pub(crate) mod strip;
use eu4_harmony_core_domain::dialogs::war::{Battle, Overview, Participant};
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_domain::Tag;
use eu4_harmony_core_native::objects::GuiManager;
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::positions, war_peace as formatting},
    points::GameFunction,
};
use formatting::{ALLIES, ENEMY, OFFER, OPPONENTS};
use panels::{actions::ApplyOutcome, tooltips};
use std::{cmp::Ordering, ffi::CStr};

pub(crate) const WAR_VIEW: usize = 0x10b8;
pub(crate) const WINDOW: usize = 0x30;
pub(crate) const HISTORY_WINDOW: usize = 0x40;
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

type Sort = TableSort<usize>;
fn sort_by(sort: &mut Sort, column: usize) {
    let reverse = sort.descending;
    sort.toggle(column, |_| reverse);
}
fn participant(sort: Sort, a: &Participant, b: &Participant) -> Ordering {
    b.leader
        .cmp(&a.leader)
        .then_with(|| {
            sort.compare(a, b, |column, a, b| match column {
                1 => b.enthusiasm.cmp(&a.enthusiasm),
                2 => b.exhaustion.cmp(&a.exhaustion),
                3 => b.stability.cmp(&a.stability),
                4 => b.balance.cmp(&a.balance),
                5 => b.participation.cmp(&a.participation),
                _ => a.name.cmp(&b.name),
            })
        })
        .then_with(|| a.name.cmp(&b.name))
        .then_with(|| a.tag.index().cmp(&b.tag.index()))
        .then_with(|| a.tag.0.cmp(&b.tag.0))
}
fn battle(sort: Sort, a: &Battle, b: &Battle) -> Ordering {
    sort.compare(a, b, |column, a, b| match column {
        1 => b.land.cmp(&a.land),
        2 => a.name.cmp(&b.name),
        3 => a.numbers.cmp(&b.numbers),
        4 => b.score.cmp(&a.score),
        5 => b.won.cmp(&a.won),
        _ => a.index.cmp(&b.index),
    })
    .then_with(|| a.index.cmp(&b.index))
}
const US: [&CStr; 6] =
    [c"sort_us_name", c"sort_us_war_capacity", c"sort_us_war_exhaustion", c"sort_us_stability", c"sort_us_economy", c"sort_us_participation"];
const THEM: [&CStr; 6] =
    [c"sort_them_name", c"sort_them_war_capacity", c"sort_them_war_exhaustion", c"sort_them_stability", c"sort_them_economy", c"sort_them_participation"];
const HISTORY: [&CStr; 5] = [c"sort_type", c"sort_name", c"sort_winloose", c"sort_score", c"sort_win"];
struct Page {
    enemy: u64,
    owner: usize,
    sorts: [Sort; 3],
    canvas: HostReconciler<Choice>,
}
static DEMAND: PageDemands<()> = PageDemands::new();
thread_local! {static PAGE:RefCell<Option<Page>>=const{RefCell::new(None)};}

pub(super) fn reset() {
    if let Some(mut page) = PAGE.take() {
        page.canvas.discard();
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

pub(crate) fn close_on_transition(m: &Memory, idler: usize) -> Result<()> {
    let owner = m.ptr(idler + WAR_VIEW)?;
    if owner != 0 && active() {
        close(m, owner)?;
    }
    Ok(())
}

replace_hook! {WAR_HOVER(ctx)=>{
    if !panels::uses_ordered_inputs()||crate::host().formatting(ctx.rcx,ctx.r8){return Replace::Original}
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
            panels::map_prompts::submit(root, [crate::publication::OrderedCommand::Domain { actor: root.viewer.acting_country(), command }])
                .map_err(|e| format!("war leadership refused: {e:?}"))?;
        }
        Choice::Sort { table, column } => {
            PAGE.with_borrow_mut(|page| {
                if let Some(page) = page.as_mut().filter(|p| p.owner == owner) {
                    sort_by(&mut page.sorts[table], column);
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
        let b = WidgetPass::new(&m, &active).button(p.canvas.owner()?.0.addr(), name).ok()??;
        p.canvas.intent(DisplayedObjectId::from_addr(b.0)).copied()
    }) else {
        return;
    };
    if let Err(e) = choose(&m, panels::gui_idler_addr(), owner, choice) {
        log_once!("drawing: war choice failed: {e}");
    }
}

fn sort_click(owner: usize, button: usize, history: bool) {
    let Some(choice @ Choice::Sort { table, .. }) = PAGE.with_borrow(|page| {
        let page = page.as_ref().filter(|p| p.owner == owner)?;
        page.canvas.intent(DisplayedObjectId::from_addr(button)).copied()
    }) else {
        return;
    };
    if (table == 2) == history {
        if let Err(e) = choose(&hooked_memory(), panels::gui_idler_addr(), owner, choice) {
            log_once!("drawing: war sort failed: {e}");
        }
    }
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
handler!(COUNTRIES, |owner, button| sort_click(owner, button, false));
handler!(BATTLES, |owner, button| sort_click(owner, button, true));
handler!(REFRESH, |_, _| invalidate());
handler!(FRAME, |_, _| {});

fn battle_score(n: i32) -> String {
    let value = n.unsigned_abs();
    format!("{}{}.{:02}", if n < 0 { "-" } else { "" }, value / 1000, value % 1000 / 10)
}
fn score_place(anchor: GuiPos, score: i32, max: i32) -> GuiPos {
    let [x, y] = anchor.xy();
    let dx = ((score as f32 * 100. / max.max(1) as f32 + 100.) / 200. * 450.) as i32;
    GuiPos::new(x + 24 + dx, y + 375)
}

fn draw(page: &mut Page, pass: &WidgetPass, idler: usize, overview: &Overview, lease: &PublicationLease<'_>) -> Result<()> {
    let owner = page.owner;
    let enemy = page.enemy;
    let mut view = page.canvas.begin_pass(pass, IdlerId::from_addr(idler))?;
    let root = view.window().addr();
    overview::draw(&mut view, owner, overview, page.sorts, lease.root().viewer.acting_country())?;
    pass.check()?;
    page.canvas.commit_controls(Some(lease.sequence()), |button, choice| {
        button.local(move |m, current| {
            if active()
                && current.addr() == idler
                && m.ptr(idler + WAR_VIEW)? == owner
                && m.ptr(owner + WINDOW)? == root
                && m.u64(owner + ENEMY)? == enemy
                && m.u8(root + GuiWindow::OPEN)? != 0
            {
                return choose(m, idler, owner, choice);
            }
            Ok(ApplyOutcome::Handled)
        })
    })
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
    let mut page = PAGE.take().unwrap_or_else(|| Page { owner, enemy, sorts: [Sort::new(0, false); 3], canvas: HostReconciler::default() });
    if page.owner != owner || page.enemy != enemy {
        page.canvas.discard();
        page.owner = owner;
        page.enemy = enemy;
        page.sorts = [Sort::new(0, false); 3];
    }
    if page.canvas.attach(m, host, context).is_some() {
        page.sorts = [Sort::new(0, false); 3];
    }
    let projected: Result<bool> = (|| {
        DEMAND
            .request((), context, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(Query::War { enemy })))
            .map_err(|e| format!("war demand: {e:?}"))?;
        if let Some(ResolvedDemand::Dialogs(data)) = DEMAND.read(&(), lease) {
            if let Snapshot::War(overview) = data.as_ref() {
                if overview.us.is_empty() || overview.them.is_empty() {
                    page.canvas.discard();
                    close(m, owner)?;
                    return Ok(false);
                }
                draw(&mut page, &pass, idler.addr(), overview, lease)?;
            }
        }
        Ok(current())
    })();
    if matches!(projected, Ok(true)) {
        PAGE.set(Some(page));
    } else {
        page.canvas.discard();
    }
    projected.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_domain::Tag;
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
                let sort = Sort::new(column, reverse);
                rows.sort_by(|a, b| participant(sort, a, b));
                assert_eq!(rows.each_ref().map(|p| p.tag.0), [9, 3, 7]);
                battles.sort_by(|a, b| battle(sort, a, b));
                assert_eq!(battles[0].index, if column == 0 && reverse { 9 } else { 4 });
            }
        }
        let mut sort = Sort::new(0, false);
        rows[2].exhaustion = 9000;
        sort_by(&mut sort, 2);
        assert_eq!(participant(sort, &rows[2], &rows[1]), Ordering::Less);
        sort_by(&mut sort, 2);
        assert_eq!(participant(sort, &rows[2], &rows[1]), Ordering::Greater);
    }
}
