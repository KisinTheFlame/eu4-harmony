//! Read economy controls at native pricing points for simulation previews.
use super::{pass, sliders, submit_preview, GuiPassGuard, END, FIRST, ROOT};
use crate::drawing::publication::{EconomyPricingAction, PublicationRoot};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    hooks::Call,
    memory::Memory,
    objects::GuiWindow,
    points::{GameFunction, Point},
};

pub(super) const CLASS: usize = 0x1d38d68;
const MAINTENANCE: GameFunction<1> = GameFunction::at(0xeb7840);
const ROWS: GameFunction<1> = GameFunction::at(0xeb7cb0);
const BALANCE: GameFunction<1> = GameFunction::at(0xeb4280);
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(0xeb2bf0, "48 8b c4 48 89 58 10 48 89 68 18 48 89 70 20 48", "construct the economy page", 2, None, Some(recreated)),
        Point::keep(0xeb2ca7, "48 8d 05 ba 60 e8 00 48 89 06", "economy page class").uses(&[CLASS]),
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
    if !super::uses_ordered_inputs() || sliders::applying_writeback() || call.faulted() {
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
    if sliders::applying_writeback() {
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
                if super::on_gui_thread() && !sliders::applying_writeback() {
                    let m = eu4_harmony_core_native::hooked_memory();
                    let _pass = GuiPassGuard::enter(&m, None);
                    super::development::pricing(ctx.rcx, Pricing::$kind);
                }
                Replace::Return
            }
        }
    };
}
pricing_hook!(SEED, seeded, Seed);
pricing_hook!(REFRESH, rows_refreshed, Rows);
pricing_hook!(UPDATE, updating_balance, Balance);

#[cfg(test)]
mod tests;
