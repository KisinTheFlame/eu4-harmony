//! Resolve a message while its simulation-owned action is being recorded.
use super::{interaction, panels::dialogs::messages::*};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::{dialogs::goto::Navigation, ProvinceId, Tag};
use eu4_harmony_core_native::{game_string, memory::Memory};

use crate::drawing::{
    gui_queue::effects,
    publication::{MessageGuiEffect as Effect, SelectionTarget},
    sim_loop,
};
use eu4_harmony_core_world::{self as game, domain::dialogs::goto as destination};

pub(super) fn simulation_goto(m: &Memory, message: usize) -> Result<bool> {
    if message == 0 {
        return Ok(true);
    }
    effects::close_map(m);
    effects::record(Effect::DismissPanelDialog);
    let settings = m.ptr(message + SETTINGS)?;
    if settings == 0 {
        return Ok(true);
    }
    let ctx = game::world_context_any(m).map_err(|e| e.message)?;
    let key = game_string::read(m, settings + KEY)?;
    let detail = game_string::read(m, message + DETAIL)?;
    let sender = Tag(m.u64(message + SENDER)?);
    let other = Tag(m.u64(message + OTHER)?);
    let location = m.ptr(message + LOCATION)?;
    let province = if location != 0 {
        game::Province::from_addr(location)
    } else if key == b"BUILDING_DONE" {
        game::country(m, &ctx, if sender.valid() { sender } else { other }).ok().and_then(|c| c.capital(m).ok().flatten())
    } else {
        None
    }
    .and_then(|p| p.id(m).ok())
    .and_then(|i| u32::try_from(i).ok())
    .and_then(ProvinceId::new);
    let action = classify(&key, &detail, sender, other, province);
    match action {
        GoTo::Stop { actor, target } if ctx.player.acting() == Some(actor) => {
            if let Some(cmd) = destination::stop(m, &ctx, actor, target) {
                let session = game::command_session(m, &ctx).map_err(|e| e.message)?;
                if let game::commands::CommandSubmission::Posted(ticket) = game::commands::post_session_command(m, session, cmd).map_err(|e| e.message)? {
                    effects::posted(ticket);
                }
            }
        }
        GoTo::Travel(req) => match destination::read(m, &ctx, req).map_err(|e| e.message)? {
            Navigation::Camera { select, position } => {
                if let Some(id) = select {
                    if let Some(prov) = game::province_array(m, ctx.world).map_err(|e| e.message)?.get(id.get() as usize) {
                        sim_loop::selection::add_active(m, prov.addr() + interaction::PROVINCE_SELECTABLE)?;
                        sim_loop::queue_selection(SelectionTarget::Province(id));
                    }
                }
                effects::record(Effect::LookAt { x: position.x.into(), y: position.y.into() });
            }
            Navigation::Window(window) => {
                effects::record(Effect::ToggleMechanic(window));
            }
            nav => {
                effects::record(Effect::Navigate(nav));
            }
        },
        _ => {}
    }
    Ok(action.keep_open())
}
