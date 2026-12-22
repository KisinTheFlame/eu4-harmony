use super::*;
use crate::domain::{self, ProvinceId, ProvinceVisibility};
use eu4_harmony_core_native::objects::ProvinceGeometry;

pub(super) static MODE_TEXT: domain::CheckedCall<3> = domain::CheckedCall::direct(0x82395f, "e8 1c ec ff ff", "map mode title or description");
pub(super) static RANK_TEXT: domain::CheckedCall<3> = domain::CheckedCall::direct(0xb83d01, "e8 4a b4 83 ff", "country rank and government tooltip");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MapTarget {
    Province(ProvinceId),
    Stack { province: ProvinceId, unit: u64, fleet: bool },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hover {
    Mode { number: i32, shortcut: bool },
    Map { target: MapTarget, mode: i32 },
    Control(GameText),
}

fn answer(main: Vec<u8>, delayed: Vec<u8>) -> GResult<Snapshot> {
    Ok(Snapshot::Hover { main: text(main)?, delayed: text(delayed)? })
}

fn line(out: &mut Vec<u8>, bytes: &[u8]) {
    if !bytes.is_empty() {
        if !out.is_empty() {
            out.push(b'\n');
        }
        out.extend_from_slice(bytes);
    }
}

fn development_text(d: domain::Development) -> String {
    use domain::whole_development;
    format!(" {} / {} / {}", whole_development(d.tax), whole_development(d.production), whole_development(d.manpower))
}

fn map(m: &Memory, ctx: &World, target: MapTarget, mode: i32, modifiers: Modifiers) -> GResult<Snapshot> {
    let (id, stack) = match target {
        MapTarget::Province(id) => (id, None),
        MapTarget::Stack { province, unit, fleet } => (province, Some((unit, fleet))),
    };
    let Some(p) = crate::province_array(m, ctx.world)?.get(id.get() as usize) else {
        return answer(vec![], vec![]);
    };
    let visibility = domain::visibility(m, p, ctx.player.acting())?;
    if visibility == ProvinceVisibility::TerraIncognita {
        return answer(game_string::unformatted(m, "TERRA_INCOGNITA")?, vec![]);
    }
    let Some(g) = p.geometry(m)? else { return answer(vec![], vec![]) };
    if g.climate(m)? & ProvinceGeometry::IMPASSABLE != 0 {
        return answer(game_string::unformatted(m, "IMPASSABLE")?, vec![]);
    }
    let mut main = g.name().read(m)?;
    let mut delayed = Vec::new();
    let owner = p.owner(m)?;
    if owner.normal() {
        main.extend_from_slice(b" (");
        main.extend_from_slice(country_name(m, ctx, owner)?.as_bytes());
        main.push(b')');
    }
    if visibility == ProvinceVisibility::Visible {
        if let Some((unit, fleet)) = stack {
            for u in p.units().read(m, 8192)? {
                if u.id(m)? != unit {
                    continue;
                }
                let Some(found) = crate::commands::movement::identity(m, u)? else { continue };
                if (found.kind == domain::MapUnitKind::Navy) != fleet {
                    continue;
                }
                let tag = u.owner(m)?;
                if tag.normal() {
                    line(&mut main, country_name(m, ctx, tag)?.as_bytes());
                    main.extend_from_slice(format!(" ({})", u.regiments().len(m, 8192)?).as_bytes());
                }
                break;
            }
        }
        if p.active_siege(m)? != 0 {
            line(&mut main, &game_string::unformatted(m, "SIEGE")?);
        }
        if owner.normal() {
            let d = domain::development(m, p)?;
            let mut dev = game_string::unformatted(m, "DEVELOPMENT")?;
            dev.extend_from_slice(development_text(d).as_bytes());
            line(if modifiers.shift { &mut main } else { &mut delayed }, &dev);
        }
        if let Some(node) = p.trade_node(m)? {
            if let Some(definition) = node.definition(m)? {
                let name = domain::foreign::merchants::name(m, definition.addr())?;
                line(if mode == 4 || modifiers.alt { &mut main } else { &mut delayed }, name.as_bytes());
            }
        }
    }
    answer(main, delayed)
}

// Only raw localisation is safe for an unbound control. Dynamic script
// expansion belongs to the ordered route and must never run as a demand.
fn control(m: &Memory, ctx: &World, name: &GameText) -> GResult<Snapshot> {
    let Ok(name) = std::str::from_utf8(name.as_bytes()) else { return answer(vec![], vec![]) };
    if name.len() > 256 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return answer(vec![], vec![]);
    }
    if name == "player_shield" {
        let main = game_string::unformatted(m, "OPEN_COUNTRY_VIEW")?;
        let delayed = if let Ok(country) = crate::country(m, ctx, ctx.player.seen_as()) {
            game_string::written(m, |out| RANK_TEXT.target().call(m, [country.addr(), out, 1]))?.1
        } else {
            Vec::new()
        };
        return answer(main, delayed);
    }
    if let Some(tag) = ctx.player.acting() {
        if name == "PlayerNationText" {
            return answer(country_name(m, ctx, tag)?.as_bytes().to_vec(), vec![]);
        }
        let field = name.strip_prefix("icon_").or_else(|| name.strip_prefix("text_"));
        if let Some((title, format_value)) = field.and_then(stat) {
            let bar = domain::read_topbar(m, crate::country(m, ctx, tag)?, None)?;
            let mut main = game_string::unformatted(m, title)?;
            line(&mut main, format_value(&bar).as_bytes());
            return answer(main, vec![]);
        }
    }
    let key = match name {
        "category_button_map" => "CATEGORY_MAP".to_owned(),
        "category_button_political" => "CATEGORY_POLITICAL".to_owned(),
        "category_button_economical" => "CATEGORY_ECONOMICAL".to_owned(),
        "category_button_geographical" => "CATEGORY_GEOGRAPHICAL".to_owned(),
        "add_mapmode_button" => "ADD_MAPMODE_TT".to_owned(),
        "remove_mapmode_button" => "REMOVE_MAPMODE_TT".to_owned(),
        "more_mapmodes_locked" => "LOCK_MORE_MAPMODES".to_owned(),
        "menu_button" => "M_MENU_BUTTON".to_owned(),
        "ledger_button" => "M_LEDGER_BUTTON".to_owned(),
        "history_button" => "M_HISTORY_BUTTON".to_owned(),
        "button_goto" => "GOTO".to_owned(),
        "icon_score_rank" | "text_score_rank" => "SCORE_RANK_IRO".to_owned(),
        "icon_stability" | "text_stability" => "STAB_IRO".to_owned(),
        "ButtonMenuButton" => "MENU".to_owned(),
        "observer_select_country" => "OBSERVER_SELECT_COUNTRY".to_owned(),
        "observer_unselect" => "OBSERVER_UNSELECT".to_owned(),
        "sort_them_war_exhaustion" | "sort_us_war_exhaustion" => "war_exhaustion".to_owned(),
        "AgreeButton" => "ACCEPT".to_owned(),
        "DeclineButton" => "DECLINE".to_owned(),
        "GotoButton" => "GOTO".to_owned(),
        _ => name.to_ascii_uppercase(),
    };
    let lookup = |key: &str| -> GResult<Vec<u8>> {
        let raw = game_string::unformatted(m, key)?;
        Ok(if raw.contains(&b'$') || raw.contains(&b'[') { Vec::new() } else { raw })
    };
    let mut main = lookup(&key)?;
    if main.is_empty() {
        main = lookup(name)?;
    }
    let delayed = if main.is_empty() { Vec::new() } else { lookup(&format!("{key}_DESC"))? };
    answer(main, delayed)
}

type Formatter = fn(&domain::PublishedTopbar) -> String;
fn stat(field: &str) -> Option<(&'static str, Formatter)> {
    fn count(n: crate::envoys::EnvoyCount) -> String {
        format!("{} / {}", n.free, n.total)
    }
    Some(match field {
        "gold" => ("TECH_TRESURY_TITLE", |b| format!("{:.2}", b.treasury_milli as f64 / 1000.)),
        "manpower" => ("LEDGER_MANPOWER", |b| format!("{} / {}", b.manpower, b.max_manpower)),
        "sailors" => ("LEDGER_SAILORS", |b| format!("{} / {}", b.sailors, b.max_sailors)),
        "stability" => ("LEDGER_STABILITY", |b| format!("{:+}", b.stability)),
        "prestige" => ("LEDGER_PRESTIGE", |b| format!("{:+.2}", f64::from(b.prestige_milli) / 1000.)),
        "corruption" => ("corruption", |b| format!("{:.2}", f64::from(b.corruption_milli) / 1000.)),
        "powerprojection" => ("power_projection", |b| format!("{:.2}", f64::from(b.power_projection_milli) / 1000.)),
        "ADM" => ("ADM_POWER", |b| b.adm_power.to_string()),
        "DIP" => ("DIP_POWER", |b| b.dip_power.to_string()),
        "MIL" => ("MIL_POWER", |b| b.mil_power.to_string()),
        "merchant" | "merchants" => ("HINT_MERCHANT_TITLE", |b| count(b.merchants)),
        "settler" | "settlers" => ("HINT_COLONIST_TITLE", |b| count(b.colonists)),
        "diplomat" | "diplomats" => ("HINT_DIPLOMAT_TITLE", |b| count(b.diplomats)),
        "missionary" | "missionaries" => ("HINT_MISSIONARY_TITLE", |b| count(b.missionaries)),
        _ => return None,
    })
}

pub(super) fn read(m: &Memory, ctx: &World, target: &Hover, modifiers: Modifiers) -> GResult<Snapshot> {
    match target {
        Hover::Map { target, mode } => map(m, ctx, *target, *mode, modifiers),
        Hover::Control(name) => control(m, ctx, name),
        Hover::Mode { number, shortcut } => {
            if !(0..=0x54).contains(number) {
                return answer(vec![], vec![]);
            }
            let get = |details| -> GResult<Vec<u8>> { Ok(game_string::written(m, |s| MODE_TEXT.target().call(m, [s, *number as usize, details]))?.1) };
            if !shortcut {
                return answer(get(1)?, vec![]);
            }
            let mut main = get(0)?;
            line(&mut main, &game_string::unformatted(m, "MAPMODE_RIGHTCLICK")?);
            answer(main, get(1)?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn map_hover_uses_whole_development_like_the_province_window() {
        let d = domain::Development { tax: 3000, production: 2000, manpower: 1000 };
        assert_eq!(development_text(d), " 3 / 2 / 1");
        assert_eq!(development_text(domain::Development { production: 2999, manpower: 0, ..d }), " 3 / 2 / 0");
    }

    #[test]
    fn hud_values_use_display_units() {
        let bar = domain::PublishedTopbar { treasury_milli: 12050, stability: -1, manpower: 123, max_manpower: 500, ..Default::default() };
        assert_eq!(stat("gold").unwrap().1(&bar), "12.05");
        assert_eq!(stat("stability").unwrap().1(&bar), "-1");
        assert_eq!(stat("manpower").unwrap().1(&bar), "123 / 500");
        assert!(stat("other").is_none());
    }
    #[test]
    fn hover_storage_counts_only_copied_bytes() {
        let q = Query::Hover { target: Hover::Control(text(b"minimap".to_vec()).unwrap()), modifiers: Modifiers::default() };
        assert_eq!(q.variable_bytes(), 7);
        let q = Query::Hover { target: Hover::Map { target: MapTarget::Province(ProvinceId::new(183).unwrap()), mode: 1 }, modifiers: Modifiers::default() };
        assert_eq!(q.variable_bytes(), 0);
        assert_eq!(answer(vec![1; 12], vec![2; 7]).unwrap().variable_bytes(), 19);
    }
}
