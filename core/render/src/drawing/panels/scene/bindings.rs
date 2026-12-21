//! Retain only GUI identities. Resolve the displayed state from this pass,
//! including publications that arrived after the GUI scene was captured.
use super::super::{find_button_direct, with_active_lease, HostWindowId, Roots, Selection};
use crate::drawing::{
    actions::{active_war_taxes_snapshot, war_binding, war_taxes_order, BindingScope, Command, CurrentBinding, IntendedChange},
    SPEED_UP,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::classes, GuiButton, GuiElement},
    speed_up,
};

#[derive(Default, PartialEq, Eq)]
pub(super) struct Bindings {
    host: HostWindowId,
    owner: usize,
}

pub(super) fn capture(m: &Memory, roots: &Roots) -> Result<Bindings> {
    let root = roots.pages[0];
    let owner = find_button_direct(m, root, c"raise_wartaxes")?;
    Ok(Bindings { host: HostWindowId::from_addr(root), owner })
}

pub(in crate::drawing::panels) fn live_entry(m: &Memory, roots: &Roots, selected: Selection, owner: usize) -> Result<Option<CurrentBinding>> {
    if selected.selected() != Some(0) {
        return Ok(None);
    }
    let bindings = capture(m, roots)?;
    let Some(entry) = bindings.entry(0, owner) else { return Ok(None) };
    if m.ptr(owner)? != m.at(classes::BUTTON)
        || m.u8(owner + GuiElement::DEAD)? != 0
        || active_war_taxes_snapshot().is_none_or(|s| s.frame.raw() != m.i32(owner + GuiButton::FRAME).unwrap_or_default())
    {
        return Ok(None);
    }
    Ok(Some(entry))
}

impl Bindings {
    pub(super) fn unchanged(&self, m: &Memory, roots: &Roots) -> bool {
        capture(m, roots).is_ok_and(|fresh| fresh == *self)
    }

    pub(super) fn entry(&self, page: usize, owner: usize) -> Option<CurrentBinding> {
        if page != 0 || owner == 0 || owner != self.owner || speed_up::game_path(&SPEED_UP) {
            return None;
        }
        let snap = active_war_taxes_snapshot()?;
        let lifetime = war_binding(self.host, &snap);
        let sender = with_active_lease(|lease| lease.root().viewer.sender_tag())?;
        Some(CurrentBinding {
            command: if snap.eligible { Command::Ready(war_taxes_order(&snap, lifetime)) } else { Command::Stale },
            host: self.host,
            lifetime,
            scope: BindingScope::Actor { actor: snap.actor, sender },
            intended: IntendedChange::ToggleWarTaxes { raise: !snap.raised },
        })
    }
}
