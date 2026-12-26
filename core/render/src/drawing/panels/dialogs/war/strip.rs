//! The bottom bar owns an overlapping box, whose rows differ from list box entries.
use super::*;
use eu4_harmony_core_native::objects::{
    campaign::Tag,
    gui::{classes, overlapping},
};
use panels::{
    actions::ApplyOutcome,
    lists,
    local_actions::{self, PublishedLocalAction},
};

const MENU: usize = 0x11a0;
const NATIVE: usize = 0x815dbc;
const CHAT: usize = 0x8163d8;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x815d9b, "49 8b 8d a0 11 00 00 48 8b 01 48 8d 15 4c 08 4a 01", "menu window containing the wars").uses(&[MENU]),
        Point::mid_hook(0x815db5, "48 8d 95 40 02 00 00", "choose active war shield source", &SOURCE),
        Point::keep(NATIVE, "49 8b cd e8 5c bd ff ff", "war shield player lookup"),
        Point::keep(CHAT, "49 8b bd 78 11 00 00 48 8b 07", "chat update after the war shields"),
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

pub(in crate::drawing::panels) struct RightPress {
    context: PublicationRoot,
    host: HostWindowId,
    enemy: Tag,
    lifetime: u64,
}

pub(in crate::drawing::panels) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    STRIP.with_borrow(|state| {
        let state = state.as_ref()?;
        let row = state.rows.iter().find(|r| r.button == button)?;
        Some(RightPress { context: state.context, host: state.host, enemy: row.enemy, lifetime: panels::actions::published(button)?.lifetime().get() })
    })
}
impl RightPress {
    pub(in crate::drawing::panels) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(current) = right_press(button, true) else { return Ok(()) };
        if active()
            && idler != 0
            && m.ptr(idler + MENU)? == self.host.addr()
            && current.host == self.host
            && current.enemy == self.enemy
            && self.lifetime == current.lifetime
            && self.context.same_context(&current.context)
            && current.context.viewer.acting_country().is_some()
        {
            super::super::peace::open(m, idler, self.enemy)?;
        }
        Ok(())
    }
}
fn open(m: &Memory, idler: usize, tag: Tag) -> Result<ApplyOutcome> {
    if active() && idler != 0 && STRIP.with_borrow(|s| s.as_ref().is_some_and(|s| s.rows.iter().any(|r| r.enemy == tag))) {
        let owner = m.ptr(idler + WAR_VIEW)?;
        if owner != 0 {
            super::open(m, owner, tag)?;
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
                pass.set(button.0, eu4_harmony_core_native::objects::GuiButton::SET_RIGHT_CLICK, &[button.0, 1])?;
                let button = DisplayedObjectId::from_addr(button.0);
                let enemy = entry.enemy;
                let receiver = local_actions::register(host, button, move |m, idler| open(m, idler.addr(), enemy)).ok_or("war strip capacity")?;
                rows.push(Row { enemy, root: row.root, button, _click: receiver });
            }
            Strip { context, host, list, rows }
        }
    };
    // The idler shows the overlapping box even when the last war ends.
    pass.visible(list, true)?;
    let mut tips = BTreeMap::new();
    for (row, entry) in state.rows.iter().zip(entries) {
        pass.scripted(row.button.addr(), true)?;
        if let Some(icon) = pass.icon(row.root.addr(), c"waroverview_icon")? {
            pass.icon_shield(at, icon, entry.enemy)?;
        }
        if let Some(progress) = pass.row_label(row.root.addr(), c"progress")? {
            pass.text(progress, entry.progress.as_bytes())?;
            pass.scripted(progress.0, true)?;
        }
        sprite(&pass, row.root.addr(), c"war_enthusiasm_icon", entry.sprite)?;
        tip(&mut tips, row.button.addr(), &entry.tip);
        if let Some(icon) = pass.icon(row.root.addr(), c"war_enthusiasm_icon")? {
            tip(&mut tips, icon.0, &entry.enthusiasm);
        }
    }
    if !tooltips::publish_host(host, lease.sequence(), tips) {
        return Err("war shield tooltip capacity".into());
    }
    pass.check()?;
    state.context = context;
    STRIP.set(Some(state));
    Ok(())
}
