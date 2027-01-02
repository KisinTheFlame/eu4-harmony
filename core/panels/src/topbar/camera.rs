//! Each envoy pool advances independently within the current viewer's publication context.
use super::*;
use eu4_harmony_core_domain::{EnvoySlotTarget, ProvinceId, MAX_PROVINCES};
use eu4_harmony_core_native::{
    game_string,
    objects::{camera::functions::LOOK_AT_PROVINCE, Map},
};

thread_local! {
    static CURSORS: Cell<Option<Cursors>> = const { Cell::new(None) };
}

pub(super) fn reset() {
    CURSORS.take();
}

#[derive(Clone, Copy)]
struct Cursors {
    binding: Binding,
    next: [usize; 4],
}

pub(super) fn destination(targets: &[EnvoySlotTarget], cursor: &mut usize, capital: Option<ProvinceId>) -> Option<ProvinceId> {
    // Only locatable entries count toward a match. The last physical
    // slot is a fallback only if that slot is itself locatable.
    let wanted = *cursor;
    *cursor = if wanted + 1 < targets.len() { wanted + 1 } else { 0 };
    let mut count = 0;
    for (index, target) in targets.iter().enumerate() {
        let province = match *target {
            EnvoySlotTarget::Unlocatable => continue,
            EnvoySlotTarget::AssignedWithoutProvince => None,
            EnvoySlotTarget::IdleCapital(id) => capital.or(id),
            EnvoySlotTarget::Province(id) => Some(id),
        };
        if count == wanted || index + 1 == targets.len() {
            return province;
        }
        count += 1;
    }
    None
}

pub(super) fn cycle(m: &Memory, idler: usize, top: usize, button: usize) -> Result<()> {
    let menu = m.ptr(idler + InGameIdler::MENU)?;
    if button == 0 || (menu != 0 && m.u8(menu + GuiWindow::OPEN)? != 0) {
        return Ok(());
    }
    let name = m.call(m.vslot(button, GuiElement::NAME)?, &[button])?;
    let bytes = game_string::read_truncated(m, name, 32)?;
    let Some(index) = ENVOYS.iter().position(|(icon, _)| icon.to_bytes() == bytes) else { return Ok(()) };
    let target = crate::with_interface_session(
        |p| {
            let player = p.player();
            let actor = player.actor_country?;
            let bar = player.topbar.as_ref()?;
            let pools = [&bar.colonist_targets, &bar.merchant_targets, &bar.missionary_targets, &bar.diplomat_targets];
            let capital = p.countries().find_by_tag(actor).and_then(|c| c.capital);
            let binding = Binding::new(top, p.root());
            let mut cursors = CURSORS.get().filter(|c| c.binding.matches(binding)).unwrap_or(Cursors { binding, next: [0; 4] });
            let id = destination(pools[index], &mut cursors.next[index], capital);
            CURSORS.set(Some(cursors));
            id
        },
        || None,
    )
    .flatten();
    let Some(id) = target else { return Ok(()) };
    focus_province(m, idler, id)
}

pub(crate) fn focus_province(m: &Memory, idler: usize, id: ProvinceId) -> Result<()> {
    // 0x80fe20 uses only the stable ID and map geometry. Resolve the
    // index against CMap's own bounded vector, never the world mirror.
    let Some(map) = Map::current(m)? else { return Ok(()) };
    let Some(province) = map.provinces().get(m, id.get() as usize, MAX_PROVINCES + 1)? else { return Ok(()) };
    if province.id(m)? as u32 != id.get() {
        return Ok(());
    }
    LOOK_AT_PROVINCE.call(m, [idler, province.addr()])?;
    let app = m.ptr(idler + InGameIdler::APPLICATION)?;
    if app != 0 {
        let location = m.ptr(app + LOCATION)?;
        if location != 0 {
            m.write(location + LAST_PROVINCE, &id.get().to_le_bytes())?;
        }
    }
    Ok(())
}
