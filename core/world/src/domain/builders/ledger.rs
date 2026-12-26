//! Only the row vector and the inputs used by the installed pair exist
//! during enumeration. Native row addresses die before publication.
use super::*;
use eu4_harmony_core_native::{
    containers, game_heap, hooked_memory,
    objects::{campaign::functions::COUNTRY_NAME, list},
    points::GameFunction,
    replace_hook,
};
use std::{cell::RefCell, collections::BTreeMap};
static YEAR: CheckedCall<1> = CheckedCall::direct(0x11ac4fc, "e8 6f 38 f2 fe", "Calendar year for a ledger chart tick");
const NEIGHBOR: GameFunction<2> = GameFunction::at(0x1292e0);
const WAR_ENEMY_LIST: usize = 0x1b88;
const WAR_ALLY_LIST: usize = 0x1bc0;
const ROWS: usize = 0xb0;
const WORLD: usize = 0x80;
const VIEWER: usize = 0x40;
const PAGE: usize = 0x50;
const SELECTED: usize = 0x90;
const PERIOD: usize = 0x88;
const LIMIT: usize = 32768;
const NEW_CELL: GameFunction<1> = GameFunction::at(0x117a860);
pub(super) const PIE: GameFunction<5> = GameFunction::at(0x11ac520);
static TRAIT: CheckedCall<1> = CheckedCall::direct(0x119e3e2, "e8 19 85 6c ff", "Leader personality");
static TEXTURE: CheckedCall<3> = CheckedCall::direct(0x8efa6e, "e8 ad fb ff ff", "Modifier texture path");
static PROJECTS: CheckedCall<0> = CheckedCall::direct(0x118f142, "e8 b9 b8 64 ff", "Ledger project database");
static PROJECT: CheckedCall<2> = CheckedCall::direct(0x118f151, "e8 4a c2 64 ff", "Ledger project type");
static PROJECT_ICON: CheckedCall<2> = CheckedCall::direct(0x118f1d6, "e8 05 b5 fe ff", "Ledger project sprite name");
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0x118e07b, "e8 d0 57 57 00", "Ledger decimal amount");
static INTEGER: CheckedCall<2> = CheckedCall::direct(0x118ce61, "e8 3a 6b 57 00", "Ledger integer text");
static WIDE: CheckedCall<3> = CheckedCall::direct(0x118e440, "e8 5b 58 57 00", "Ledger wide amount");
static DATE: CheckedCall<3> = CheckedCall::direct(0x118e790, "e8 9b 70 55 ff", "Ledger calendar date");
static COUNT: CheckedCall<3> = CheckedCall::direct(0x118e742, "e8 19 0a 33 00", "Ledger rounded count");
static TOTAL: CheckedCall<2> = CheckedCall::direct(0x118e767, "e8 54 0a 33 00", "Ledger total");
static DROP_VECTOR: CheckedCall<1> = CheckedCall::direct(0x118d61a, "e8 a1 14 f0 fe", "Release ledger value arrays");
pub(super) fn points() -> Vec<Point> {
    vec![
        YEAR.point(),
        Point::keep(NEIGHBOR, "48 89 5c 24 08 57 48 83 ec 20 48 c1 ea 20 48 8b f9 48 0f bf da 48 3b 99 08 1b 00 00", "Country neighbor bitmap"),
        Point::keep(PIE, "40 55 56 57 41 54 41 55 41 56 41 57", "Ledger pie slices"),
        Point::keep(0x1192980, "48 8b 01 42 8b 4c 38 48 89 4d 20 42 8b 54 38 08", "Pie slice weight and color type").uses(&[0x48, 8]),
        Point::keep(0x119299e, "42 0f 10 44 38 10", "Pie slice color").uses(&[0x10]),
        Point::keep(0x1192be8, "48 83 c2 28", "Pie legend string").uses(&[0x28]),
        Point::keep(0x1192d82, "49 83 c7 50", "Pie slice stride").uses(&[0x50]),
        Point::keep(0x11976f5, "0f 10 87 20 25 00 00 41 0f 11 46 20", "Country color in a graph label").uses(&[0x20]),
        Point::keep(0x11906c9, "4c 8d be 90 00 00 00", "Selected ledger series").uses(&[SELECTED]),
        Point::keep(0x1191e78, "3b b8 88 00 00 00", "Ledger history length").uses(&[PERIOD]),
        Point::keep(0xef3f0d, "48 8b 8a 80 23 00 00 48 8b 82 88 23 00 00", "Opinion vector bounds").uses(&[Country::OPINION_CACHE, Country::OPINION_CACHE_END]),
        Point::keep(0x1198701, "48 8b 83 88 1b 00 00", "Ledger war enemies").uses(&[WAR_ENEMY_LIST]),
        Point::keep(0x1198755, "48 8b 83 c0 1b 00 00", "Ledger war allies").uses(&[WAR_ALLY_LIST]),
        Point::keep(0x1193f9a, "48 8b 81 80 00 00 00", "World for province enumeration").uses(&[WORLD]),
        Point::keep(0x1194000, "48 8b 43 40", "Ledger viewer").uses(&[VIEWER]),
        Point::keep(0x1198b7a, "48 8b 95 b8 00 00 00 48 8d 8d b0 00 00 00 48 89 5c 24 48 48 3b 95 c0 00 00 00", "Ledger row buffer").uses(&[
            ROWS,
            ROWS + 8,
            ROWS + 16,
        ]),
        Point::keep(NEW_CELL, "33 d2 48 c7 01 1b 00 00 00 48 8d 05 30 e4 ac 00", "Initialize ledger column value"),
        TRAIT.point(),
        TEXTURE.point(),
        PROJECTS.point(),
        PROJECT.point(),
        PROJECT_ICON.point(),
        Point::keep(0x118f296, "49 8d 57 30", "Ledger project title").uses(&[0x30]),
        Point::keep(0x118e95d, "4a 8b 1c f3 48 8b 9b 68 04 00 00", "Ledger province owner").uses(&[Province::OWNER]),
        Point::keep(0x117a8af, "89 51 48 c7 41 4c 01 00 00 00", "Ledger button state").uses(&[0x48, 0x4c]),
        DROP_VECTOR.point(),
        DECIMAL.point(),
        INTEGER.point(),
        WIDE.point(),
        DATE.point(),
        COUNT.point(),
        TOTAL.point(),
        Point::keep(0x118bf5b, "4c 89 6c 24 20 4c 8d 4d a0 49 8b 14 d2 49 8b ce ff d7", "Ledger row help argument"),
        Point::keep(0x117a923, "48 89 91 c0 00 00 00", "Ledger cell text").uses(&[0xc0]),
        Point::keep(0x117a8d3, "c7 41 70 f8 77 9c 02", "Ledger cell date").uses(&[0x70]),
        Point::keep(0x117a8a7, "48 89 51 38", "Ledger wide value").uses(&[0x38]),
        Point::keep(0x117a8ab, "48 89 51 40", "Ledger decimal").uses(&[0x40]),
        Point::keep(0x1198c6a, "89 47 44", "Ledger integer").uses(&[0x44]),
        Point::replace_hook(0x11985a0, "48 89 5c 24 08 48 89 74 24 10", "Collect owner boundaries during ledger enumeration", &FILTER),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nation {
    pub tag: Tag,
    pub name: GameText,
    pub groups: u16,
    pub viewer: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub kind: u32,
    pub number: i32,
    pub wide: i64,
    pub help: GameText,
    pub delayed: GameText,
    pub rgba: [u32; 4],
    pub color_type: u32,
    pub color_empty: bool,
    pub text: GameText,
    pub flags: Box<[Tag]>,
    pub image: GameText,
    pub frame: i32,
    pub enabled: bool,
    pub state: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub nation: Option<usize>,
    pub cells: Box<[Cell]>,
    pub series: Box<[i32]>,
    pub selected: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ledger {
    pub table: Table,
    pub filters: Box<[GameText]>,
    pub years: Option<[i32; 5]>,
    pub nations: Box<[Nation]>,
    pub lines: Box<[Line]>,
}
impl Ledger {
    pub(super) fn variable_bytes(&self) -> usize {
        size_of_val(&*self.filters)
            + self.filters.iter().map(GameText::byte_len).sum::<usize>()
            + size_of_val(&*self.nations)
            + self.nations.iter().map(|n| n.name.byte_len()).sum::<usize>()
            + size_of_val(&*self.lines)
            + self.lines.iter().map(|l| size_of_val(&*l.cells) + size_of_val(&*l.series) + l.cells.iter().map(Cell::bytes).sum::<usize>()).sum::<usize>()
    }
}

struct Walk {
    owner: usize,
    groups: BTreeMap<usize, Tag>,
    failed: bool,
}
thread_local! {static WALK:RefCell<Option<Walk>>=const{RefCell::new(None)};}
struct Scope;
impl Drop for Scope {
    fn drop(&mut self) {
        WALK.take();
    }
}

// The game calls this before appending zero or more rows for a country.
// Only the private receiver is admitted here. A live ledger always takes
// its own path, including in multiplayer.
replace_hook! {
    FILTER(ctx)=>{
        WALK.with_borrow_mut(|active|{
            let Some(w)=active.as_mut().filter(|w|w.owner==ctx.rcx) else{return Replace::Original};
            let m=hooked_memory();
            let group=(||->eu4_harmony_core_base::Result<_>{
                let start=m.ptr(w.owner+ROWS)?;
                let n=containers::span(start,m.ptr(w.owner+ROWS+8)?,8,LIMIT)?;
                let c=Country::from_addr(ctx.rdx).ok_or("missing ledger owner")?;
                Ok((n,c.tag(&m)?))
            })();
            match group{
                Ok((n,tag))=>{w.groups.insert(n,tag);}
                Err(_)=>w.failed=true,
            }
            ctx.rax=0;
            Replace::Return
        })
    }
}

fn memberships(m: &Memory, viewer: Country) -> GResult<BTreeMap<i16, u16>> {
    let mut members = BTreeMap::new();
    for (bit, offset, item, next) in [
        (1, Country::ALLIES, list::ITEM, list::NEXT),
        (2, Country::RIVALS, Country::RIVAL_TAG, Country::RIVAL_NEXT),
        (4, WAR_ENEMY_LIST, list::ITEM, list::NEXT),
        (8, WAR_ALLY_LIST, list::ITEM, list::NEXT),
    ] {
        for node in containers::chain(m, m.ptr(viewer.addr() + offset)?, next, LIMIT)? {
            *members.entry(Tag(m.u64(node + item)?).index()).or_default() |= bit;
        }
    }
    Ok(members)
}

impl Cell {
    fn main_help(&self, m: &Memory, provided: Vec<u8>) -> GResult<GameText> {
        // The ledger's shield hover path (0x118bc1a) names the displayed
        // country, which need not be the country used to filter the row.
        if self.kind == 23 && provided.is_empty() {
            if let Some(tag) = self.flags.first() {
                let name = COUNTRY_NAME.call(m, [&raw const tag.0 as usize, 0, 0, 0])?;
                return text(game_string::read(m, name)?);
            }
        }
        text(provided)
    }

    fn bytes(&self) -> usize {
        size_of_val(&*self.flags) + self.image.byte_len() + self.text.byte_len() + self.help.byte_len() + self.delayed.byte_len()
    }
    pub fn key(&self) -> i64 {
        if matches!(self.kind, 13..=15) {
            self.wide
        } else {
            i64::from(self.number)
        }
    }
    fn format(&self, m: &Memory, at: usize) -> GResult<GameText> {
        let precision = m.i32(at + 4)?;
        let number = self.number as u32 as usize;
        let mut bytes = match self.kind {
            9..=12 => {
                let amount = if self.kind == 11 { self.number.wrapping_mul(100) } else { self.number };
                decimal(m, amount, precision)?
            }
            13..=15 => {
                // The wide percentage path multiplies by Q15(100) before shifting.
                let amount = if self.kind == 15 { self.wide.wrapping_mul(100 << 15) >> 15 } else { self.wide };
                game_string::written(m, |out| WIDE.target().call(m, [out, &raw const amount as usize, precision.clamp(0, 7) as usize]))?.1
            }
            17 => integer(m, self.number)?,
            18 => game_string::written(m, |out| COUNT.target().call(m, [out, number, 2]))?.1,
            19 => game_string::written(m, |out| TOTAL.target().call(m, [out, number]))?.1,
            20 => game_string::written(m, |out| DATE.target().call(m, [at + 0x70, out, 0]))?.1,
            _ => return text(game_string::read(m, at + 0xc0)?),
        };
        match self.kind {
            10 | 14 => bytes.push(0xa4),
            11 | 12 | 15 => bytes.push(b'%'),
            _ => {}
        }
        text(bytes)
    }
}
pub(super) fn integer(m: &Memory, value: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| INTEGER.target().call(m, [out, value as u32 as usize]))?.1)
}

// Unlike the wide and count formatters, the fixed-point writer takes a
// character buffer in RCX. Its return address points past the digits.
pub(super) fn decimal(m: &Memory, amount: i32, precision: i32) -> GResult<Vec<u8>> {
    let mut buffer = [0u8; 32];
    let digits = precision.clamp(-1, 3) as u32 as usize;
    DECIMAL.target().call(m, [buffer.as_mut_ptr() as usize, &raw const amount as usize, digits, 0])?;
    let end = buffer.iter().position(|&b| b == 0).ok_or("unterminated ledger decimal".to_string())?;
    Ok(buffer[..end].to_vec())
}

fn decorations(m: &Memory, ctx: &World, cell: &mut Cell, at: usize) -> GResult<()> {
    match cell.kind {
        3 | 4 => {
            let list = at + if cell.kind == 3 { 0x90 } else { 0xa8 };
            let start = m.ptr(list)?;
            let len = containers::span(start, m.ptr(list + 8)?, 8, 4096)?;
            let mut flags = Vec::with_capacity(len);
            for i in 0..len {
                let raw = m.u64(start + i * 8)?;
                let tag = if cell.kind == 3 {
                    let Some(p) = Province::from_addr(raw as usize) else { continue };
                    p.owner(m)?
                } else {
                    Tag(raw)
                };
                if tag.valid() {
                    flags.push(tag);
                }
            }
            cell.flags = flags.into_boxed_slice();
        }
        23 if cell.number > 0 => {
            if let Some(c) = ctx.countries.get(m, cell.number as usize)? {
                cell.flags = Box::new([c.tag(m)?]);
            }
        }
        24 => {
            cell.state = m.i32(at + 0x48)?;
            cell.frame = m.i32(at + 0x4c)?;
            cell.enabled = m.u8(at + 0x88)? != 0;
        }
        26 => {
            let db = PROJECTS.target().call(m, [])?;
            let project = PROJECT.target().call(m, [db, at + 0xc0])?;
            if project != 0 {
                cell.text = text(game_string::read(m, project + 0x30)?)?;
                cell.image = text(game_string::written(m, |out| PROJECT_ICON.target().call(m, [project, out]))?.1)?;
            }
        }
        _ => {}
    }
    Ok(())
}
fn release_cell(m: &Memory, at: usize) -> GResult<()> {
    let string = game_string::destroy_checked(m, at + 0xc0);
    for offset in [0xa8, 0x90, 0x50] {
        DROP_VECTOR.target().call(m, [at + offset])?;
    }
    string?;
    Ok(())
}
fn value(m: &Memory, ctx: &World, source: &super::catalog::Source, scratch: usize, item: usize, column: usize) -> GResult<Cell> {
    let graph = source.table.graph();
    let provider = source.value;
    let mut buffer = [0usize; 28];
    let at = buffer.as_mut_ptr() as usize;
    NEW_CELL.call(m, [at])?;
    // The fifth argument is the map manager's pair of already initialized
    // strings. Capture it before row addresses leave the simulation.
    let mut help = [game_string::empty(), game_string::empty(), [0; 4]];
    let info = help.as_mut_ptr() as usize;
    let result = (|| -> GResult<Cell> {
        // The leader trait provider normally creates a GUI image on its
        // value path. Resolve only its modifier path here.
        let personality = source.table == Table::Leaders && column == 8;
        if !personality {
            provider.call(m, [scratch, item, column, at, 0])?;
        }
        let kind = m.u32(at)?;
        let number = match kind {
            9..=12 => m.i32(at + 0x40)?,
            20 => m.i32(at + 0x70)?,
            _ => m.i32(at + 0x44)?,
        };
        let wide = m.u64(at + 0x38)? as i64;
        let rgba = if column == i32::MAX as usize { [m.u32(at + 0x20)?, m.u32(at + 0x24)?, m.u32(at + 0x28)?, m.u32(at + 0x2c)?] } else { [0; 4] };
        let mut cell = Cell { kind, number, wide, rgba, ..Cell::default() };
        if graph {
            cell.color_type = m.u32(at + 0x18)?;
            cell.color_empty = m.u8(at + 0x30)? != 0;
            cell.text = text(game_string::read(m, at + 0xc0)?)?;
        } else {
            cell.text = cell.format(m, at)?;
            if personality {
                let modifier = TRAIT.target().call(m, [item])?;
                if modifier != 0 {
                    let start = m.ptr(modifier + 0xe0)?;
                    if containers::span(start, m.ptr(modifier + 0xe8)?, game_string::OBJECT, 256)? > 0 {
                        cell.image = text(game_string::written(m, |out| TEXTURE.target().call(m, [modifier, out, 0]))?.1)?;
                    }
                    cell.kind = 25;
                }
            } else {
                decorations(m, ctx, &mut cell, at)?;
            }
            let mut hover = [0usize; 28];
            let temp = hover.as_mut_ptr() as usize;
            NEW_CELL.call(m, [temp])?;
            let result = provider.call(m, [scratch, item, column, temp, info]);
            release_cell(m, temp)?;
            result?;
            cell.help = cell.main_help(m, game_string::read(m, info)?)?;
            cell.delayed = text(game_string::read(m, info + game_string::OBJECT)?)?;
        }
        Ok(cell)
    })();
    let main = game_string::destroy_checked(m, info);
    let delayed = game_string::destroy_checked(m, info + game_string::OBJECT);
    release_cell(m, at)?;
    main?;
    delayed?;
    result
}

fn pie(m: &Memory, column: usize) -> GResult<Line> {
    let mut slices = [0usize; 3];
    let mut buffer = [0usize; 28];
    let out = buffer.as_mut_ptr() as usize;
    NEW_CELL.call(m, [out])?;
    let result = PIE.call(m, [0, slices.as_mut_ptr() as usize, column, out, 0]);
    let count = containers::span(slices[0], slices[1], 0x50, 32768)?;
    let result = (|| -> GResult<_> {
        result?;
        if count > 4096 {
            return Err("too many pie slices".to_string().into());
        }
        let mut cells = Vec::with_capacity(count);
        for i in 0..count {
            let item = slices[0] + i * 0x50;
            cells.push(Cell {
                kind: m.u32(item + 8)?,
                number: m.i32(item + 0x48)?,
                rgba: [m.u32(item + 0x10)?, m.u32(item + 0x14)?, m.u32(item + 0x18)?, m.u32(item + 0x1c)?],
                color_type: m.u32(item + 8)?,
                color_empty: m.u8(item + 0x20)? != 0,
                text: text(game_string::read(m, item + 0x28)?)?,
                ..Cell::default()
            });
        }
        Ok(Line { nation: None, cells: cells.into_boxed_slice(), series: Box::new([]), selected: true })
    })();
    for i in 0..count {
        game_string::destroy_checked(m, slices[0] + i * 0x50 + 0x28)?;
    }
    game_heap::free_vector(m, slices)?;
    game_string::destroy_checked(m, out + 0xc0)?;
    for offset in [0xa8, 0x90, 0x50] {
        DROP_VECTOR.target().call(m, [out + offset])?;
    }
    result
}
pub(super) fn capture(m: &Memory, ctx: &World, table: Table, columns: u16) -> GResult<Ledger> {
    if table == Table::Pie {
        if columns != 4 {
            return Err("unexpected pie chart count".to_string().into());
        }
        return Ok(Ledger { table, filters: Box::new([]), years: None, nations: Box::new([]), lines: (0..4).map(|i| pie(m, i)).collect::<GResult<_>>()? });
    }
    if columns == 0 || columns > 512 || (!table.graph() && columns > 96) || FILTER.original_addr() == 0 || WALK.with_borrow(Option::is_some) {
        return Err("invalid ledger enumeration".to_string().into());
    }
    let viewer = ctx.player.seen_as();
    let source = table.source();
    let mut scratch = [0usize; 32];
    let mut page = [0usize; 22];
    scratch[WORLD / 8] = ctx.world.addr();
    scratch[VIEWER / 8] = viewer.0 as usize;
    scratch[PAGE / 8] = page.as_mut_ptr() as usize;
    page[PERIOD / 8] = columns as usize;
    let at = scratch.as_mut_ptr() as usize;
    let result = (|| -> GResult<Ledger> {
        let walk = {
            let _scope = Scope;
            WALK.set(Some(Walk { owner: at, groups: BTreeMap::new(), failed: false }));
            source.rows.call(m, [at])?;
            WALK.take().ok_or_else(|| "interrupted ledger walk".to_string())?
        };
        let count = containers::span(scratch[ROWS / 8], scratch[ROWS / 8 + 1], 8, LIMIT)?;
        if walk.failed || count * usize::from(columns) > 512 * 1024 {
            return Err("ledger page exceeds capacity".to_string().into());
        }
        let player = viewer.valid().then(|| crate::country(m, ctx, viewer)).transpose()?;
        let members = player.map(|c| memberships(m, c)).transpose()?.unwrap_or_default();
        let mut nations = Vec::new();
        let mut indices = BTreeMap::new();
        let mut lines = Vec::with_capacity(count);
        let mut bytes = 0;
        for i in 0..count {
            let item = m.ptr(scratch[ROWS / 8] + i * 8)?;
            let owner = match table {
                t if t.graph() => Country::from_addr(item).map(|c| c.tag(m)).transpose()?,
                Table::GlobalProvinces | Table::TradeCenters => Province::from_addr(item).map(|p| p.owner(m)).transpose()?,
                Table::Advisors => Some(walk.groups.range(..=i).next_back().map_or(viewer, |(_, tag)| *tag)),
                _ => walk.groups.range(..=i).next_back().map(|(_, tag)| *tag),
            };
            let nation = if let Some(tag) = owner.filter(|t| t.valid()) {
                let index = match indices.entry(tag.0) {
                    std::collections::btree_map::Entry::Occupied(e) => *e.get(),
                    std::collections::btree_map::Entry::Vacant(e) => {
                        let c = crate::country(m, ctx, tag)?;
                        let at = COUNTRY_NAME.call(m, [c.addr() + Country::TAG, 0, 0, 0])?;
                        let raw = game_string::read(m, at)?;
                        if raw.len() > 4096 || raw.contains(&0) {
                            return Err("invalid ledger country name".to_string().into());
                        }
                        let opinion = if viewer.valid() { crate::domain::opinion(m, c, viewer)? } else { 0 };
                        let mut groups = members.get(&tag.index()).copied().unwrap_or_default() | if opinion < 0 { 32 } else { 16 };
                        if let Some(player) = player {
                            if NEIGHBOR.call(m, [player.addr(), tag.0 as usize])? as u8 != 0 {
                                groups |= 64;
                            }
                            for node in containers::chain(m, c.rivals(m)?, Country::RIVAL_NEXT, LIMIT)? {
                                if Tag(m.u64(node + Country::RIVAL_TAG)?) == viewer {
                                    groups |= 128;
                                    break;
                                }
                            }
                            if diplomacy::known(m, c, viewer)? {
                                groups |= 256;
                            }
                        }
                        let index = nations.len();
                        nations.push(Nation { tag, name: text(raw)?, groups, viewer: tag == viewer });
                        e.insert(index);
                        index
                    }
                };
                Some(index)
            } else {
                None
            };
            let mut cells = Vec::new();
            let mut series = Vec::new();
            let selected = if table.graph() {
                cells.push(value(m, ctx, source, at, item, i32::MAX as usize)?);
                for column in 0..columns {
                    series.push(value(m, ctx, source, at, item, column as usize)?.number)
                }
                page[SELECTED / 8] != 0 && m.u8(page[SELECTED / 8] + i)? != 0
            } else {
                for column in 0..columns {
                    let cell = value(m, ctx, source, at, item, column as usize)?;
                    bytes += size_of::<Cell>() + cell.bytes();
                    if bytes > 12 * 1024 * 1024 {
                        return Err("ledger values exceed capacity".to_string().into());
                    }
                    cells.push(cell)
                }
                false
            };
            lines.push(Line { nation, cells: cells.into_boxed_slice(), series: series.into_boxed_slice(), selected });
        }
        let years = if table.graph() {
            let mut labels = [0; 5];
            for (i, label) in labels.iter_mut().enumerate() {
                let years_ago = i32::from(columns) - (i as i32 + 1) * i32::from(columns) / 5;
                let date = ctx.date - years_ago * crate::domain::mechanics::ages::YEAR;
                *label = YEAR.target().call(m, [std::ptr::from_ref(&date) as usize])? as i32;
            }
            Some(labels)
        } else {
            None
        };
        // The graph shortcuts use the higher membership bits independently.
        let keys = [c"FILTER_ALLIES", c"FILTER_RIVALS", c"FILTER_WAR_ENEMIES", c"FILTER_WAR_ALLIES", c"FILTER_POS_OPINION", c"FILTER_NEG_OPINION"];
        let filters = keys.iter().map(|key| text(game_string::localized(m, key.as_ptr() as usize)?)).collect::<GResult<_>>()?;
        Ok(Ledger { table, filters, years, nations: nations.into_boxed_slice(), lines: lines.into_boxed_slice() })
    })();
    let release = |data: &[usize], offset: usize| game_heap::free_vector(m, [data[offset / 8], data[offset / 8 + 1], data[offset / 8 + 2]]);
    let rows = release(&scratch, ROWS);
    release(&page, SELECTED)?;
    rows?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_unlabeled_country_shield_falls_back_to_its_localized_name() {
        use eu4_harmony_core_native::test_image::Image;
        const MING: Tag = Tag(0x0100_0001_0047_4e4d);
        extern "C" fn name(tag: *const u64, a: usize, b: usize, c: usize) -> usize {
            static NAME: [usize; 4] = [u32::from_le_bytes(*b"Ming") as usize, 0, 4, 15];
            if (unsafe { *tag }, a, b, c) == (MING.0, 0, 0, 0) {
                NAME.as_ptr() as usize
            } else {
                0
            }
        }
        let image = Image::new();
        image.function(COUNTRY_NAME.rva(), name as *const ());
        let mut cell = Cell { kind: 23, flags: Box::new([MING]), ..Cell::default() };
        let m = image.memory();
        let help = |cell: &Cell, provided: &[u8]| cell.main_help(m, provided.to_vec()).unwrap();
        assert_eq!(help(&cell, b"").as_bytes(), b"Ming");
        assert_eq!(help(&cell, b"Custom").as_bytes(), b"Custom");
        cell.kind = 4;
        assert!(help(&cell, b"").is_empty());
        assert!(help(&Cell { kind: 23, ..Cell::default() }, b"").is_empty());
    }

    #[test]
    fn fixed_point_cells_read_a_character_buffer_and_preserve_the_native_precision() {
        use eu4_harmony_core_native::test_image::{Image, Object};

        extern "C" fn write(out: *mut u8, value: *const i32, digits: i32, trim: u8) -> usize {
            let bytes = match (unsafe { *value }, digits, trim) {
                (0, 0, 0) => b"0\0".as_slice(),
                (5000, 0, 0) => b"5\0",
                (2650, 2, 0) => b"2.65\0",
                (52050, 2, 0) => b"52.05\0",
                (2000, 1, 0) => b"2.0\0",
                (25000, -1, 0) => b"25\0",
                _ => b"unexpected\0",
            };
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len()) };
            out as usize + bytes.len()
        }
        let image = Image::new();
        image.function(DECIMAL.target().rva(), write as *const ());
        for (kind, number, digits, expected) in [
            (9, 0, 0, b"0".as_slice()),
            (9, 5000, 0, b"5"),
            (10, 2650, 2, b"2.65\xa4"),
            (10, 52050, 2, b"52.05\xa4"),
            (11, 0, 0, b"0%"),
            (11, 250, -1, b"25%"),
            (12, 5000, 0, b"5%"),
            (9, 2000, 1, b"2.0"),
        ] {
            let data = Object::new(8).i32(4, digits);
            let cell = Cell { kind, number, ..Cell::default() };
            assert_eq!(cell.format(image.memory(), data.at()).unwrap().as_bytes(), expected);
        }
    }
}
