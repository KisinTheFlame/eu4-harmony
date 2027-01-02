use super::*;

fn close_building_list(_: &Memory, _: usize) {
    HOSTS.with_borrow_mut(|hosts| {
        if let Some(host) = hosts.get_mut(&View::Province) {
            host.display.local.apply(Local::BuildingList(false));
        }
    });
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
}

fn close_edicts_window(m: &Memory, _: usize) {
    HOSTS.with_borrow_mut(|hosts| {
        if let Some(host) = hosts.get_mut(&View::Province) {
            host.display.local.edicts = false;
            let _ = host.retire_edicts_window(m);
        }
    });
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
}

pub(super) fn register(
    live: Live,
    context: PublicationRoot,
    actor: panels::Tag,
) -> impl FnMut(panels::bindings::Button, Intent) -> Result<panels::bindings::Registration> {
    move |button, intent| match intent {
        Intent::LeaveSiege(destination) => button.local(move |m, idler| destination.open(m, idler.addr(), live, context)),
        Intent::RightOnly(_) | Intent::Disabled => button.local(|_, _| Ok(ApplyOutcome::Handled)),
        Intent::SendColonist(picker, command) => {
            button.local(move |m, idler| project::submit_colonist(m, idler.addr(), live, context, actor, picker, &command))
        }
        Intent::Construct(command, confirm) => button.local(move |m, idler| {
            use crate::publication::OrderedCommand;
            if controllers::bypass() || controllers::live(m, idler.addr(), live.query.view)? != Some(live) {
                return Ok(ApplyOutcome::Handled);
            }
            let Some(root) = panels::ordered_root().filter(|r| r.same_context(&context)) else { return Ok(ApplyOutcome::Handled) };
            let active = HOSTS.with_borrow(|hosts| hosts.get(&View::Province).is_some_and(|h| h.live == live && h.display.local.building_list));
            if !active {
                return Ok(ApplyOutcome::Handled);
            }
            if let Some(text) = &confirm {
                panels::map_prompts::confirm_domain(
                    m,
                    idler.addr(),
                    root,
                    actor,
                    DomainCommand::Provinces(command.clone()),
                    text.clone(),
                    Some(close_building_list),
                )?;
                return Ok(ApplyOutcome::Handled);
            }
            let build = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Provinces(command.clone()) };
            panels::map_prompts::submit(root, [build]).map_err(|e| format!("building command refused {e:?}"))?;
            HOSTS.with_borrow_mut(|hosts| {
                if let Some(host) = hosts.get_mut(&View::Province).filter(|h| h.live == live) {
                    host.display.local.apply(Local::BuildingList(false));
                }
            });
            Ok(ApplyOutcome::Rebuild)
        }),
        Intent::Enact(command, confirm) => button.local(move |m, idler| {
            use crate::publication::OrderedCommand;
            if controllers::bypass() || controllers::live(m, idler.addr(), live.query.view)? != Some(live) {
                return Ok(ApplyOutcome::Handled);
            }
            let Some(root) = panels::ordered_root().filter(|r| r.same_context(&context)) else { return Ok(ApplyOutcome::Handled) };
            if let Some(text) = &confirm {
                panels::map_prompts::confirm_domain(
                    m,
                    idler.addr(),
                    root,
                    actor,
                    DomainCommand::Provinces(command.clone()),
                    text.clone(),
                    Some(close_edicts_window),
                )?;
                return Ok(ApplyOutcome::Handled);
            }
            let enact = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Provinces(command.clone()) };
            panels::map_prompts::submit(root, [enact]).map_err(|e| format!("edict command refused {e:?}"))?;
            close_edicts_window(m, idler.addr());
            Ok(ApplyOutcome::Rebuild)
        }),
        Intent::ReassignMerchant(command) => button.local(move |m, idler| {
            use crate::publication::OrderedCommand;
            if controllers::bypass() || controllers::live(m, idler.addr(), live.query.view)? != Some(live) {
                return Ok(ApplyOutcome::Handled);
            }
            let Some(root) = panels::ordered_root().filter(|r| r.same_context(&context)) else { return Ok(ApplyOutcome::Handled) };
            let reassign = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Provinces(command.clone()) };
            panels::map_prompts::submit(root, [reassign]).map_err(|e| format!("merchant command refused {e:?}"))?;
            m.write(live.owner + project::PICKING_MERCHANT, &[0])?;
            HOSTS.with_borrow_mut(|hosts| {
                if let Some(host) = hosts.get_mut(&View::Trade).filter(|h| h.live == live) {
                    host.display.local.picking_merchant.close();
                }
            });
            panels::pass::invalidate_projection();
            crate::host().bump_gui_reuse_epoch();
            Ok(ApplyOutcome::Rebuild)
        }),
        Intent::StateCores(commands, confirm) => {
            let id = button.id;
            button.local(move |m, idler| {
                use crate::publication::{InputPayload, OrderedCommand, OrderedInput};
                if controllers::bypass() || controllers::live(m, idler.addr(), live.query.view)? != Some(live) {
                    return Ok(ApplyOutcome::Handled);
                }
                let Some(root) = panels::ordered_root().filter(|r| r.same_context(&context)) else { return Ok(ApplyOutcome::Handled) };
                if let Some(text) = &confirm {
                    let domain_cmds: Box<[_]> = commands.iter().cloned().map(DomainCommand::Provinces).collect();
                    panels::map_prompts::confirm_domain_batch(m, idler.addr(), root, actor, domain_cmds, text.clone(), None)?;
                    return Ok(ApplyOutcome::Handled);
                }
                let Some(bound) = panels::actions::published(id) else { return Ok(ApplyOutcome::Handled) };
                let binding = bound.lifetime();
                let batch = commands
                    .iter()
                    .map(|order| {
                        let command = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Provinces(order.clone()) };
                        OrderedInput::new(
                            panels::next_input_serial(),
                            root.session,
                            root.incarnation,
                            root.viewer_serial,
                            InputPayload::Command { binding, command },
                        )
                    })
                    .collect();
                panels::GuiInputs::batch(root, batch).map_err(|e| format!("state core admission: {e:?}"))?;
                Ok(ApplyOutcome::Handled)
            })
        }
        Intent::Boost(choices) => button.local(move |m, idler| {
            if controllers::bypass() || controllers::live(m, idler.addr(), live.query.view)? != Some(live) {
                return Ok(ApplyOutcome::Handled);
            }
            let Some(root) = panels::ordered_root().filter(|r| r.same_context(&context)) else { return Ok(ApplyOutcome::Handled) };
            let choice = &choices[usize::from(crate::host().modifiers_held().shift)];
            panels::map_prompts::confirm_domain(m, idler.addr(), root, actor, DomainCommand::Provinces(choice.command.clone()), choice.prompt.clone(), None)?;
            Ok(ApplyOutcome::Handled)
        }),
        Intent::Order(_, Some(_)) | Intent::Setup(..) => {
            let (command, text, setup) = match intent {
                Intent::Setup(command, text, setup) => (command, text, Some(setup)),
                Intent::Order(command, Some(text)) => (command, text, None),
                _ => unreachable!(),
            };
            button.local(move |m, idler| {
                if controllers::bypass() || controllers::live(m, idler.addr(), live.query.view)? != Some(live) {
                    return Ok(ApplyOutcome::Handled);
                }
                let Some(root) = panels::ordered_root().filter(|r| r.same_context(&context)) else { return Ok(ApplyOutcome::Handled) };
                let close = matches!(command.action, Action::AddClientState(_) | Action::CreateClientState);
                if close {
                    HOSTS.with_borrow_mut(|hosts| {
                        if let Some(host) = hosts.get_mut(&live.query.view).filter(|h| h.live == live) {
                            host.display.local.client_states = false;
                        }
                    });
                }
                if let Some(setup) = &setup {
                    panels::map_prompts::client_state(m, idler.addr(), root, actor, command.clone(), &text, setup)?;
                } else {
                    panels::map_prompts::confirm_domain(m, idler.addr(), root, actor, DomainCommand::Provinces(command.clone()), text.clone(), None)?;
                }
                Ok(if close { ApplyOutcome::Rebuild } else { ApplyOutcome::Handled })
            })
        }
        Intent::Order(command, None) if command.action == Action::MergeSiegeUnits => {
            button.command_with_sound(actor, DomainCommand::Provinces(command), Some(b"mergearmynavy"))
        }
        Intent::Order(command, None) => button.command(actor, DomainCommand::Provinces(command)),
        Intent::Local(change) => button.local(move |m, idler| {
            if controllers::bypass() || controllers::live(m, idler.addr(), live.query.view)? != Some(live) {
                return Ok(ApplyOutcome::Handled);
            }
            let changed = HOSTS.with_borrow_mut(|hosts| {
                let Some(host) = hosts.get_mut(&live.query.view).filter(|h| h.live == live) else { return false };
                host.display.local.apply(change);
                if live.query.view == View::Province {
                    if host.display.local.buildings_button_synced {
                        BUILDINGS_BUTTON_SYNCED_OWNER.set(Some(live.owner));
                    }
                    PRESERVED_PROVINCE_LOCAL.set(Some((live.owner, host.context.incarnation, host.display.local.preserved_across_close())));
                }
                true
            });
            if !changed {
                return Ok(ApplyOutcome::Handled);
            }
            match change {
                Local::Minorities(MinorityPicker::Closed) => project::hide_minorities(m, idler.addr(), live)?,
                Local::Close => {
                    controllers::dismiss(&WidgetPass::new(m, &panels::uses_ordered_inputs), idler.addr(), live)?;
                }
                Local::SelectProvince(id) if live.query.view == View::Colony => {
                    // A colony's owner is the child controller. Resolve the parent from the idler.
                    panels::with_interface_session(
                        |p| -> Result<()> {
                            if p.root().same_context(&context) && p.provinces().province_controller_slot(id).is_some() {
                                controllers::select_province_on_gui(m, idler.addr(), p, id)?;
                                let _ = crate::host().center(m, idler.addr(), id);
                            }
                            Ok(())
                        },
                        || Ok(()),
                    )
                    .unwrap_or(Ok(()))?;
                }
                Local::SelectProvince(id) => {
                    if let Some(root) = panels::ordered_root().filter(|r| r.same_context(&context)) {
                        crate::host().select_map_province(root, id);
                    }
                    let _ = crate::host().center(m, idler.addr(), id);
                    controllers::select_from_page(m, live.owner, context, id)?;
                }
                Local::Flagship(province) => panels::builders::open_flagship(m, idler.addr(), context, province)?,
                Local::Recruit(Recruitment::Mercenaries) => panels::builders::open_companies(m, idler.addr(), context)?,
                Local::Diplomacy(tag) => panels::open_diplomacy(m, idler.addr(), tag)?,
                Local::Siege(id) => {
                    let siege = panels::with_interface_session(
                        |p| p.root().same_context(&context).then(|| p.provinces().get(id)?.displayable_siege).flatten(),
                        || None,
                    )
                    .flatten();
                    if let Some(siege) = siege {
                        let view = m.ptr(idler.addr() + SIEGE_VIEW)?;
                        if view != 0 {
                            close_all_on_gui(m, idler.addr())?;
                            m.write(idler.addr() + SHOW_SIEGE, &[1])?;
                            crate::open_siege(m, view, siege)?;
                        }
                    }
                }
                Local::TradeNode { id, center } => {
                    panels::with_interface_session(
                        |p| p.root().same_context(&context).then(|| controllers::open_trade_node_at(m, idler.addr(), p, id, center)),
                        || None,
                    )
                    .flatten()
                    .unwrap_or(Ok(()))?;
                }
                Local::PickMerchant(_) => {
                    m.write(live.owner + project::PICKING_MERCHANT, &[1])?;
                }
                Local::Edicts | Local::State(_) | Local::ToggleState => {
                    HOSTS.with_borrow_mut(|hosts| {
                        if let Some(host) = hosts.get_mut(&View::Province).filter(|h| h.live == live && (!h.display.local.state || !h.display.local.edicts)) {
                            let _ = host.retire_edicts_window(m);
                        }
                    });
                }
                _ => {}
            }
            panels::pass::invalidate_projection();
            crate::host().bump_gui_reuse_epoch();
            Ok(ApplyOutcome::Rebuild)
        }),
    }
}
