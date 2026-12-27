//! Build the same descriptions as the row and its dialogs without creating
//! native windows or changing the map highlight from the simulation.
use super::*;

#[cfg(test)]
mod tests;

const UPGRADE_TIP: usize = 0x80;
const MOVE_TIP: usize = 0xb8;
const DESTINATION: usize = 0x90;
const START_TIER: usize = 0x1d35;
impl Boost {
    /// Shared with the monument capabilities. Days and ducats are in thousandths.
    pub const MANPOWER_DAYS: usize = 0x233e354;
    pub const MONEY_DAYS: usize = 0x233e358;
    pub const MANPOWER_COST: usize = 0x233da2c;
    pub const MONEY_COST: usize = 0x233da30;
}
static BENEFITS: CheckedCall<5> = CheckedCall::direct(0x13974aa, "e8 c1 08 44 ff", "Great project tier benefits");
static CONDITIONS: CheckedCall<3> = CheckedCall::direct(0x139b14b, "e8 f0 da 43 ff", "Great project modifier requirements");
static BUILD_COST: CheckedCall<5> = CheckedCall::direct(0x7d5b76, "e8 05 20 00 00", "Great project construction cost");
static BUILD_TIP: CheckedCall<4> = CheckedCall::direct(0x139a5db, "e8 f0 b3 43 ff", "Great project build tooltip");
static CANCEL_TIP: CheckedCall<3> = CheckedCall::direct(0x139a534, "e8 b7 61 ec fe", "Great project cancellation tooltip");
static PROGRESS_TIP: CheckedCall<3> = CheckedCall::direct(0x139a57f, "e8 6c 57 ec fe", "Great project progress tooltip");
static HISTORY: CheckedCall<2> = CheckedCall::direct(0x139aaf7, "e8 e4 65 43 ff", "Great project description");
static EFFECTS: CheckedCall<4> = CheckedCall::direct(0x139ab30, "e8 4b 67 43 ff", "Great project effects");

pub(super) fn points() -> Vec<Point> {
    vec![
        BENEFITS.point(),
        CONDITIONS.point(),
        BUILD_COST.point(),
        BUILD_TIP.point(),
        CANCEL_TIP.point(),
        PROGRESS_TIP.point(),
        HISTORY.point(),
        EFFECTS.point(),
        Point::keep(0x139a573, "48 8d 48 10", "Great project progress description").uses(&[Construction::DESCRIPTION]),
        Point::keep(0x139a600, "41 ff 91 80 00 00 00", "Great project upgrade tooltip").uses(&[UPGRADE_TIP]),
        Point::keep(0x139a666, "41 ff 92 b8 00 00 00", "Great project move tooltip").uses(&[MOVE_TIP]),
        Point::keep(0x13985ea, "48 8b 88 90 00 00 00", "Destination of a moving project").uses(&[DESTINATION]),
        Point::keep(0x1397495, "0f b6 81 35 1d 00 00", "Starting tier of a new project").uses(&[START_TIER]),
        Point::keep(0x1397d07, "8b 05 47 66 fa 00", "Days from a manpower boost").uses(&[Boost::MANPOWER_DAYS]),
        Point::keep(0x1397ae0, "8b 05 72 68 fa 00", "Days from a money boost").uses(&[Boost::MONEY_DAYS]),
        Point::keep(0x1397d8e, "8b 05 98 5c fa 00", "Manpower boost cost").uses(&[Boost::MANPOWER_COST]),
        Point::keep(0x1397b6d, "8b 05 bd 5e fa 00", "Money boost cost").uses(&[Boost::MONEY_COST]),
    ]
}

impl Site<'_> {
    pub(super) fn build_tip(&self, def: GreatProjectDef) -> GResult<Tip> {
        tooltip(self.m, |out| BUILD_TIP.target().call(self.m, [def.addr(), out, self.ctx.country.addr(), self.province.addr()]))
    }

    pub(super) fn upgrade_tip(&self, project: GreatProject) -> GResult<Tip> {
        tooltip(self.m, |out| self.m.call(self.m.vslot(project.addr(), UPGRADE_TIP)?, &[project.addr(), out, self.ctx.country.addr()]))
    }

    pub(super) fn move_tip(&self, project: GreatProject, capital: Province) -> GResult<Tip> {
        tooltip(self.m, |out| self.m.call(self.m.vslot(project.addr(), MOVE_TIP)?, &[project.addr(), out, self.ctx.country.addr(), capital.addr()]))
    }

    pub(super) fn cancel_tip(&self, construction: Construction) -> GResult<Tip> {
        tooltip(self.m, |out| CANCEL_TIP.target().call(self.m, [construction.addr(), out, self.province.addr()]))
    }

    pub(super) fn progress_tip(&self, construction: Construction) -> GResult<Tip> {
        tooltip(self.m, |out| PROGRESS_TIP.target().call(self.m, [construction.addr() + Construction::DESCRIPTION, out, self.province.addr()]))
    }

    pub(super) fn picture(&self, project: GreatProject, name: &GameText) -> GResult<Tip> {
        let m = self.m;
        let history = game_string::written(m, |out| HISTORY.target().call(m, [project.addr(), out]))?.1;
        let effects = game_string::written(m, |out| EFFECTS.target().call(m, [project.addr(), out, self.ctx.country.addr(), self.province.addr()]))?.1;
        Ok(Tip::new(text([name.as_bytes(), b"\n", &history].concat())?, text(effects)?))
    }

    fn benefits(&self, def: GreatProjectDef, tier: u8) -> GResult<Vec<u8>> {
        if tier > 3 {
            return Err("invalid great project tier".to_string().into());
        }
        Ok(game_string::written(self.m, |out| BENEFITS.target().call(self.m, [def.addr(), out, self.ctx.country.addr(), self.province.addr(), tier as usize]))?
            .1)
    }

    fn type_name(&self, def: GreatProjectDef) -> GResult<GameText> {
        match def.kind(self.m)? {
            GreatProjectDef::CANAL => localized(self.m, c"CANAL_TYPE_NAME", []),
            2 => localized(self.m, c"MONUMENT_TYPE_NAME", []),
            _ => Ok(GameText::empty()),
        }
    }

    pub(super) fn tier_tips(&self, def: GreatProjectDef, current: u8, present: bool) -> GResult<[Tip; 4]> {
        let m = self.m;
        let mut tips: [Tip; 4] = Default::default();
        let kind = self.type_name(def)?;
        for (tier, key) in [c"TIER_0_DESCRIPTION", c"TIER_1_DESCRIPTION", c"TIER_2_DESCRIPTION", c"TIER_3_DESCRIPTION"].into_iter().enumerate() {
            let description = localized(m, key, [])?;
            let heading = match (present, (tier as u8).cmp(&current)) {
                (false, _) => c"DOESNT_EXIST_TIER_DESCRIPTION",
                (_, std::cmp::Ordering::Less) => c"WORSE_TIER_DESCRIPTION",
                (_, std::cmp::Ordering::Equal) => c"MATCHING_TIER_DESCRIPTION",
                (_, std::cmp::Ordering::Greater) => c"BETTER_TIER_DESCRIPTION",
            };
            let title = localized(m, heading, [(c"TYPE", Value::Text(kind.as_bytes())), (c"TIERDESCRIPTION", Value::Text(description.as_bytes()))])?;
            let benefits = self.benefits(def, tier as u8)?;
            let bytes = game_string::written(m, |out| {
                game_string::append_checked(m, out, title.as_bytes())?;
                game_string::append_checked(m, out, b"\n\n")?;
                game_string::append_checked(m, out, &benefits)?;
                CONDITIONS.target().call(m, [def.addr(), self.province.addr(), out])
            })?
            .1;
            tips[tier] = text(bytes)?.into();
        }
        Ok(tips)
    }

    pub(super) fn build_prompt(&self, def: GreatProjectDef, name: &GameText, page: &Page) -> GResult<ConfirmPrompt> {
        let m = self.m;
        let mut cost = 0i32;
        BUILD_COST.target().call(m, [def.addr(), &raw mut cost as usize, self.ctx.country.addr(), self.province.addr(), 0])?;
        let benefits = self.benefits(def, m.u8(def.addr() + START_TIER)?)?;
        let title = localized(m, c"CONFIRMGREATPROJECTTITLE", [(c"GREATPROJECT", Value::Text(name.as_bytes()))])?;
        let body = localized(m, c"CONFIRMGREATPROJECTBUILDDESC", [(c"BENEFITS", Value::Text(&benefits)), (c"COST", Value::Integer(cost / 1000))])?;
        let ledger = localized(
            m,
            c"CONFIRMGREATPROJECTTEXTLEDGER",
            [(c"GREATPROJECT", Value::Text(name.as_bytes())), (c"PROVINCE", Value::Text(details::province_name(page)))],
        )?;
        Ok(ConfirmPrompt { title, body: text([body.as_bytes(), b"\n", ledger.as_bytes()].concat())? })
    }

    pub(super) fn cancel_prompt(&self, def: GreatProjectDef, c: Construction, kind: u8, refund: i32, name: &GameText, page: &Page) -> GResult<ConfirmPrompt> {
        let m = self.m;
        let province = details::province_name(page);
        let title = match kind {
            0 => localized(m, c"CANCEL_GREAT_PROJECT", [(c"TYPE", Value::Text(self.type_name(def)?.as_bytes()))])?,
            1 => localized(m, c"CANCEL_GREAT_PROJECT_UPGRADE", [])?,
            2 => localized(m, c"CANCEL_GREAT_PROJECT_MOVE", [])?,
            _ => return Err("unknown great project construction kind".to_string().into()),
        };
        let body = if kind == 2 {
            let target = Province::from_addr(m.ptr(c.addr() + DESTINATION)?).ok_or_else(|| "missing great project destination".to_string())?;
            let to = target.geometry(m)?.ok_or_else(|| "missing great project destination geometry".to_string())?.name().read(m)?;
            localized(
                m,
                c"CANCEL_GREAT_PROJECT_MOVE_PROGRESS",
                [
                    (c"BUILDING", Value::Text(name.as_bytes())),
                    (c"FROMPROVINCE", Value::Text(province)),
                    (c"TOPROVINCE", Value::Text(&to)),
                    (c"PERCENTAGE_RETURNED", Value::Fixed(refund)),
                ],
            )?
        } else {
            let key = if kind == 0 { c"CANCEL_GREAT_PROJECT_PROGRESS" } else { c"CANCEL_GREAT_PROJECT_UPGRADE_PROGRESS" };
            localized(
                m,
                key,
                [(c"BUILDING", Value::Text(name.as_bytes())), (c"PROVINCE", Value::Text(province)), (c"PERCENTAGE_RETURNED", Value::Fixed(refund))],
            )?
        };
        Ok(ConfirmPrompt { title, body })
    }
}

pub(super) struct Prices {
    payment: Boost,
    cost: i32,
    days: i32,
}

impl Prices {
    pub(super) fn read(m: &Memory, payment: Boost) -> GResult<Self> {
        let (cost, days) = match payment {
            Boost::Manpower => (Boost::MANPOWER_COST, Boost::MANPOWER_DAYS),
            Boost::Money => (Boost::MONEY_COST, Boost::MONEY_DAYS),
        };
        Ok(Self { payment, cost: m.i32(m.at(cost))?, days: m.i32(m.at(days))? })
    }

    pub(super) fn tip(&self, m: &Memory) -> GResult<GameText> {
        let (one, five, name, amount) = match self.payment {
            Boost::Manpower => (c"SPEND_MANPOWER_TO_BOOST_PROGRESS", c"SHIFT_SPEND_MANPOWER_TO_BOOST_PROGRESS", c"NUMBER", self.cost),
            Boost::Money => (c"SPEND_MONEY_TO_BOOST_PROGRESS", c"SHIFT_SPEND_MONEY_TO_BOOST_PROGRESS", c"COST", self.cost / 1000),
        };
        let line = |key, count| localized(m, key, [(name, Value::Integer(amount.wrapping_mul(count))), (c"DAYS", Value::Integer(self.days / 1000 * count))]);
        text([line(one, 1)?.as_bytes(), b"\n", line(five, 5)?.as_bytes()].concat())
    }

    pub(super) fn prompt(&self, m: &Memory, shift: bool) -> GResult<ConfirmPrompt> {
        let count = if shift { 5 } else { 1 };
        // Unlike the hover text, the dialog multiplies before truncation.
        let days = (self.days.wrapping_mul(count) / 1000).to_string();
        let cost = self.cost.wrapping_mul(count);
        let money = (cost / 1000).to_string();
        let (key, name, amount) = match self.payment {
            Boost::Manpower => (c"CONFIRMGREATPROJECT_BOOST_MANPOWER_TEXT", c"MANPOWER", Value::Integer(cost)),
            Boost::Money => (c"CONFIRMGREATPROJECT_BOOST_MONEY_TEXT", c"COST", Value::Text(money.as_bytes())),
        };
        let body = localized(m, key, [(name, amount), (c"DAYS", Value::Text(days.as_bytes()))])?;
        Ok(ConfirmPrompt { title: localized(m, c"CONFIRMGREATPROJECT_BOOST_TITLE", [])?, body })
    }
}
