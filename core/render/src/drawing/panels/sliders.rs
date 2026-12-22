//! Sample the GUI controls where the economy page prices them. A commit is
//! separate from pricing and posts even unchanged settings in native order.
use super::{economy, next_input_serial, pass, GuiPassGuard};
use crate::drawing::{
    publication::{
        world_executor, EconomyControlSlots, EconomySliderWriteback, EconomySliders, InputPayload, OrderedCommand, OrderedInput, Permille, SubmitRefusal,
        Ticket as BusTicket,
    },
    staged,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{memory::Memory, points::Point};
use std::cell::Cell;

/// Ten control slots checked by `0xeb4307..0xeb438d` before `0xeb4aa0` runs.
pub const COLONIAL_SLIDER: usize = 0x680;
pub const COLONIAL_VALUE: usize = 0x688;
pub const MISSIONARY_SLIDER: usize = 0x690;
pub const MISSIONARY_VALUE: usize = 0x698;
pub const NAVAL_SLIDER: usize = 0x6a0;
pub const NAVAL_VALUE: usize = 0x6a8;
pub const LAND_SLIDER: usize = 0x6b0;
pub const LAND_VALUE: usize = 0x6b8;
pub const CORRUPTION_SLIDER: usize = 0x6c0;
pub const CORRUPTION_VALUE: usize = 0x6c8;

const SLIDER_VALUE_SUBOBJECT: usize = 0xc8;
const SLIDER_GET_VALUE_SLOT: usize = 0x20;
const SLIDER_SET_VALUE_SLOT: usize = 0x38;

/// Economy page receiver pointers wired to `0xeb3e50` (`0xeb2ccd..0xeb2cf0`).
pub const LISTENER_STEP_DOWN: usize = 0xd8;
pub const LISTENER_STEP_UP: usize = 0xe0;
pub const LISTENER_RELEASE_OR_TRACK: usize = 0xf0;

const FIND_SLIDER: usize = 0x128;
const SUBSCRIBE: usize = 8;
const LISTENER: usize = 0xc0;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xebc9f3usize, "48 8b 99 28 01 00 00", "Find the slider in its list row").uses(&[FIND_SLIDER]),
        Point::keep(0xebca79usize, "4c 8b 40 08 49 8d 97 c0 00 00 00 41 ff d0", "Connect the maintenance listener").uses(&[SUBSCRIBE, LISTENER]),
        Point::method(super::economy::CLASS, 0x38, 0xeb3e50, "economy page maintenance commit on leave"),
        Point::keep(0xeb3e50usize, "e9 0b 00 00 00", "economy slider maintenance commit thunk"),
        Point::replace_hook(0xeb3e60usize, "40 53 55 56 57 41 56 48 83 ec 50 0f 29 74 24 40", "post economy maintenance settings in native order", &COMMIT),
        Point::keep(
            0xeb2ccdusize,
            "48 8d 05 7c 11 00 00 48 89 86 d8 00 00 00 48 89 86 e0 00 00 00 48 89 ae e8 00 00 00 48 8d 05 60 11 00 00 48 89 86 f0 00 00 00",
            "economy slider step and release receiver slots",
        )
        .uses(&[LISTENER_STEP_DOWN, LISTENER_STEP_UP, LISTENER_RELEASE_OR_TRACK]),
        Point::keep(
            0xeb4307usize,
            "48 83 be 80 06 00 00 00 0f 84 3a 07 00 00 \
             48 83 be 90 06 00 00 00 0f 84 2c 07 00 00 \
             48 83 be b0 06 00 00 00 0f 84 1e 07 00 00 \
             48 83 be a0 06 00 00 00 0f 84 10 07 00 00 \
             48 83 be 88 06 00 00 00 0f 84 02 07 00 00 \
             48 83 be 98 06 00 00 00 0f 84 f4 06 00 00 \
             48 83 be b8 06 00 00 00 0f 84 e6 06 00 00 \
             48 83 be a8 06 00 00 00 0f 84 d8 06 00 00 \
             48 83 be c0 06 00 00 00 0f 84 ca 06 00 00 \
             48 83 be c8 06 00 00 00 0f 84 bc 06 00 00",
            "ten economy slider and label slots required for pricing",
        )
        .uses(&[
            COLONIAL_SLIDER,
            MISSIONARY_SLIDER,
            LAND_SLIDER,
            NAVAL_SLIDER,
            COLONIAL_VALUE,
            MISSIONARY_VALUE,
            LAND_VALUE,
            NAVAL_VALUE,
            CORRUPTION_SLIDER,
            CORRUPTION_VALUE,
        ]),
        Point::keep(0xeb3e9cusize, "48 81 c1 c8 00 00 00 48 8b 01 ff 50 20", "read slider value from +0xc8 subobject")
            .uses(&[SLIDER_VALUE_SUBOBJECT, SLIDER_GET_VALUE_SLOT]),
        Point::keep(0xcfb50usize, "40 53 48 83 ec 20 0f 28 d1 0f 57 c0 0f 2f c8", "convert slider float to thousandths"),
        Point::keep(
            0x5d9994usize,
            "48 81 c1 c8 00 00 00 0f 5b c9 41 b1 01 45 33 c0 48 8b 01 f3 0f 5e 0d 89 7f 7e 01 ff 50 38",
            "write the original maintenance setting to the slider with notifications",
        )
        .uses(&[SLIDER_VALUE_SUBOBJECT, SLIDER_SET_VALUE_SLOT]),
    ]
}

thread_local! {
    static APPLYING_SLIDER_WRITEBACK: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn applying_writeback() -> bool {
    APPLYING_SLIDER_WRITEBACK.get()
}

struct WritebackGuard(bool);

impl Drop for WritebackGuard {
    fn drop(&mut self) {
        APPLYING_SLIDER_WRITEBACK.set(self.0);
    }
}

pub(super) fn read_control_slots(m: &Memory, page: usize) -> Result<EconomyControlSlots> {
    Ok(EconomyControlSlots {
        colonial_slider: m.ptr(page + COLONIAL_SLIDER)? != 0,
        colonial_text: m.ptr(page + COLONIAL_VALUE)? != 0,
        missionary_slider: m.ptr(page + MISSIONARY_SLIDER)? != 0,
        missionary_text: m.ptr(page + MISSIONARY_VALUE)? != 0,
        naval_slider: m.ptr(page + NAVAL_SLIDER)? != 0,
        naval_text: m.ptr(page + NAVAL_VALUE)? != 0,
        land_slider: m.ptr(page + LAND_SLIDER)? != 0,
        land_text: m.ptr(page + LAND_VALUE)? != 0,
        corruption_slider: m.ptr(page + CORRUPTION_SLIDER)? != 0,
        corruption_text: m.ptr(page + CORRUPTION_VALUE)? != 0,
    })
}

/// A slider and its preceding value row are separate list entries. The
/// page owns the ten slots used by the native commit and writeback paths.
pub(super) fn install(pass: &super::widgets::WidgetPass, page: usize, slot: usize, window: usize, value: usize) -> Result<()> {
    let slider = eu4_harmony_core_native::game_string::with_string(pass.m, b"slider", |at| pass.call(window, FIND_SLIDER, &[window, at]))?;
    if slider != 0 {
        let sub = slider + SLIDER_VALUE_SUBOBJECT;
        pass.call(sub, SUBSCRIBE, &[sub, page + LISTENER])?;
    }
    pass.m.write(page + slot, &slider.to_le_bytes())?;
    pass.m.write(page + slot + 8, &value.to_le_bytes())
}

pub(super) fn seed(pass: &super::widgets::WidgetPass, page: usize, s: EconomySliders) -> Result<()> {
    let _guard = WritebackGuard(APPLYING_SLIDER_WRITEBACK.replace(true));
    for (slot, setting) in [
        (COLONIAL_SLIDER, s.colonies),
        (MISSIONARY_SLIDER, s.missionaries),
        (CORRUPTION_SLIDER, s.corruption),
        (LAND_SLIDER, s.armies),
        (NAVAL_SLIDER, s.fleets),
    ] {
        pass.check()?;
        set_value(pass.m, page, slot, setting)?;
    }
    pass.check()
}

fn value(m: &Memory, slider: usize) -> Result<Permille> {
    if slider == 0 {
        return Ok(Permille::ZERO);
    }
    let subobject = slider + SLIDER_VALUE_SUBOBJECT;
    let method = m.vslot(subobject, SLIDER_GET_VALUE_SLOT)?;
    if method == 0 {
        return Err("missing economy slider getter".into());
    }
    let get: unsafe extern "C" fn(usize) -> f32 = unsafe { std::mem::transmute(method) };
    Ok(Permille::from_slider_float(unsafe { get(subobject) }))
}

pub(super) fn read_slider_values(m: &Memory, page: usize) -> Result<EconomySliders> {
    Ok(EconomySliders {
        colonies: value(m, m.ptr(page + COLONIAL_SLIDER)?)?,
        missionaries: value(m, m.ptr(page + MISSIONARY_SLIDER)?)?,
        armies: value(m, m.ptr(page + LAND_SLIDER)?)?,
        fleets: value(m, m.ptr(page + NAVAL_SLIDER)?)?,
        corruption: value(m, m.ptr(page + CORRUPTION_SLIDER)?)?,
    })
}

fn resolve_commit_hook(m: &Memory, page: usize, ordered_mode: bool, uses_ordered_inputs: bool) -> eu4_harmony_core_native::mid_hook::Replace {
    use eu4_harmony_core_native::mid_hook::Replace;
    if !ordered_mode {
        return Replace::Original;
    }
    if !uses_ordered_inputs {
        return Replace::Return;
    }
    match commit(m, page) {
        Err(SubmitRefusal::Full) => eu4_harmony_core_base::log_once!("drawing: economy slider input queue full"),
        Err(refusal) => log!("drawing: economy slider commit skipped: {refusal:?}"),
        Ok(_) => {}
    }
    Replace::Return
}

eu4_harmony_core_native::replace_hook! {
    COMMIT(ctx) => {
        let m = eu4_harmony_core_native::hooked_memory();
        resolve_commit_hook(&m, ctx.rcx, super::ordered_mode(), super::uses_ordered_inputs())
    }
}

/// Step buttons, track clicks, thumb release and page exit all reach 0xeb3e60.
/// Each post has its own ticket, but capacity is reserved for the whole batch.
pub(super) fn commit(m: &Memory, page: usize) -> std::result::Result<Vec<BusTicket>, SubmitRefusal> {
    if world_executor().active_context().is_none() {
        return Err(SubmitRefusal::Expired);
    }
    if !super::uses_ordered_inputs() || applying_writeback() {
        return Ok(Vec::new());
    }
    let _pass = GuiPassGuard::enter(m, None);
    let root = pass::input_root().ok_or(SubmitRefusal::Expired)?;
    let actor = root.viewer.acting_country().ok_or(SubmitRefusal::Expired)?;
    if page == 0 || m.ptr(page) != Ok(m.at(economy::CLASS)) {
        return Err(SubmitRefusal::Expired);
    }
    let executor = world_executor();
    let binding = executor.next_binding_lifetime();
    let mut inputs = Vec::with_capacity(4);
    let mut post = |command| {
        inputs.push(OrderedInput::new(next_input_serial(), root.session, root.incarnation, root.viewer_serial, InputPayload::Command { binding, command }));
    };
    for slot in [COLONIAL_SLIDER, CORRUPTION_SLIDER, MISSIONARY_SLIDER] {
        let slider = m.ptr(page + slot).map_err(|_| SubmitRefusal::Expired)?;
        if slider != 0 {
            let permille = value(m, slider).map_err(|_| SubmitRefusal::Expired)?;
            post(match slot {
                COLONIAL_SLIDER => OrderedCommand::ColonialMaintenance { actor, permille },
                CORRUPTION_SLIDER => OrderedCommand::RootOutCorruption { actor, permille },
                _ => OrderedCommand::MissionaryMaintenance { actor, permille },
            });
        }
    }
    let land = m.ptr(page + LAND_SLIDER).map_err(|_| SubmitRefusal::Expired)?;
    let naval = m.ptr(page + NAVAL_SLIDER).map_err(|_| SubmitRefusal::Expired)?;
    if land != 0 && naval != 0 {
        post(OrderedCommand::LandNavalMaintenance {
            actor,
            land_permille: value(m, land).map_err(|_| SubmitRefusal::Expired)?,
            naval_permille: value(m, naval).map_err(|_| SubmitRefusal::Expired)?,
        });
    }
    if inputs.is_empty() {
        return Ok(Vec::new());
    }
    match super::GuiInputs::batch(root, inputs)? {
        super::Admission::Accepted(tickets) => Ok(tickets),
        super::Admission::Deferred => Ok(Vec::new()),
    }
}

fn set_value(m: &Memory, page: usize, offset: usize, setting: Permille) -> Result<()> {
    let slider = m.ptr(page + offset)?;
    if slider != 0 {
        let subobject = slider + SLIDER_VALUE_SUBOBJECT;
        let method = m.vslot(subobject, SLIDER_SET_VALUE_SLOT)?;
        if method == 0 {
            return Err("missing economy slider setter".into());
        }
        let setter: unsafe extern "C" fn(usize, f32, u8, u8) = unsafe { std::mem::transmute(method) };
        unsafe { setter(subobject, setting.raw() as f32 / 1000.0, 0, 1) };
        staged::bump_gui_reuse_epoch();
    }
    Ok(())
}

/// The simulation already checked the actor. Native commands update any
/// existing slider even on a closed page and even when the setting was clamped.
pub(super) fn writeback(m: &Memory, idler: usize, wb: EconomySliderWriteback) -> Result<()> {
    if !super::uses_ordered_inputs() {
        return Ok(());
    }
    let page = economy::page0(m, idler)?;
    if page == 0 {
        return Ok(());
    }
    let _guard = WritebackGuard(APPLYING_SLIDER_WRITEBACK.replace(true));
    let set = |offset, setting| set_value(m, page, offset, setting);
    match wb {
        EconomySliderWriteback::Colonial { permille, .. } => set(COLONIAL_SLIDER, permille),
        EconomySliderWriteback::RootOutCorruption { permille, .. } => set(CORRUPTION_SLIDER, permille),
        EconomySliderWriteback::Missionary { permille, .. } => set(MISSIONARY_SLIDER, permille),
        EconomySliderWriteback::LandNaval { land, naval, .. } => {
            set(LAND_SLIDER, land)?;
            set(NAVAL_SLIDER, naval)
        }
    }
}

#[cfg(test)]
mod tests;
