use super::*;
use crate::{
    domain::{self, CheckedCall},
    Country,
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::functions::SUBJECT_TYPE, list, CountryRelation, ValVec, War},
};
use std::collections::BTreeMap;

const SUBJECT_SPRITE: usize = 0xd8;
const OVERLORD_SPRITE: usize = 0xf8;
const WAR_NEXT: usize = 0x20;
const WARS: usize = 0x50;
const WARS_COUNT: usize = 0x5c;
static BREAKDOWN: CheckedCall<47> = CheckedCall::direct(0x10ccb43, "e8 98 dd 29 ff", "Diplomatic status lists");
static FREE_WARS: CheckedCall<1> = CheckedCall::direct(0x10cf6ec, "e8 7f 56 34 ff", "Release conflict lists");
static FREE_GROUPS: CheckedCall<1> = CheckedCall::direct(0x10cf6b8, "e8 23 33 09 ff", "Release subject groups");
static FREE_VECTOR: CheckedCall<1> = CheckedCall::direct(0x10cf50b, "e8 b0 f5 fb fe", "Release the auxiliary vector");
static FREE_LIST: CheckedCall<1> = CheckedCall::direct(0x10cdce2, "e8 39 23 00 ff", "Release relation list");
static LIST_TEXT: CheckedCall<3> = CheckedCall::direct(0x10cdbcd, "e8 ce 5d 35 ff", "Country list text");
static LEADS: CheckedCall<2> = CheckedCall::direct(0x10ce819, "e8 62 7c a7 ff", "Trade league leader");
static GROUP_COUNT: CheckedCall<1> = CheckedCall::direct(0x10cecba, "e8 e1 97 34 ff", "Subject group count");
static GROUP: CheckedCall<2> = CheckedCall::direct(0x10cecda, "e8 b1 a2 34 ff", "Subject group");
static PLURAL: CheckedCall<2> = CheckedCall::direct(0x10cee10, "e8 4b 27 a5 ff", "Plural subject type");
static SINGULAR: CheckedCall<2> = CheckedCall::direct(0x10cef93, "e8 28 24 a5 ff", "Singular subject type");
static VECTOR_TEXT: CheckedCall<3> = CheckedCall::direct(0x10cf77e, "e8 7d 43 35 ff", "Subject list text");
static EXPIRY: CheckedCall<3> = CheckedCall::direct(0x10cd77b, "e8 d0 25 9a ff", "Truce expiration date");
static MONTH: CheckedCall<2> = CheckedCall::direct(0x10cd92d, "e8 0e 82 61 ff", "Truce month and year");
static SCORE: CheckedCall<5> = CheckedCall::direct(0x10cd070, "e8 fb 4c cc ff", "War score against opposing leader");
pub(super) fn points() -> Vec<Point> {
    vec![
        BREAKDOWN.point(),
        FREE_WARS.point(),
        FREE_GROUPS.point(),
        FREE_VECTOR.point(),
        FREE_LIST.point(),
        LIST_TEXT.point(),
        LEADS.point(),
        GROUP_COUNT.point(),
        GROUP.point(),
        PLURAL.point(),
        SINGULAR.point(),
        VECTOR_TEXT.point(),
        EXPIRY.point(),
        MONTH.point(),
        SCORE.point(),
        Point::keep(0x10cedf4, "49 8d 97 d8 00 00 00", "Subject sprite").uses(&[SUBJECT_SPRITE]),
        Point::keep(0x10cf01c, "4d 8d 86 f8 00 00 00", "Overlord sprite").uses(&[OVERLORD_SPRITE]),
        Point::keep(0x10cd5ef, "48 8b 46 20", "Next conflict").uses(&[WAR_NEXT]),
        Point::keep(0x10ccee8, "49 8b 48 50 49 63 50 5c", "Wars by opponent").uses(&[WARS, WARS_COUNT]),
        Point::keep(0x10cd763, "44 0f be 44 c8 24 48 8d 14 cd 34 00 00 00", "Truce terms").uses(&[CountryRelation::TRUCE_BONUS, CountryRelation::TRUCE_DATE]),
    ]
}

// Parameter numbers follow the game's breakdown. The war list contains
// lists, and the subject groups and the auxiliary vector own their buffers.
type Header = [usize; list::SIZE / size_of::<usize>()];
struct Breakdown([Header; 46]);
impl Breakdown {
    fn address(&self, n: usize) -> usize {
        self.0[n - 2].as_ptr() as usize
    }
    fn first(&self, n: usize) -> usize {
        self.0[n - 2][0]
    }
    fn release(&mut self, m: &Memory) -> GResult<()> {
        let mut result = Ok(());
        for (i, h) in self.0.iter_mut().enumerate().rev() {
            let release = match i + 2 {
                2 => &FREE_WARS,
                5 => &FREE_GROUPS,
                27 => &FREE_VECTOR,
                _ => &FREE_LIST,
            };
            if let Err(e) = release.target().call(m, [h.as_mut_ptr() as usize]) {
                result = Err(e.into());
            }
        }
        result
    }
    fn names(&self, m: &Memory, n: usize) -> GResult<Vec<u8>> {
        let empty = Header::default();
        Ok(game_string::written(m, |out| LIST_TEXT.target().call(m, [out, self.address(n), empty.as_ptr() as usize]))?.1)
    }
    fn tags(&self, m: &Memory, n: usize) -> GResult<Vec<Tag>> {
        containers::chain(m, self.first(n), list::NEXT, 32768)?.into_iter().map(|node| Ok(Tag(m.u64(node)?))).collect()
    }
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, owner: Country, page: &mut Page) -> GResult<()> {
    let mut groups = Breakdown([[0; 3]; 46]);
    let mut args = [0; 47];
    args[0] = owner.addr();
    for (arg, header) in args[1..].iter_mut().zip(&mut groups.0) {
        *arg = header.as_mut_ptr() as usize;
    }
    let result = match BREAKDOWN.target().call(m, args) {
        Ok(_) => collect(m, ctx, owner, page, &groups),
        Err(e) => Err(e.into()),
    };
    let freed = groups.release(m);
    result.and(freed)
}
fn add(page: &mut Page, sprite: &[u8], main: &[u8], target: Option<Tag>) -> GResult<()> {
    page.statuses.push(DiplomaticStatus { sprite: text(sprite)?, tip: Tip::new(text(main)?, GameText::empty()), target });
    Ok(())
}
fn joined(m: &Memory, items: &[Vec<u8>]) -> GResult<Vec<u8>> {
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            if i + 1 == items.len() {
                out.extend(game_string::localized(m, c"AND".as_ptr() as usize)?);
            } else {
                out.extend(b", ");
            }
        }
        out.extend(item);
    }
    Ok(out)
}
fn collect(m: &Memory, ctx: &Ctx, owner: Country, page: &mut Page, groups: &Breakdown) -> GResult<()> {
    if groups.first(2) != 0 {
        wars(m, owner, page, groups)?;
    }
    if groups.first(9) != 0 {
        truces(m, owner, page, groups)?;
    }
    let subject = owner.overlord(m)?.0 >> 56 != 0;
    let leader = groups.first(39) != 0 && LEADS.target().call(m, [m.ptr(owner.addr() + domain::foreign::LEAGUE)?, page.owner.0 as usize])? as u8 != 0;
    for (n, key, sprite) in [
        (3, c"ALLIEDWITH", "alliances"),
        (36, if subject { c"INDEPENDENCESUPPORTED" } else { c"SUPPORTINGINDEPENDENCE" }, "support_independence"),
        (37, c"TRANSFERING_TRADE_POWER", "transfertrade"),
        (38, c"RECEIVING_TRADE_POWER_FROM", "receivingtrade"),
        (46, c"STEERING_TRADE_TO_LIST", "steertradeto"),
        (47, c"TRADE_STEERED_FROM_LIST", "tradesteeredfrom"),
        (35, c"FEDERATIONWITH", "federation"),
        (39, if leader { c"LEADSTRADELEAGUEWITH" } else { c"TRADELEAGUEWITH" }, "tradeleague"),
        (31, c"COALITIONTARGET", "coalitions_against"),
        (30, c"COALITIONAGAINST", "coalitions"),
        (8, c"GUARANTEED", "guaranteed"),
        (7, c"GUARANTING", "guaranting"),
    ] {
        if n == 8 {
            subjects(m, ctx, owner, page, groups)?;
        }
        if groups.first(n) == 0 {
            continue;
        }
        let names = if n == 35 {
            let names = groups.tags(m, n)?.into_iter().filter(|t| *t != page.owner).map(|t| details::country_name(m, t)).collect::<GResult<Vec<_>>>()?;
            if names.is_empty() {
                continue;
            }
            joined(m, &names)?
        } else {
            groups.names(m, n)?
        };
        let tip = game_string::localized_with(m, key.as_ptr() as usize, &[(c"LIST", &names)])?;
        add(page, format!("GFX_diplomacy_{sprite}").as_bytes(), &tip, None)?;
    }
    Ok(())
}
fn subjects(m: &Memory, ctx: &Ctx, owner: Country, page: &mut Page, groups: &Breakdown) -> GResult<()> {
    let v = groups.address(5);
    let count = GROUP_COUNT.target().call(m, [v])? as i32;
    if !(0..=32768).contains(&count) {
        return Err("invalid subject group count".to_string().into());
    }
    for i in 0..count {
        let group = GROUP.target().call(m, [v, i as usize])?;
        let Some(tags) = ValVec::<Tag>::from_addr(group) else { continue };
        let mut seen = Vec::new();
        let mut names = Vec::new();
        let mut sprite = Vec::new();
        for tag in tags.read(m, 32768)? {
            let kind = SUBJECT_TYPE.call(m, [crate::country(m, ctx, tag)?.addr()])?;
            if kind == 0 || seen.contains(&kind) {
                continue;
            }
            seen.push(kind);
            if sprite.is_empty() {
                sprite = game_string::read(m, kind + SUBJECT_SPRITE)?;
            }
            names.push(game_string::written(m, |s| PLURAL.target().call(m, [kind, s]))?.1);
        }
        if names.is_empty() {
            continue;
        }
        let empty = Header::default();
        let list = game_string::written(m, |s| VECTOR_TEXT.target().call(m, [s, group, empty.as_ptr() as usize]))?.1;
        let title = joined(m, &names)?;
        let tip = game_string::localized_with(m, c"LEADSUBJECTSLIST".as_ptr() as usize, &[(c"SUBJECTTYPES", &title), (c"LIST", &list)])?;
        add(page, &sprite, &tip, None)?;
    }
    if groups.first(6) != 0 {
        let kind = SUBJECT_TYPE.call(m, [owner.addr()])?;
        if kind != 0 {
            let title = game_string::written(m, |s| SINGULAR.target().call(m, [kind, s]))?.1;
            let names = groups.names(m, 6)?;
            let names = std::ffi::CString::new(names).map_err(|_| "invalid overlord name".to_string())?;
            let names = game_string::localized(m, names.as_ptr() as usize)?;
            let tip = game_string::localized_with(m, c"AMSUBJECT".as_ptr() as usize, &[(c"LIST", &names), (c"SUBJECTTYPE", &title)])?;
            add(page, &game_string::read(m, kind + OVERLORD_SPRITE)?, &tip, Some(page.owner))?;
        }
    }
    Ok(())
}
fn truces(m: &Memory, owner: Country, page: &mut Page, groups: &Breakdown) -> GResult<()> {
    let mut dates = BTreeMap::<i32, Vec<Vec<u8>>>::new();
    for tag in groups.tags(m, 9)? {
        let Some(relation) = owner.relations().get(m, tag.index() as usize, 32768)? else { continue };
        let mut date = 0i32;
        let bonus = m.u8(relation.addr() + CountryRelation::TRUCE_BONUS)? as i8;
        EXPIRY.target().call(m, [&raw mut date as usize, relation.addr() + CountryRelation::TRUCE_DATE, bonus as usize])?;
        dates.entry(date).or_default().push(details::country_name(m, tag)?);
    }
    let mut tip = Vec::new();
    for (date, names) in dates {
        let date = game_string::written(m, |s| MONTH.target().call(m, [&raw const date as usize, s]))?.1;
        let names = names.join(b", ".as_slice());
        tip.extend(game_string::localized_with(m, c"TRUCEWITHENDS".as_ptr() as usize, &[(c"COUNTRY", &names), (c"DATE", &date)])?);
        tip.push(b'\n');
    }
    add(page, b"GFX_diplomacy_truce", &tip, None)
}
fn wars(m: &Memory, owner: Country, page: &mut Page, groups: &Breakdown) -> GResult<()> {
    let filter = groups.tags(m, 22)?;
    let base = owner.diplomacy().addr();
    let count = m.i32(base + WARS_COUNT)?;
    if !(0..=32768).contains(&count) {
        return Err("invalid war count".to_string().into());
    }
    let entries = m.ptr(base + WARS)?;
    let mut tip = Vec::new();
    for group in containers::chain(m, groups.first(2), WAR_NEXT, 32768)? {
        for node in containers::chain(m, m.ptr(group)?, list::NEXT, 32768)? {
            let enemy = Tag(m.u64(node)?);
            if !filter.is_empty() && !filter.contains(&enemy) {
                continue;
            }
            for i in 0..count as usize {
                let entry = entries + i * super::foreign::STRIDE;
                if m.i32(entry)? != i32::from(enemy.index()) {
                    continue;
                }
                let Some(war) = War::from_addr(m.ptr(entry + super::foreign::RECORD)?) else { continue };
                let attackers = war.attackers().read(m, 32768)?;
                let enemies = if attackers.contains(&page.owner) { war.defenders().read(m, 32768)? } else { attackers };
                let Some(first) = enemies.first() else { continue };
                let score = SCORE.target().call(m, [war.addr(), page.owner.0 as usize, first.0 as usize, 0, 0])? as i32;
                if tip.is_empty() {
                    tip.extend(game_string::localized(m, c"LEDGER_CURRENT_WARS".as_ptr() as usize)?);
                    tip.extend(b":\n");
                }
                tip.extend(if score > 0 { b"(\xa7G+".as_slice() } else { b"(\xa7R" });
                tip.extend(score.to_string().as_bytes());
                tip.extend(b"\xa7!) - ");
                let names = enemies.into_iter().map(|tag| details::country_name(m, tag)).collect::<GResult<Vec<_>>>()?;
                tip.extend(joined(m, &names)?);
                tip.push(b'\n');
                break;
            }
        }
    }
    add(page, b"GFX_diplomacy_war", &tip, None)
}
