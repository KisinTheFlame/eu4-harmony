//! The colony's send button can open a two-step picker. Only an open
//! picker needs the country's provinces, and only its selected minority
//! needs individual development, settler chances and refusal messages.
use super::*;
use crate::{
    domain::{governance::cultures, CheckedCall},
    economy::{localized, Value},
};
use eu4_harmony_core_native::{containers, objects::Religion};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

static MAY_EXPEL: CheckedCall<1> = CheckedCall::direct(0xe39632, "e8 89 b8 42 ff", "Expulsion available to the colonizing country");
// The command's checks are the same as the inlined picker checks, including
// can_expel_minority_from with the province as the script scope.
static DESTINATION: CheckedCall<1> = CheckedCall::direct(0x446422, "e8 89 eb e1 ff", "Unowned colonial destination");
static LISTED: CheckedCall<1> = CheckedCall::direct(0x446416, "e8 35 eb e1 ff", "Homeland eligible for expulsion");
static AVAILABLE: CheckedCall<2> = CheckedCall::direct(0xe2e94b, "e8 a0 66 43 ff", "Expulsion availability and reasons");
static ACCEPTED: CheckedCall<2> = CheckedCall::direct(0xe2eaaa, "e8 31 d9 4c ff", "Accepted minority culture");
static TOLERATED: CheckedCall<3> = CheckedCall::direct(0xe2ec50, "e8 ab f6 53 ff", "Accepted minority religion");
static PERCENT: CheckedCall<4> = CheckedCall::direct(0xe3a42f, "e8 ec 21 68 00", "Expulsion settler chance");
const DEVELOPMENT: usize = 0x233da08;
const SETTLERS: usize = 0x233da28;

pub(super) fn points() -> Vec<Point> {
    vec![
        MAY_EXPEL.point(),
        DESTINATION.point(),
        LISTED.point(),
        AVAILABLE.point(),
        ACCEPTED.point(),
        TOLERATED.point(),
        PERCENT.point(),
        Point::keep(0x264f26, "48 8b 88 b0 14 00 00 48 8b 89 a0 08 00 00 48 8b 01 ff 50 40", "Capital colonial region").uses(&[
            crate::Country::CAPITAL,
            Province::COLONIAL_REGION,
            Province::VALID,
        ]),
        Point::keep(0x264fc3, "48 8b 89 a0 08 00 00 48 8b 01 ff 50 40", "Destination colonial region").uses(&[Province::COLONIAL_REGION, Province::VALID]),
        Point::keep(0x264f62, "48 8b 89 a0 08 00 00 48 8b 01 ff 50 40", "Homeland colonial region").uses(&[Province::COLONIAL_REGION, Province::VALID]),
        Point::keep(0x264f78, "48 8b 88 88 02 00 00", "Expulsion script trigger"),
        Point::keep(0x264f90, "e8 5b 7d 86 00", "Check expulsion trigger"),
        Point::keep(0xe2f42a, "4d 8d 48 68", "Minority culture label").uses(&[cultures::culture::NAME]),
        Point::keep(0xe2f69a, "4d 8d 88 b0 00 00 00", "Minority religion label").uses(&[Religion::NAME]),
        Point::keep(0xe3a261, "48 63 0d a0 37 50 01", "Expulsion development factor").uses(&[DEVELOPMENT]),
        Point::keep(0xe3a3f2, "48 63 15 2f 36 50 01", "Expulsion settler chance factor").uses(&[SETTLERS]),
        Point::keep(0xe3a46b, "48 8b 91 48 04 00 00 8b 92 70 05 00 00", "Homeland religion icon").uses(&[Province::RELIGION, Religion::ICON]),
        Point::keep(0xe39a88, "c7 43 44 ca 28 00 00", "Send colonist command token"),
        Point::keep(
            0xe39a97,
            "48 8d 15 5a a7 e2 00 48 89 13 48 89 4b 50 8b 40 20 89 43 58 41 8b 46 20 89 43 5c c6 43 60 00",
            "Expulsion destination and homeland",
        )
        .uses(&[eu4_harmony_core_native::objects::commands_rva::SEND_COLONIST, Province::ID]),
        Point::method(eu4_harmony_core_native::objects::commands_rva::SEND_COLONIST, 0x40, 0x4462f0, "Send colonist command validation"),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Minority {
    Culture(u32),
    Religion(u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MinorityPicker {
    #[default]
    Closed,
    Groups,
    Provinces(Minority),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Expulsions {
    pub send_tip: GameText,
    pub colonize_label: Tip,
    pub expel_label: GameText,
    pub groups: Vec<Group>,
    pub homes: Vec<Home>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub minority: Minority,
    pub enabled: bool,
    pub label: GameText,
    pub tip: Tip,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Home {
    pub province: ProvinceId,
    pub label: GameText,
    pub bonus: GameText,
    pub chance: GameText,
    pub faith: i32,
    development: i32,
}
impl Expulsions {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.send_tip.byte_len()
            + self.colonize_label.bytes()
            + self.expel_label.byte_len()
            + self.groups.capacity() * size_of::<Group>()
            + self.groups.iter().map(|g| g.label.byte_len() + g.tip.bytes()).sum::<usize>()
            + self.homes.capacity() * size_of::<Home>()
            + self.homes.iter().map(|h| h.label.byte_len() + h.bonus.byte_len() + h.chance.byte_len()).sum::<usize>()
    }
}

struct Count {
    minority: Minority,
    accepted: bool,
    enabled: bool,
    total: i32,
}
impl Count {
    fn extra(&self) -> &'static std::ffi::CStr {
        if !self.enabled {
            c"SELECT_MINORITY_TOOLTIP_EXTRA_UNVAILABLE"
        } else if self.accepted {
            c"SELECT_MINORITY_TOOLTIP_EXTRA_ACCEPTED"
        } else {
            c"SELECT_MINORITY_TOOLTIP_EXTRA_NOT_ACCEPTED"
        }
    }
    fn group(&self, m: &Memory, name: &[u8], destination: &[u8]) -> GResult<Group> {
        let label = localized(m, c"EXPEL_MINORITY", [(c"NAME", Value::Text(name))])?;
        let title = localized(m, c"SELECT_MINORITY_TOOLTIP", [(c"MINORITY", Value::Text(name)), (c"PROVINCE", Value::Text(destination))])?;
        let delayed = localized(m, self.extra(), [(c"NUM", Value::Integer(self.total))])?;
        Ok(Group { minority: self.minority, enabled: self.enabled, label, tip: Tip::new(title, delayed) })
    }
}

// The native maps compare localized names within each kind. Keep the first
// definition's identity if a localisation gives two definitions the same name.
#[derive(Default)]
struct Groups(BTreeMap<(bool, Vec<u8>), Count>);
impl Groups {
    fn record(&mut self, minority: Minority, name: Vec<u8>, available: bool, accepted: impl FnOnce() -> GResult<bool>) -> GResult<()> {
        let key = (matches!(minority, Minority::Religion(_)), name);
        if let Some(group) = self.0.get_mut(&key) {
            group.enabled |= available;
            group.total += 1;
        } else {
            self.0.insert(key, Count { minority, accepted: accepted()?, enabled: available, total: 1 });
        }
        Ok(())
    }
    fn ordered(&self) -> impl Iterator<Item = (&[u8], &Count)> {
        [true, false]
            .into_iter()
            .flat_map(|enabled| self.0.iter().filter(move |(_, group)| group.enabled == enabled).map(|((_, name), group)| (name.as_slice(), group)))
    }
}

fn written(actor: Tag, destination: ProvinceId, home: Option<ProvinceId>) -> String {
    let mut block = Block::new().tag("country", actor.letters()).word("location", destination.get());
    if let Some(home) = home {
        block = block.word("expulsion_province", home.get());
    }
    write("send_colonist", block)
}

pub(super) fn send(m: &Memory, ctx: &Ctx, target: Province, page: &mut Page, may_send: bool, why: Vec<u8>) -> GResult<()> {
    let picker = page.query.minorities;
    let expel = may_send && MAY_EXPEL.target().call(m, [ctx.player.0 as usize])? as u8 != 0 && DESTINATION.target().call(m, [target.addr()])? as u8 != 0;
    // A command captured from either send button must still belong to that
    // button when build_command repeats this query on the simulation thread.
    let open = picker != MinorityPicker::Closed;
    page.choice(Action::Colonist, why, (may_send && expel == open).then(|| written(ctx.player, page.province, None)))?;
    if expel {
        let mut options = Expulsions::default();
        if open {
            options.capture(m, ctx, page)?;
        }
        page.expulsions = Some(Box::new(options));
    }
    Ok(())
}

fn scaled(development: i32, factor: i32) -> i32 {
    (i64::from(development) * i64::from(factor) / 1000) as i32
}

impl Expulsions {
    fn capture(&mut self, m: &Memory, ctx: &Ctx, page: &mut Page) -> GResult<()> {
        let mut groups = Groups::default();
        let map = crate::province_array(m, ctx.world)?;
        let actor = ctx.country;
        let ids = actor.owned(m)?;
        let count = containers::bounded(actor.owned_count(m)?, map.count)?;
        let primary = actor.primary_culture(m)?;
        let state = actor.state_religion(m)?;
        for index in 0..count {
            let Some(id) = ProvinceId::new(m.u32(ids + index * size_of::<u32>())?) else { continue };
            let Some(p) = map.get(id.get() as usize) else { continue };
            if p.owner(m)?.index() != ctx.player.index() || LISTED.target().call(m, [p.addr()])? as u8 == 0 {
                continue;
            }
            let available = AVAILABLE.target().call(m, [p.addr(), 0])? as u8 != 0;
            let mut selected = false;
            if let Some(culture) = p.culture(m)?.filter(|c| Some(*c) != primary) {
                let group = Minority::Culture(culture.token(m)?);
                let name = game_string::read(m, culture.addr() + cultures::culture::NAME)?;
                groups.record(group, name, available, || Ok(ACCEPTED.target().call(m, [actor.addr(), culture.addr()])? as u8 != 0))?;
                selected |= page.query.minorities == MinorityPicker::Provinces(group);
            }
            let religion = p.religion(m)?;
            if let Some(faith) = religion.filter(|r| Some(*r) != state) {
                let group = Minority::Religion(faith.token(m)?);
                groups.record(group, faith.name().read(m)?, available, || Ok(TOLERATED.target().call(m, [actor.addr(), faith.addr(), 0])? as u8 != 0))?;
                selected |= page.query.minorities == MinorityPicker::Provinces(group);
            }
            if selected {
                let faith = religion.map(|r| r.icon(m)).transpose()?.unwrap_or_default();
                self.homes.push(Home::capture(m, p, id, faith)?);
                let (_, reason) = game_string::written(m, |out| AVAILABLE.target().call(m, [p.addr(), out]))?;
                page.choice(Action::Expel(id), reason, available.then(|| written(ctx.player, page.province, Some(id))))?;
            }
        }
        self.homes.sort_by_key(|home| std::cmp::Reverse(home.development));
        let target = details::province_name(page);
        let describe = |key: &std::ffi::CStr| localized(m, key, [(c"PROVINCE", Value::Text(target))]);
        self.send_tip = describe(c"SEND_COLONIST_TOOLTIP")?;
        self.colonize_label = Tip::new(describe(c"SEND_COLONIST_LABEL_TOOLTIP")?, localized(m, c"SEND_COLONIST_TOOLTIP_EXTRA", [])?);
        self.expel_label = describe(c"EXPEL_MINORITY_TOOLTIP")?;
        self.groups = groups.ordered().map(|(name, group)| group.group(m, name, target)).collect::<GResult<_>>()?;
        Ok(())
    }
}

impl Home {
    fn capture(m: &Memory, p: Province, province: ProvinceId, faith: i32) -> GResult<Self> {
        let name = p.geometry(m)?.map(|g| g.name().read(m)).transpose()?.unwrap_or_default();
        let label = localized(m, c"EXPEL_MINORITIES_FROM", [(c"PROVINCE", Value::Text(&name))])?;
        let development = prompts::total_development(m, p)?;
        let dev = scaled(development, m.i32(m.at(DEVELOPMENT))?) / 1000;
        let bonus = localized(m, c"GREEN_TEXT", [(c"NAME", Value::Integer(dev))])?;
        let increase = scaled(development, m.i32(m.at(SETTLERS))?);
        let chance = text(game_string::written(m, |out| PERCENT.target().call(m, [out, &raw const increase as usize, 2, 1]))?.1)?;
        Ok(Self { province, label, bonus, chance, faith, development })
    }
}
