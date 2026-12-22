use super::{
    advisors::{self as a, advisor, kind},
    *,
};
use crate::{domain::CheckedCall, power, thousandths};
use eu4_harmony_core_native::{containers, objects::Person as NativePerson};

static AGE: CheckedCall<1> = CheckedCall::direct(0xed2fa0, "e8 2b b3 b7 ff", "age displayed in court");
static FULL_NAME: CheckedCall<2> = CheckedCall::direct(0xed2e74, "e8 47 84 b7 ff", "full name in court");
static TITLE: CheckedCall<3> = CheckedCall::direct(0xed2e8a, "e8 41 2c 44 ff", "ruler title");
static CLAIM: CheckedCall<2> = CheckedCall::direct(0xed4906, "e8 d5 db b7 ff", "heir claim description");
use crate::commands::{write, Block};
use eu4_harmony_core_native::points::GameFunction;

const ABDICATE: GameFunction<2> = GameFunction::at(0x30ff90);
const DISINHERIT: GameFunction<2> = GameFunction::at(0x311340);
const ASSIGN: GameFunction<2> = GameFunction::at(0x30c790);
static PERSON_ID: CheckedCall<1> = CheckedCall::direct(0x2e05a0, "e8 7b a3 db ff", "person ID in the country writer");
const FEMALE_ADVISOR: usize = 0x2bd;
const TRAITS: usize = 0x80;
const CLAIM_VALUE: usize = 0x98;
pub(super) fn points() -> Vec<Point> {
    vec![
        AGE.point(),
        Point::keep(0xeca47d, "41 80 be bd 02 00 00 00", "female advisor portrait suffix").uses(&[FEMALE_ADVISOR]),
        PERSON_ID.point(),
        Point::keep(ABDICATE, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "ruler may abdicate"),
        Point::keep(DISINHERIT, "48 89 5c 24 08 48 89 74 24 10 55 57 41 56", "heir may be disinherited"),
        Point::keep(ASSIGN, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "country may introduce an heir"),
        Point::keep(0x2bcaa8, "0f bf 5b 54 ba 9d 28 00 00", "abdication and disinheritance write a signed country index"),
        FULL_NAME.point(),
        TITLE.point(),
        CLAIM.point(),
        Point::keep(0xed2804, "48 8d 96 80 00 00 00", "court personalities").uses(&[TRAITS]),
        Point::keep(0xed48f9, "ff 90 98 00 00 00", "heir claim getter").uses(&[CLAIM_VALUE]),
        Point::keep(0xed2744, "ff 50 58", "court person present").uses(&[NativePerson::PRESENT]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoyalAction {
    Abdicate,
    Disinherit,
    Introduce,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Succession {
    action: RoyalAction,
    ruler: Option<u64>,
    heir: Option<u64>,
}
impl RoyalAction {
    fn condition(self) -> GameFunction<2> {
        match self {
            Self::Abdicate => ABDICATE,
            Self::Disinherit => DISINHERIT,
            Self::Introduce => ASSIGN,
        }
    }
    pub(super) fn written(self, tag: Tag) -> String {
        match self {
            Self::Abdicate => write("abdicate_command", Block::new().word("country", tag.index())),
            Self::Disinherit => write("disinherit_command", Block::new().word("country", tag.index())),
            Self::Introduce => write("assign_heir", Block::new().block("members", Block::new().tag("dummy", tag.letters()))),
        }
    }
}
fn subject(m: &Memory, c: &Ctx, action: RoyalAction) -> GResult<Succession> {
    let id = |p: Option<NativePerson>| -> GResult<Option<u64>> {
        let Some(p) = p else { return Ok(None) };
        if m.call(m.vslot(p.addr(), NativePerson::PRESENT)?, &[p.addr()])? as u8 == 0 {
            return Ok(None);
        }
        Ok(Some(m.u64(PERSON_ID.target().call(m, [p.addr()])?)?))
    };
    Ok(Succession { action, ruler: id(c.country.ruler(m)?)?, heir: id(c.country.heir(m)?)? })
}
pub(super) fn succession_order(m: &Memory, c: &Ctx, order: Succession) -> GResult<Option<String>> {
    // All three commands name only the country. A succession between
    // publication and posting would otherwise act on someone else.
    Ok((order == subject(m, c, order.action)? && order.action.condition().call(m, [c.country.addr(), 0])? as u8 != 0).then(|| order.action.written(c.player)))
}

fn person(m: &Memory, c: &Ctx, p: Option<NativePerson>, role: usize) -> GResult<Option<Person>> {
    let Some(p) = p else { return Ok(None) };
    if m.call(m.vslot(p.addr(), NativePerson::PRESENT)?, &[p.addr()])? as u8 == 0 {
        return Ok(None);
    }
    let (_, mut name) = game_string::written(m, |out| FULL_NAME.target().call(m, [p.addr(), out]))?;
    if role == 0 {
        let (_, mut title) = game_string::written(m, |out| TITLE.target().call(m, [c.country.addr(), out, p.addr()]))?;
        if !title.is_empty() {
            title.push(b' ');
            title.append(&mut name);
            name = title
        }
    }
    let claim = if role == 1 {
        let mut value = 0i32;
        m.call(m.vslot(p.addr(), CLAIM_VALUE)?, &[p.addr(), (&raw mut value) as usize])?;
        let (_, formatted) = game_string::written(m, |out| CLAIM.target().call(m, [out, (&raw const value) as usize]))?;
        text(game_string::localized_with(m, c"HEIR_CLAIM".as_ptr() as usize, &[(c"CLAIM", &formatted)])?)?
    } else {
        GameText::empty()
    };
    let mut traits = Vec::new();
    for t in containers::pointers(m, p.addr() + TRAITS, 256)? {
        if t != 0 {
            // The monarch tooltip uses the trait's name method, checked by the personality repair.
            let at = m.call(m.vslot(t, 0x40)?, &[t])?;
            if at != 0 {
                traits.push(text(game_string::read(m, at)?)?)
            }
        }
    }
    Ok(Some(Person {
        name: text(name)?,
        claim,
        age: text((AGE.target().call(m, [p.addr()])? as i32).to_string())?,
        skills: [text(p.adm(m)?.to_string())?, text(p.dip(m)?.to_string())?, text(p.mil(m)?.to_string())?],
        traits: traits.into_boxed_slice(),
    }))
}

fn occupant(m: &Memory, c: &Ctx, seat: usize) -> GResult<Option<u32>> {
    let at = m.ptr(c.country.addr() + a::SEATS + seat * 8)?;
    if a::real(m, at)? {
        Ok(Some(m.u32(at + advisor::NUMBER)?))
    } else {
        Ok(None)
    }
}

pub(super) fn order(m: &Memory, c: &Ctx, seat: usize, expected: Option<u32>, order: AdvisorOrder) -> GResult<Option<String>> {
    let Some(&power) = a::POWERS.get(seat) else { return Ok(None) };
    if occupant(m, c, seat)? != expected {
        return Ok(None);
    }
    Ok(match order {
        AdvisorOrder::Hire(id) | AdvisorOrder::Dismiss(id) => {
            let mut found = false;
            for at in a::pool(m, c)? {
                if m.u32(at + advisor::NUMBER)? == id && a::power(m, at)? == power {
                    found = true;
                    break;
                }
            }
            found.then(|| if matches!(order, AdvisorOrder::Dismiss(_)) { dismiss(c.player, id) } else { a::change_text(c.player, power, Some(id)) })
        }
        AdvisorOrder::Fire => expected.map(|_| a::change_text(c.player, power, None)),
        AdvisorOrder::Promote => expected.map(|id| a::promote_text(c.player, id)),
    })
}

pub(super) fn dismiss(tag: Tag, id: u32) -> String {
    write("dismiss_advisor", Block::new().tag("country", tag.letters()).block("advisor", a::id_block(id)))
}

fn advisor(m: &Memory, c: &Ctx, at: usize, hired: bool) -> GResult<Advisor> {
    let seat = a::seat(a::power(m, at)?);
    let id = m.u32(at + advisor::NUMBER)?;
    let tag = c.player.0 as usize;
    let skill = m.i32(at + advisor::SKILL)?;
    let name = text(game_string::read(m, at + advisor::NAME)?)?;
    let key = game_string::key(m, m.ptr(at + advisor::TYPE)? + kind::KEY)?;
    let title = local(m, &key)?;
    // Native regional portrait lookup consults the GUI manager. Publish
    // the country-independent fallback from the same advisor type.
    let suffix = if m.u8(at + FEMALE_ADVISOR)? != 0 { "_female" } else { "" };
    let sprite = text(format!("GFX_advisor_{key}{suffix}"))?;
    let discount = m.i32(at + advisor::DISCOUNT)?;
    let mut salary = 0i32;
    a::SALARY.call(
        m,
        [
            (&raw mut salary) as usize,
            tag,
            skill as usize,
            seat,
            m.ptr(at + advisor::CULTURE)?,
            m.ptr(at + advisor::RELIGION)?,
            (&raw const discount) as usize,
            0,
        ],
    )?;
    let salary = text(format!("{:.2}", thousandths(salary)))?;
    let current = occupant(m, c, seat)?;
    let command = |order| Command::Advisor { seat, occupant: current, order };
    let mut row =
        Advisor { name, sprite, title, skill: text(skill.to_string())?, salary, seat, id, price: GameText::empty(), hire: None, fire: None, promote: None };
    if hired {
        let (can, why) = game_string::written(m, |out| a::MAY_FIRE.call(m, [at, out]))?;
        row.fire = Some(Action { enabled: can as u8 != 0, tooltip: lines(&[row.name.as_bytes(), &why])?, command: command(AdvisorOrder::Fire) });
        let (can, why) = game_string::written(m, |out| a::MAY_PROMOTE.call(m, [at, tag, out]))?;
        let price = format!("{:.2}", thousandths(a::cost(m, a::PROMOTE_COST, at, c.player)?));
        row.promote =
            Some(Action { enabled: can as u8 != 0, tooltip: lines(&[row.name.as_bytes(), price.as_bytes(), &why])?, command: command(AdvisorOrder::Promote) });
    } else {
        let price = a::cost(m, a::HIRE_COST, at, c.player)?;
        row.price = text(format!("{:.2}", thousandths(price)))?;
        let active = m.ptr(c.country.addr() + a::SEATS + seat * 8)?;
        let (can, why) = if current.is_some() { game_string::written(m, |out| a::MAY_FIRE.call(m, [active, out]))? } else { (1, Vec::new()) };
        row.fire = Some(Action {
            enabled: price <= c.country.treasury(m)?,
            tooltip: lines(&[local(m, "DISMISS_ADVISOR")?.as_bytes(), row.name.as_bytes(), row.price.as_bytes()])?,
            command: command(AdvisorOrder::Dismiss(id)),
        });
        row.hire = Some(Action {
            enabled: price < c.country.treasury(m)? && can as u8 != 0,
            tooltip: lines(&[row.title.as_bytes(), row.name.as_bytes(), row.price.as_bytes(), &why])?,
            command: command(AdvisorOrder::Hire(id)),
        });
    }
    Ok(row)
}

pub(super) fn capture(m: &Memory, c: &Ctx) -> GResult<Court> {
    let country = c.country;
    let family = [person(m, c, country.ruler(m)?, 0)?, person(m, c, country.heir(m)?, 1)?, person(m, c, country.consort(m)?, 2)?];
    let current_focus = m.i32(country.addr() + focus::FOCUS)?;
    let (may, why) = game_string::written(m, |out| focus::MAY_CHANGE.call(m, [country.addr(), out]))?;
    let tip = text(why)?;
    let focus = [0, 1, 2].map(|i| Action {
        enabled: may as u8 != 0,
        tooltip: tip.clone(),
        command: Command::Focus { before: current_focus, after: if i == current_focus { focus::NONE } else { i } },
    });
    let mut advisors = Vec::new();
    for at in a::seated(m, c)? {
        advisors.push(advisor(m, c, at, true)?)
    }
    for at in a::pool(m, c)? {
        advisors.push(advisor(m, c, at, false)?)
    }
    let skill = |i: usize| text(power::points_of(m, country.addr(), a::POWERS[i])?.to_string());
    let royal = |action: RoyalAction, title: &str, who: usize| -> GResult<Action> {
        let (can, why) = game_string::written(m, |out| action.condition().call(m, [country.addr(), out]))?;
        let name = family[who].as_ref().map_or(&[][..], |p| p.name.as_bytes());
        Ok(Action {
            enabled: can as u8 != 0,
            tooltip: lines(&[local(m, title)?.as_bytes(), name, &why])?,
            command: Command::Succession(subject(m, c, action)?),
        })
    };
    let succession = [
        royal(RoyalAction::Abdicate, "ABDICATETITLE", 0)?,
        royal(RoyalAction::Disinherit, "DISINHERITTITLE", 1)?,
        royal(RoyalAction::Introduce, "ASSIGN_HEIR_TITLE", 0)?,
    ];
    Ok(Court {
        succession,
        confirm: local(m, "CONFIRM")?,
        family,
        current_focus,
        focus,
        advisors: advisors.into_boxed_slice(),
        power: [skill(0)?, skill(1)?, skill(2)?],
    })
}
