//! One demand per live host. A publication can outlive a window and its
//! address can be reused, so a matching key alone never authorizes a write.

use super::*;
use crate::drawing::{
    panels::{displayed_open, next_intent_serial},
    publication::{world_executor, DemandHandle, DemandKey, DemandScope, PureOperation, ResolvedDemand, MAX_DEMAND_CONSUMERS},
    staged,
};
use std::sync::Arc;

static HOST_WINDOW_DEMANDS: Mutex<BTreeMap<HostWindowId, DemandHandle>> = Mutex::new(BTreeMap::new());

pub(super) fn lookup(host: HostWindowId) -> Option<DemandHandle> {
    HOST_WINDOW_DEMANDS.lock().unwrap_or_else(|e| e.into_inner()).get(&host).cloned()
}

pub(in crate::drawing) fn host_name(host: HostWindowId) -> Option<ContentKey> {
    let entry = lookup(host)?;
    if !entry.context.same_context(&world_executor().active_context()?.root()) {
        return None;
    }
    match entry.key.scope {
        DemandScope::HostWindow { host_window, .. } => Some(host_window),
        _ => None,
    }
}

pub(in crate::drawing) fn window_name(m: &Memory, host: HostWindowId) -> Result<ContentKey> {
    if host.is_null() {
        return Err("missing scripted host".into());
    }
    let gui = host.addr() + GuiWindow::GUI;
    let name = read_name(m, m.call(m.vslot(gui, gui::GuiElement::NAME)?, &[gui])?)?;
    if name.is_empty() {
        return Err("empty scripted host name".into());
    }
    ContentKey::from_bytes(name).map_err(|e| e.to_string())
}

pub(super) fn remove(host: HostWindowId) {
    let retired = HOST_WINDOW_DEMANDS.lock().unwrap_or_else(|e| e.into_inner()).remove(&host);
    if let Some(old) = retired {
        world_executor().invalidate_binding(old.binding());
    }
}

pub(super) fn reset() {
    let retired = std::mem::take(&mut *HOST_WINDOW_DEMANDS.lock().unwrap_or_else(|e| e.into_inner()));
    for (host, old) in retired {
        world_executor().invalidate_binding(old.binding());
        invalidate_hover_window(host);
    }
}

fn contains_scripted_controls(spec: &ScriptedWindowTreeSpec) -> bool {
    !spec.buttons.is_empty()
        || !spec.text_boxes.is_empty()
        || !spec.icons.is_empty()
        || spec.children.iter().any(|child| child.is_scripted || contains_scripted_controls(&child.subtree))
}

fn request(m: &Memory, host: HostWindowId, scope: ScriptedHostScope) -> Result<Option<DemandHandle>> {
    let bus = world_executor();
    let Some(context) = bus.active_context().map(|ctx| ctx.root()) else { return Ok(None) };
    let Some(spec) = extract_scripted_window_tree_spec(m, host)?.filter(contains_scripted_controls) else { return Ok(None) };
    let key = DemandKey::new(DemandScope::HostWindow { host_window: window_name(m, host)?, scope }, PureOperation::CustomGuiWindow { spec: Arc::new(spec) });
    if let Some(old) = lookup(host) {
        if old.context.same_context(&context) && old.key == key {
            return Ok(Some(old));
        }
        remove(host);
        expire_bindings(host);
    }
    if HOST_WINDOW_DEMANDS.lock().unwrap_or_else(|e| e.into_inner()).len() >= MAX_DEMAND_CONSUMERS {
        return Err("scripted host demand table is full".into());
    }
    let binding = bus.next_binding_lifetime();
    let intent = next_intent_serial();
    let entry = bus.register_demand(context, key, binding, intent).map_err(|e| format!("scripted demand skipped: {e:?}"))?;
    HOST_WINDOW_DEMANDS.lock().unwrap_or_else(|e| e.into_inner()).insert(host, entry.clone());
    Ok(Some(entry))
}

enum Outcome {
    Miss,
    Projected { changed: bool },
}

fn project(m: &Memory, host: HostWindowId, entry: &DemandHandle, lease: &PublicationLease<'_>) -> Result<Outcome> {
    if lease.is_revoked() || !entry.context.same_context(&lease.root()) {
        return Ok(Outcome::Miss);
    }
    let DemandScope::HostWindow { scope, .. } = entry.key.scope else { return Ok(Outcome::Miss) };
    let Some(ResolvedDemand::CustomGuiWindow(eval)) = lease.read(entry) else { return Ok(Outcome::Miss) };
    let projection = Projection { host, scope, lifetime: entry.binding(), publication: lease.sequence() };
    let changed = apply_scripted_window(m, gui_owned_shield_helper(m), projection, eval)?;
    record_scripted_window_replacement();
    Ok(Outcome::Projected { changed })
}

pub(in crate::drawing) fn prepare_scope(m: &Memory, host: HostWindowId, scope: ScriptedHostScope) {
    match request(m, host, scope) {
        Ok(Some(_)) => expire_bindings(host),
        result => {
            if let Err(error) = result {
                log_once!("drawing: scripted host request failed: {error}");
            }
            remove(host);
            expire_bindings(host);
        }
    }
}

pub(in crate::drawing) fn refresh(m: &Memory, host: HostWindowId, scope: ScriptedHostScope) {
    let entry = match request(m, host, scope) {
        Ok(Some(entry)) => entry,
        result => {
            if let Err(error) = result {
                log_once!("drawing: scripted host request failed: {error}");
            }
            remove(host);
            expire_bindings(host);
            return;
        }
    };
    match with_active_lease(|lease| project(m, host, &entry, lease)) {
        Some(Ok(Outcome::Projected { .. })) => {}
        other => {
            if let Some(Err(error)) = other {
                log_once!("drawing: scripted window projection failed: {error}");
            }
            expire_bindings(host);
        }
    }
}

fn reproject_one(m: &Memory, host: HostWindowId, lease: &PublicationLease<'_>) -> Option<bool> {
    if host.is_null() || lease.is_revoked() {
        return Some(false);
    }
    let Some(entry) = lookup(host) else { return Some(false) };
    if !entry.context.same_context(&lease.root()) || m.u8(host.addr() + GuiWindow::DEAD).unwrap_or(1) != 0 {
        remove(host);
        expire_bindings(host);
        return Some(false);
    }
    if !displayed_open(host.addr(), m.u8(host.addr() + GuiWindow::OPEN).unwrap_or(0) != 0) {
        expire_bindings(host);
        return Some(false);
    }
    match project(m, host, &entry, lease) {
        Ok(Outcome::Projected { changed }) => Some(changed),
        other => {
            if let Err(error) = &other {
                log_once!("drawing: scripted window reprojection failed: {error}");
            }
            expire_bindings(host);
            other.ok().map(|_| false)
        }
    }
}

pub(super) fn reproject_host(m: &Memory, host: HostWindowId, lease: &PublicationLease<'_>) {
    if speed_up::game_path(&SPEED_UP) {
        return;
    }
    if reproject_one(m, host, lease).unwrap_or(false) {
        staged::bump_gui_reuse_epoch();
    }
}

/// A pure demand may be fulfilled without the native panel updating again.
/// Copy identities before calling any setter, since GUI calls can reenter.
pub(super) fn reproject(m: &Memory, lease: &PublicationLease<'_>) -> bool {
    if speed_up::game_path(&SPEED_UP) {
        return true;
    }
    let hosts: Vec<_> = HOST_WINDOW_DEMANDS.lock().unwrap_or_else(|e| e.into_inner()).keys().copied().collect();
    let mut clean = true;
    let mut changed = false;
    for host in hosts {
        if lease.is_revoked() {
            break;
        }
        match reproject_one(m, host, lease) {
            Some(update) => changed |= update,
            None => clean = false,
        }
    }
    if changed {
        staged::bump_gui_reuse_epoch();
    }
    clean
}
