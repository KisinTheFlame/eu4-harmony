//! The bottom bar owns an overlapping box, whose rows differ from list box entries.
use super::*;
use eu4_harmony_core_domain::dialogs::war::Shield;
use eu4_harmony_core_native::objects::GuiButton;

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

#[derive(Default)]
struct Strip {
    canvas: HostReconciler<Tag>,
    list: usize,
}

static WARS: PageDemands<()> = PageDemands::new();
thread_local! {static STRIP:RefCell<Option<Strip>>=const{RefCell::new(None)};}

pub(in crate::dialogs) fn reset() {
    if let Some(mut state) = STRIP.take() {
        state.canvas.discard();
    }
    WARS.reset();
}

pub(crate) struct RightPress {
    context: PublicationRoot,
    host: HostWindowId,
    enemy: Tag,
    lifetime: u64,
}

pub(crate) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    STRIP.with_borrow(|state| {
        let state = state.as_ref()?;
        let (host, context) = state.canvas.owner()?;
        let enemy = *state.canvas.intent(button)?;
        Some(RightPress { context, host, enemy, lifetime: panels::actions::published(button)?.lifetime().get() })
    })
}
impl RightPress {
    pub(crate) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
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
fn open(m: &Memory, idler: usize, button: DisplayedObjectId, tag: Tag) -> Result<ApplyOutcome> {
    if active() && idler != 0 && STRIP.with_borrow(|s| s.as_ref().is_some_and(|s| s.canvas.intent(button) == Some(&tag))) {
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
    let list = pass.overlapping_box(menu, c"WarOverviewButtonList")?;
    if list == 0 {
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
    let mut state = STRIP.take().unwrap_or_default();
    if state.list != list {
        state.canvas.retire(m, false);
        state.list = list;
    }
    state.canvas.attach(m, host, context);
    let projected = draw(&mut state, &pass, IdlerId::from_addr(at), entries, lease);
    if projected.is_ok() && current() {
        STRIP.set(Some(state));
    } else {
        state.canvas.discard();
    }
    projected
}

fn draw(state: &mut Strip, pass: &WidgetPass, idler: IdlerId, entries: &[Shield], lease: &PublicationLease<'_>) -> Result<()> {
    let list = state.list;
    let mut view = state.canvas.begin_pass(pass, idler)?;
    if pass.m.ptr(idler.addr() + panels::scripted::IDLER_SHIELD_HELPER)? == 0 {
        view.clear_group(list)?;
        state.canvas.discard();
        return Ok(());
    }
    let rows = entries.iter().enumerate().map(|(i, entry)| RowSpec::new(i, b"waroverview_shieldItem").slot(entry.enemy.0));
    view.shield_group_at(list, rows, |row, i| shield(row, &entries[i]))?;
    // The idler shows the overlapping box even when the last war ends.
    pass.visible(list, true)?;
    pass.check()?;
    state.canvas.commit_controls(Some(lease.sequence()), |button, enemy| {
        let id = button.id;
        button.local(move |m, idler| open(m, idler.addr(), id, enemy))
    })
}

fn shield(row: &mut Scope<Tag>, entry: &Shield) -> Result<()> {
    let button = ButtonNode::new(c"button_war_overview_item", Click::Bound(entry.enemy), &entry.tip).show(Visibility::Scripted(true));
    if !row.paint_button(button, |w, b| w.set(b.0, GuiButton::SET_RIGHT_CLICK, &[b.0, 1]))? {
        return Err("missing war overview button".into());
    }
    let idler = row.idler().addr();
    row.paint(IconNode::new(c"waroverview_icon", TipSpec::Empty), |w, i| w.icon_shield(idler, i, entry.enemy).map(drop))?;
    row.field(LabelNode::new(c"progress", Some(entry.progress.as_bytes()), TipSpec::Empty).row().show(Visibility::Scripted(true)))?;
    row.image(IconNode::new(c"war_enthusiasm_icon", &entry.enthusiasm).sprite(entry.sprite).show(Visibility::Scripted(!entry.sprite.is_empty())))?;
    Ok(())
}
