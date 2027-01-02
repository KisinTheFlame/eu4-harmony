//! The template list command replaces the country's full list. Re-read
//! both kinds at dispatch and reject any lossy serialization.
use super::*;
use eu4_harmony_core_domain::builders::templates::safe;
pub use eu4_harmony_core_domain::builders::templates::{Composition, Template, TemplateSummary};
use eu4_harmony_core_native::containers;
const SYNCED: usize = 0x2300;
const LOCAL: usize = 0x22e8;
const OWNED_POOL: usize = 0x14b0;
const CAVALRY_TYPE: usize = 0xd50;
const ARTILLERY_TYPE: usize = 0xd58;
const HEAVY_TYPE: usize = 0xd60;
const LIGHT_TYPE: usize = 0xd68;
const GALLEY_TYPE: usize = 0xd70;
const TRANSPORT_TYPE: usize = 0xd78;
const PORT_FILTER_DEFINE: usize = 0x233e0c8;
pub(in crate::domain) const ARMY_CLASS: usize = 0x1c4e6c8;
pub(in crate::domain) const NAVY_CLASS: usize = 0x1c4e620;
static CHECK: CheckedCall<5> = CheckedCall::direct(0x11c7a6a, "e8 e1 d3 ba ff", "Recruit template in a province");
static LANDLOCKED: CheckedCall<1> = CheckedCall::direct(0x120d25c, "e8 4f 00 20 ff", "Country has no coastal provinces");
static COST: CheckedCall<5> = CheckedCall::direct(0x11d2c42, "e8 f9 1a ba ff", "Template recruitment cost");
static MANPOWER: CheckedCall<2> = CheckedCall::direct(0x11d2c72, "e8 49 20 ba ff", "Army template manpower in thousands");
static DAYS: CheckedCall<3> = CheckedCall::direct(0x11d2c93, "e8 08 1d ba ff", "Template estimated recruitment days");
static RECRUIT_DAYS: CheckedCall<3> = CheckedCall::direct(0x1330f44, "e8 57 3a a4 ff", "Template recruitment days in province");
static PORTS: CheckedCall<5> = CheckedCall::direct(0x120d6cb, "e8 e0 2e 14 ff", "Closest owned coastal port for fleet template");
static CANNONS: CheckedCall<1> = CheckedCall::direct(0x120d728, "e8 93 8d b6 ff", "Fleet template total cannons");
pub(super) fn points() -> Vec<Point> {
    vec![
        CHECK.point(),
        LANDLOCKED.point(),
        COST.point(),
        MANPOWER.point(),
        DAYS.point(),
        RECRUIT_DAYS.point(),
        PORTS.point(),
        CANNONS.point(),
        Point::method(ARMY_CLASS, 0x58, 0xd75d00, "Army template monthly maintenance"),
        Point::method(NAVY_CLASS, 0x58, 0xd761f0, "Fleet template monthly maintenance"),
        Point::method(ARMY_CLASS, 0x60, 0xd75e10, "Army template exceeds force limit"),
        Point::method(NAVY_CLASS, 0x60, 0xd76400, "Fleet template exceeds force limit"),
        Point::keep(0x11d2c34, "4d 8b 8f b0 14 00 00", "Country owned province pool for template").uses(&[OWNED_POOL]),
        Point::keep(0x350a29, "8b 05 99 d6 fe 01", "Fleet template port distance filter define").uses(&[PORT_FILTER_DEFINE]),
        Point::keep(
            0x11d28b9,
            "48 0f bf c9 48 8b 80 18 01 00 00 48 8b 0c c8 4c 8b a1 50 0d 00 00 49 8b 04 24 49 8b cc ff 50 68",
            "Cavalry unit type unlock check",
        )
        .uses(&[CAVALRY_TYPE, 0x68]),
        Point::keep(
            0x11d29fc,
            "48 0f bf c9 48 8b 80 18 01 00 00 48 8b 0c c8 4c 8b a1 58 0d 00 00 49 8b 04 24 49 8b cc ff 50 68",
            "Artillery unit type unlock check",
        )
        .uses(&[ARTILLERY_TYPE, 0x68]),
        Point::keep(0x120d4a7, "4d 8b bd 60 0d 00 00 49 8b 07 49 8b cf ff 50 68", "Heavy ship unit type unlock check").uses(&[HEAVY_TYPE, 0x68]),
        Point::keep(0x120d374, "4d 8b bd 68 0d 00 00 49 8b 07 49 8b cf ff 50 68", "Light ship unit type unlock check").uses(&[LIGHT_TYPE, 0x68]),
        Point::keep(0x120d241, "4d 8b bd 70 0d 00 00 49 8b 07 49 8b cf ff 50 68", "Galley unit type unlock check").uses(&[GALLEY_TYPE, 0x68]),
        Point::keep(
            0x120d10d,
            "48 0f bf c9 48 8b 80 18 01 00 00 48 8b 0c c8 4c 8b a1 78 0d 00 00 49 8b 04 24 49 8b cc ff 50 68",
            "Transport unit type unlock check",
        )
        .uses(&[TRANSPORT_TYPE, 0x68]),
        Point::keep(0x14887cb, "ff 50 68", "Template is for armies").uses(&[0x68]),
        Point::keep(0x268228, "48 8d 0d f1 63 9e 01", "Fleet template class").uses(&[NAVY_CLASS]),
        Point::keep(0x268292, "48 8d 0d 2f 64 9e 01", "Army template class").uses(&[ARMY_CLASS]),
        Point::keep(0xd7423f, "c7 41 08 65 01 00 00", "Template base type").uses(&[8]),
        Point::keep(0xd74282, "44 89 41 30 44 88 49 34", "Template province count and option").uses(&[0x30, 0x34]),
        Point::keep(0xd75462, "48 8d 57 10", "Template name").uses(&[0x10]),
        Point::keep(0x268050usize, "48 81 c7 00 23 00 00", "Template command destination").uses(&[SYNCED]),
        Point::keep(0x267fa8usize, "48 8b 82 f0 22 00 00 48 2b 82 e8 22 00 00", "Local template bounds").uses(&[LOCAL, LOCAL + 8]),
        Point::keep(0x267f7busize, "c7 41 44 52 32 00 00", "Template list order"),
        Point::keep(0xa04ceeusize, "40 c7 40 44 9b 30 00 00", "Build template order"),
        Point::keep(0xd75453usize, "ba 1b 00 00 00", "Template name token"),
        Point::keep(0xd75483usize, "ba 86 30 00 00", "Template province count"),
        Point::keep(0xd75499usize, "ba a4 3b 00 00", "Template option"),
        Point::keep(0x26815ausize, "ba 48 32 00 00", "Army template list member"),
        Point::keep(0x268173usize, "ba 49 32 00 00", "Fleet template list member"),
        Point::keep(0x26ef93usize, "ba 88 30 00 00", "Army order member"),
        Point::keep(0x26efaeusize, "ba 89 30 00 00", "Fleet order member"),
        Point::keep(0x26ee92usize, "ba 43 28 00 00", "Template recruitment province"),
        Point::keep(0x268109usize, "ba 05 2a 00 00", "Template country"),
        Point::keep(0xd75f25usize, "44 8b 43 38 45 85 c0 74 0d ba 81 27 00 00", "Infantry count"),
        Point::keep(0xd75f3busize, "44 8b 43 3c 45 85 c0 74 0d ba 80 27 00 00", "Cavalry count"),
        Point::keep(0xd75f51usize, "44 8b 43 40 45 85 c0 74 0d ba 82 27 00 00", "Artillery count"),
        Point::keep(0xd76625usize, "44 8b 43 38 45 85 c0 74 0d ba 84 27 00 00", "Heavy ship count"),
        Point::keep(0xd7663busize, "44 8b 43 3c 45 85 c0 74 0d ba 85 27 00 00", "Light ship count"),
        Point::keep(0xd76651usize, "44 8b 43 44 45 85 c0 74 0d ba 86 27 00 00", "Transport count"),
        Point::keep(0xd76667usize, "44 8b 43 40 45 85 c0 74 0d ba 87 27 00 00", "Galley count"),
    ]
}
pub(in crate::domain) fn has_local_template(m: &Memory, country: Country, army: bool) -> GResult<bool> {
    let list = country.addr() + SYNCED;
    let start = m.ptr(list)?;
    for i in 0..containers::span(start, m.ptr(list + 8)?, 8, 512)? {
        let template = m.ptr(start + i * 8)?;
        if template != 0 && m.call(m.vslot(template, 0x68)?, &[template])? as u8 == u8::from(army) {
            return Ok(true);
        }
    }
    Ok(false)
}
fn read(m: &Memory, c: Country, offset: usize) -> GResult<Vec<Template>> {
    let list = c.addr() + offset;
    let start = m.ptr(list)?;
    let count = containers::span(start, m.ptr(list + 8)?, 8, 512)?;
    let mut items = Vec::new();
    for i in 0..count {
        let at = m.ptr(start + i * 8)?;
        let class = m.ptr(at)?;
        let fleet = class == m.at(NAVY_CLASS);
        if !fleet && class != m.at(ARMY_CLASS) {
            return Err("unknown unit template".to_string().into());
        }
        let field = |offset| -> GResult<u16> { u16::try_from(m.u32(at + offset)?).map_err(|e| e.to_string().into()) };
        let name = text(game_string::read(m, at + 0x10)?)?;
        let counts = [field(0x38)?, field(0x3c)?, field(0x40)?, if fleet { field(0x44)? } else { 0 }];
        let option = match m.u8(at + 0x34)? {
            0 => false,
            1 => true,
            _ => return Err("unknown template option".to_string().into()),
        };
        let plan = Composition { fleet, provinces: field(0x30)?, counts, option };
        items.push(Template { name, plan });
    }
    Ok(items)
}
pub(in crate::domain) fn local_templates(m: &Memory, c: Country) -> GResult<Vec<Template>> {
    read(m, c, SYNCED)
}
pub(super) fn all(m: &Memory, c: Country) -> GResult<Vec<Template>> {
    read(m, c, SYNCED)
}
pub(super) fn delete_prompt(m: &Memory, t: &Template) -> GResult<ConfirmPrompt> {
    let title = text(game_string::localized(m, c"DELETE_TEMPLATE_DIALOG_TITLE".as_ptr() as usize)?)?;
    let body = crate::economy::localized(m, c"DELETE_TEMPLATE_DIALOG_DESC", [(c"NAME", crate::economy::Value::Text(t.name.as_bytes()))])?;
    Ok(if t.plan.fleet { ConfirmPrompt::country_message(title, body) } else { ConfirmPrompt::new(title, body) })
}
pub(super) fn page(m: &Memory, c: Country, mut plan: Composition) -> GResult<Snapshot> {
    let actor = c.tag(m)?;
    let templates: Box<[Template]> = all(m, c)?.into_iter().filter(|t| t.plan.fleet == plan.fleet).collect();
    let unit_unlocked = |offset: usize| -> GResult<bool> {
        let u = m.ptr(c.addr() + offset)?;
        Ok(u != 0 && m.call(m.vslot(u, 0x68)?, &[u])? as u8 != 0)
    };
    let owned_count = c.owned_count(m)?.clamp(0, i32::from(u16::MAX)) as u16;
    let capital = m.ptr(c.addr() + OWNED_POOL)?;
    let (unlocked, max_provinces, pool) = if plan.fleet {
        let coastal = LANDLOCKED.target().call(m, [c.addr()])? as u8 == 0;
        let unlocked = if coastal {
            [unit_unlocked(HEAVY_TYPE)?, unit_unlocked(LIGHT_TYPE)?, unit_unlocked(GALLEY_TYPE)?, unit_unlocked(TRANSPORT_TYPE)?]
        } else {
            [false; 4]
        };
        let mut port_filter = m.i32(m.at(PORT_FILTER_DEFINE))?;
        let port = if coastal && capital != 0 { PORTS.target().call(m, [c.addr(), capital, (&raw mut port_filter) as usize, 0, 1])? } else { 0 };
        (unlocked, if coastal { owned_count } else { 0 }, port)
    } else {
        let unlocked = [true, unit_unlocked(CAVALRY_TYPE)?, unit_unlocked(ARTILLERY_TYPE)?, false];
        (unlocked, owned_count, capital)
    };
    for (i, &ok) in unlocked.iter().enumerate() {
        if !ok {
            plan.counts[i] = 0;
        }
    }
    let total = plan.counts.iter().fold(0u16, |a, &b| a.saturating_add(b));
    plan.provinces = if total > 0 && max_provinces > 0 { plan.provinces.clamp(1, total.min(max_provinces)) } else { 1 };
    let methods = m.at(if plan.fleet { NAVY_CLASS } else { ARMY_CLASS });
    let mut native = NativePlan {
        methods,
        kind: 0x165,
        name: game_string::empty(),
        provinces: u32::from(plan.provinces),
        option: u32::from(plan.option),
        counts: plan.counts.map(u32::from),
    };
    let native_ptr = std::ptr::from_mut(&mut native) as usize;
    let cannons = if plan.fleet { CANNONS.target().call(m, [native_ptr])? as i32 } else { 0 };
    let manpower = if plan.fleet { 0 } else { (MANPOWER.target().call(m, [native_ptr, actor.0 as usize])? as i32).saturating_mul(1000) };
    let (mut cost, mut maintenance, mut days) = (0i32, 0i32, 0i32);
    if pool != 0 && total > 0 {
        let cost_ptr = COST.target().call(m, [native_ptr, (&raw mut cost) as usize, actor.0 as usize, pool, 0])?;
        if cost_ptr != 0 {
            cost = m.i32(cost_ptr)?;
        }
        let maint_fn = m.vslot(native_ptr, 0x58)?;
        let maint_ptr = m.call(maint_fn, &[native_ptr, (&raw mut maintenance) as usize, pool])?;
        if maint_ptr != 0 {
            maintenance = m.i32(maint_ptr)?;
        }
        days = DAYS.target().call(m, [native_ptr, actor.0 as usize, pool])? as i32;
    }
    let days_unit = text(game_string::localized(m, c"DAYS".as_ptr() as usize)?)?;
    Ok(Snapshot::Templates(Box::new(TemplateSummary { templates, unlocked, max_provinces, cost, maintenance, manpower, cannons, days, days_unit })))
}
fn block(m: &Memory, plan: Composition, name: &str) -> Option<Block> {
    let key = |t| commands::type_name(m, t);
    let mut block = Block::new().quoted(&key(0x1b)?, name).word(&key(0x3086)?, plan.provinces);
    if plan.option {
        block = block.word(&key(0x3ba4)?, "yes")
    }
    let fields = if plan.fleet { [0x2784, 0x2785, 0x2787, 0x2786] } else { [0x2781, 0x2780, 0x2782, 0] };
    for (token, n) in fields.into_iter().zip(plan.counts) {
        if n > 0 {
            block = block.word(&key(token)?, n)
        }
    }
    Some(block)
}
fn serialize_list(m: &Memory, actor: Tag, items: &[Template]) -> Option<String> {
    let mut body = Block::new().tag(&commands::type_name(m, 0x2a05)?, actor.letters());
    for t in items {
        let token = if t.plan.fleet { 0x3249 } else { 0x3248 };
        body = body.block(&commands::type_name(m, token)?, block(m, t.plan, safe(&t.name)?)?)
    }
    Some(commands::write(&commands::type_name(m, 0x3252)?, body))
}
pub(super) fn save(m: &Memory, c: Country, actor: Tag, new: &Template) -> Option<String> {
    let mut items = read(m, c, SYNCED).ok()?;
    if !new.plan.valid() || items.len() >= 512 || items.iter().any(|t| t.name == new.name && t.plan.fleet == new.plan.fleet) {
        return None;
    }
    items.push(new.clone());
    serialize_list(m, actor, &items)
}
pub(super) fn delete(m: &Memory, c: Country, actor: Tag, target: &Template) -> Option<String> {
    let mut items = read(m, c, SYNCED).ok()?;
    let index = items.iter().position(|t| t == target)?;
    items.remove(index);
    serialize_list(m, actor, &items)
}
pub(super) fn train(m: &Memory, actor: Tag, p: ProvinceId, plan: Composition) -> Option<String> {
    let token = if plan.fleet { 0x3089 } else { 0x3088 };
    let body = Block::new()
        .tag(&commands::type_name(m, 0x2a05)?, actor.letters())
        .word(&commands::type_name(m, 0x2843)?, p.get())
        .block(&commands::type_name(m, token)?, block(m, plan, "")?);
    Some(commands::write(&commands::type_name(m, 0x309b)?, body))
}
#[repr(C)]
struct NativePlan {
    methods: usize,
    kind: usize,
    name: [usize; 4],
    provinces: u32,
    option: u32,
    counts: [u32; 4],
}
const _: () = assert!(size_of::<NativePlan>() == 0x48);
pub(super) fn allowed(m: &Memory, plan: Composition, actor: Tag, p: Province, out: usize) -> GResult<bool> {
    if !plan.valid() {
        return Ok(false);
    }
    let methods = m.at(if plan.fleet { NAVY_CLASS } else { ARMY_CLASS });
    let mut native = NativePlan {
        methods,
        kind: 0x165,
        name: game_string::empty(),
        provinces: u32::from(plan.provinces),
        option: u32::from(plan.option),
        counts: plan.counts.map(u32::from),
    };
    Ok(CHECK.target().call(m, [std::ptr::from_mut(&mut native) as usize, actor.0 as usize, p.addr(), 0, out])? as u8 != 0)
}

pub(super) fn marker(m: &Memory, c: Country, actor: Tag, p: Province, plan: Composition, prov_name: &GameText, choice: &mut Choice) -> GResult<GameText> {
    let methods = m.at(if plan.fleet { NAVY_CLASS } else { ARMY_CLASS });
    let mut native = NativePlan {
        methods,
        kind: 0x165,
        name: game_string::empty(),
        provinces: u32::from(plan.provinces),
        option: u32::from(plan.option),
        counts: plan.counts.map(u32::from),
    };
    let native_ptr = std::ptr::from_mut(&mut native) as usize;
    let mut cost = 0i32;
    let cost_ptr = COST.target().call(m, [native_ptr, (&raw mut cost) as usize, actor.0 as usize, p.addr(), 0])?;
    if cost_ptr != 0 {
        cost = m.i32(cost_ptr)?;
    }
    choice.cost = cost;
    let mut label = ledger::decimal(m, cost, 1)?;
    label.push(0xa4);
    let exceeds = m.call(m.vslot(native_ptr, 0x60)?, &[native_ptr, actor.0 as usize])? as u8 != 0;
    if exceeds {
        label = [b"\xa7R".as_slice(), &label, b"\xa7!"].concat();
    }
    choice.label = text(label)?;
    if choice.order.is_some() {
        if let Some(template) = all(m, c)?.into_iter().find(|t| t.plan == plan) {
            choice.tooltip = crate::economy::localized(
                m,
                c"MACRO_CLICK_TO_BUILD_TEMPLATE",
                [(c"NAME", crate::economy::Value::Text(template.name.as_bytes())), (c"PROVINCE", crate::economy::Value::Text(prov_name.as_bytes()))],
            )?;
        }
        if exceeds {
            choice.delayed = text(game_string::localized(m, c"MACRO_WILL_EXCEED_FORCE_LIMIT_WARNING".as_ptr() as usize)?)?;
        }
    }
    let days = RECRUIT_DAYS.target().call(m, [native_ptr, actor.0 as usize, p.addr()])? as i32;
    let mut duration = ledger::integer(m, days)?;
    duration.push(b' ');
    duration.extend(game_string::localized(m, c"DAYS".as_ptr() as usize)?);
    duration.extend(b"\xa3time");
    text(duration)
}

#[cfg(test)]
#[test]
fn templates_preserve_both_kinds_and_support_deletion() {
    let mut army = Template { name: text("First").unwrap(), plan: Composition::new(false) };
    assert!(army.save(Tag(1)).is_none());
    assert!(army.delete(Tag(1)).is_none());
    army.plan.counts[0] = 5;
    let mut fleet = Template { name: text("Second").unwrap(), plan: Composition::new(true) };
    fleet.plan.counts[0] = 2;
    let command = army.save(Tag(1)).unwrap();
    assert_eq!(command.bytes(), 5);
    let delete_command = fleet.delete(Tag(1)).unwrap();
    assert_eq!(delete_command.bytes(), 6);
    assert_eq!(
        Snapshot::Templates(Box::new(TemplateSummary { templates: Box::new([army]), ..Default::default() })).variable_bytes(),
        size_of::<TemplateSummary>() + size_of::<Template>() + 5
    );
}
