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
    objects::{gui::classes, Country, GuiButton, GuiElement, GuiWindow},
    points::{GameFunction, Point},
    speed_up,
};

use std::sync::atomic::{AtomicU64, Ordering};

pub(super) const CLASS: usize = 0x1d38d68;
const MAINTENANCE: GameFunction<1> = GameFunction::at(0xeb7840);
const ROWS: GameFunction<1> = GameFunction::at(0xeb7cb0);
const BALANCE: GameFunction<1> = GameFunction::at(0xeb4280);
/// Native helper called at `0xec068e`; invoked *only* when `drawing-thread` is
/// disabled (`speed_up::game_path(&SPEED_UP)`) for unmodified reference runs.
const NATIVE_READ_COUNTRY_WAR_TAXES: GameFunction<1> = GameFunction::at(0x33ce40);
const PAGE_WAR_TAXES_INVERSE: usize = 0x5f4;

const ROW_WAR_TAXES_SITE: usize = 0xec068e;
const ROW_WAR_TAXES_NATIVE: usize = 0xec0696;
const ROW_WAR_TAXES_SKIP: usize = 0xec06dc;

const BALANCE_WAR_TAXES_SITE: usize = 0xeb476b;
const BALANCE_WAR_TAXES_CONTINUE: usize = 0xeb477e;
const BALANCE_WAR_TAXES_REFRESH: usize = 0xeb47a3;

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
        Point::observe(MAINTENANCE, "48 89 5c 24 18 48 89 74 24 20 57 48 83 ec 70", "seed maintenance costs", 1, None, Some(seeded)),
        Point::observe(
            ROWS,
            "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 38 c6 ff ff",
            "refresh the economy rows and controls",
            1,
            None,
            Some(rows_refreshed),
        ),
        Point::observe(BALANCE, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55", "update the economy balance and loans", 1, Some(updating_balance), None),
        Point::keep(NATIVE_READ_COUNTRY_WAR_TAXES, "0f b6 81 08 0d 00 00 c3", "country war taxes for the economy page").uses(&[Country::WAR_TAXES]),
        Point::mid_hook(ROW_WAR_TAXES_SITE, "49 8b cd e8 aa c7 47 ff", "economy row refresh war taxes projection", &ROW_WAR_TAXES_HOOK),
        Point::keep(ROW_WAR_TAXES_NATIVE, "8b df 84 c0 0f 95 c3", "native war taxes frame computation after country read"),
        Point::keep(ROW_WAR_TAXES_SKIP, "33 d2 49 8b cd", "resume economy row refresh after war taxes"),
        Point::mid_hook(BALANCE_WAR_TAXES_SITE, "41 80 bf 08 0d 00 00 00", "economy balance war taxes inverse cache check", &BALANCE_WAR_TAXES_HOOK)
            .uses(&[Country::WAR_TAXES]),
        Point::keep(BALANCE_WAR_TAXES_CONTINUE, "41 8b 87 d4 0b 00 00", "resume economy balance checks after war taxes"),
        Point::keep(BALANCE_WAR_TAXES_REFRESH, "48 8b 06 48 8b ce ff 50 48", "economy balance triggers row refresh on state mismatch"),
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

fn seeded(call: &mut Call) {
    observe_preview(call, |_, _, root| Ok(EconomyPricingAction::SeedFromCountrySettings { actor: root.viewer.seen_as() }));
}

fn rows_refreshed(call: &mut Call) {
    observe_preview(call, |m, page, root| {
        Ok(EconomyPricingAction::RowRefresh { actor: root.viewer.seen_as(), sliders: sliders::read_slider_values(m, page)? })
    });
}

fn updating_balance(call: &mut Call) {
    observe_preview(call, |m, page, root| {
        let controls = sliders::read_control_slots(m, page)?;
        // The simulation evaluates the ten-slot guard before pricing.
        let sliders = sliders::read_slider_values(m, page)?;
        Ok(EconomyPricingAction::BalanceUpdate { actor: root.viewer.seen_as(), controls, sliders })
    });
}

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

mid_hook! {
    ROW_WAR_TAXES_HOOK(ctx) -> Native = ROW_WAR_TAXES_NATIVE, Skip = ROW_WAR_TAXES_SKIP => {
        let m = eu4_harmony_core_native::hooked_memory();
        if !super::uses_ordered_inputs() {
            ctx.rcx = ctx.r13;
            ctx.rax = NATIVE_READ_COUNTRY_WAR_TAXES.call(&m, [ctx.r13]).unwrap_or(0);
            return Exit::Native;
        }
        project_row(&m, ctx.r15);
        Exit::Skip
    }
}

fn project_row(m: &Memory, page: usize) {
    let _pass = GuiPassGuard::enter(m, None);
    if let Some(snapshot) = active_war_taxes_snapshot() {
        if let Ok(root) = m.ptr(page + ROOT) {
            let _ = project(m, page, root, &snapshot);
        }
    }
}

mid_hook! {
    BALANCE_WAR_TAXES_HOOK(ctx) -> Continue = BALANCE_WAR_TAXES_CONTINUE, Refresh = BALANCE_WAR_TAXES_REFRESH => {
        let m = eu4_harmony_core_native::hooked_memory();
        if balance_needs_rows(&m, ctx.rsi, ctx.r15) { Exit::Refresh } else { Exit::Continue }
    }
}

fn balance_needs_rows(m: &Memory, page: usize, country: usize) -> bool {
    let inverse = if !super::uses_ordered_inputs() {
        u8::from(m.u8(country + Country::WAR_TAXES).unwrap_or(0) == 0)
    } else {
        let _pass = GuiPassGuard::enter(m, None);
        let Some(snapshot) = active_war_taxes_snapshot() else { return false };
        record_war_taxes_replacement();
        u8::from(!snapshot.raised)
    };
    m.u8(page + PAGE_WAR_TAXES_INVERSE) != Ok(inverse)
}

#[cfg(test)]
mod tests;
