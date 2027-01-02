//! Country modifier values and their sources for the government page.
use super::{estates, land, loc, local, text, Ctx, GResult, GameText, Memory, Modifier, Point, Tag, Tip};
use crate::{domain::development::institutions::scaled_sources, economy::MAX_GAME_TEXT_BYTES, modifiers, scripted_gui};
use eu4_harmony_core_native::{
    containers, game_string,
    objects::{ModifierType, StructVec},
    points::GameFunction,
};

const NAME: GameFunction<3> = GameFunction::at(0x8ead20);
pub(super) const HIDDEN: GameFunction<2> = GameFunction::at(0x8eae50);
const COUNTRY: u8 = 8;
const BOOLEAN: u8 = 0x40;
const POSITIVE: u8 = 2;

const ESTATE_DATA: usize = 0x558;
const ESTATE_COUNT: usize = 0x564;
const RECORD: usize = 0x40;
const GROUP: usize = 0x38;
const INDEX: usize = 0x3c;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(NAME, "40 53 48 81 ec 80 03 00 00 48 8b da 4c 8b d1", "localized modifier name for a country"),
        Point::keep(HIDDEN, "48 89 5c 24 08 57 48 81 ec f0 00 00 00 48 8b f9", "country modifier visibility"),
        Point::keep(0xf389f5, "f6 43 5c 08", "country modifier type").uses(&[ModifierType::FLAGS, COUNTRY as usize]),
        Point::keep(0xf38ac1, "0f b6 43 5c a8 40 0f 84 b1 01 00 00 24 02", "yes or no modifier and polarity").uses(&[
            ModifierType::FLAGS,
            BOOLEAN as usize,
            POSITIVE as usize,
        ]),
        Point::keep(0xf38e45, "49 63 b6 64 05 00 00", "estate modifier count").uses(&[ESTATE_COUNT]),
        Point::keep(0xf38e51, "49 8b 86 58 05 00 00 8b 7c 03 38 8b 4c 03 3c", "estate modifier groups and types").uses(&[ESTATE_DATA, GROUP, INDEX]),
        Point::keep(0xf38eb9, "48 83 c3 40", "estate modifier record size").uses(&[RECORD]),
    ]
}

// Pass the acting country explicitly so the game does not need to resolve
// the default country again during localisation.
pub(super) fn name(m: &Memory, def: ModifierType, tag: Tag) -> GResult<GameText> {
    text(game_string::written(m, |out| NAME.call(m, [def.addr(), out, tag.0 as usize]))?.1)
}

fn yes_no(yes: bool, positive: bool, label: &GameText) -> GResult<GameText> {
    let color = if yes == positive { b"\xa7G" } else { b"\xa7R" };
    text([color.as_slice(), label.as_bytes(), b"\xa7!"].concat())
}

// The ordinary path asks for the current value. An estate group supplies
// the total itself, formatted as the first member's type, even at zero.
fn formatted(m: &Memory, values: usize, index: usize, total: Option<i32>) -> GResult<GameText> {
    let scale = 1000i32;
    let mut base = total.unwrap_or_default();
    text(
        game_string::written(m, |out| {
            land::DESCRIPTION.target().call(m, [values, out, index, (&raw const scale) as usize, (&raw mut base) as usize, usize::from(total.is_some())])
        })?
        .1,
    )
}

struct Row {
    name_len: usize,
    item: Modifier,
}

impl Row {
    fn new(key: GameText, label: &GameText, value: &GameText, main: GameText, sources: &[u8]) -> GResult<Self> {
        // Keep separators between contributions but omit the final line
        // break when publishing the displayed tooltip.
        let delayed = text(sources.strip_suffix(b"\n").unwrap_or(sources))?;
        let text = text([label.as_bytes(), b": ", value.as_bytes()].concat())?;
        Ok(Self { name_len: label.byte_len(), item: Modifier { text, key, tip: Tip::new(main, delayed) } })
    }

    fn name(&self) -> &[u8] {
        &self.item.text.as_bytes()[..self.name_len]
    }
}

// A group can have a zero net value while individual modifiers still
// contribute. Its first visible member supplies the name and icon.
#[derive(Default)]
struct EstateGroup {
    members: Vec<usize>,
    active: bool,
    sum: i32,
}

impl EstateGroup {
    fn add(&mut self, index: usize, raw: i32) {
        self.members.push(index);
        self.active |= raw != 0;
        self.sum = self.sum.wrapping_add(raw);
    }
}

struct Browser<'m> {
    m: &'m Memory,
    tag: Tag,
    values: usize,
    types: Vec<ModifierType>,
    rows: Vec<Row>,
}

impl Browser<'_> {
    fn hidden(&self, def: ModifierType) -> GResult<bool> {
        Ok(HIDDEN.call(self.m, [def.addr(), self.tag.0 as usize])? as u8 != 0)
    }

    fn push(&mut self, def: ModifierType, value: &GameText, mut sources: Vec<u8>) -> GResult<()> {
        let label = name(self.m, def, self.tag)?;
        let main = loc(self.m, c"MODIFIER_IN_COUNTRY", &[(c"MODIFIER", label.as_bytes())])?;
        if sources.contains(&b'[') {
            sources = scripted_gui::expand_text_in_country_scope(self.m, self.tag, &sources)?;
        }
        let key = text(def.key().read(self.m)?)?;
        self.rows.push(Row::new(key, &label, value, main, &sources)?);
        Ok(())
    }

    fn ordinary(&mut self) -> GResult<()> {
        for index in 0..self.types.len() {
            let def = self.types[index];
            let flags = def.flags(self.m)?;
            if flags & COUNTRY == 0 || self.hidden(def)? {
                continue;
            }
            let raw = modifiers::value(self.m, self.values, index as i32)?;
            let sources = scaled_sources(self.m, self.values, index, false)?;
            if raw == 0 && sources.is_empty() {
                continue;
            }
            let value = if flags & BOOLEAN == 0 {
                formatted(self.m, self.values, def.index(self.m)? as usize, None)?
            } else {
                let label = local(self.m, if raw > 0 { "LEDGER_YES" } else { "LEDGER_NO" })?;
                yes_no(raw > 0, flags & POSITIVE != 0, &label)?
            };
            self.push(def, &value, sources.into_bytes())?;
        }
        Ok(())
    }

    fn estate(&mut self, estate: usize) -> GResult<()> {
        let data = self.m.ptr(estate + ESTATE_DATA)?;
        let count = containers::bounded(self.m.i32(estate + ESTATE_COUNT)?, estates::MOST)?;
        let mut groups: [EstateGroup; 3] = Default::default();
        for i in 0..count {
            let at = data + i * RECORD;
            let Some(group) = groups.get_mut(self.m.u32(at + GROUP)? as usize) else { continue };
            let index = self.m.u32(at + INDEX)? as usize;
            let def = self.types.get(index).ok_or_else(|| "invalid estate modifier type".to_string())?;
            if !self.hidden(*def)? {
                group.add(index, modifiers::value(self.m, self.values, index as i32)?);
            }
        }
        for group in groups.into_iter().filter(|group| group.active) {
            let first = group.members[0];
            let mut sources = Vec::new();
            for index in group.members {
                let contribution = scaled_sources(self.m, self.values, index, false)?;
                if sources.len() + contribution.byte_len() > MAX_GAME_TEXT_BYTES {
                    return Err("estate modifier sources exceed the publication limit".to_string().into());
                }
                sources.extend_from_slice(contribution.as_bytes());
            }
            let value = formatted(self.m, self.values, first, Some(group.sum))?;
            self.push(self.types[first], &value, sources)?;
        }
        Ok(())
    }
}

pub(super) fn capture(m: &Memory, c: &Ctx) -> GResult<Box<[Modifier]>> {
    let table = StructVec::from_addr(m.at(ModifierType::TYPES)).ok_or_else(|| "missing modifier types".to_string())?;
    let mut browser = Browser { m, tag: c.player, values: modifiers::values(m, c.country.addr())?, types: table.read(m, containers::MOST)?, rows: Vec::new() };
    browser.ordinary()?;
    for entry in estates::entries(m, c.country)? {
        browser.estate(entry.estate(m)?)?;
    }
    browser.rows.sort_by(|a, b| a.name().cmp(b.name()));
    Ok(browser.rows.into_iter().map(|row| row.item).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sort_key_excludes_the_value_and_the_breakdown_keeps_internal_lines() {
        let label = text("Diplomatic Relations").unwrap();
        let main = text(b"\xa7YDiplomatic Relations\xa7!").unwrap();
        let value = text(b"\xa7G+4\xa7!").unwrap();
        let row = Row::new(GameText::empty(), &label, &value, main.clone(), b"Base Value: \xa7G+4\xa7!\n").unwrap();
        assert_eq!(row.name(), label.as_bytes());
        assert_eq!(row.item.text.as_bytes(), b"Diplomatic Relations: \xa7G+4\xa7!");
        assert_eq!(row.item.tip.main, main);
        assert_eq!(row.item.tip.delayed.as_bytes(), b"Base Value: \xa7G+4\xa7!");
        let row = Row::new(GameText::empty(), &label, &value, main, b"First\nSecond\n").unwrap();
        assert_eq!(row.item.tip.delayed.as_bytes(), b"First\nSecond");
    }

    #[test]
    fn offsetting_estate_modifiers_keep_the_group_and_its_first_member() {
        let mut group = EstateGroup::default();
        group.add(5, 0);
        assert!(!group.active);
        group.add(8, 1000);
        group.add(2, -1000);
        assert!(group.active);
        assert_eq!(group.members, [5, 8, 2]);
        assert_eq!(group.sum, 0);
    }

    #[test]
    fn yes_and_no_follow_the_modifier_polarity() {
        let label = text("Yes").unwrap();
        assert_eq!(yes_no(true, true, &label).unwrap().as_bytes(), b"\xa7GYes\xa7!");
        assert_eq!(yes_no(true, false, &label).unwrap().as_bytes(), b"\xa7RYes\xa7!");
        let label = text("No").unwrap();
        assert_eq!(yes_no(false, true, &label).unwrap().as_bytes(), b"\xa7RNo\xa7!");
        assert_eq!(yes_no(false, false, &label).unwrap().as_bytes(), b"\xa7GNo\xa7!");
    }
}
