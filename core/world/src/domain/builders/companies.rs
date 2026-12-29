use super::*;
use crate::economy::{localized, Value};
use eu4_harmony_core_native::objects::{Leader, Technology};
use std::ffi::CString;

pub use eu4_harmony_core_domain::builders::companies::{Company, CompanyId, CompanyModifier};

const OFFERS: usize = 0x23f0;
const OFFER_COUNT: usize = 0x23fc;
const CAPITAL_PROVINCE: usize = 0x14b0;
const ID: usize = 0x10;
const TEMPLATE: usize = 0x28;
const LEADER: usize = 0x48;
const HIRING_DATE: usize = 0x50;
const DISBAND_DATE: usize = 0x54;
const SORT_WEIGHT: usize = 0x258;
const HOME_PROVINCE: usize = 0x25c;
const MOD_KINDS: usize = 0xc8;
const MOD_ENTRIES_BEGIN: usize = 0xe0;
const MOD_ENTRIES_END: usize = 0xe8;
const MOD_TEXTS: usize = 0xf8;
const MOD_NONE_KIND: usize = 0x286;
const MOD_DESCRIBE_SLOT: usize = 0x50;
const HIRED_MANPOWER_SCALE: usize = 0x233ef80;
const MANPOWER_RECOVERY_MONTHS: usize = 0x233f00c;

static NAME: CheckedCall<2> = CheckedCall::direct(0x12352cf, "e8 dc a9 6c ff", "Mercenary entry name");
static PRICE: CheckedCall<4> = CheckedCall::direct(0x1235cd9, "e8 d2 af 6c ff", "Company hiring price");
static UPKEEP: CheckedCall<4> = CheckedCall::direct(0x1236715, "e8 46 9f 6c ff", "Company monthly upkeep");
static TROOPS: CheckedCall<3> = CheckedCall::direct(0x12358ee, "e8 0d a8 6c ff", "Company regiments and manpower");
static MANPOWER_TEXT: CheckedCall<3> = CheckedCall::direct(0x1235b10, "e8 fb 30 8b ff", "Company manpower text");
static HIRE: CheckedCall<4> = CheckedCall::direct(0x123518c, "e8 5f 9f 6c ff", "Company availability");
static COOLDOWN: CheckedCall<3> = CheckedCall::direct(0x1235f28, "e8 f3 98 6c ff", "Company recovery cooldown");
static MODIFIERS: CheckedCall<1> = CheckedCall::direct(0x123491c, "e8 4f b7 6c ff", "Company static modifiers");
static MODIFIER_ICON: CheckedCall<3> = CheckedCall::direct(0x1234a72, "e8 a9 ab 6b ff", "Company modifier texture");
static LEADER_SKILL: CheckedCall<2> = CheckedCall::direct(0x12356c3, "e8 28 07 63 ff", "Company leader skill pips");
static DESC_KEY: CheckedCall<2> = CheckedCall::direct(0x12360a6, "e8 85 9d 6c ff", "Company description key");
static TECH_EFFECTS: CheckedCall<4> = CheckedCall::direct(0x12362fd, "e8 9e b8 93 ff", "Company military technology summary");
static IN_RANGE: CheckedCall<5> = CheckedCall::direct(0x1236f63, "e8 18 b2 11 ff", "Company within recruitment range");
static LOCATION: CheckedCall<4> = CheckedCall::direct(0x9ee050, "e8 5b 17 f1 ff", "Company recruitment location");

pub(super) fn points() -> Vec<Point> {
    vec![
        NAME.point(),
        PRICE.point(),
        UPKEEP.point(),
        TROOPS.point(),
        MANPOWER_TEXT.point(),
        HIRE.point(),
        COOLDOWN.point(),
        MODIFIERS.point(),
        MODIFIER_ICON.point(),
        LEADER_SKILL.point(),
        DESC_KEY.point(),
        TECH_EFFECTS.point(),
        IN_RANGE.point(),
        LOCATION.point(),
        Point::keep(0x4112e9, "0f 84 b8 08 00 00 49 8b 0c 24 48 8b 81 f0 23 00 00 48 63 89 fc 23 00 00", "Country company offers").uses(&[OFFERS, OFFER_COUNT]),
        Point::keep(0x411353, "48 89 50 10", "Company identity").uses(&[ID]),
        Point::keep(0x1236ed6, "49 8b 47 28 8b b8 58 02 00 00", "Company template and sort weight").uses(&[TEMPLATE, SORT_WEIGHT]),
        Point::keep(0x12351ef, "48 85 c9 74 1e 48 63 89 5c 02 00 00", "Company home province id").uses(&[HOME_PROVINCE]),
        Point::keep(0x1236f4d, "4c 8b 83 b0 14 00 00", "Country capital province on company sort").uses(&[CAPITAL_PROVINCE]),
        Point::keep(0x123559b, "49 8b 74 24 48 48 85 f6 74 46 48 8d 56 20", "Company leader and leader name").uses(&[LEADER, Leader::NAME]),
        Point::keep(0x1236594, "8b 4e 54 39 4e 50 0f 4f 05 df 89 10 01 48 63 15 64 8a 10 01", "Company manpower recovery rate").uses(&[
            DISBAND_DATE,
            HIRING_DATE,
            HIRED_MANPOWER_SCALE,
            MANPOWER_RECOVERY_MONTHS,
        ]),
        Point::keep(
            0x1234a06,
            "49 8b 8e e8 00 00 00 49 2b 8e e0 00 00 00 48 c1 f9 05 48 8d 77 ff 85 c9 0f 8e 5e 01 00 00 49 8b 86 c8 00 00 00 81 38 86 02 00 00",
            "Company static modifier entries and types",
        )
        .uses(&[MOD_ENTRIES_END, MOD_ENTRIES_BEGIN, MOD_KINDS, MOD_NONE_KIND]),
        Point::keep(0x1234af3, "49 8b 96 f8 00 00 00", "Company static modifier display texts").uses(&[MOD_TEXTS]),
        Point::keep(0x123636d, "48 8b 08 4c 8b 51 50", "Company static modifier description method").uses(&[MOD_DESCRIBE_SLOT]),
        Point::keep(0x1235274, "8b 05 7e ad 10 01", "Company military technology category index").uses(&[Technology::MIL]),
    ]
}

pub(in crate::domain) trait CompanyIdExt: Sized {
    fn block(self) -> Block;
}

impl CompanyIdExt for CompanyId {
    fn block(self) -> Block {
        Block::new().word("id", self.0 >> 32).word("type", self.0 as u32)
    }
}

fn offers(m: &Memory, c: Country) -> GResult<impl Iterator<Item = usize>> {
    let n = m.u32(c.addr() + OFFER_COUNT)? as usize;
    let start = m.ptr(c.addr() + OFFERS)?;
    if n > 1000 || n != 0 && start == 0 {
        return Err("invalid company list".to_string().into());
    }
    Ok((0..n).map(move |i| start + i * 8))
}

fn sort_score(m: &Memory, provinces: &crate::ProvinceArray, c: Country, at: usize) -> GResult<i32> {
    let def = m.ptr(at + TEMPLATE)?;
    let mut score = if def == 0 { 0 } else { m.i32(def + SORT_WEIGHT)? };
    if HIRE.target().call(m, [at, c.addr(), 0, 0])? as u8 != 0 {
        score += 10_000;
    }
    let home_id = if def == 0 { 0 } else { m.i32(def + HOME_PROVINCE)? };
    if def == 0 || home_id != 0 {
        if let Some(p) = usize::try_from(home_id).ok().and_then(|idx| provinces.get(idx)) {
            let capital = m.ptr(c.addr() + CAPITAL_PROVINCE)?;
            if IN_RANGE.target().call(m, [c.addr(), at, capital, p.addr(), 0])? as u8 == 0 {
                score -= 1_000;
            }
        }
    }
    Ok(score)
}

fn capture_modifiers(m: &Memory, mod_ptr: usize) -> GResult<[Option<CompanyModifier>; 4]> {
    let mut out = [const { None }; 4];
    if mod_ptr == 0 {
        return Ok(out);
    }
    let begin = m.ptr(mod_ptr + MOD_ENTRIES_BEGIN)?;
    let end = m.ptr(mod_ptr + MOD_ENTRIES_END)?;
    let count = end.checked_sub(begin).map_or(0, |bytes| bytes >> 5);
    let kinds = m.ptr(mod_ptr + MOD_KINDS)?;
    let texts = m.ptr(mod_ptr + MOD_TEXTS)?;
    for (slot, item) in out.iter_mut().enumerate() {
        if slot >= count || kinds == 0 || texts == 0 {
            break;
        }
        if m.i32(kinds + slot * 4)? as usize == MOD_NONE_KIND {
            continue;
        }
        let (_, texture) = game_string::written(m, |s| MODIFIER_ICON.target().call(m, [mod_ptr, s, slot]))?;
        let value = game_string::read(m, texts + slot * game_string::OBJECT)?;
        *item = Some(CompanyModifier { texture: text(texture)?, value: text(value)? });
    }
    Ok(out)
}

fn monthly_manpower_recovery(m: &Memory, at: usize, manpower: i32) -> GResult<i32> {
    let scale = if m.i32(at + DISBAND_DATE)? < m.i32(at + HIRING_DATE)? { m.i32(m.at(HIRED_MANPOWER_SCALE))? } else { 1000 };
    let months = ((i64::from(m.i32(m.at(MANPOWER_RECOVERY_MONTHS))?) * i64::from(scale)) / 1000) as i32;
    let recovery = if months == 0 { -1 } else { ((i64::from(manpower) * 1000) / i64::from(months)) as i32 };
    Ok(recovery.max(1))
}

fn ensure_newline(buf: &mut Vec<u8>) {
    if !buf.is_empty() && !buf.ends_with(b"\n") {
        buf.push(b'\n');
    }
}

pub(super) fn list(m: &Memory, ctx: &World, c: Country) -> GResult<Snapshot> {
    let provinces = crate::province_array(m, ctx.world)?;
    let mut entries = Vec::new();
    for entry in offers(m, c)? {
        let at = m.ptr(entry)?;
        if at != 0 {
            entries.push((at, sort_score(m, &provinces, c, at)?));
        }
    }
    entries.sort_by_key(|b| std::cmp::Reverse(b.1));

    let mil_idx = usize::try_from(m.i32(m.at(Technology::MIL))?).ok();
    let mut items = Vec::with_capacity(entries.len());
    for (at, _) in entries {
        let id = CompanyId(m.u64(at + ID)?);
        let (_, raw_name) = game_string::written(m, |out| NAME.target().call(m, [at, out]))?;

        let def = m.ptr(at + TEMPLATE)?;
        let home_id = if def == 0 { 0 } else { m.i32(def + HOME_PROVINCE)? };
        let home_province = usize::try_from(home_id).ok().and_then(|idx| provinces.get(idx));
        let tech_country = match home_province {
            Some(p) => {
                let owner = p.owner(m)?;
                if owner.valid() {
                    crate::country(m, ctx, owner)?
                } else {
                    c
                }
            }
            None => c,
        };
        let tech = tech_country.technology(m)?;
        let mil_tech = match (tech, mil_idx) {
            (Some(t), Some(idx)) => t.levels().read(m, 32)?.get(idx).copied().unwrap_or(0),
            _ => 0,
        };

        let mut display_name = raw_name.clone();
        display_name.extend_from_slice(b" \xa7Y(");
        display_name.extend_from_slice(mil_tech.to_string().as_bytes());
        display_name.extend_from_slice(b")\xa7!");

        let raw_origin = if def == 0 || home_id != 0 {
            match home_province {
                Some(p) => super::name(m, p)?.into_bytes(),
                None => Vec::new(),
            }
        } else {
            localized(m, c"MERCENARY_COMPANY_LOCAL", [])?.into_bytes()
        };
        let origin = localized(m, c"MERCENARY_COMPANY_ORIGIN", [(c"PROVINCE", Value::Text(&raw_origin))])?;

        let leader_ptr = m.ptr(at + LEADER)?;
        let raw_leader = if leader_ptr == 0 { localized(m, c"NO_GENERAL", [])?.into_bytes() } else { game_string::read(m, leader_ptr + Leader::NAME)? };
        let leader = localized(m, c"LEADER_NAME_GREEN", [(c"NAME", Value::Text(&raw_leader))])?;
        let leader_skill =
            if leader_ptr == 0 { GameText::empty() } else { text(game_string::written(m, |out| LEADER_SKILL.target().call(m, [leader_ptr, out]))?.1)? };

        let (cooling_down, cd_tip) = game_string::written(m, |out| COOLDOWN.target().call(m, [at, ctx.date as usize, out]))?;
        let cooldown_tooltip = (cooling_down as u8 != 0).then(|| text(cd_tip)).transpose()?;

        let mod_ptr = MODIFIERS.target().call(m, [at])?;
        let modifiers = capture_modifiers(m, mod_ptr)?;

        let (may, help) = game_string::written(m, |out| HIRE.target().call(m, [at, c.addr(), 1, out]))?;
        let available = may as u8 != 0;
        let tooltip = if available { localized(m, c"HIRE_MERCENARY_COMPANY_INSTANT", [(c"COMPANY", Value::Text(&raw_name))])? } else { text(help)? };

        let mut delayed = Vec::new();
        let (_, desc_key) = game_string::written(m, |out| DESC_KEY.target().call(m, [at, out]))?;
        if !desc_key.is_empty() {
            if let Ok(key) = CString::new(desc_key) {
                delayed.extend_from_slice(localized(m, &key, [])?.as_bytes());
                ensure_newline(&mut delayed);
            }
        }
        delayed.extend_from_slice(localized(m, c"CURRENT_MERC_TECH_DESC", [(c"TECH", Value::Integer(mil_tech))])?.as_bytes());
        ensure_newline(&mut delayed);
        if let Some(t) = tech {
            let tech_summary =
                game_string::with_borrowed(b"- ", |dash| Ok(game_string::written(m, |out| TECH_EFFECTS.target().call(m, [t.addr(), out, 0, dash]))?.1))?;
            delayed.extend_from_slice(&tech_summary);
        }
        if mod_ptr != 0 {
            let describe = m.vslot(mod_ptr, MOD_DESCRIBE_SLOT)?;
            let effects = game_string::written(m, |out| m.call(describe, &[mod_ptr, out, 0, 2, 0, Tag::NONE.0 as usize, 0]))?.1;
            if effects.len() > 2 {
                delayed.extend_from_slice(b"\n\n");
                delayed.extend_from_slice(localized(m, c"MERCENARY_COMPANY_EFFECTS", [(c"COMPANY", Value::Text(&raw_name))])?.as_bytes());
                delayed.extend_from_slice(&effects);
                delayed.push(b'\n');
            }
        }

        let mut price = 0i32;
        let (_, price_tip) = game_string::written(m, |out| PRICE.target().call(m, [at, std::ptr::from_mut(&mut price) as usize, c.addr(), out]))?;
        let mut upkeep = 0i32;
        let (_, upkeep_tip) = game_string::written(m, |out| UPKEEP.target().call(m, [at, std::ptr::from_mut(&mut upkeep) as usize, c.addr(), out]))?;
        let mut troops = [0i32; 5];
        TROOPS.target().call(m, [at, troops.as_mut_ptr() as usize, c.addr()])?;
        let [infantry, cavalry, artillery, _, manpower] = troops;
        let (_, mp_text) = game_string::written(m, |out| MANPOWER_TEXT.target().call(m, [out, std::ptr::from_ref(&manpower) as usize, 1000]))?;
        let recovery = monthly_manpower_recovery(m, at, manpower)?;
        let manpower_tooltip = localized(m, c"MERCENARY_MANPOWER_TOOLTIP", [(c"AMOUNT", Value::Integer(recovery))])?;

        items.push(Company {
            id,
            name: text(display_name)?,
            origin,
            leader,
            leader_skill,
            price,
            price_tooltip: text(price_tip)?,
            upkeep,
            upkeep_tooltip: text(upkeep_tip)?,
            infantry,
            cavalry,
            artillery,
            manpower,
            manpower_text: text(mp_text)?,
            manpower_tooltip,
            cooldown_tooltip,
            modifiers,
            available,
            tooltip,
            delayed_tooltip: text(delayed)?,
        });
    }
    Ok(Snapshot::Companies(items.into_boxed_slice()))
}

pub(super) fn may_hire(m: &Memory, c: Country, p: Province, id: CompanyId, out: usize) -> GResult<bool> {
    for entry in offers(m, c)? {
        let at = m.ptr(entry)?;
        if at != 0 && m.u64(at + ID)? == id.0 {
            return Ok(LOCATION.target().call(m, [at, c.addr(), p.addr(), out])? as u8 != 0);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn company_modifiers_skip_placeholder_slots_and_manpower_recovery_respects_hired_scale() {
        extern "C" fn icon(_: usize, out: *mut u8, slot: usize) -> usize {
            let path: &[u8] = if slot == 0 { b"disc.dds" } else { b"morale.dds" };
            unsafe { game_string::set_inline(out, path) };
            out as usize
        }
        extern "C" fn destroy(_: usize) {}
        register_checked(&crate::points());
        let image = Image::new();
        image
            .function(MODIFIER_ICON.target().rva(), icon as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ())
            .i32(HIRED_MANPOWER_SCALE, 2000)
            .i32(MANPOWER_RECOVERY_MONTHS, 120_000);
        let m = image.memory();

        let entries = Object::new(3 * 32);
        let kinds = Object::new(12).i32(0, 12).i32(4, MOD_NONE_KIND as i32).i32(8, 34);
        let texts = Object::new(3 * game_string::OBJECT).string(0, "+5.0%").string(game_string::OBJECT, "ignored").string(2 * game_string::OBJECT, "+10.0%");
        let mod_obj = Object::new(0x108)
            .u64(MOD_ENTRIES_BEGIN, entries.at() as u64)
            .u64(MOD_ENTRIES_END, (entries.at() + 3 * 32) as u64)
            .u64(MOD_KINDS, kinds.at() as u64)
            .u64(MOD_TEXTS, texts.at() as u64);

        let captured = capture_modifiers(m, mod_obj.at()).unwrap();
        assert_eq!(captured[0], Some(CompanyModifier { texture: text("disc.dds").unwrap(), value: text("+5.0%").unwrap() }));
        assert_eq!(captured[1], None);
        assert_eq!(captured[2], Some(CompanyModifier { texture: text("morale.dds").unwrap(), value: text("+10.0%").unwrap() }));
        assert_eq!(captured[3], None);

        let idle = Object::new(0x68).i32(HIRING_DATE, 100).i32(DISBAND_DATE, 200);
        let hired = Object::new(0x68).i32(HIRING_DATE, 300).i32(DISBAND_DATE, 200);
        assert_eq!(monthly_manpower_recovery(m, idle.at(), 12_000).unwrap(), 100);
        assert_eq!(monthly_manpower_recovery(m, hired.at(), 12_000).unwrap(), 50);
    }
}
