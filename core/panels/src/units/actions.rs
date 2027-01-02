use super::*;
use crate::bindings::{Button, Registration};
pub(super) fn register(root: HostWindowId, context: PublicationRoot) -> impl FnMut(Button, Intent) -> Result<Registration> {
    move |button, intent| match intent {
        Intent::Recruit(actor, request) => button.local(move |m, idler| {
            if !native::ordered() || Windows::get(m, idler.addr())?.leaders != root.addr() {
                return Ok(ApplyOutcome::Handled);
            }
            panels::map_prompts::leader::open(idler, context, actor, request)
        }),
        Intent::TransferKind(actor, command) => button.local(move |m, idler| {
            reorg::submit(m, idler.addr(), root, context, actor, command.transfer_order(false))?;
            Ok(ApplyOutcome::Handled)
        }),
        Intent::PickFleet(actor, fleet, mode, stop) => button.local(move |m, idler| {
            if native::ordered()
                && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                && Windows::get(m, idler.addr())?.single == root.addr()
                && STATE.with_borrow(|s| s.selection.cards == [fleet] && s.selection.mission == Some(Mission::Fleet))
            {
                if let Some(command) = &stop {
                    let order = panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(command.clone()) };
                    panels::map_prompts::submit(context, [order]).map_err(|e| format!("fleet cancellation refused: {e:?}"))?;
                }
                STATE.with_borrow_mut(|s| s.selection.apply(&Local::Menu(Some(mode))));
            }
            Ok(ApplyOutcome::Rebuild)
        }),
        Intent::SendFleet(actor, cmd) => button.local(move |m, idler| {
            if native::ordered()
                && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                && Windows::get(m, idler.addr())?.single == root.addr()
                && STATE.with_borrow(|s| cmd.matches_fleet_picker(&s.selection.cards, s.selection.mission))
            {
                let order = panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(cmd.clone()) };
                panels::map_prompts::submit(context, [order]).map_err(|e| format!("naval mission refused: {e:?}"))?;
                STATE.with_borrow_mut(|s| s.selection.apply(&Local::Menu(None)));
            }
            Ok(ApplyOutcome::Rebuild)
        }),
        Intent::Template(actor, cmd) => button.local(move |m, idler| {
            if native::ordered() && panels::ordered_root().is_some_and(|live| live.same_context(&context)) && Windows::get(m, idler.addr())?.bar == root.addr()
            {
                let order = panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(cmd.clone()) };
                panels::map_prompts::submit(context, [order]).map_err(|e| format!("unit template refused: {e:?}"))?;
                STATE.with_borrow_mut(|s| s.selection.apply(&Local::Menu(None)));
            }
            Ok(ApplyOutcome::Rebuild)
        }),
        Intent::Create(actor, id, cmd) => button.local(move |m, idler| {
            if native::ordered()
                && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                && Windows::get(m, idler.addr())?.single == root.addr()
            {
                let created = std::sync::Arc::new(std::sync::OnceLock::new());
                let order = panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(cmd.clone().with_new_unit(created.clone())) };
                panels::map_prompts::submit(context, [order]).map_err(|e| format!("new unit refused: {e:?}"))?;
                STATE.with_borrow_mut(|s| s.new_unit = Some(NewUnit { source: id, created }));
            }
            Ok(ApplyOutcome::Rebuild)
        }),
        Intent::Assign(actor, cmd) => button.local(move |m, idler| {
            if native::ordered()
                && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                && Windows::get(m, idler.addr())?.leaders == root.addr()
            {
                let order = panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(cmd.clone()) };
                panels::map_prompts::submit(context, [order]).map_err(|e| format!("leader assignment refused: {e:?}"))?;
                close_leaders_on_gui(m, idler.addr());
            }
            Ok(ApplyOutcome::Rebuild)
        }),
        Intent::Order(actor, cmd) => button.command(actor, DomainCommand::Units(cmd)),
        Intent::Prompt(actor, cmd, prompt) => button.local(move |m, idler| {
            if native::ordered()
                && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                && Windows::get(m, idler.addr())?.roots().any(|r| r == root.addr())
            {
                panels::map_prompts::confirm_domain(
                    m,
                    idler.addr(),
                    context,
                    actor,
                    DomainCommand::Units(cmd.clone()),
                    (*prompt).clone(),
                    (Windows::get(m, idler.addr())?.leaders == root.addr()).then_some(close_leaders_on_gui),
                )?;
            }
            Ok(ApplyOutcome::Handled)
        }),
        Intent::Local(action) => button.local(move |m, idler| {
            if !native::ordered() {
                return Ok(ApplyOutcome::Handled);
            }
            let windows = Windows::get(m, idler.addr())?;
            if !windows.roots().any(|r| r == root.addr()) {
                return Ok(ApplyOutcome::Handled);
            }
            if let Local::Diplomacy(tag) = action {
                panels::open_diplomacy(m, idler.addr(), tag)?;
                return Ok(ApplyOutcome::Rebuild);
            }
            if let Local::NodeCenter(id) = action {
                crate::host().center(m, idler.addr(), id)?;
                return Ok(ApplyOutcome::Rebuild);
            }
            if action == Local::Ignore {
                return Ok(ApplyOutcome::Handled);
            }
            if let Local::Cargo(id, armies) = &action {
                if crate::host().replace_map_units(*id, armies) {
                    close_leaders_on_gui(m, idler.addr());
                }
                return Ok(ApplyOutcome::Rebuild);
            }
            if let Local::Cycle(id, next) = action {
                if let Some(target) = next {
                    crate::host().cycle_units(m, idler.addr(), id, target)?;
                }
                return Ok(ApplyOutcome::Rebuild);
            }
            if action == Local::GotoSiege {
                m.write(idler.addr() + panels::provinces::SHOW_SIEGE, &[1])?;
                STATE.with_borrow_mut(|s| s.views = native::SelectionViews::default());
            }
            let change = action.selection_change();
            if change.is_some_and(|change| !crate::host().edit_map_units(change)) {
                return Ok(ApplyOutcome::Rebuild);
            }
            if action == Local::Reorganize {
                Windows::show_reorg(m, idler.addr(), windows.reorg == 0)?;
            } else if (change.is_some() || action == Local::Clear) && windows.reorg != 0 {
                Windows::show_reorg(m, idler.addr(), false)?;
            }
            if matches!(action, Local::OpenLeaders(_)) {
                Windows::show_leaders(m, idler.addr())?;
            } else if action == Local::CloseLeaders || (windows.leaders != 0 && matches!(action, Local::Units(_) | Local::Clear)) {
                close_leaders_on_gui(m, idler.addr());
            }
            if action == Local::Clear {
                if let Some(context) = panels::ordered_root() {
                    crate::host().clear_map(m, idler.addr(), context)?;
                }
            }
            STATE.with_borrow_mut(|s| s.selection.apply(&action));
            Ok(ApplyOutcome::Rebuild)
        }),
    }
}
// Both mouse buttons share a registration. Rebinding to a different
// source, destination or group of members expires the right press too.
pub(crate) enum RightPress {
    Diplomacy(panels::PressStamp),
    Transfer { stamp: panels::PressStamp, root: HostWindowId, actor: Tag },
}
pub(crate) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    STATE.with_borrow(|state| {
        state.hosts.iter().find_map(|(&root, host)| {
            let stamp = || panels::panel_bus().capture_press(panels::actions::published(button)?.lifetime());
            match host.canvas.intent(button)? {
                Intent::Local(Local::Diplomacy(_)) => Some(RightPress::Diplomacy(stamp()?)),
                Intent::TransferKind(actor, _) => Some(RightPress::Transfer { stamp: stamp()?, root: HostWindowId::from_addr(root), actor: *actor }),
                _ => None,
            }
        })
    })
}
impl RightPress {
    pub(crate) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(current) = panels::actions::published(button) else { return Ok(()) };
        match self {
            Self::Diplomacy(stamp) => {
                panels::Action::from(current).apply(m, idler, Some(stamp))?;
            }
            Self::Transfer { stamp, root, actor } => {
                if !panels::panel_bus().validate_press(stamp, current.lifetime()) {
                    return Ok(());
                }
                let Some(context) = panels::ordered_root() else { return Ok(()) };
                let order = STATE.with_borrow(|state| {
                    let Intent::TransferKind(_, command) = state.hosts.get(&root.addr())?.canvas.intent(button)? else { return None };
                    command.transfer_order(true)
                });
                reorg::submit(m, idler, root, context, actor, order)?;
            }
        }
        Ok(())
    }
}
