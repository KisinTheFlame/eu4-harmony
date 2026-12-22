use super::*;
use eu4_harmony_core_native::containers;
use std::collections::BTreeMap;

const HAS_HIGHLIGHT: usize = 0x194;
const UNLOCKED: eu4_harmony_core_native::points::GameFunction<2> = eu4_harmony_core_native::points::GameFunction::at(0x8d4e50);
const SLOT: usize = 0x138;
const POSITION: usize = 0x178;
const ICON: usize = 0x30;
const PREREQUISITES: usize = 0x128;
const COUNT: usize = 0x134;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xfc1d46, "83 ba 94 01 00 00 00", "Mission province highlighting").uses(&[HAS_HIGHLIGHT]),
        Point::keep(UNLOCKED, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48", "Check the prerequisite missions"),
        Point::keep(0xfc3dcc, "45 8b ae 38 01 00 00", "One-based mission series slot").uses(&[SLOT]),
        Point::keep(0xfc3ec8, "8b 88 78 01 00 00", "Minimum mission row").uses(&[POSITION]),
        Point::keep(0xfc016c, "48 8d 56 30 ff 90 b0 02 00 00", "Mission sprite name").uses(&[ICON]),
        Point::keep(
            0x8d4e6a,
            "48 8b 99 28 01 00 00 48 8b 05 58 8a a6 01 48 63 b9 34 01 00 00 48 c1 ea 20 4c 0f bf c2 48 8b 90 18 01 00 00 48 c1 e7 05",
            "Mission prerequisite keys",
        )
        .uses(&[PREREQUISITES, COUNT]),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(C)]
pub struct Cell {
    pub column: i32,
    pub row: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mission {
    pub key: GameText,
    pub icon: GameText,
    pub cell: Cell,
    pub completed: bool,
    pub eligible: bool,
    pub unlocked: bool,
    pub highlight: bool,
    pub requirements: Box<[Cell]>,
    pub choice: Choice,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub target: Tag,
    pub countries: Box<[Tag]>,
    pub nodes: Box<[Mission]>,
}
impl Tree {
    pub(super) fn bytes(&self) -> usize {
        std::mem::size_of_val(&*self.countries)
            + std::mem::size_of_val(&*self.nodes)
            + self.nodes.iter().map(|n| n.key.byte_len() + n.icon.byte_len() + n.choice.bytes() + std::mem::size_of_val(&*n.requirements)).sum::<usize>()
    }
}

// A later series can continue a previous one in the same slot. Explicit
// positions insert empty rows and never move the cursor upward.
#[derive(Default)]
struct Layout(BTreeMap<i32, i32>);
impl Layout {
    fn place(&mut self, slot: i32, position: i32) -> GResult<Cell> {
        if !(1..=4096).contains(&slot) {
            return Err("invalid mission slot".to_owned().into());
        }
        let next = self.0.entry(slot).or_default();
        let row = position.max(*next);
        if row >= 4096 {
            return Err("mission column too long".to_owned().into());
        }
        *next = row + 1;
        Ok(Cell { column: slot - 1, row })
    }
}

fn order(viewer: Tag, target: Tag, key: &str, done: bool, eligible: bool) -> Option<String> {
    (target == viewer && !done && eligible).then(|| missions::written(viewer, key))
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, target: Tag) -> GResult<Tree> {
    let mut countries = ctx.country.subjects().read(m, containers::MOST)?;
    countries.insert(0, ctx.player);
    let target = if countries.contains(&target) { target } else { ctx.player };
    let country = crate::country(m, ctx, target)?;
    let columns = country.addr() + missions::MISSIONS + missions::COLUMNS;
    let count = containers::bounded(m.i32(columns + containers::ARRAY_COUNT)?, containers::MOST)?;
    let data = m.ptr(columns + containers::ARRAY_DATA)?;
    let mut layout = Layout::default();
    let mut nodes = Vec::new();
    let mut positions = BTreeMap::new();
    for i in 0..count {
        for series in containers::array(m, data + i * missions::COLUMN, containers::MOST)? {
            if series == 0 {
                continue;
            }
            let slot = m.i32(series + SLOT)?;
            for mission in containers::array(m, series + missions::SERIES_MISSIONS, containers::MOST)? {
                if nodes.len() >= 4096 {
                    return Err("too many missions".to_string().into());
                }
                let cell = layout.place(slot, m.i32(mission + POSITION)?)?;
                let key = game_string::key(m, mission + missions::KEY)?;
                positions.insert(key.clone(), cell);
                nodes.push((mission, cell, key));
            }
        }
    }
    let nodes = nodes
        .into_iter()
        .map(|(at, cell, key)| -> GResult<Mission> {
            let completed = missions::completed(m, country, at)?;
            let unlocked = UNLOCKED.call(m, [at, target.0 as usize])? as u8 != 0;
            let highlight = !completed && m.i32(at + HAS_HIGHLIGHT)? != 0;
            let eligible = unlocked && !completed && missions::CAN_COMPLETE.call(m, [at, target.0 as usize])? as u8 != 0;
            let start = m.ptr(at + PREREQUISITES)?;
            let mut requirements = Vec::new();
            for i in 0..containers::bounded(m.i32(at + COUNT)?, 4096)? {
                let name = game_string::key(m, start + i * game_string::OBJECT)?;
                if let Some(&other) = positions.get(&name) {
                    requirements.push(other)
                }
            }
            let choice = Choice::new(
                localized(m, &format!("{key}_title"))?,
                localized(m, &format!("{key}_desc"))?,
                order(ctx.player, target, &key, completed, eligible),
            )?;
            Ok(Mission {
                key: text(game_string::read(m, at + missions::KEY)?)?,
                icon: text(game_string::read(m, at + ICON)?)?,
                cell,
                completed,
                eligible,
                unlocked,
                highlight,
                requirements: requirements.into_boxed_slice(),
                choice,
            })
        })
        .collect::<GResult<Box<[_]>>>()?;
    Ok(Tree { target, countries: countries.into_boxed_slice(), nodes })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rows_continue_across_series_and_gaps() {
        let mut layout = Layout::default();
        assert_eq!(layout.place(2, -1).unwrap(), Cell { column: 1, row: 0 });
        assert_eq!(layout.place(2, 4).unwrap().row, 4);
        assert_eq!(layout.place(1, 0).unwrap().row, 0);
        assert_eq!(layout.place(2, 1).unwrap().row, 5);
        assert!(layout.place(0, 0).is_err());
        assert!(layout.place(7, i32::MAX).is_err());
    }
    #[test]
    fn only_eligible_own_missions_have_a_command() {
        let actor = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        assert_eq!(order(actor, actor, "build", false, true).unwrap(), r#"complete_mission={ members={ dummy="FRA" dummy="build" } }"#);
        assert!(order(actor, Tag(1), "build", false, true).is_none());
        assert!(order(actor, actor, "build", true, true).is_none());
        assert!(order(actor, actor, "build", false, false).is_none());
    }
}
