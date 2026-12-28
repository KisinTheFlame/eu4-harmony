//! Finish naming the units while the movement check still owns them.
use super::*;
use crate::{
    domain::{CheckedCall, ConfirmPrompt},
    economy::{localized, Value},
};
use eu4_harmony_core_native::game_string;

pub(super) static UNIT_LIST: CheckedCall<2> = CheckedCall::direct(0xd43de0, "e8 5b 62 62 ff", "Transport unit names and locations");

pub(super) fn mission(m: &Memory, kind: MissionCancelKind, unit: Unit) -> GResult<ConfirmPrompt> {
    let (title, body, field) = match kind {
        MissionCancelKind::Drilling => (c"CANCEL_DRILLING_MOVE_CONFIRM_TITLE", c"CANCEL_DRILLING_MOVE_CONFIRM_DESC", c"ARMY"),
        MissionCancelKind::RebelHunt => (c"CANCEL_REBEL_HUNT_MOVE_CONFIRM_TITLE", c"CANCEL_REBEL_HUNT_MOVE_CONFIRM_DESC", c"ARMY"),
        MissionCancelKind::CarpetSiege => (c"CANCEL_CARPET_SIEGE_MOVE_CONFIRM_TITLE", c"CANCEL_CARPET_SIEGE_MOVE_CONFIRM_DESC", c"ARMY"),
        MissionCancelKind::DrillingLoad => (c"CANCEL_DRILLING_LOAD_CONFIRM_TITLE", c"CANCEL_DRILLING_LOAD_CONFIRM_DESC", c"NAVY"),
    };
    let name = game_string::read(m, m.call(m.vslot(unit.addr(), Unit::DISPLAY_NAME)?, &[unit.addr()])?)?;
    Ok(ConfirmPrompt::country_message(localized(m, title, [])?, localized(m, body, [(field, Value::Text(&name))])?))
}

fn unit_list(m: &Memory, units: &[usize]) -> GResult<Vec<u8>> {
    let native = pointer_vector(units);
    Ok(game_string::written(m, |out| UNIT_LIST.target().call(m, [out, native.as_ptr() as usize]))?.1)
}

pub(super) fn transport(m: &Memory, actor: Tag, armies: &[MapUnitId], fleets: &[usize], to: Province) -> GResult<ConfirmPrompt> {
    let units = armies.iter().map(|&id| resolve(m, actor, id).map(Unit::addr)).collect::<GResult<Vec<_>>>()?;
    let destination = to.geometry(m)?.ok_or_else(|| "missing transport destination".to_string())?.name().read(m)?;
    let body = localized(
        m,
        c"MOVE_AUTO_TRANSPORT_DIALOG",
        [(c"UNIT", Value::Text(&unit_list(m, &units)?)), (c"LIST", Value::Text(&unit_list(m, fleets)?)), (c"DESTINATION", Value::Text(&destination))],
    )?;
    Ok(ConfirmPrompt::country_message(localized(m, c"MOVE_AUTO_TRANSPORT_TITLE", [])?, body))
}

#[cfg(any(test, feature = "testing"))]
pub fn prompt_test_functions() -> [usize; 5] {
    [UNIT_LIST.target().rva(), game_string::VALUE_NEW.rva(), game_string::VALUE_DESTROY.rva(), game_string::LOCALIZE_AT.rva(), game_string::DESTROY_AT.rva()]
}
