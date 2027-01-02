use super::*;
use crate::domain::{
    dialogs::{hover::FORMAT_DATE, names::INTERREGNUM},
    foreign::SHORT_NAME,
    internal::{policies::MODIFIER_LINES, tooltip::TRIM},
};
use eu4_harmony_core_native::{
    containers, game_heap, game_string,
    objects::campaign::functions::DATE_YEAR_FN,
    points::{GameFunction, Point},
};
use std::collections::BTreeMap;

const TRIGGERED_DB: GameFunction<0> = GameFunction::at(0xd2fc40);
const TRIGGERED_VISIBLE: GameFunction<2> = GameFunction::at(0xd2f450);
const BUILD_CHRONICLES: GameFunction<1> = GameFunction::at(0x291900);
const PREPARE_CHRONICLE: GameFunction<1> = GameFunction::at(0x1043770);
const EMPTY_CHRONICLE: GameFunction<2> = GameFunction::at(0x296690);
const FREE_CHRONICLES: GameFunction<1> = GameFunction::at(0x1045610);
const COUNTRY_MONARCHS: GameFunction<2> = GameFunction::at(0x3129f0);
const FREE_MONARCHS: GameFunction<1> = GameFunction::at(0x8eac0);
const MONARCH_DATE: GameFunction<4> = GameFunction::at(0x312ae0);
pub(in crate::domain) const RULER_TITLE: GameFunction<3> = GameFunction::at(0x315ad0);
const FORMAT_CHRONICLE: GameFunction<7> = GameFunction::at(0x1042510);

const TRIGGERED_ENTRIES: usize = 0x10;
const TRIGGERED_NAME: usize = 0x18;
const TRIGGERED_EFFECT: usize = 0x58;
const TRIGGERED_TRIGGER: usize = 0x1f0;
const TRIGGERED_CONDITIONS: usize = 0x1f8;
const TRIGGERED_PROGRESS: usize = 0x60;
const ACTIVE_MODIFIERS: usize = 0x220;

const CHRONICLE_NODE_SIZE: usize = 0x1f8;
const NODE_PARENT: usize = 0x08;
const NODE_RIGHT: usize = 0x10;
const NODE_SENTINEL: usize = 0x19;
const NODE_KEY: usize = 0x20;
const NODE_CHRONICLE: usize = 0x28;
const CHRONICLE_REGNAL: usize = 400;
const CHRONICLE_TITLE: usize = 0x1b0;

const MONARCH_HISTORY: usize = 0x11a8;
const COUNTRY_GOVERNMENT_RANK_TITLE: usize = 0x1280;
const MONARCH_ID: usize = 0x14;
const MONARCH_NAME: usize = 0x28;
const MONARCH_FEMALE: usize = 0x74;
const MONARCH_CONSORT: usize = 0x78;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(TRIGGERED_DB, "48 89 5c 24 10 57 48 83 ec 20 48 8b 05 17 c2 6f", "Triggered modifier database"),
        Point::keep(TRIGGERED_VISIBLE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Triggered modifier visibility"),
        Point::keep(BUILD_CHRONICLES, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41", "Collect monarch chronicles"),
        Point::keep(PREPARE_CHRONICLE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Prepare a monarch chronicle"),
        Point::keep(EMPTY_CHRONICLE, "40 53 48 83 ec 20 48 8b 02 48 8b d9 41 b8 c8 01", "Construct an empty monarch chronicle"),
        Point::keep(FREE_CHRONICLES, "40 53 48 83 ec 20 4c 8b 01 48 8b d1 48 8b d9 4d", "Free monarch chronicle tree"),
        Point::keep(COUNTRY_MONARCHS, "48 89 5c 24 18 48 89 54 24 10 55 56 57 48 83 ec", "Collect country monarchs"),
        Point::keep(FREE_MONARCHS, "40 53 48 83 ec 20 48 8b d9 48 8b 09 48 85 c9 74", "Free country monarch vector"),
        Point::keep(MONARCH_DATE, "48 89 5c 24 18 55 56 41 56 48 83 ec 20 49 8b 59", "Resolve monarch reign start date"),
        Point::keep(RULER_TITLE, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 48", "Format monarch ruler title"),
        Point::keep(FORMAT_CHRONICLE, "48 89 5c 24 08 4c 89 4c 24 20 4c 89 44 24 18 48", "Format monarch chronicle text"),
    ]
}

pub(super) fn triggered_modifiers(m: &Memory, c: Country, p: &mut Page) -> GResult<()> {
    let db = TRIGGERED_DB.call(m, [])?;
    if db == 0 || !p.actor.valid() {
        return Ok(());
    }
    let active = containers::items(m, c.addr() + ACTIVE_MODIFIERS, 4096)?;
    let mut scope = Scope::new(m, p.actor, 0)?;
    let no_tag = eu4_harmony_core_native::objects::RouteOptions::NO_TAG;
    let scale = 1000i32;
    for (index, entry) in containers::pointers(m, db + TRIGGERED_ENTRIES, 4096)?.into_iter().enumerate() {
        if entry == 0 || TRIGGERED_VISIBLE.call(m, [entry, p.actor.0 as usize])? as u8 == 0 {
            continue;
        }
        let name = text(game_string::read(m, entry + TRIGGERED_NAME)?)?;
        let mut row = Row::new(Group::TriggeredModifiers, index as u64, name);
        let effect = m.vslot(entry, TRIGGERED_EFFECT)?;
        row.detail = text(game_string::written(m, |out| m.call(effect, &[entry, out, 3, 0, 0, &raw const no_tag as usize, 0, &raw const scale as usize]))?.1)?;
        row.sprite = crate::domain::development::texture(m, entry, 0)?;
        row.selected = active.contains(&entry);

        let mut met = 0u32;
        let mut total = 0u32;
        let count = m.i32(entry + TRIGGERED_CONDITIONS + containers::ARRAY_COUNT)?.clamp(0, 4096) as usize;
        let items = m.ptr(entry + TRIGGERED_CONDITIONS)?;
        for i in 0..count {
            let child = m.ptr(items + i * 8)?;
            if child != 0 {
                let check = m.vslot(child, TRIGGERED_PROGRESS)?;
                m.call(check, &[child, scope.address(), &raw mut met as usize, &raw mut total as usize])?;
            }
        }
        row.value = text(format!("{met} / {total}"))?;
        row.progress = if total > 0 { ((u64::from(met) * 100) / u64::from(total)).min(100) as u8 } else { 0 };

        let tip_effects = game_string::written(m, |out| m.call(effect, &[entry, out, 0, 0, 0, &raw const no_tag as usize, 0, &raw const scale as usize]))?.1;
        row.choice.tooltip = text([b"\xa7Y".as_slice(), row.name.as_bytes(), b"\xa7W\n", &tip_effects].concat())?;
        row.choice.delayed = text(game_string::written(m, |out| MODIFIER_LINES.call(m, [entry, out, p.actor.0 as usize, 0]))?.1)?;
        let conditions = text(scope.formatted_lines(entry + TRIGGERED_TRIGGER)?)?;
        row.tips.push((Field::Count, Tip::from(conditions)));
        p.rows.push(row);
    }
    Ok(())
}

struct ChronicleTree<'m> {
    m: &'m Memory,
    tree: [usize; 2],
}

impl Drop for ChronicleTree<'_> {
    fn drop(&mut self) {
        if self.tree[0] != 0 {
            let _ = FREE_CHRONICLES.call(self.m, [self.tree.as_mut_ptr() as usize]);
        }
    }
}

struct MonarchVec<'m> {
    m: &'m Memory,
    vec: [usize; 3],
}

impl Drop for MonarchVec<'_> {
    fn drop(&mut self) {
        let _ = FREE_MONARCHS.call(self.m, [self.vec.as_mut_ptr() as usize]);
    }
}

struct FallbackChronicle<'m> {
    m: &'m Memory,
    addr: usize,
}

impl Drop for FallbackChronicle<'_> {
    fn drop(&mut self) {
        if self.addr != 0 {
            let _ = game_string::destroy_checked(self.m, self.addr + NODE_CHRONICLE + CHRONICLE_REGNAL);
            let _ = game_string::destroy_checked(self.m, self.addr + NODE_CHRONICLE + CHRONICLE_TITLE);
            let _ = game_heap::delete(self.m, self.addr, CHRONICLE_NODE_SIZE);
        }
    }
}

fn strip_first_byte(bytes: &mut Vec<u8>, target: u8) {
    if let Some(pos) = bytes.iter().position(|&b| b == target) {
        bytes.remove(pos);
    }
}

fn format_chronicle_entry(m: &Memory, chronicle: usize, regnal: &[u8], title: &[u8], female: u8, has_consort: bool, scope: usize) -> GResult<Vec<u8>> {
    let mut regnal_slot = game_string::empty();
    let regnal_at = regnal_slot.as_mut_ptr() as usize;
    if !regnal.is_empty() {
        if let Err(e) = game_string::append_checked(m, regnal_at, regnal) {
            let _ = game_string::destroy_checked(m, regnal_at);
            return Err(e.into());
        }
    }
    let mut title_slot = game_string::empty();
    let title_at = title_slot.as_mut_ptr() as usize;
    if !title.is_empty() {
        if let Err(e) = game_string::append_checked(m, title_at, title) {
            let _ = game_string::destroy_checked(m, title_at);
            let _ = game_string::destroy_checked(m, regnal_at);
            return Err(e.into());
        }
    }
    // 0x1042510 destroys both by-value string arguments before returning.
    let raw = game_string::with_output(m, |out| {
        FORMAT_CHRONICLE.call(m, [chronicle, out, regnal_at, title_at, usize::from(female), usize::from(has_consort), scope])?;
        game_string::written(m, |trimmed| TRIM.call(m, [out, trimmed])).map(|r| r.1)
    })?;
    Ok(raw)
}

pub(super) fn country_history(m: &Memory, c: Country, p: &mut Page) -> GResult<()> {
    if !p.actor.valid() {
        return Ok(());
    }
    p.title = format_text(m, c"COUNTRY_HISTORY_HEADER", &[(c"COUNTRY", nation(m, p.actor)?.as_bytes())])?;

    let head = game_heap::new(m, CHRONICLE_NODE_SIZE)?;
    if head == 0 {
        return Err("cannot allocate chronicle tree sentinel".to_string().into());
    }
    m.write(head, &head.to_le_bytes())?;
    m.write(head + NODE_PARENT, &head.to_le_bytes())?;
    m.write(head + NODE_RIGHT, &head.to_le_bytes())?;
    m.write(head + 0x18, &0x0101u16.to_le_bytes())?;
    let mut tree = ChronicleTree { m, tree: [head, 0] };
    BUILD_CHRONICLES.call(m, [tree.tree.as_mut_ptr() as usize])?;

    let mut chronicles = BTreeMap::new();
    let sentinel = tree.tree[0];
    let mut node = m.ptr(sentinel)?;
    let mut visited = 0usize;
    while node != 0 && node != sentinel && m.u8(node + NODE_SENTINEL)? == 0 {
        visited += 1;
        if visited > 8192 {
            return Err("chronicle tree cycle".to_string().into());
        }
        PREPARE_CHRONICLE.call(m, [node + NODE_CHRONICLE])?;
        chronicles.insert(m.i32(node + NODE_KEY)?, node + NODE_CHRONICLE);
        let right = m.ptr(node + NODE_RIGHT)?;
        if m.u8(right + NODE_SENTINEL)? == 0 {
            node = right;
            let mut left = m.ptr(node)?;
            while m.u8(left + NODE_SENTINEL)? == 0 {
                node = left;
                left = m.ptr(node)?;
            }
        } else {
            let mut parent = m.ptr(node + NODE_PARENT)?;
            while m.u8(parent + NODE_SENTINEL)? == 0 && node == m.ptr(parent + NODE_RIGHT)? {
                node = parent;
                parent = m.ptr(node + NODE_PARENT)?;
            }
            node = parent;
        }
    }

    let mut scope = Scope::new(m, p.actor, 0)?;
    let mut monarchs = MonarchVec { m, vec: [0; 3] };
    COUNTRY_MONARCHS.call(m, [c.addr(), monarchs.vec.as_mut_ptr() as usize])?;
    let list = containers::pointers(m, monarchs.vec.as_ptr() as usize, 4096)?;
    let year_fn = GameFunction::<1>::at(DATE_YEAR_FN);

    for (index, &monarch) in list.iter().enumerate() {
        if monarch == 0 {
            continue;
        }
        let mut start_raw = 0i32;
        MONARCH_DATE.call(m, [c.addr(), &raw mut start_raw as usize, monarch, c.addr() + MONARCH_HISTORY])?;
        if (year_fn.call(m, [&raw const start_raw as usize])? as i32) <= 9 {
            continue;
        }
        let has_consort = m.ptr(monarch + MONARCH_CONSORT)? != 0;
        let mut name_bytes = if INTERREGNUM.call(m, [monarch])? as u8 != 0 && m.u64(monarch + MONARCH_NAME + game_string::SIZE)? == 0 {
            localized(m, "INTERREGNUM")?.into_bytes()
        } else {
            game_string::read(m, monarch + MONARCH_NAME)?
        };
        if has_consort {
            strip_first_byte(&mut name_bytes, b'(');
            strip_first_byte(&mut name_bytes, b')');
        }
        let start_date = text(game_string::written(m, |out| FORMAT_DATE.call(m, [&raw const start_raw as usize, out, 0]))?.1)?;
        let end_date = if let Some(&next) = list.get(index + 1).filter(|&&ptr| ptr != 0) {
            let mut end_raw = 0i32;
            MONARCH_DATE.call(m, [c.addr(), &raw mut end_raw as usize, next, c.addr() + MONARCH_HISTORY])?;
            text(game_string::written(m, |out| FORMAT_DATE.call(m, [&raw const end_raw as usize, out, 0]))?.1)?
        } else {
            GameText::empty()
        };

        let regnal = game_string::written(m, |out| SHORT_NAME.call(m, [monarch, out]))?.1;
        let title = game_string::written(m, |out| RULER_TITLE.call(m, [c.addr(), out, m.ptr(c.addr() + COUNTRY_GOVERNMENT_RANK_TITLE)?]))?.1;
        let female = m.u8(monarch + MONARCH_FEMALE)?;
        let id = m.i32(monarch + MONARCH_ID)?;
        let mut fallback = FallbackChronicle { m, addr: 0 };
        let chronicle = if let Some(&existing) = chronicles.get(&id) {
            existing
        } else {
            let buf = game_heap::new(m, CHRONICLE_NODE_SIZE)?;
            if buf == 0 {
                return Err("cannot allocate fallback chronicle".to_string().into());
            }
            let id_ptr = &raw const id as usize;
            EMPTY_CHRONICLE.call(m, [buf + NODE_KEY, &raw const id_ptr as usize])?;
            fallback.addr = buf;
            buf + NODE_CHRONICLE
        };
        let story = format_chronicle_entry(m, chronicle, &regnal, &title, female, has_consort, scope.address())?;
        drop(fallback);

        let mut row = Row::new(Group::CountryHistory, index as u64, text(name_bytes)?);
        row.value = start_date;
        row.rank = end_date;
        row.detail = text(story)?;
        p.rows.push(row);
    }
    Ok(())
}
