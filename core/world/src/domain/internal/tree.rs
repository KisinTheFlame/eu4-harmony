use super::*;
use crate::{conditions::Scope, domain::CheckedCall, economy::COMPLETE_PARAGRAPH_BREAK};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::functions::COUNTRY_NAME, RouteOptions},
    points::GameFunction,
};
use std::{
    collections::BTreeMap,
    ffi::CStr,
    hash::{DefaultHasher, Hash, Hasher},
};

const HIGHLIGHT: usize = 0x180;
static ADJECTIVE: CheckedCall<1> = CheckedCall::direct(0xfc4571, "e8 8a 50 2c ff", "Country adjective for the mission tree title");
const UNLOCKED: GameFunction<2> = GameFunction::at(0x8d4e50);
const TITLE_KEY: GameFunction<2> = GameFunction::at(0x487ab0);
const EXPAND: GameFunction<4> = GameFunction::at(0x6f7c90);
const MISSION_DATABASE: GameFunction<0> = GameFunction::at(0x8d5810);
const FIND_MISSION: GameFunction<2> = GameFunction::at(0x70f9b0);
const FULFILLED: GameFunction<2> = GameFunction::at(0x8d4da0);
const REQUIREMENT_MARK: GameFunction<2> = GameFunction::at(0x14bf5f0);
const UNMET_MARK: GameFunction<1> = GameFunction::at(0x14bf530);
static FAILING: CheckedCall<6> = CheckedCall::direct(0xfc09a0, "e8 bb 78 bd ff", "Format unmet mission conditions");
const REWARDS: usize = 0xe8;
const SHOW_COUNTRY: usize = 0x138;
const SLOT: usize = 0x138;
const POSITION: usize = 0x178;
const ICON: usize = 0x30;
const PREREQUISITES: usize = 0x128;
const COUNT: usize = 0x134;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xfc470b, "41 3b 82 fc 99 00 00", "Compare the number of mission columns")
            .uses(&[missions::MISSIONS + missions::COLUMNS + containers::ARRAY_COUNT]),
        Point::keep(0xfc4721, "4d 8b 92 f0 99 00 00", "Compare the selected country's mission columns")
            .uses(&[missions::MISSIONS + missions::COLUMNS + containers::ARRAY_DATA]),
        ADJECTIVE.point(),
        Point::keep(0xfc2561, "49 81 c0 80 01 00 00", "Mission province highlight trigger").uses(&[HIGHLIGHT]),
        Point::keep(0xfc1d46, "83 ba 94 01 00 00 00", "Mission province highlighting").uses(&[HIGHLIGHT + containers::ARRAY_COUNT]),
        Point::keep(UNLOCKED, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48", "Check the prerequisite missions"),
        Point::keep(TITLE_KEY, "48 89 54 24 10 53 48 83 ec 30 48 8b da", "Build a mission title key"),
        Point::keep(0x487ac3, "48 8d 51 10 48 83 7a 18 10", "Read the mission key").uses(&[missions::KEY]),
        Point::keep(EXPAND, "48 8b c4 4c 89 48 20 4c 89 40 18 48 89 50 10", "Expand localisation in the mission country scope"),
        Point::keep(MISSION_DATABASE, "48 89 5c 24 18 48 89 74 24 20 57 48 83 ec 20", "Mission database"),
        Point::keep(FIND_MISSION, "48 89 5c 24 08 57 48 83 ec 30 48 83 7a 18 10", "Find the prerequisite mission by key"),
        Point::keep(FULFILLED, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 40", "Evaluate the mission trigger"),
        Point::keep(REQUIREMENT_MARK, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 70", "Mark a mission prerequisite"),
        Point::keep(UNMET_MARK, "48 89 4c 24 08 53 48 83 ec 30 48 8b d9", "Mark an unmet mission prerequisite"),
        Point::keep(0xfc0987, "48 83 c1 70 c6 44 24 28 02", "Mission trigger and failing conditions mode").uses(&[missions::TRIGGER]),
        FAILING.point(),
        Point::keep(0xfc02cc, "48 81 c1 e8 00 00 00", "Mission reward effects").uses(&[REWARDS]),
        Point::keep(0xfc0186, "0f b6 96 38 01 00 00", "Show the country shield on a mission").uses(&[SHOW_COUNTRY]),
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
    pub targets: Box<[crate::domain::ProvinceId]>,
    pub requirements: Box<[Cell]>,
    pub title: GameText,
    pub overview: Choice,
    pub conditions: Tip,
    pub rewards: Tip,
    pub country: Option<Tip>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionCountry {
    pub tag: Tag,
    pub tip: Tip,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub target: Tag,
    pub title: GameText,
    pub signature: MissionSignature,
    pub countries: Box<[MissionCountry]>,
    pub nodes: Box<[Mission]>,
    pub empty_cells: Box<[Cell]>,
}
/// Definition identity is local to this world. No native address leaves capture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MissionSignature(pub u64);

impl Tree {
    pub(super) fn bytes(&self) -> usize {
        self.title.byte_len()
            + std::mem::size_of_val(&*self.countries)
            + self.countries.iter().map(|entry| entry.tip.bytes()).sum::<usize>()
            + std::mem::size_of_val(&*self.nodes)
            + std::mem::size_of_val(&*self.empty_cells)
            + self
                .nodes
                .iter()
                .map(|n| {
                    n.key.byte_len()
                        + n.icon.byte_len()
                        + n.title.byte_len()
                        + n.overview.bytes()
                        + n.conditions.bytes()
                        + n.rewards.bytes()
                        + n.country.as_ref().map_or(0, Tip::bytes)
                        + std::mem::size_of_val(&*n.requirements)
                        + std::mem::size_of_val(&*n.targets)
                })
                .sum::<usize>()
    }
}

// A later series can continue a previous one in the same slot. Explicit
// positions insert empty rows and never move the cursor upward.
#[derive(Default)]
struct Layout {
    next: BTreeMap<i32, i32>,
    gaps: Vec<Cell>,
}
impl Layout {
    fn place(&mut self, slot: i32, position: i32) -> GResult<Cell> {
        if !(1..=4096).contains(&slot) {
            return Err("invalid mission slot".to_owned().into());
        }
        let next = self.next.entry(slot).or_default();
        let row = position.max(*next);
        if row >= 4096 {
            return Err("mission column too long".to_owned().into());
        }
        if self.gaps.len() + (row - *next) as usize > 4096 {
            return Err("too many empty mission cells".to_owned().into());
        }
        self.gaps.extend((*next..row).map(|row| Cell { column: slot - 1, row }));
        *next = row + 1;
        Ok(Cell { column: slot - 1, row })
    }
}

fn order(viewer: Tag, target: Tag, key: &str, done: bool, eligible: bool) -> Option<String> {
    (target == viewer && !done && eligible).then(|| missions::written(viewer, key))
}

fn window_title(m: &Memory, target: Tag) -> GResult<GameText> {
    let adjective = game_string::read(m, ADJECTIVE.target().call(m, [&raw const target.0 as usize])?)?;
    crate::economy::localized(m, c"ADJECTIVE_MISSION_TITLE", [(c"ADJ", crate::economy::Value::Text(&adjective))])
}

fn country_line(m: &Memory, key: &CStr, tag: Tag) -> GResult<GameText> {
    let name = COUNTRY_NAME.call(m, [&raw const tag.0 as usize, 0, 0, 0])?;
    text(game_string::localized_with(m, key.as_ptr() as usize, &[(c"COUNTRY", &game_string::read(m, name)?)])?)
}

fn country_entry(m: &Memory, player: Tag, target: Tag, tag: Tag) -> GResult<MissionCountry> {
    let main = country_line(m, c"VIEW_MISSION_TREE", tag)?;
    let delayed = country_line(
        m,
        if tag == target {
            c"VIEW_MISSION_TREE_CURRENT"
        } else if tag == player {
            c"VIEW_MISSION_TREE_OURS"
        } else {
            c"VIEW_MISSION_TREE_SUBJECT"
        },
        tag,
    )?;
    Ok(MissionCountry { tag, tip: Tip { main, delayed } })
}

pub(super) fn expanded(m: &Memory, scope: usize, key: usize) -> eu4_harmony_core_base::Result<Vec<u8>> {
    Ok(game_string::written(m, |out| EXPAND.call(m, [scope, out, key, RouteOptions::NO_TAG as usize]))?.1)
}

fn title(m: &Memory, scope: usize, at: usize) -> GResult<Vec<u8>> {
    Ok(game_string::with_output(m, |key| {
        TITLE_KEY.call(m, [at, key])?;
        expanded(m, scope, key)
    })?)
}

fn overview_heading(title: &[u8], description: &[u8], status: &[u8]) -> Vec<u8> {
    [b"\xa7Y".as_slice(), title, b"\xa7!\n", description, b"\n\n", status].concat()
}

fn rewards(m: &Memory, target: Tag, at: usize, completed: bool) -> GResult<Tip> {
    let mut scope = Scope::new(m, target, 0)?;
    let mut lines = if completed {
        game_string::written(m, |out| {
            game_string::localize_into(m, out, c"MISSION_COMPLETED_TITLE".as_ptr() as usize, 0, 0)?;
            COMPLETE_PARAGRAPH_BREAK.call(m, [out])
        })?
        .1
    } else {
        Vec::new()
    };
    let effects = effect_lines(m, at + REWARDS, scope.address())?;
    lines.extend_from_slice(trim(m, effects.as_bytes())?.as_bytes());
    Ok(Tip::from(text(lines)?))
}

// A prerequisite can belong to a series outside the displayed grid. Resolve
// its text and verdict against the database, independently of the arrows.
struct Prerequisites {
    cells: Vec<Cell>,
    conditions: Vec<u8>,
    unmet: Vec<u8>,
}
fn prerequisites(m: &Memory, scope: usize, country: crate::Country, at: usize, positions: &BTreeMap<String, Cell>, locked: bool) -> GResult<Prerequisites> {
    let mut result = Prerequisites { cells: Vec::new(), conditions: Vec::new(), unmet: Vec::new() };
    let start = m.ptr(at + PREREQUISITES)?;
    for i in 0..containers::bounded(m.i32(at + COUNT)?, 4096)? {
        let key = start + i * game_string::OBJECT;
        if let Some(&cell) = positions.get(&game_string::key(m, key)?) {
            result.cells.push(cell);
        }
        let prerequisite = FIND_MISSION.call(m, [MISSION_DATABASE.call(m, [])?, key])?;
        if prerequisite == 0 {
            continue;
        }
        let name = title(m, scope, prerequisite)?;
        let prefix = game_string::localized_with(m, c"COMPLETE_MISSION_PREFIX".as_ptr() as usize, &[(c"MISSION", &name)])?;
        let done = missions::completed(m, country, prerequisite)?;
        let mark = game_string::written(m, |out| REQUIREMENT_MARK.call(m, [out, usize::from(done)]))?.1;
        result.conditions.extend(mark);
        result.conditions.extend_from_slice(&prefix);
        result.conditions.push(b'\n');
        if locked && !done {
            result.unmet.push(b'\n');
            result.unmet.extend(game_string::written(m, |out| UNMET_MARK.call(m, [out]))?.1);
            result.unmet.extend(prefix);
        }
        if result.conditions.len() > crate::economy::MAX_GAME_TEXT_BYTES || result.unmet.len() > crate::economy::MAX_GAME_TEXT_BYTES {
            return Err("mission prerequisites exceed text capacity".to_owned().into());
        }
    }
    Ok(result)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, target: Tag) -> GResult<Tree> {
    let mut countries = ctx.country.subjects().read(m, containers::MOST)?;
    countries.insert(0, ctx.player);
    let target = if countries.contains(&target) { target } else { ctx.player };
    let country = crate::country(m, ctx, target)?;
    let heading = window_title(m, target)?;
    let countries = countries.into_iter().map(|tag| country_entry(m, ctx.player, target, tag)).collect::<GResult<Box<[_]>>>()?;
    let country_tip = Tip::from(country_line(m, if ctx.player == target { c"COUNTRY_MISSION" } else { c"COUNTRY_MISSION_OTHER" }, target)?);
    let columns = country.addr() + missions::MISSIONS + missions::COLUMNS;
    let count = containers::bounded(m.i32(columns + containers::ARRAY_COUNT)?, containers::MOST)?;
    let data = m.ptr(columns + containers::ARRAY_DATA)?;
    // Compare the ordered lists as at 0xfc4690, including empty columns
    // and series boundaries even when the resulting grid looks identical.
    let mut signature = DefaultHasher::new();
    count.hash(&mut signature);
    let mut layout = Layout::default();
    let mut nodes = Vec::new();
    let mut positions = BTreeMap::new();
    for i in 0..count {
        let column = containers::array(m, data + i * missions::COLUMN, containers::MOST)?;
        column.hash(&mut signature);
        for series in column {
            if series == 0 {
                continue;
            }
            let slot = m.i32(series + SLOT)?;
            let definitions = containers::array(m, series + missions::SERIES_MISSIONS, containers::MOST)?;
            slot.hash(&mut signature);
            definitions.hash(&mut signature);
            for mission in definitions {
                if nodes.len() >= 4096 {
                    return Err("too many missions".to_string().into());
                }
                let cell = layout.place(slot, m.i32(mission + POSITION)?)?;
                let key = game_string::key(m, mission + missions::KEY)?;
                key.hash(&mut signature);
                positions.insert(key.clone(), cell);
                nodes.push((mission, cell, key));
            }
        }
    }
    let mut highlights = highlights::Highlights::default();
    let nodes = nodes
        .into_iter()
        .map(|(at, cell, key)| -> GResult<Mission> {
            let completed = missions::completed(m, country, at)?;
            let unlocked = UNLOCKED.call(m, [at, target.0 as usize])? as u8 != 0;
            let highlight = !completed && m.i32(at + HIGHLIGHT + containers::ARRAY_COUNT)? != 0;
            let targets = if highlight { highlights.capture(m, ctx, target, at + HIGHLIGHT)? } else { Box::default() };
            let eligible = unlocked && !completed && missions::CAN_COMPLETE.call(m, [at, target.0 as usize])? as u8 != 0;
            // Each native hover gets a fresh country scope. Script evaluation
            // in one branch must not advance another branch's scope.
            let mut conditions_scope = Scope::new(m, target, 0)?;
            let Prerequisites { cells, mut conditions, unmet } = prerequisites(m, conditions_scope.address(), country, at, &positions, !unlocked)?;
            let trigger = at + missions::TRIGGER;
            conditions.extend_from_slice(trim(m, &conditions_scope.formatted_lines(trigger)?)?.as_bytes());
            let conditions = highlights::conditions(m, trim(m, &conditions)?, &targets)?;
            let mut scope = Scope::new(m, target, 0)?;
            let title = title(m, scope.address(), at)?;
            let mission_key = game_string::read(m, at + missions::KEY)?;
            let desc_key = [mission_key.as_slice(), b"_desc"].concat();
            let description = game_string::with_string(m, &desc_key, |key| expanded(m, scope.address(), key))?;
            let status = localized(
                m,
                if completed {
                    "MISSION_ALREADY_COMPLETED"
                } else if eligible {
                    "COMPLETE_MISSION"
                } else {
                    "CANNOT_COMPLETE_MISSION"
                },
            )?;
            let mut overview = overview_heading(&title, &description, status.as_bytes());
            if !completed && !eligible {
                overview.extend(unmet);
                if FULFILLED.call(m, [at, scope.address()])? as u8 == 0 {
                    let failed = game_string::written(m, |out| FAILING.target().call(m, [trigger, out, scope.address(), 0, 0, 2]))?.1;
                    overview.push(b'\n');
                    overview.extend_from_slice(trim(m, &failed)?.as_bytes());
                }
            }
            Ok(Mission {
                key: text(mission_key)?,
                icon: text(game_string::read(m, at + ICON)?)?,
                cell,
                completed,
                eligible,
                unlocked,
                highlight,
                targets,
                requirements: cells.into_boxed_slice(),
                title: trim(m, &title)?,
                overview: Choice::new(text(overview)?, GameText::empty(), order(ctx.player, target, &key, completed, eligible))?,
                conditions,
                rewards: rewards(m, target, at, completed)?,
                country: (m.u8(at + SHOW_COUNTRY)? != 0).then(|| country_tip.clone()),
            })
        })
        .collect::<GResult<Box<[_]>>>()?;
    Ok(Tree { target, title: heading, signature: MissionSignature(signature.finish()), countries, nodes, empty_cells: layout.gaps.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_title_uses_the_displayed_countrys_adjective() {
        use eu4_harmony_core_native::test_image::Image;
        static ADJ: [u64; 4] = [u64::from_le_bytes(*b"ar\xe9a\0\0\0\0"), 0, 4, 15];
        extern "C" fn adjective(tag: *const u64) -> usize {
            if unsafe { *tag } == 42 {
                ADJ.as_ptr() as usize
            } else {
                0
            }
        }
        extern "C" fn localize(out: usize, key: *const std::ffi::c_char, args: usize, count: usize) -> usize {
            if count == 1
                && unsafe { CStr::from_ptr(key) } == c"ADJECTIVE_MISSION_TITLE"
                && unsafe { CStr::from_ptr(*(args as *const *const std::ffi::c_char)) } == c"ADJ"
            {
                let value = unsafe { game_string::text((args + game_string::VALUE_TEXT) as *const u8) };
                unsafe { game_string::set_inline(out as *mut u8, value) };
            }
            out
        }
        extern "C" fn unused(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image
            .function(ADJECTIVE.target().rva(), adjective as *const ())
            .function(game_string::VALUE_NEW.rva(), unused as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::DESTROY_AT.rva(), unused as *const ());
        assert_eq!(window_title(image.memory(), Tag(42)).unwrap().as_bytes(), b"ar\xe9a");
    }

    #[test]
    fn title_expansion_receives_the_key_and_scope_and_releases_both_strings() {
        use eu4_harmony_core_native::test_image::Image;
        use std::sync::atomic::{AtomicUsize, Ordering};

        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn key(mission: usize, out: usize) -> usize {
            if mission == 42 {
                unsafe { game_string::set_inline(out as *mut u8, b"act_title") };
            }
            out
        }
        extern "C" fn expand(scope: usize, out: usize, input: usize, tag: usize) -> usize {
            if scope == 7 && tag == RouteOptions::NO_TAG as usize && unsafe { game_string::text(input as *const u8) } == b"act_title" {
                unsafe { game_string::set_inline(out as *mut u8, b"\xa7YAct\xa7!") };
            }
            out
        }
        extern "C" fn destroy(_: usize) -> usize {
            RELEASED.fetch_add(1, Ordering::Relaxed)
        }
        let image = Image::new();
        image
            .function(TITLE_KEY.rva(), key as *const ())
            .function(EXPAND.rva(), expand as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        assert_eq!(title(image.memory(), 7, 42).unwrap(), b"\xa7YAct\xa7!");
        assert_eq!(RELEASED.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn overview_keeps_game_text_bytes_and_native_line_breaks() {
        assert_eq!(overview_heading(b"\xa7GA\xa7!", b"\xa3yes B", b"C"), b"\xa7Y\xa7GA\xa7!\xa7!\n\xa3yes B\n\nC");
    }
    #[test]
    fn rows_continue_across_series_and_gaps() {
        let mut layout = Layout::default();
        assert_eq!(layout.place(2, -1).unwrap(), Cell { column: 1, row: 0 });
        assert_eq!(layout.place(2, 4).unwrap().row, 4);
        assert_eq!(layout.place(1, 0).unwrap().row, 0);
        assert_eq!(layout.place(2, 1).unwrap().row, 5);
        assert_eq!(layout.gaps, [1, 2, 3].map(|row| Cell { column: 1, row }));
        assert!(layout.place(0, 0).is_err());
        assert!(layout.place(7, i32::MAX).is_err());
        assert!(layout.place(3, 4095).is_err());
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
