//! Read economy controls at native pricing points and project war taxes
//! from the same publication as the rest of the GUI pass.
use super::{
    active_war_taxes_snapshot, is_reconciling_l1_navigation, pass,
    scene::bindings::{self, DisplayedAction},
    sliders, submit_preview,
    widgets::WidgetPass,
    DisplayedObjectId, GuiPassGuard, HostWindowId, END, FIRST, ROOT,
};
use crate::drawing::{
    actions,
    publication::{EconomyPricingAction, PublicationLease, PublicationRoot, WarTaxesSnapshot},
    staged, SPEED_UP,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    hooks::Call,
    memory::Memory,
    objects::{gui::classes, GuiButton, GuiElement, GuiWindow},
    points::{GameFunction, Point},
    speed_up,
};

use std::sync::atomic::{AtomicU64, Ordering};

pub(super) const CLASS: usize = 0x1d38d68;
const MAINTENANCE: GameFunction<1> = GameFunction::at(0xeb7840);
const ROWS: GameFunction<1> = GameFunction::at(0xeb7cb0);
const BALANCE: GameFunction<1> = GameFunction::at(0xeb4280);
const PAGE_WAR_TAXES_INVERSE: usize = 0x5f4;

static WAR_TAXES_REPLACEMENTS: AtomicU64 = AtomicU64::new(0);

pub fn war_taxes_projection_replacements() -> u64 {
    WAR_TAXES_REPLACEMENTS.load(Ordering::Relaxed)
}

pub(in crate::drawing) fn record_war_taxes_replacement() {
    if !speed_up::game_path(&SPEED_UP) {
        WAR_TAXES_REPLACEMENTS.fetch_add(1, Ordering::Relaxed);
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(0xeb2bf0, "48 8b c4 48 89 58 10 48 89 68 18 48 89 70 20 48", "construct the economy page", 2, None, Some(recreated)),
        Point::keep(0xeb2ca7, "48 8d 05 ba 60 e8 00 48 89 06", "economy page class").uses(&[CLASS]),
        Point::keep(0xec06d0usize, "84 c0 0f 94 c0 41 88 87 f4 05 00 00", "cache inverse war taxes byte on economy page").uses(&[PAGE_WAR_TAXES_INVERSE]),
        Point::keep(0xeb3d09, "e8 32 3b 00 00 48 8b 03 48 8b cb ff 50 48 48 8b 03 48 8b cb ff 50 50", "economy updates before opening"),
        Point::method(CLASS, 0x48, ROWS.rva(), "economy page refresh"),
        Point::method(CLASS, 0x50, BALANCE.rva(), "economy page update"),
        Point::replace_hook(MAINTENANCE.rva(), "48 89 5c 24 18 48 89 74 24 20 57 48 83 ec 70", "Seed the economy page", &SEED),
        Point::replace_hook(ROWS.rva(), "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 38 c6 ff ff", "Refresh economy rows", &REFRESH),
        Point::replace_hook(BALANCE.rva(), "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55", "Update economy balance", &UPDATE),
    ]
}

/// A closed page may still receive command writebacks. Only projection
/// requires the window to be open.
pub(super) fn page0(m: &Memory, idler: usize) -> Result<usize> {
    if idler == 0 {
        return Ok(0);
    }
    let first = m.ptr(idler + FIRST)?;
    if first == 0 || m.ptr(idler + END)?.saturating_sub(first) < size_of::<usize>() {
        return Ok(0);
    }
    let page = m.ptr(first)?;
    Ok(if live_root(m, page)? == 0 { 0 } else { page })
}

fn live_root(m: &Memory, page: usize) -> Result<usize> {
    if page == 0 || m.ptr(page)? != m.at(CLASS) {
        return Ok(0);
    }
    let root = m.ptr(page + ROOT)?;
    Ok(if root != 0 && m.u8(root + GuiWindow::DEAD)? == 0 { root } else { 0 })
}

fn observe_preview(call: &Call, sample: impl FnOnce(&Memory, usize, PublicationRoot) -> Result<EconomyPricingAction>) {
    if !super::uses_ordered_inputs() || sliders::applying_writeback() || is_reconciling_l1_navigation() || call.faulted() {
        return;
    }
    let m = call.memory();
    let _pass = GuiPassGuard::enter(&m, None);
    if let Some(root) = pass::input_root() {
        if let Err(error) = sample(&m, call.arg(0), root).and_then(|action| submit_preview(&m, action)) {
            log!("drawing: economy preview failed: {error}");
        }
    }
}

fn recreated(call: &mut Call) {
    observe_preview(call, |_, _, _| Ok(EconomyPricingAction::PageRecreated));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pricing {
    Seed,
    Rows,
    Balance,
}

fn sample(m: &Memory, page: usize, root: PublicationRoot, kind: Pricing) -> Result<EconomyPricingAction> {
    let actor = root.viewer.seen_as();
    Ok(match kind {
        Pricing::Seed => EconomyPricingAction::SeedFromCountrySettings { actor },
        Pricing::Rows => EconomyPricingAction::RowRefresh { actor, sliders: sliders::read_slider_values(m, page)? },
        Pricing::Balance => {
            EconomyPricingAction::BalanceUpdate { actor, controls: sliders::read_control_slots(m, page)?, sliders: sliders::read_slider_values(m, page)? }
        }
    })
}
pub(super) fn price(m: &Memory, page: usize, kind: Pricing) -> Result<()> {
    if sliders::applying_writeback() || is_reconciling_l1_navigation() {
        return Ok(());
    }
    if let Some(root) = pass::input_root() {
        submit_preview(m, sample(m, page, root, kind)?)?
    }
    Ok(())
}

macro_rules! pricing_hook {
    ($hook:ident,$observe:ident,$kind:ident) => {
        #[cfg(test)]
        fn $observe(call: &mut Call) {
            observe_preview(call, |m, page, root| sample(m, page, root, Pricing::$kind))
        }
        eu4_harmony_core_native::replace_hook! {
            $hook(ctx) => {
                if !super::uses_ordered_inputs() {
                    return Replace::Original;
                }
                if super::on_gui_thread() && !sliders::applying_writeback() && !is_reconciling_l1_navigation() {
                    let m = eu4_harmony_core_native::hooked_memory();
                    let _pass = GuiPassGuard::enter(&m, None);
                    let kind = Pricing::$kind;
                    super::development::pricing(ctx.rcx, kind);
                    if kind == Pricing::Rows || kind == Pricing::Balance && balance_needs_rows(&m, ctx.rcx, 0) {
                        project_row(&m, ctx.rcx);
                    }
                }
                Replace::Return
            }
        }
    };
}
pricing_hook!(SEED, seeded, Seed);
pricing_hook!(REFRESH, rows_refreshed, Rows);
pricing_hook!(UPDATE, updating_balance, Balance);

pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>) -> Result<()> {
    if !super::uses_ordered_inputs() || lease.is_revoked() {
        return Ok(());
    }
    let Some(snapshot) = lease.player().war_taxes.as_ref() else { return Ok(()) };
    if !snapshot.actor.valid() || snapshot.actor != lease.root().viewer.seen_as() || snapshot.frame.raw() != 1 + i32::from(snapshot.raised) {
        return Ok(());
    }
    let page = page0(m, idler)?;
    if page != 0 {
        let root = m.ptr(page + ROOT)?;
        if super::displayed_open(root, m.u8(root + GuiWindow::OPEN)? != 0) {
            project(m, page, root, snapshot)?;
        } else {
            bindings::retire(HostWindowId::from_addr(root));
        }
    }
    Ok(())
}

/// The button stays enabled even when raising taxes is unavailable. Its
/// explicit frame and the inverse cached by the page must agree.
pub(super) fn project(m: &Memory, page: usize, root: usize, snapshot: &WarTaxesSnapshot) -> Result<()> {
    if speed_up::game_path(&SPEED_UP) || root == 0 || live_root(m, page)? != root {
        return Ok(());
    }
    let host = HostWindowId::from_addr(root);
    bindings::retire(host);
    let generation = actions::generation();
    let valid = || actions::generation() == generation && live_root(m, page) == Ok(root);
    let widgets = WidgetPass::new(m, &valid);
    let Some(button) = widgets.button(root, c"raise_wartaxes")? else {
        actions::war_host_destroyed(host);
        return Ok(());
    };
    if m.ptr(button.0)? != m.at(classes::BUTTON) || m.u8(button.0 + GuiElement::DEAD)? != 0 {
        actions::war_host_destroyed(host);
        return Ok(());
    }
    let inverse = u8::from(!snapshot.raised);
    widgets.button_frame(button, snapshot.frame.raw())?;
    let cache_changed = m.u8(page + PAGE_WAR_TAXES_INVERSE)? != inverse;
    if cache_changed {
        m.write(page + PAGE_WAR_TAXES_INVERSE, &[inverse])?;
    }
    if widgets.changed.get() {
        staged::bump_gui_reuse_epoch();
    }
    let lifetime = actions::war_binding(host, DisplayedObjectId::from_addr(button.0), snapshot);
    if let Some(sender) = super::with_active_lease(|lease| lease.root().viewer.sender_tag()) {
        let binding = actions::CurrentBinding {
            command: if snapshot.eligible { actions::Command::Ready(actions::war_taxes_order(snapshot, lifetime)) } else { actions::Command::Stale },
            host,
            lifetime,
            scope: actions::BindingScope::Actor { actor: snapshot.actor, sender },
            intended: actions::IntendedChange::ToggleWarTaxes { raise: !snapshot.raised },
        };
        bindings::publish(host, [DisplayedAction { binding, button: DisplayedObjectId::from_addr(button.0), live: live_war_button }]);
    }
    record_war_taxes_replacement();
    Ok(())
}

fn live_war_button(m: &Memory, host: HostWindowId, owner: DisplayedObjectId) -> Result<bool> {
    let button = owner.addr();
    Ok(super::find_button_direct(m, host.addr(), c"raise_wartaxes")? == button
        && m.ptr(button)? == m.at(classes::BUTTON)
        && m.u8(button + GuiElement::DEAD)? == 0
        && active_war_taxes_snapshot().is_some_and(|s| m.i32(button + GuiButton::FRAME) == Ok(s.frame.raw())))
}

fn project_row(m: &Memory, page: usize) {
    let _pass = GuiPassGuard::enter(m, None);
    if let Some(snapshot) = active_war_taxes_snapshot() {
        if let Ok(root) = live_root(m, page) {
            if super::displayed_open(root, true) {
                let _ = project(m, page, root, &snapshot);
            }
        }
    }
}
fn balance_needs_rows(m: &Memory, page: usize, _country: usize) -> bool {
    let _pass = GuiPassGuard::enter(m, None);
    active_war_taxes_snapshot().is_some_and(|s| m.u8(page + PAGE_WAR_TAXES_INVERSE) != Ok(u8::from(!s.raised)))
}
#[cfg(test)]
mod tests;
