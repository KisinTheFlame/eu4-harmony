//! The center's native hover dispatcher reads the current viewer from the
//! interface. Supply the actor from this publication to its rules instead.
use super::*;
use crate::{
    commands::movement::{HUNT_SETTING as DHARMA, SETTING},
    domain::internal::missionaries::PROGRESS_SEPARATOR,
    economy::{localized, Value},
};
use eu4_harmony_core_native::objects::{
    province::centers_of_trade::{MAY_CHANGE, MAY_DOWNGRADE, MAY_UPGRADE, UPGRADE_COST},
    CenterOfTrade, CenterOfTradeData,
};

static SPRITE: CheckedCall<2> = CheckedCall::direct(0x13920b9, "e8 f2 43 ff ff", "Center of trade sprite");
static MAY_BUILD: CheckedCall<4> = CheckedCall::direct(0x1392086, "e8 95 88 f9 fe", "Center of trade province permission");
static MODIFIERS: CheckedCall<2> = CheckedCall::direct(0x1395421, "e8 6a f2 0d ff", "Center of trade modifiers");
static DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x1395431, "e8 2a 53 de ff", "Center of trade description");
static DATABASE: CheckedCall<0> = CheckedCall::direct(0x13955aa, "e8 c1 fb 0d ff", "Center of trade database");
static LEVEL: CheckedCall<3> = CheckedCall::direct(0x13955bd, "e8 ae 03 0e ff", "Center of trade by kind and level");
const LIBERTY_DESIRE: usize = 0x233e13c;
const PRESTIGE: i32 = 10_000;

pub(super) fn points() -> Vec<Point> {
    vec![
        SPRITE.point(),
        MAY_BUILD.point(),
        MODIFIERS.point(),
        DESCRIPTION.point(),
        DATABASE.point(),
        LEVEL.point(),
        Point::keep(0x13920b5, "49 8b 4f 08", "Center of trade definition").uses(&[CenterOfTrade::DATA]),
        Point::keep(0x139524f, "41 83 7f 10 01", "Coastal center of trade").uses(&[CenterOfTradeData::KIND]),
        Point::keep(0x13952dd, "49 8d bf 88 04 00 00", "Center of trade name").uses(&[CenterOfTradeData::KEY]),
        Point::keep(0x1395863, "8b 1d d3 88 fa 00", "Liberty desire from a downgrade").uses(&[LIBERTY_DESIRE]),
        Point::keep(0x1393521, "c7 85 70 01 00 00 10 27 00 00", "Prestige in the downgrade prompt").uses(&[PRESTIGE as usize]),
        Point::keep(0x13957e0, "c7 85 e8 00 00 00 f0 d8 ff ff", "Prestige in the downgrade tooltip"),
    ]
}

struct Level {
    name: GameText,
    description: Vec<u8>,
    modifiers: Vec<u8>,
}
impl Level {
    fn read(m: &Memory, data: CenterOfTradeData) -> GResult<Self> {
        let key = std::ffi::CString::new(data.key().read(m)?).map_err(|e| e.to_string())?;
        // Both helpers construct a single string. The dispatcher puts the
        // complete description in the delayed portion of its own result.
        Ok(Self {
            name: localized(m, &key, [])?,
            description: game_string::written(m, |out| DESCRIPTION.target().call(m, [data.addr(), out]))?.1,
            modifiers: game_string::written(m, |out| MODIFIERS.target().call(m, [data.addr(), out]))?.1,
        })
    }
    fn prompt(&self, m: &Memory, up: bool, cost: i32) -> GResult<ConfirmPrompt> {
        let title = if up { c"COT_UPGRADE_CONFIRM_TITLE" } else { c"COT_DOWNGRADE_CONFIRM_TITLE" };
        let body = if up { c"COT_UPGRADE_CONFIRM_DESC" } else { c"COT_DOWNGRADE_CONFIRM_DESC" };
        Ok(ConfirmPrompt {
            title: localized(m, title, [])?,
            body: localized(
                m,
                body,
                [
                    (c"NAME", Value::Text(self.name.as_bytes())),
                    (c"DESCRIPTION", Value::Text(&self.description)),
                    (c"COST", Value::Fixed(cost)),
                    (c"BENEFITS", Value::Text(&self.modifiers)),
                ],
            )?,
        })
    }
}

struct Center {
    current: CenterOfTrade,
    kind: i32,
    level: i32,
    owned: bool,
    permitted: bool,
}
impl Center {
    fn change(&self, m: &Memory, page: &mut Page, up: bool) -> GResult<Change> {
        let may = if up { MAY_UPGRADE } else { MAY_DOWNGRADE };
        let actor = page.actor.0 as usize;
        let (allowed, mut lines) = game_string::written(m, |out| may.call(m, [self.current.addr(), actor, out]))?;
        if allowed as u8 == 0 {
            return Ok(Change { allowed: false, lines });
        }
        let level = self.level + if up { 1 } else { -1 };
        let db = DATABASE.target().call(m, [])?;
        let data = CenterOfTradeData::from_addr(LEVEL.target().call(m, [db, self.kind as usize, level as usize])?)
            .ok_or_else(|| "Missing center of trade definition".to_string())?;
        let target = Level::read(m, data)?;
        let name = Value::Text(target.name.as_bytes());
        let mut cost = PRESTIGE;
        let hint = if up {
            UPGRADE_COST.call(m, [self.current.addr(), &raw mut cost as usize, actor])?;
            localized(m, c"COT_CLICK_TO_UPGRADE", [(c"NAME", name), (c"COST", Value::Fixed(cost))])?
        } else if self.owned {
            localized(m, c"COT_RIGHT_CLICK_TO_DOWNGRADE", [(c"NAME", name), (c"COST", Value::Fixed(-cost))])?
        } else {
            localized(
                m,
                c"COT_RIGHT_CLICK_TO_DOWNGRADE_SUBJECT",
                [(c"NAME", name), (c"COST", Value::Fixed(-cost)), (c"LIBERTY_DESIRE", Value::Fixed(m.i32(m.at(LIBERTY_DESIRE))?))],
            )?
        };
        lines.extend_from_slice(hint.as_bytes());
        if self.permitted {
            let kind = if up { Action::CenterUpgrade(level) } else { Action::CenterDowngrade(level) };
            let members = Block::new().word("dummy", page.province.get()).word("dummy", level).tag("dummy", page.actor.letters());
            let command = write("modify_center_of_trade", Block::new().block("members", members));
            page.offer(kind, Tip::default(), Some(command), Some(target.prompt(m, up, cost)?))?;
        }
        Ok(Change { allowed: true, lines })
    }
}

struct Change {
    allowed: bool,
    lines: Vec<u8>,
}

fn append_changes(delayed: &mut Vec<u8>, separator: &[u8], up: Change, down: Change) {
    let (first, second) = if !up.allowed && down.allowed { (down, up) } else { (up, down) };
    delayed.extend_from_slice(&first.lines);
    if !first.lines.is_empty() && !second.lines.is_empty() {
        delayed.extend_from_slice(separator);
        delayed.extend_from_slice(separator);
    }
    delayed.extend_from_slice(&second.lines);
}

pub(in crate::domain::provinces) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let Some(current) = p.center_of_trade(m)? else { return Ok(()) };
    let data = current.data(m)?.ok_or_else(|| "Missing center of trade data".to_string())?;
    let (_, sprite) = game_string::written(m, |out| SPRITE.target().call(m, [data.addr(), out]))?;
    page.put(Field::CenterSprite, sprite)?;
    let level = data.level(m)?;
    let kind = data.kind(m)?;
    let owned = page.owner.index() == page.actor.index();
    let dharma = SETTING.call(m, [m.at(DHARMA)])? as u8 != 0;
    let current_level = Level::read(m, data)?;
    let name = current_level.name.as_bytes();
    let coast = localized(m, if kind == 1 { c"COT_COASTAL" } else { c"COT_INLAND" }, [])?;
    let separator = game_string::read(m, m.at(PROGRESS_SEPARATOR))?;
    let mut main =
        localized(m, c"COT_DESCRIPTION_SHORT", [(c"NAME", Value::Text(name)), (c"LEVEL", Value::Integer(level)), (c"TYPE", Value::Text(coast.as_bytes()))])?
            .into_bytes();
    if dharma && owned {
        main.extend_from_slice(&separator);
        main.extend_from_slice(localized(m, c"COT_UPGRADE_DOWNGRADE", [])?.as_bytes());
    }
    let mut delayed = localized(
        m,
        c"COT_DESCRIPTION",
        [(c"NAME", Value::Text(name)), (c"DESCRIPTION", Value::Text(&current_level.description)), (c"MODIFIERS", Value::Text(&current_level.modifiers))],
    )?
    .into_bytes();
    if dharma {
        let (allowed, reasons) = game_string::written(m, |out| MAY_CHANGE.call(m, [current.addr(), page.actor.0 as usize, out]))?;
        delayed.extend(reasons);
        if allowed as u8 != 0 {
            let permitted = MAY_BUILD.target().call(m, [ctx.country.addr(), p.addr(), 0, 0])? as u8 != 0;
            let center = Center { current, level, kind, owned, permitted };
            let up = center.change(m, page, true)?;
            let down = center.change(m, page, false)?;
            append_changes(&mut delayed, &separator, up, down);
        }
    }
    page.explain_pair(Field::TradeCenter, main, delayed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn downgrade_leads_only_when_it_is_the_only_available_change() {
        for (up, down, expected) in [(true, true, "u~~d"), (true, false, "u~~d"), (false, true, "d~~u"), (false, false, "u~~d")] {
            let mut text = vec![];
            append_changes(&mut text, b"~", Change { allowed: up, lines: vec![b'u'] }, Change { allowed: down, lines: vec![b'd'] });
            assert_eq!(text, expected.as_bytes());
        }
    }
}
