//! The bottom bar owns an overlapping box, whose rows differ from list box entries.
use super::*;
use eu4_harmony_core_native::{
    objects::{
        campaign::Tag,
        gui::{classes, overlapping},
    },
    points::GameFunction,
};
use panels::{
    actions::ApplyOutcome,
    lists,
    local_actions::{self, PublishedLocalAction},
    widgets::Button,
};

const MENU: usize = 0x11a0;
const NATIVE: usize = 0x815dbc;
const CHAT: usize = 0x8163d8;
const OPEN: GameFunction<2> = GameFunction::at(0x1492610);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x815d9b, "49 8b 8d a0 11 00 00 48 8b 01 48 8d 15 4c 08 4a 01", "menu window containing the wars").uses(&[MENU]),
        Point::mid_hook(0x815db5, "48 8d 95 40 02 00 00", "choose active war shield source", &SOURCE),
        Point::keep(NATIVE, "49 8b cd e8 5c bd ff ff", "war shield player lookup"),
        Point::keep(CHAT, "49 8b bd 78 11 00 00 48 8b 07", "chat update after the war shields"),
        Point::keep(OPEN, "48 89 5c 24 10 57 48 83 ec 20 48 8b f9", "open the war overview on an opponent"),
    ]
}

mid_hook! {
    SOURCE(ctx)->Native=NATIVE,Published=CHAT=>{
        if !panels::uses_ordered_inputs(){
            ctx.rdx=ctx.rbp+0x240;
            return Exit::Native;
        }
        Exit::Published
    }
}

struct Row {
    enemy: Tag,
    root: GuiWindow,
    button: DisplayedObjectId,
    _click: PublishedLocalAction,
}

struct Strip {
    context: PublicationRoot,
    host: HostWindowId,
    list: usize,
    rows: Vec<Row>,
}

static WARS: PageDemands<()> = PageDemands::new();
thread_local! {static STRIP:RefCell<Option<Strip>>=const{RefCell::new(None)};}

pub(in crate::drawing::panels::dialogs) fn reset() {
    if let Some(old) = STRIP.take() {
        tooltips::retire_host(old.host);
    }
    WARS.reset();
}

fn open(m: &Memory, idler: usize, tag: Tag) -> Result<ApplyOutcome> {
    if active() && idler != 0 && STRIP.with_borrow(|s| s.as_ref().is_some_and(|s| s.rows.iter().any(|r| r.enemy == tag))) {
        let owner = m.ptr(idler + WAR_VIEW)?;
        if owner != 0 {
            OPEN.call(m, [owner, tag.0 as usize])?;
            invalidate();
            return Ok(ApplyOutcome::Rebuild);
        }
    }
    Ok(ApplyOutcome::Handled)
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let at = idler.addr();
    let menu = m.ptr(at + MENU)?;
    if menu == 0 {
        reset();
        return Ok(());
    }
    let current = || valid() && m.ptr(at + MENU) == Ok(menu);
    let pass = WidgetPass::new(m, &current);
    let list = pass.call(menu, GuiWindow::FIND_OVERLAPPING_BOX, &[menu, c"WarOverviewButtonList".as_ptr() as usize])?;
    if list == 0 || m.ptr(list)? != m.at(classes::OVERLAPPING_BOX) {
        reset();
        return Ok(());
    }
    let host = HostWindowId::from_addr(menu);
    let context = lease.root();
    WARS.request((), context, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(Query::Wars))).map_err(|e| format!("war shields: {e:?}"))?;
    let entries = match WARS.read(&(), lease) {
        Some(ResolvedDemand::Dialogs(data)) => match data.as_ref() {
            Snapshot::Wars(wars) => wars.as_ref(),
            _ => &[],
        },
        _ => &[],
    };
    let mut state = match STRIP.take() {
        Some(state)
            if state.context.same_context(&context)
                && state.host == host
                && state.list == list
                && state.rows.iter().map(|r| r.enemy).eq(entries.iter().map(|e| e.enemy))
                && state.rows.iter().all(|r| panels::actions::published(r.button).is_some()) =>
        {
            state
        }
        old => {
            if let Some(old) = old {
                tooltips::retire_host(old.host);
            }
            pass.set(list, overlapping::CLEAR, &[list])?;
            let manager = m.ptr(at + panels::scripted::IDLER_SHIELD_HELPER)?;
            if manager == 0 {
                return Ok(());
            }
            let mut rows = Vec::new();
            for entry in entries {
                let row = lists::create(&pass, manager, b"waroverview_shieldItem")?;
                pass.set(list, overlapping::ADD, &[list, row.entry.addr(), 1])?;
                let Some(button) = pass.button(row.root.addr(), c"button_war_overview_item")? else { return Err("missing war overview button".into()) };
                let button = DisplayedObjectId::from_addr(button.0);
                let enemy = entry.enemy;
                let receiver = local_actions::register(host, button, move |m, idler| open(m, idler.addr(), enemy)).ok_or("war strip capacity")?;
                rows.push(Row { enemy, root: row.root, button, _click: receiver });
            }
            Strip { context, host, list, rows }
        }
    };
    let mut tips = BTreeMap::new();
    for (row, entry) in state.rows.iter().zip(entries) {
        if let Some(icon) = pass.icon(row.root.addr(), c"waroverview_icon")? {
            pass.country_shield(at, Button(icon.0), entry.enemy, false)?;
        }
        label(&pass, row.root.addr(), c"progress", format!("{}%", entry.score).as_bytes())?;
        tips.insert(row.button, HoverContent::new(entry.name.clone(), GameText::empty()));
    }
    if !tooltips::publish_host(host, lease.sequence(), tips) {
        return Err("war shield tooltip capacity".into());
    }
    pass.check()?;
    state.context = context;
    STRIP.set(Some(state));
    Ok(())
}
