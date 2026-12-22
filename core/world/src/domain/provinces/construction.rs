use super::*;
use eu4_harmony_core_native::objects::{Building, Construction, UnitType};

const COMPLETION: usize = 0xb8;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x137073e, "4c 8b 81 b8 00 00 00", "construction progress").uses(&[COMPLETION]),
        Point::keep(0x270d84, "ba a6 28 00 00", "recruitment unit type key"),
        Point::keep(0x270daf, "ba ed 29 00 00", "recruitment index key"),
        Point::keep(0x270df9, "ba e1 00 00 00", "recruitment kind key"),
        Point::keep(0x1378534, "c6 40 68 0c", "cancel first recruitment"),
    ]
}
fn progress(m: &Memory, c: Construction) -> GResult<u8> {
    let mut result = 0i32;
    let returned = m.call(m.vslot(c.addr(), COMPLETION)?, &[c.addr(), &raw mut result as usize])?;
    if returned == 0 {
        return Err("missing construction progress".to_string().into());
    }
    Ok(((m.i32(returned)?.clamp(0, 1000) + 5) / 10) as u8)
}
fn recruitment(m: &Memory, page: &Page, key: &str) -> Option<String> {
    let token = |n| crate::commands::type_name(m, n);
    let fields = Block::new()
        .tag("country", page.actor.letters())
        .word("province", page.province.get())
        .quoted(&token(0x28a6)?, key)
        .word(&token(0x29ed)?, 0)
        .word(&token(0xe1)?, 12);
    Some(write("cancel_unit", fields))
}
pub(super) fn capture(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    if page.owner != page.actor && page.controller != page.actor {
        return Ok(());
    }
    for c in p.constructions().read(m, 4096)? {
        let start = c.start(m)?;
        let id = page.province.get();
        let actor = page.actor;
        let own = c.country(m)? == actor;
        let (action, icon, order) = match c.kind(m)? {
            0x28c8 if page.recruitment.is_none() && own && page.controller == actor => {
                let Some(kind) = UnitType::from_addr(c.makes(m)?) else { continue };
                let key = kind.name().key(m)?;
                let action = Action::CancelUnit(start);
                let percent = progress(m, c)?;
                let key_c = std::ffi::CString::new(key.as_str()).map_err(|e| e.to_string())?;
                let mut tip = game_string::localized(m, key_c.as_ptr() as usize)?;
                tip.extend_from_slice(format!("\n{percent}%").as_bytes());
                page.choice(action, tip, recruitment(m, page, &key))?;
                page.recruitment = Some(ProgressBar { action, percent, icon: kind.kind(m)?.saturating_add(1) });
                continue;
            }
            0x2dfd | 0x2dfe if own && page.owner == actor => {
                let core = c.kind(m)? == 0x2dfd;
                let (action, frame, verb) =
                    if core { (Action::StopCore(start), 2, "cancel_build_core") } else { (Action::StopConversion(start), 1, "cancel_change_culture") };
                (action, frame, Some(write(verb, Block::new().tag("country", actor.letters()).word("province", id))))
            }
            0x28c7 if c.builder(m)? == actor => {
                let Some(b) = Building::from_addr(c.makes(m)?) else { continue };
                let action = Action::Cancel(b.index(m)?, start);
                (action, 4, details::building_order(action, actor, id))
            }
            0x28c9 if c.makes(m)? as u64 == actor.0 => (Action::Missionary, 3, None),
            _ => continue,
        };
        if page.construction.is_some() {
            continue;
        }
        let percent = progress(m, c)?;
        if !page.choices.iter().any(|c| c.action == action) {
            let mut tip = game_string::localized(m, c"CANCEL".as_ptr() as usize)?;
            tip.extend_from_slice(format!("\n{percent}%").as_bytes());
            page.choice(action, tip, order)?;
        }
        page.construction = Some(ProgressBar { action, percent, icon });
    }
    Ok(())
}
