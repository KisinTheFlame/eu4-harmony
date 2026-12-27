mod breakdowns;
use super::*;
use crate::{
    domain::CheckedCall,
    economy::{
        localized,
        Value::{Integer, Text},
    },
};
use std::ffi::CStr;
use tooltips::localized as loc;

const SIEGE_SIZE: usize = 0x233fe20;
const SIEGE_FACTOR: usize = 0x233fe0c;
const LOW_THRESHOLD: usize = 0x233da58;
const MAX_DRILL: usize = 0x233e530;
static PROF_DB: CheckedCall<0> = CheckedCall::direct(0x14693df, "e8 1c c5 4e ff", "Army professionalism database");
static LEVEL: CheckedCall<2> = CheckedCall::direct(0x146940c, "e8 ef dc 4e ff", "Country professionalism level");
static PROF_MOD: CheckedCall<1> = CheckedCall::direct(0x146b381, "e8 ca f8 b3 ff", "Current professionalism modifiers");
static PROF_TIP: CheckedCall<8> = CheckedCall::direct(0x146b3d7, "e8 24 26 00 00", "Professionalism level and effects");
static KIND_STRENGTH: CheckedCall<3> = CheckedCall::direct(0x146645e, "e8 ad 08 8e ff", "Personnel of a unit category");
static PERSONNEL: CheckedCall<3> = CheckedCall::direct(0x1466471, "e8 9a 27 68 ff", "Format manpower with grouping");
static COUNT: CheckedCall<2> = CheckedCall::direct(0x1467159, "e8 d2 8f c6 fe", "Count a unit category");
static LIMIT: CheckedCall<5> = CheckedCall::direct(0x1452515, "e8 76 e2 8e ff", "Cavalry to infantry limit");
static SUPPRESS: CheckedCall<3> = CheckedCall::direct(0x14514bc, "e8 bf 29 d5 fe", "Unrest suppression and breakdown");
static CARPET: CheckedCall<0> = CheckedCall::direct(0x145166b, "e8 40 3b 52 ff", "Carpet siege availability");
static SAILORS: CheckedCall<3> = CheckedCall::direct(0x1454744, "e8 57 e7 4b ff", "Sailor maintenance breakdown");
static REINFORCE: CheckedCall<2> = CheckedCall::direct(0x146c682, "e8 59 b3 d3 fe", "Army reinforcement details");
static CAPACITY: CheckedCall<1> = CheckedCall::direct(0x14669c2, "e8 c9 75 8e ff", "Total regiment capacity of a fleet");
static ABOARD: CheckedCall<2> = CheckedCall::direct(0x146b79f, "e8 1c 6a 90 ff", "Count embarked regiments");
static ARRIVAL: CheckedCall<3> = CheckedCall::direct(0x146ada7, "e8 44 64 8e ff", "Unit arrival date");
static DATE: CheckedCall<3> = CheckedCall::direct(0x146adbb, "e8 70 aa 27 ff", "Unit arrival date label");
static FIXED: CheckedCall<4> = CheckedCall::direct(0x146c812, "e8 29 74 29 00", "Format unit values");
static DRILL_EFFECTS: CheckedCall<2> = CheckedCall::direct(0x146cc8c, "e8 8f 6c 67 ff", "Drill effects for a regiment");
pub(super) fn points() -> Vec<Point> {
    vec![
        PROF_DB.point(),
        LEVEL.point(),
        PROF_MOD.point(),
        PROF_TIP.point(),
        KIND_STRENGTH.point(),
        PERSONNEL.point(),
        COUNT.point(),
        LIMIT.point(),
        SUPPRESS.point(),
        CARPET.point(),
        SAILORS.point(),
        REINFORCE.point(),
        CAPACITY.point(),
        ABOARD.point(),
        ARRIVAL.point(),
        DATE.point(),
        FIXED.point(),
        DRILL_EFFECTS.point(),
        Point::keep(0x144c9e5, "4c 8b 41 78", "Format regiment strength or ship condition").uses(&[0x78]),
        Point::keep(0x144be52, "3b 58 64", "Regiment band category").uses(&[Regiment::SPECIAL_CATEGORY]),
        Point::keep(0x14678f2, "ff 90 f8 00 00 00", "Attrition comparison").uses(&[0xf8]),
        Point::keep(0x1467bde, "4c 63 05 3b 82 ed 00", "Siege regiment size").uses(&[SIEGE_SIZE]),
        Point::keep(0x1467c1d, "4c 63 05 e8 81 ed 00", "Regiments per fort level").uses(&[SIEGE_FACTOR]),
        Point::keep(0x14682ca, "ff 90 b0 00 00 00", "Low morale indicator").uses(&[0xb0]),
        Point::keep(0x146898f, "80 b8 11 02 00 00 00", "Unit naming indicator").uses(&[Unit::NAMING]),
        Point::keep(0x1469561, "49 8d 9f 88 01 00 00", "Professionalism sprite prefix").uses(&[0x188]),
        Point::keep(0x146982d, "49 83 bf f8 00 00 00 00", "Professionalism icon length").uses(&[0xf8]),
        Point::keep(0x1469841, "49 8d 97 e8 00 00 00", "Professionalism level icon").uses(&[0xe8]),
        Point::keep(0x146b389, "4c 8b 51 50", "Professionalism effects").uses(&[0x50]),
        Point::keep(0x1467857, "ff 90 28 01 00 00", "Format selected unit strength").uses(&[0x128]),
        Point::keep(0x1455ce0, "ff 90 68 01 00 00", "Reinforcements in progress").uses(&[0x168]),
        Point::keep(0x146d18f, "4c 8b 81 e0 00 00 00", "Unit attrition breakdown").uses(&[0xe0]),
        Point::keep(0x146b04b, "66 0f 6e 0d 05 2a ed 00", "Low morale threshold").uses(&[LOW_THRESHOLD]),
        Point::keep(0x146cbae, "8b 05 7c 19 ed 00", "Maximum drill").uses(&[MAX_DRILL]),
        Point::keep(0x146c678, "ff 50 60", "Army for reinforcement").uses(&[0x60]),
    ]
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Category {
    pub value: GameText,
    pub count: GameText,
    pub composition: GameText,
    pub tip: Tip,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Display {
    pub multi_bg: GameText,
    pub single_bg: GameText,
    pub leaders_bg: GameText,
    pub card_bg: GameText,
    pub level: GameText,
    pub strength: GameText,
    pub siege: GameText,
    pub loot: GameText,
    pub attrition: GameText,
    pub blockade: GameText,
    pub company: GameText,
    pub location: GameText,
    pub free: GameText,
    pub embarked: GameText,
    pub suppression: GameText,
    pub mission: GameText,
    pub load: GameText,
    pub level_tip: Tip,
    pub strength_tip: Tip,
    pub siege_tip: Tip,
    pub loot_tip: Tip,
    pub attrition_tip: Tip,
    pub blockade_tip: Tip,
    pub company_tip: Tip,
    pub location_tip: Tip,
    pub free_tip: Tip,
    pub embarked_tip: Tip,
    pub suppression_tip: Tip,
    pub mission_tip: Tip,
    pub destination_tip: Tip,
    pub shattered_tip: Tip,
    pub exile_tip: Tip,
    pub morale_tip: Tip,
    pub drill_tip: Tip,
    pub low_tip: Tip,
    pub sailors_tip: Tip,
    pub low: bool,
    pub shattered: bool,
    pub naming: bool,
    pub may_choose: bool,
    pub destination_frame: i32,
    pub mission_frame: i32,
    pub menu_frame: Option<i32>,
    pub cargo: Box<[MapUnitId]>,
    pub categories: Box<[Category]>,
    pub carpet: bool,
}
impl Display {
    pub(super) fn bytes(&self) -> usize {
        self.multi_bg.byte_len()
            + self.single_bg.byte_len()
            + self.leaders_bg.byte_len()
            + self.card_bg.byte_len()
            + self.level.byte_len()
            + self.strength.byte_len()
            + self.siege.byte_len()
            + self.loot.byte_len()
            + self.attrition.byte_len()
            + self.blockade.byte_len()
            + self.company.byte_len()
            + self.location.byte_len()
            + self.free.byte_len()
            + self.embarked.byte_len()
            + self.suppression.byte_len()
            + self.mission.byte_len()
            + self.load.byte_len()
            + self.level_tip.bytes()
            + self.strength_tip.bytes()
            + self.siege_tip.bytes()
            + self.loot_tip.bytes()
            + self.attrition_tip.bytes()
            + self.blockade_tip.bytes()
            + self.company_tip.bytes()
            + self.location_tip.bytes()
            + self.free_tip.bytes()
            + self.embarked_tip.bytes()
            + self.suppression_tip.bytes()
            + self.mission_tip.bytes()
            + self.destination_tip.bytes()
            + self.shattered_tip.bytes()
            + self.exile_tip.bytes()
            + self.morale_tip.bytes()
            + self.drill_tip.bytes()
            + self.low_tip.bytes()
            + self.sailors_tip.bytes()
            + size_of_val(&*self.cargo)
            + size_of_val(&*self.categories)
            + self.categories.iter().map(|c| c.value.byte_len() + c.count.byte_len() + c.composition.byte_len() + c.tip.bytes()).sum::<usize>()
    }
    fn finish(mut self, m: &Memory) -> GResult<Self> {
        for tip in [
            &mut self.level_tip,
            &mut self.strength_tip,
            &mut self.siege_tip,
            &mut self.loot_tip,
            &mut self.attrition_tip,
            &mut self.blockade_tip,
            &mut self.company_tip,
            &mut self.location_tip,
            &mut self.free_tip,
            &mut self.embarked_tip,
            &mut self.suppression_tip,
            &mut self.mission_tip,
            &mut self.destination_tip,
            &mut self.shattered_tip,
            &mut self.exile_tip,
            &mut self.morale_tip,
            &mut self.drill_tip,
            &mut self.low_tip,
            &mut self.sailors_tip,
        ] {
            trim_tip(m, tip)?;
        }
        Ok(self)
    }
}

pub(super) fn render(m: &Memory, object: usize, method: usize) -> GResult<GameText> {
    let f = m.vslot(object, method)?;
    text(game_string::written(m, |out| m.call(f, &[object, out]))?.1)
}
fn personnel(m: &Memory, n: i32) -> GResult<GameText> {
    text(game_string::written(m, |out| PERSONNEL.target().call(m, [out, &raw const n as usize, 1000]))?.1)
}
pub(super) fn fixed(m: &Memory, n: i32, precision: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| FIXED.target().call(m, [out, &raw const n as usize, precision, 0]))?.1)
}
pub(super) fn pair(m: &Memory, key: &CStr, description: &CStr) -> GResult<Tip> {
    Ok(Tip::new(trim(m, &loc(m, key)?)?, trim(m, &loc(m, description)?)?))
}
fn colored(color: u8, value: &[u8]) -> GResult<GameText> {
    text([&[0xa7, color][..], value, b"\xa7!"].concat())
}
fn modifier(m: &Memory, set: usize) -> GResult<Vec<u8>> {
    let call = m.vslot(set, 0x50)?;
    Ok(game_string::written(m, |out| m.call(call, &[set, out, 0, 0, 0, 0x2d2d2d, 0]))?.1)
}

impl Display {
    fn backgrounds(&mut self, m: &Memory, c: Country, army: bool, company: bool) -> GResult<()> {
        let db = PROF_DB.target().call(m, [])?;
        let level = LEVEL.target().call(m, [db, c.addr()])?;
        let prefix = if army && level != 0 { Some(game_string::read(m, level + 0x188)?) } else { None };
        let sprite = |suffix: &[u8], fallback: &[u8]| text([prefix.as_deref().unwrap_or(fallback), suffix].concat());
        self.multi_bg = sprite(b"multiselection_bg", b"GFX_")?;
        self.single_bg = sprite(b"regiment_bg", if army { b"GFX_ap4_" } else { b"GFX_" })?;
        self.leaders_bg = sprite(b"unitpanel_assign_leader_bg", b"GFX_ap4_")?;
        self.card_bg = if army && company { text(b"GFX_unitpanel_mercenary_bg".to_vec())? } else { sprite(b"unitpanel_bg", b"GFX_")? };
        if army && !company && level != 0 && m.ptr(level + 0xf8)? != 0 && movement::SETTING.call(m, [m.at(crate::domain::development::DRILLING)])? as u8 != 0 {
            self.level = text(game_string::read(m, level + 0xe8)?)?;
            let set = PROF_MOD.target().call(m, [c.addr()])?;
            let (_, tip) = game_string::written(m, |out| {
                game_string::written(m, |mods| {
                    m.call(m.vslot(set, 0x50)?, &[set, mods, 0, 0, 0, 0x2d2d2d, 0])?;
                    PROF_TIP.target().call(m, [out, 0, 0, level + 0x18, 0, c.addr() + Country::ARMY_PROFESSIONALISM, 0, mods])
                })
            })?;
            self.level_tip = text(tip)?.into();
        }
        Ok(())
    }
    fn categories(&mut self, m: &Memory, u: Unit, army: bool) -> GResult<()> {
        let at = u.addr();
        let mut limit = 0i32;
        if army {
            LIMIT.target().call(m, [at, &raw mut limit as usize, 299, 0, 0])?;
        }
        let mut slots = Vec::new();
        let mut infantry = 0;
        let mut counts = vec![];
        for (kind, (key, desc)) in [
            (c"INFANTRY", c"INFANTRY_DESC"),
            (c"CAVALRY", c"CAVALRY_DESC"),
            (c"ARTILLERY", c"ARTILLERY_DESC"),
            (c"HEAVY_SHIP", c"HEAVY_SHIP_DESC"),
            (c"LIGHT_SHIP", c"LIGHT_SHIP_DESC"),
            (c"GALLEY", c"GALLEY_DESC"),
            (c"TRANSPORT", c"TRANSPORT_DESC"),
        ]
        .into_iter()
        .enumerate()
        {
            if (kind < 3) != army {
                continue;
            }
            let current = COUNT.target().call(m, [at, kind])? as i32;
            counts.push(current.to_string());
            let queued = m.call(m.vslot(at, 0x168)?, &[at, kind])? as i32;
            let mut main = colored(b'Y', &loc(m, key)?)?.into_bytes();
            let count = if queued > 0 {
                main.push(b'\n');
                main.extend(localized(m, c"BUILD_TO_ARMY_QUEUE_TOOLTIP", [(c"NUM", Integer(queued))])?.as_bytes());
                format!("{current}({})", current + queued)
            } else {
                current.to_string()
            };
            let mut amount = 0i32;
            let composition = if army {
                KIND_STRENGTH.target().call(m, [at, &raw mut amount as usize, kind])?;
                personnel(m, amount)?
            } else {
                text(current.to_string().into_bytes())?
            };
            let mut value = composition.clone();
            if kind == 0 {
                infantry = amount;
            }
            if kind == 1 {
                let total = i64::from(infantry) + i64::from(amount);
                if total > 0 && i64::from(amount) * 1000 / total > i64::from(limit) {
                    value = text([b"\xa7R".as_slice(), composition.as_bytes()].concat())?;
                }
                main.push(b'\n');
                main.extend(localized(m, c"CAV_TO_INF_RATIO", [(c"MAX", Text(fixed(m, limit * 100, 0)?.as_bytes()))])?.as_bytes());
            }
            slots.push(Category { value, count: text(count.into_bytes())?, composition, tip: Tip::new(trim(m, &main)?, trim(m, &loc(m, desc)?)?) });
        }
        let amount = render(m, at, 0x128)?;
        self.strength = if army { amount } else { colored(b'G', amount.as_bytes())? };
        let mut summary = vec![];
        if army {
            summary.extend(b" (");
            summary.extend(loc(m, c"UV_MANPOWER")?);
            summary.push(b' ');
            summary.extend(slots.iter().map(|s| s.composition.as_bytes()).collect::<Vec<_>>().join(b" / ".as_slice()));
            summary.extend(b")\n");
        }
        summary.extend(b" (");
        summary.extend(loc(m, if army { c"UV_REGIMENTS" } else { c"UV_SHIPS" })?);
        summary.push(b' ');
        summary.extend(counts.join(" / ").as_bytes());
        summary.push(b')');
        if army {
            self.strength_tip.main = text(summary)?;
            let army = m.call(m.vslot(at, 0x60)?, &[at])?;
            self.strength_tip.delayed = text(game_string::written(m, |out| REINFORCE.target().call(m, [army, out]))?.1)?;
        } else {
            self.strength_tip = breakdowns::fleet(m, u, summary)?;
        }
        self.categories = slots.into_boxed_slice();
        Ok(())
    }
}
static MOD_DESC: CheckedCall<2> = CheckedCall::direct(0x144cd19, "e8 c2 ec c3 fe", "Flagship modification description");
static DRILL_LOSS: CheckedCall<3> = CheckedCall::direct(0x144dd8e, "e8 3d f1 68 ff", "Monthly drill decay");
static DRILL_GAIN: CheckedCall<5> = CheckedCall::direct(0x144daa6, "e8 95 dc d7 fe", "Monthly regiment drill");
static NUMBER: CheckedCall<2> = CheckedCall::direct(0x146cbc8, "e8 73 6f 29 00", "Format maximum drill");
static RECOVERY: CheckedCall<3> = CheckedCall::direct(0x146c8ba, "e8 41 1a 67 ff", "Monthly morale recovery");
static SHATTERED: CheckedCall<6> = CheckedCall::direct(0x146b157, "e8 a4 43 dc ff", "Shattered retreat destination and morale");
pub(super) fn detail_points() -> Vec<Point> {
    let mut points = breakdowns::points();
    points.extend([
        MOD_DESC.point(),
        DRILL_LOSS.point(),
        DRILL_GAIN.point(),
        NUMBER.point(),
        RECOVERY.point(),
        SHATTERED.point(),
        Point::keep(0x144c1a2, "49 8b 45 40", "Flagship modifications").uses(&[0x40]),
        Point::keep(0x144c27d, "45 3b 7d 4c", "Number of flagship modifications").uses(&[0x4c]),
        Point::keep(0x144ccba, "48 8d 53 10", "Modification content key").uses(&[0x10]),
        Point::keep(0x144cd53, "48 8d 4b 30", "Flagship modifiers").uses(&[0x30]),
        Point::keep(0x144cd78, "ff 50 50", "Describe flagship modifiers").uses(&[0x50]),
        Point::keep(0x145188b, "ff 90 98 00 00 00", "Unit mission description").uses(&[0x98]),
        Point::keep(0x145190d, "4c 8b 41 40", "Mission selection button frame").uses(&[0x40]),
        Point::keep(0x1455313, "ff 50 70", "Fleet for the mission tooltip").uses(&[0x70]),
        Point::keep(0x14669bc, "ff 52 78", "Fleet for transport capacity").uses(&[0x78]),
        Point::keep(0x1451966, "ff 50 48", "Unit mission icon").uses(&[0x48]),
        Point::keep(0x1455305, "48 8b 98 a0 00 00 00", "Fleet mission tooltip").uses(&[0xa0]),
        Point::keep(0x146b0ff, "48 63 0d 36 40 ed 00", "Morale after retreat").uses(&[RETREAT_MORALE]),
        Point::keep(0x146b3bd, "4c 8d 4b 18", "Professionalism level title").uses(&[0x18]),
        Point::keep(0x146b3b2, "48 8b 4f 50", "Country professionalism").uses(&[Country::ARMY_PROFESSIONALISM]),
    ]);
    points
}

const RETREAT_MORALE: usize = 0x233f13c;

pub(super) fn modifications(m: &Memory, design: usize) -> GResult<Box<[native_leaders::Personality]>> {
    let mut result = Vec::new();
    let items = m.ptr(design + 0x40)?;
    for i in 0..m.i32(design + 0x4c)?.clamp(0, 5) as usize {
        let item = m.ptr(items + 8 * i)?;
        let key = std::ffi::CString::new(game_string::read(m, item + 0x10)?).map_err(|e| e.to_string())?;
        let texture = text([b"GFX_flagship_".as_slice(), key.as_bytes()].concat())?;
        let mut delayed = game_string::written(m, |out| MOD_DESC.target().call(m, [item, out]))?.1;
        delayed.push(b'\n');
        delayed.extend(modifier(m, item + 0x30)?);
        let tip = Tip::new(trim(m, &loc(m, &key)?)?, trim(m, &delayed)?);
        result.push(native_leaders::Personality { texture, tip });
    }
    Ok(result.into_boxed_slice())
}
pub(super) fn drill_tip(m: &Memory, amount: i32, regiment: Option<Regiment>, unit: Option<Unit>, country: Country) -> GResult<Tip> {
    let maximum = m.i32(m.at(MAX_DRILL))?;
    let max = game_string::written(m, |out| NUMBER.target().call(m, [out, &raw const maximum as usize]))?.1;
    let current = fixed(m, amount, 2)?;
    let main = colored(b'Y', &loc(m, c"ARMY_DRILL")?)?;
    let mut summary = main.into_bytes();
    summary.push(b'\n');
    summary.extend(
        localized(
            m,
            if regiment.is_some() { c"SUBUNIT_DRILL_FAST_DESC" } else { c"UNIT_DRILL_FAST_DESC" },
            [(c"CURRENT", Text(current.as_bytes())), (c"MAX", Text(&max))],
        )?
        .as_bytes(),
    );
    let effects = game_string::written(m, |out| DRILL_EFFECTS.target().call(m, [out, &raw const amount as usize]))?.1;
    let separator = game_string::read(m, m.at(crate::domain::internal::missionaries::PROGRESS_SEPARATOR))?;
    let mut details = Vec::new();
    if let Some(r) = regiment {
        let parent = m.ptr(r.addr() + 0x40)?;
        let task = if parent != 0 { m.ptr(parent + Unit::TASK)? } else { 0 };
        let training = task != 0 && m.call(m.vslot(task, Unit::MISSION_KIND_SLOT)?, &[task])? as i32 == 15;
        let mut delta = 0i32;
        let (_, lines) = game_string::written(m, |out| {
            if training {
                DRILL_GAIN.target().call(m, [&raw mut delta as usize, country.addr(), r.addr(), out, 2])
            } else {
                DRILL_LOSS.target().call(m, [r.addr(), &raw mut delta as usize, out])
            }
        })?;
        let (key, field) = if training { (c"SUBUNIT_DRILL_DESC", c"INC") } else { (c"SUBUNIT_NO_DRILL_DESC", c"DEC") };
        details.extend(localized(m, key, [(field, crate::economy::Value::Fixed(delta))])?.as_bytes());
        details.extend(lines);
        if effects.len() > 2 {
            details.extend(&separator);
            details.extend(localized(m, c"SUBUNIT_DRILL_EFFECTS", [(c"DRILL", Text(current.as_bytes()))])?.as_bytes());
            details.extend(effects);
        }
    } else if let Some(u) = unit {
        details.extend(loc(m, c"UNIT_DRILL_DESC")?);
        if effects.len() > 2 {
            details.extend(&separator);
            details.extend(loc(m, c"SUBUNIT_AVERAGE_DRILL_EFFECTS")?);
            details.extend(effects);
        }
        let modifiers = breakdowns::unit_effects(m, u)?;
        if !modifiers.is_empty() {
            details.extend(separator);
            details.extend(loc(m, c"UNIT_DRILL_EFFECTS")?);
            details.extend(modifiers);
        }
    }
    Ok(Tip::new(trim(m, &summary)?, trim(m, &details)?))
}

pub(super) fn native_tip(m: &Memory, format: impl FnOnce(usize) -> Result<usize, String>) -> GResult<Tip> {
    let mut lines = [game_string::empty(), game_string::empty(), [0x1000001, 0, 0, 0]];
    let first = lines.as_mut_ptr() as usize;
    let second = first + game_string::OBJECT;
    let result = (|| -> GResult<Tip> {
        format(first)?;
        Ok(Tip::new(text(game_string::read(m, first)?)?, text(game_string::read(m, second)?)?))
    })();
    let main = game_string::destroy_checked(m, first);
    game_string::destroy_checked(m, second)?;
    main?;
    result
}
fn siege_strength(m: &Memory, rows: &[Subunit]) -> GResult<i32> {
    let raw = rows.iter().map(|r| i64::from(r.strength)).sum::<i64>() / 1000 * 1000;
    let mut strength = raw;
    for divisor in [SIEGE_SIZE, SIEGE_FACTOR] {
        let scale = i64::from(m.i32(m.at(divisor))?);
        strength = if scale == 0 { 0 } else { strength * 1000 / scale };
        if divisor == SIEGE_SIZE {
            strength *= 1000;
        }
    }
    Ok((strength / 1000) as i32)
}

fn blockade_label(blockade: i32) -> GResult<GameText> {
    colored(b'R', blockade.to_string().as_bytes())
}

pub(super) fn capture(m: &Memory, c: Country, u: Unit, id: MapUnitId, rows: &[Subunit]) -> GResult<Display> {
    let army = id.kind == MapUnitKind::Army;
    let at = u.addr();
    let mut d = Display::default();
    let company = u.company(m)?;
    d.backgrounds(m, c, army, company != 0)?;
    d.categories(m, u, army)?;
    let p = u.location(m)?.ok_or_else(|| "missing location".to_owned())?;
    let location = place(m, p)?;
    let mothballed = !army && u.mothballed(m)?;
    d.location = if mothballed { text([b"\xa3mothball_icon_in_text ".as_slice(), location.as_bytes()].concat())? } else { location.clone() };
    d.location_tip.main = text(
        [loc(m, c"UNIT_LOCATION_LABEL")?.as_slice(), b"\n", localized(m, c"UNIT_LOCATION_TEXT", [(c"LOCATION", Text(location.as_bytes()))])?.as_bytes()]
            .concat(),
    )?;
    if mothballed {
        d.location_tip.delayed = text(loc(m, c"EStopMissionReason_Mothballed")?)?;
    }
    d.exile_tip = text(loc(m, c"UNIT_EXILE_DESC")?)?.into();
    d.shattered = u.retreating().get(m, 1)?;
    d.naming = u.naming(m)?;
    d.destination_frame = if u.retreating().get(m, 0)? {
        4
    } else if u.path().count(m)? == 0 {
        1
    } else if commanders::hostile(m, c, p.owner(m)?)? {
        2
    } else {
        3
    };
    if let Some(end) = Province::from_addr(movement::END.call(m, [at])?) {
        let destination = place(m, end)?;
        let mut arrival = 0i32;
        ARRIVAL.target().call(m, [at, &raw mut arrival as usize, at + Unit::PATH])?;
        let date = game_string::written(m, |out| DATE.target().call(m, [&raw const arrival as usize, out, 0]))?.1;
        let detail = localized(m, c"UNIT_DESTINATION_TEXT", [(c"LOCATION", Text(destination.as_bytes())), (c"DATE", Text(&date))])?;
        let mut main = loc(m, c"UNIT_MOVEMENT_LABEL")?;
        main.push(b'\n');
        main.extend(detail.as_bytes());
        if d.destination_frame != 1 {
            main.extend(loc(
                m,
                match d.destination_frame {
                    4 => c"UNIT_MOVEMENT_RETREATING",
                    2 => c"UNIT_MOVEMENT_ENEMY",
                    _ => c"UNIT_MOVEMENT_FRIENDLY",
                },
            )?);
        }
        d.destination_tip.main = text(main)?;
        if d.shattered {
            let value = fixed(m, m.i32(m.at(RETREAT_MORALE))? * 100, 0)?;
            let (_, tip) = game_string::written(m, |out| {
                game_string::with_string(m, value.as_bytes(), |n| {
                    game_string::with_string(m, destination.as_bytes(), |s| SHATTERED.target().call(m, [out, 0, 0, n, 0, s]))
                })
            })?;
            d.shattered_tip.main = text(tip)?;
        }
    }
    let mut supply = 0i32;
    m.call(m.vslot(at, 0xf8)?, &[at, &raw mut supply as usize])?;
    let attrition = u.attrition(m)?;
    let color = match attrition.cmp(&supply.saturating_mul(100)) {
        std::cmp::Ordering::Less => b'G',
        std::cmp::Ordering::Equal => b'Y',
        std::cmp::Ordering::Greater => b'R',
    };
    d.attrition = text([&[0xa7, color][..], format!("{:.1}", f64::from(attrition) / 1000.).as_bytes(), b"\xa7W%"].concat())?;
    d.attrition_tip = Tip::new(render(m, at, 0xe0)?, text(loc(m, c"CURR_ATTR_IRO")?)?);
    d.low = m.call(m.vslot(at, 0xb0)?, &[at])? as u8 != 0;
    if d.low {
        d.low_tip.main = localized(m, c"LOW_MORALE_DESC", [(c"THRESHOLD", Text(fixed(m, m.i32(m.at(LOW_THRESHOLD))?, 2)?.as_bytes()))])?;
    }
    let mut now = 0i32;
    let mut maximum = 0i32;
    eu4_harmony_core_native::objects::army_rva::MORALE.call(m, [at, &raw mut now as usize, 1])?;
    MAXIMUM.target().call(m, [at, &raw mut maximum as usize, 0, 0])?;
    let color = if now >= maximum {
        b"\xa7G"
    } else if now <= 10 {
        b"\xa7R"
    } else {
        b"\xa7Y"
    };
    let line = localized(
        m,
        c"UNIT_MORALE_TT",
        [(c"COL", Text(color)), (c"CURR", Text(fixed(m, now, 2)?.as_bytes())), (c"MAX", Text(fixed(m, maximum, 2)?.as_bytes()))],
    )?;
    d.morale_tip.main = text([colored(b'Y', &loc(m, c"MORALE")?)?.as_bytes(), b"\n", line.as_bytes()].concat())?;
    if let Some(first) = u.regiments().slots(m, MAX_ROWS)?.first().copied().flatten() {
        let mut rate = 0i32;
        let (_, details) = game_string::written(m, |out| RECOVERY.target().call(m, [first.addr(), &raw mut rate as usize, out]))?;
        let recovery = localized(
            m,
            c"MORALE_RECOVER",
            [
                (c"PART", Text(fixed(m, rate * 100, 2)?.as_bytes())),
                (c"VAL", Text(fixed(m, (i64::from(rate) * i64::from(maximum) / 1000) as i32, 2)?.as_bytes())),
                (c"MAX", Text(fixed(m, maximum, 2)?.as_bytes())),
            ],
        )?;
        d.morale_tip.delayed = text([recovery.as_bytes(), &details].concat())?;
    }
    let task = u.task(m)?;
    if task != 0 {
        d.mission = text(game_string::written(m, |out| m.call(m.vslot(task, 0x98)?, &[task, at, out]))?.1)?;
        d.mission_frame = m.call(m.vslot(task, 0x48)?, &[task, at])? as i32;
        if !army {
            d.menu_frame = Some(m.call(m.vslot(task, 0x40)?, &[task, at])? as i32);
            let fleet = m.call(m.vslot(at, 0x70)?, &[at])?;
            d.mission_tip = native_tip(m, |out| m.call(m.vslot(task, 0xa0)?, &[task, fleet, out]))?;
        }
    }
    d.may_choose = tooltips::may_choose(m, u)?;
    if army {
        let mut amount = 0i32;
        let (_, detail) = game_string::written(m, |out| LOOT.target().call(m, [at, &raw mut amount as usize, out]))?;
        d.loot = colored(b'G', format!("{:.1}", f64::from(amount) / 1000.).as_bytes())?;
        d.loot_tip = Tip::new(text(loc(m, c"LOOT_CAPABILITY")?)?, text([loc(m, c"LOOT_CAPABILITY_DESC")?.as_slice(), b"\n\n", &detail].concat())?);
        d.siege = colored(b'G', siege_strength(m, rows)?.to_string().as_bytes())?;
        d.siege_tip = pair(m, c"SIEGE_CAPABILITY", c"SIEGE_CAPABILITY_DESC")?;
        let (_, detail) = game_string::written(m, |out| SUPPRESS.target().call(m, [at, &raw mut amount as usize, out]))?;
        d.suppression = colored(b'G', fixed(m, amount, 2)?.as_bytes())?;
        d.suppression_tip = Tip::new(text(loc(m, c"RR_SUPPRESSION_CAPABILITY")?)?, text(detail)?);
        d.carpet = CARPET.target().call(m, [])? as u8 != 0;
        if company != 0 {
            d.company = personnel(m, m.i32(company + 0x58)?)?;
            d.company_tip = breakdowns::company(m, c, u, company, &d.company)?;
        }
        let mut visible = 0u8;
        DRILL.target().call(m, [at, &raw mut amount as usize, &raw mut visible as usize, 0])?;
        if visible != 0 {
            d.drill_tip = drill_tip(m, amount, None, Some(u), c)?;
        }
    } else {
        let fleet = m.call(m.vslot(at, 0x78)?, &[at])?;
        let (blockade, detail) = game_string::written(m, |out| BLOCKADE.target().call(m, [fleet, 0, out]))?;
        d.blockade = blockade_label(blockade as i32)?;
        d.blockade_tip = Tip::new(localized(m, c"PORT_BLOCKADE_CAPACITY", [(c"VAL", Integer(blockade as i32))])?, text(detail)?);
        let mut amount = 0i32;
        let (_, detail) = game_string::written(m, |out| SAILORS.target().call(m, [at, &raw mut amount as usize, out]))?;
        d.sailors_tip.main = text([colored(b'Y', &loc(m, c"MODIFIER_SAILOR_MAINTENANCE")?)?.as_bytes(), &detail].concat())?;
        let mut cargo = Vec::new();
        movement::inspect_transport(m, u, |id, _| {
            cargo.push(id);
            Ok(())
        })?;
        let embarked = ABOARD.target().call(m, [at + Unit::ABOARD, 0x2d2d2d])? as i32;
        let capacity = CAPACITY.target().call(m, [fleet])? as i32;
        let room = capacity - embarked;
        d.load = localized(m, c"LOAD_CAPACITY_LABEL", [(c"NUM", Integer(capacity))])?;
        d.free = colored(if room > 0 { b'G' } else { b'Y' }, room.to_string().as_bytes())?;
        d.free_tip.main = localized(m, c"EMBARKED_UNITS_FREE_SLOTS", [(c"VAL", Integer(room))])?;
        d.embarked = text(embarked.to_string().into_bytes())?;
        let line = localized(m, c"EMBARKED_UNITS", [(c"REGIMENTS", Integer(embarked)), (c"UNITS", Integer(u.aboard().count(m)?))])?;
        d.embarked_tip.main = text([colored(b'Y', &loc(m, c"TRANSPORT")?)?.as_bytes(), b"\n", line.as_bytes()].concat())?;
        d.cargo = cargo.into_boxed_slice();
    }
    d.finish(m)
}

#[cfg(test)]
#[test]
fn blockade_capacity_uses_red_integer_without_percent() {
    assert_eq!(blockade_label(58).unwrap().as_bytes(), b"\xa7R58\xa7!");
    assert_eq!(blockade_label(0).unwrap().as_bytes(), b"\xa7R0\xa7!");
}
