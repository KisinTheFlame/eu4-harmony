use super::{
    advisors::{self as a, advisor},
    *,
};
use crate::{
    commands::{movement::SETTING, write, Block},
    domain::{development::DLC_RANK, internal::expansion::PROVOKE_DLC, CheckedCall, HAS_MERITOCRACY, MONARCHY, REFORMS},
};
use eu4_harmony_core_native::{containers, objects::Person as NativePerson, points::GameFunction};

#[cfg(test)]
mod tests;

values! {
    Person {
        name: GameText,
        age: GameText,
        skills: [GameText; 3],
        skill_tips: [Tip; 3],
        claim: GameText,
        traits: Box<[Personality]>,
    }
    female: bool,
    age_years: i32,
}
values! {
    Personality {
        tip: Tip,
        texture: GameText,
    }
    progress: Option<i32>,
}
values! {
    AdvisorModifier {
        text: GameText,
        texture: GameText,
    }
}
values! {
    Advisor {
        name: GameText,
        sprite: GameText,
        title: GameText,
        skill: GameText,
        salary: GameText,
        price: GameText,
        hire: Option<Action>,
        fire: Option<Action>,
        promote: Option<Action>,
        culture: Tip,
        religion: Tip,
        skill_tip: Tip,
        name_tip: Tip,
        effect_tip: Tip,
        button_tip: Tip,
        salary_tip: Tip,
        age_tip: Tip,
        age: GameText,
        home: GameText,
        effect: GameText,
        texture: GameText,
        modifiers: Box<[AdvisorModifier]>,
    }
    id: u32,
    seat: usize,
    skill_level: i32,
    culture_frame: i32,
    religion_frame: i32,
}
values! {
    Seat {
        monthly: GameText,
        power: GameText,
        button: Tip,
        name: Tip,
        culture: Tip,
        religion: Tip,
        gain: Tip,
        progress: Tip,
    }
    progress_frame: i32,
}
#[cfg(test)]
impl Seat {
    pub(super) fn empty() -> Self {
        Self {
            monthly: GameText::empty(),
            power: GameText::empty(),
            progress_frame: 1,
            button: Tip::default(),
            name: Tip::default(),
            culture: Tip::default(),
            religion: Tip::default(),
            gain: Tip::default(),
            progress: Tip::default(),
        }
    }
}
values! {
    Court {
        succession: [Option<Action>; 3],
        extend: Option<Action>,
        support: Option<Action>,
        election: GameText,
        absent: [GameText; 3],
        no_advisor: GameText,
        family: [Option<Person>; 3],
        family_tips: [Tip; 3],
        focus: [Action; 3],
        advisors: Box<[Advisor]>,
        seats: [Seat; 3],
        purchase: GameText,
    }
    current_focus: i32,
    support_dlc: bool,
    heir_crown: bool,
    consort_crown: bool,
    heir_banner: bool,
    consort_banner: bool,
    show_claim: bool,
}

static AGE: CheckedCall<1> = CheckedCall::direct(0xed2fa0, "e8 2b b3 b7 ff", "age displayed in court");
static REGENCY_NAME: CheckedCall<2> = CheckedCall::direct(0xed2e17, "e8 14 84 b7 ff", "Regency council name in court");
static FULL_NAME: CheckedCall<2> = CheckedCall::direct(0xed2e74, "e8 47 84 b7 ff", "full name in court");
static TITLE: CheckedCall<3> = CheckedCall::direct(0xed2e8a, "e8 41 2c 44 ff", "ruler title");
static HEIR_TITLE: CheckedCall<3> = CheckedCall::direct(0xed4501, "e8 9a 1c 44 ff", "Heir title by gender");
static CONSORT_TITLE: CheckedCall<3> = CheckedCall::direct(0xed51b7, "e8 64 0d 44 ff", "Consort title by gender");
static HAS_CONSORTS: CheckedCall<1> = CheckedCall::direct(0xed4c6d, "e8 ce 7d 8d ff", "Government allows consorts");
const HAS_SPONSOR: usize = 0xa8;
const SPONSOR: usize = 0x150;
pub(in crate::domain) static CLAIM: CheckedCall<2> = CheckedCall::direct(0xed4906, "e8 d5 db b7 ff", "heir claim description");

const ABDICATE: GameFunction<2> = GameFunction::at(0x30ff90);
const DISINHERIT: GameFunction<2> = GameFunction::at(0x311340);
const ASSIGN: GameFunction<2> = GameFunction::at(0x30c790);
static SUPPORT: CheckedCall<2> = CheckedCall::direct(0xed2627, "e8 94 6f 50 ff", "May support the country's own heir");
static CANDIDATE: CheckedCall<2> = CheckedCall::direct(0x3d9685, "e8 56 fc ff ff", "Find the candidate supported by a country");
static PENDING: CheckedCall<2> = CheckedCall::direct(0xed1a9c, "e8 ff 53 88 ff", "Pending event blocks royal actions");
const RES_PUBLICA: usize = 0x233fed4;
const SUPPORT_CLASS: usize = 0x1c54288;
static PERSON_ID: CheckedCall<1> = CheckedCall::direct(0x2e05a0, "e8 7b a3 db ff", "person ID in the country writer");
pub(super) const FEMALE_ADVISOR: usize = 0x2bd;
const TRAITS: usize = 0x80;
pub(in crate::domain) const CLAIM_VALUE: usize = 0x98;
const LEVIATHAN: usize = 0x233ff48;
pub(in crate::domain) const RIGHTS: usize = 0x233ff20;
const PRESTIGE: usize = 0x233e4d4;
const LEGITIMACY: usize = 0x233e4d0;
const ADMINISTRATION: usize = 0x10b0;
const LAST_ELECTION: usize = 0xcfc;
const MONARCHISTS: usize = 0x2278;
static TERM: CheckedCall<1> = CheckedCall::direct(0xed3856, "e8 b5 86 53 ff", "Election term");
static ELECTIONS: CheckedCall<1> = CheckedCall::direct(0xed3846, "e8 15 87 8d ff", "Regular elections");
static ELECTION_DATE: CheckedCall<3> = CheckedCall::direct(0xed3897, "e8 94 1f 81 ff", "Next election date");
pub(in crate::domain) static HEREDITARY: CheckedCall<1> = CheckedCall::direct(0xed213e, "e8 6d a8 8d ff", "Government has hereditary succession");
pub(in crate::domain) static ELECTIVE: CheckedCall<1> = CheckedCall::direct(0xed217e, "e8 3d a3 8d ff", "Elective monarchy");
static JUNIOR: CheckedCall<1> = CheckedCall::direct(0xed218a, "e8 51 63 50 ff", "Country under a union");
static EXTEND: CheckedCall<2> = CheckedCall::direct(0xed21a5, "e8 36 ea 43 ff", "May extend a regency");
static EXPAND: CheckedCall<2> = CheckedCall::direct(0x1058b9f, "e8 fc 4b 3b ff", "May expand administration");
static COST: CheckedCall<2> = CheckedCall::direct(0x1057a3f, "e8 fc 5e 3b ff", "Reform progress spent on administration");
static EXPAND_TEXT: CheckedCall<6> = CheckedCall::direct(0x1057a57, "e8 c4 16 3d ff", "Format the administration cost and modifier");
pub(super) fn points() -> Vec<Point> {
    vec![
        TERM.point(),
        ELECTIONS.point(),
        ELECTION_DATE.point(),
        HEREDITARY.point(),
        ELECTIVE.point(),
        HAS_CONSORTS.point(),
        HEIR_TITLE.point(),
        CONSORT_TITLE.point(),
        Point::keep(0xed449d, "ff 90 a8 00 00 00", "Heir has an electoral sponsor").uses(&[HAS_SPONSOR]),
        Point::keep(0xed44cc, "48 8b 8f 50 01 00 00", "Electoral sponsor's country tag").uses(&[SPONSOR]),
        Point::keep(0xed4863, "3b 05 2b 9a 46 01", "Age to display the heir's crown").uses(&[royal::ADULT]),
        Point::keep(0xed25d4, "48 8d 0d f9 d8 46 01", "Res Publica for electoral support").uses(&[RES_PUBLICA]),
        Point::keep(0xed25e4, "48 8d 0d 55 d9 46 01", "Common Sense for electoral support").uses(&[DLC_RANK]),
        Point::keep(0xed24e2, "48 8d 0d 5b da 46 01", "Emperor for introducing an heir").uses(&[PROVOKE_DLC]),
        PENDING.point(),
        SUPPORT.point(),
        CANDIDATE.point(),
        Point::keep(0xed656d, "c7 40 44 f7 2f 00 00", "Support own heir command"),
        Point::keep(0xed657c, "48 8d 05 05 dd d7 00", "Support own heir command class").uses(&[SUPPORT_CLASS]),
        Point::method(SUPPORT_CLASS, 0x10, 0x2a4d40, "Write the country supporting its own heir"),
        Point::keep(0x2a4dbc, "e8 cf 2f 46 01", "Write the country tag as a quoted string"),
        JUNIOR.point(),
        EXTEND.point(),
        EXPAND.point(),
        COST.point(),
        EXPAND_TEXT.point(),
        Point::keep(0xed369e, "41 83 bf 78 22 00 00 00", "Monarchists in power").uses(&[MONARCHISTS]),
        Point::keep(0xed3861, "41 03 8f fc 0c 00 00", "Last election date").uses(&[LAST_ELECTION]),
        Point::keep(0xed26ef, "80 3d 2a d8 46 01 00", "Rights of Man personalities").uses(&[RIGHTS]),
        Point::keep(0xed2089, "80 3d b8 de 46 01 00", "Regency expansion setting").uses(&[LEVIATHAN]),
        Point::keep(0xed6224, "8b 0d aa 82 46 01", "Prestige for introducing an heir").uses(&[PRESTIGE]),
        Point::keep(0xed61d5, "8b 0d f5 82 46 01", "Legitimacy for introducing an heir").uses(&[LEGITIMACY]),
        Point::keep(0x1057a07, "48 8b 88 b0 10 00 00 48 8b 01 4c 8b 50 50", "Administration modifier")
            .uses(&[ADMINISTRATION, crate::economy::STATIC_MODIFIER_DESCRIBE_SLOT]),
        Point::keep(0xec7ee5, "c7 40 44 a6 3b 00 00", "Extend regency command"),
        Point::keep(0x105d2b5, "c7 40 44 6d 39 00 00", "Boost states command"),
        Point::keep(0xed2ce9, "0f b6 48 74", "Ruler gender frame").uses(&[NativePerson::FEMALE]),
        Point::keep(0xed2d17, "ff 50 60", "Regency council personality check in court").uses(&[royal::PERSONALITIES_ALLOWED]),
        Point::keep(0xed2d3a, "48 83 7f 78 00", "Regency council exclusion pointer in court").uses(&[royal::PERSONALITY_EXCLUSION]),
        AGE.point(),
        REGENCY_NAME.point(),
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
    Extend,
    Disinherit,
    Introduce,
    Support,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Succession {
    action: RoyalAction,
    ruler: Option<u64>,
    heir: Option<u64>,
    candidate: Option<u64>,
}
impl Succession {
    pub fn action(self) -> RoyalAction {
        self.action
    }
}
impl RoyalAction {
    fn condition(self) -> GameFunction<2> {
        match self {
            Self::Abdicate => ABDICATE,
            Self::Extend => EXTEND.target(),
            Self::Disinherit => DISINHERIT,
            Self::Introduce => ASSIGN,
            Self::Support => SUPPORT.target(),
        }
    }
    pub(super) fn written(self, tag: Tag) -> String {
        match self {
            Self::Abdicate => write("abdicate_command", Block::new().word("country", tag.index())),
            Self::Extend => write("extend_regency", Block::new().word("country", tag.index())),
            Self::Disinherit => write("disinherit_command", Block::new().word("country", tag.index())),
            Self::Introduce => write("assign_heir", Block::new().block("members", Block::new().tag("dummy", tag.letters()))),
            Self::Support => write("support_own_heir", Block::new().tag("country", tag.letters())),
        }
    }
}
fn subject(m: &Memory, c: &Ctx, action: RoyalAction) -> GResult<Succession> {
    let id = |p: NativePerson| m.u64(PERSON_ID.target().call(m, [p.addr()])?);
    let present = |p: Option<NativePerson>| -> GResult<Option<u64>> {
        let Some(p) = p else { return Ok(None) };
        if m.call(m.vslot(p.addr(), NativePerson::PRESENT)?, &[p.addr()])? as u8 == 0 {
            return Ok(None);
        }
        Ok(Some(id(p)?))
    };
    // The country's own candidate may be different from the leading heir.
    let candidate = if action == RoyalAction::Support {
        let at = CANDIDATE.target().call(m, [c.country.addr(), c.player.0 as usize])?;
        NativePerson::from_addr(at).map(id).transpose()?
    } else {
        None
    };
    Ok(Succession { action, ruler: present(c.country.ruler(m)?)?, heir: present(c.country.heir(m)?)?, candidate })
}

struct RoyalRules {
    monarchy: bool,
    hereditary: bool,
    elective: bool,
    rights: bool,
    emperor: bool,
    support_dlc: bool,
    extend: bool,
    pending: bool,
}

impl RoyalRules {
    fn read(m: &Memory, c: &Ctx, reforms: usize) -> GResult<Self> {
        let dlc = |setting| SETTING.call(m, [m.at(setting)]).map(|value| value as u8 != 0);
        let monarchy = MONARCHY.target().call(m, [reforms])? as u8 != 0;
        let hereditary = HEREDITARY.target().call(m, [reforms])? as u8 != 0;
        let elective = ELECTIVE.target().call(m, [reforms])? as u8 != 0;
        Ok(Self {
            monarchy,
            hereditary,
            elective,
            rights: dlc(RIGHTS)?,
            emperor: dlc(PROVOKE_DLC)?,
            support_dlc: dlc(RES_PUBLICA)? || dlc(DLC_RANK)?,
            extend: monarchy && hereditary && !elective && dlc(LEVIATHAN)? && JUNIOR.target().call(m, [c.country.addr()])? as u8 == 0,
            pending: PENDING.target().call(m, [c.world.addr(), c.player.0 as usize])? as u8 != 0,
        })
    }

    fn visible(&self, action: RoyalAction, heir: bool) -> bool {
        match action {
            RoyalAction::Abdicate => self.rights && self.monarchy,
            RoyalAction::Disinherit => self.rights && !(self.support_dlc && self.elective) && heir,
            RoyalAction::Introduce => self.emperor && self.monarchy && self.hereditary && !heir,
            RoyalAction::Extend => self.extend,
            RoyalAction::Support => self.support_dlc && self.elective,
        }
    }

    fn enabled(&self, m: &Memory, c: &Ctx, action: RoyalAction) -> GResult<bool> {
        // The pending-event pass runs on the four confirmation buttons only.
        // In particular the introduce-heir check with a text output continues
        // past failed requirements to collect every reason and can return true.
        Ok((action == RoyalAction::Support || !self.pending) && action.condition().call(m, [c.country.addr(), 0])? as u8 != 0)
    }

    fn action(&self, m: &Memory, c: &Ctx, action: RoyalAction) -> GResult<Action> {
        let enabled = self.enabled(m, c, action)?;
        let (_, why) = game_string::written(m, |out| action.condition().call(m, [c.country.addr(), out]))?;
        Ok(Action::new(enabled, text(why)?, Command::Succession(subject(m, c, action)?)))
    }

    fn button(&self, m: &Memory, c: &Ctx, action: RoyalAction, heir: bool) -> GResult<Option<Action>> {
        if !self.visible(action, heir) {
            return Ok(None);
        }
        let button = self.action(m, c, action)?;
        let (key, body) = match action {
            RoyalAction::Support => return Ok(Some(button)),
            RoyalAction::Abdicate => ("ABDICATETITLE", button.tooltip.clone()),
            RoyalAction::Disinherit => ("DISINHERITTITLE", button.tooltip.clone()),
            RoyalAction::Extend => ("EXTEND_REGENCY_TITLE", button.tooltip.clone()),
            RoyalAction::Introduce => (
                "ASSIGN_HEIR_TITLE",
                loc(
                    m,
                    c"ASSIGN_HEIR_DESC",
                    &[(c"PRESTIGE", m.i32(m.at(PRESTIGE))?.to_string().as_bytes()), (c"LEGITIMACY", m.i32(m.at(LEGITIMACY))?.to_string().as_bytes())],
                )?,
            ),
        };
        Ok(Some(button.confirmed(local(m, key)?, body)))
    }
}

pub(super) fn succession_order(m: &Memory, c: &Ctx, order: Succession) -> GResult<Option<String>> {
    // These commands name only the country. A succession between
    // publication and posting would otherwise act on someone else.
    let rules = RoyalRules::read(m, c, REFORMS.target().call(m, [c.country.addr()])?)?;
    Ok((rules.visible(order.action, order.heir.is_some()) && order == subject(m, c, order.action)? && rules.enabled(m, c, order.action)?)
        .then(|| order.action.written(c.player)))
}

fn family_name(m: &Memory, c: &Ctx, p: NativePerson, role: usize, female: bool, elective: bool) -> GResult<GameText> {
    let (_, name) = game_string::written(m, |out| FULL_NAME.target().call(m, [p.addr(), out]))?;
    // A ruler title takes the person, but both other titles take the gender byte.
    let (_, mut title) = game_string::written(m, |out| {
        let country = c.country.addr();
        match role {
            0 => TITLE.target().call(m, [country, out, p.addr()]),
            1 => HEIR_TITLE.target().call(m, [country, out, female as usize]),
            _ => CONSORT_TITLE.target().call(m, [country, out, female as usize]),
        }
    })?;
    if !title.is_empty() {
        if role == 0 {
            title.push(b' ');
        } else {
            title.extend_from_slice(b": ");
        }
    }
    title.extend(name);
    if role == 1 && elective && m.call(m.vslot(p.addr(), HAS_SPONSOR)?, &[p.addr()])? as u8 != 0 {
        title.extend_from_slice(b" - @");
        title.extend(Tag(m.u64(p.addr() + SPONSOR)?).letters());
    }
    text(title)
}

fn regency_council_ruler(m: &Memory, p: NativePerson, role: usize) -> GResult<bool> {
    Ok(role == 0 && m.call(m.vslot(p.addr(), royal::PERSONALITIES_ALLOWED)?, &[p.addr()])? as u8 == 0 && m.ptr(p.addr() + royal::PERSONALITY_EXCLUSION)? != 0)
}

fn person_identity(m: &Memory, c: &Ctx, p: NativePerson, role: usize, female: bool, elective: bool, age: i32) -> GResult<(bool, GameText, GameText)> {
    if regency_council_ruler(m, p, role)? {
        let (_, short) = game_string::written(m, |out| REGENCY_NAME.target().call(m, [p.addr(), out]))?;
        Ok((true, text(short)?, GameText::empty()))
    } else {
        Ok((false, family_name(m, c, p, role, female, elective)?, loc(m, c"HEIR_AGE", &[(c"AGE", age.to_string().as_bytes())])?))
    }
}

fn person(m: &Memory, c: &Ctx, p: Option<NativePerson>, role: usize, rules: &RoyalRules, show_claim: bool) -> GResult<Option<Person>> {
    let Some(p) = p else { return Ok(None) };
    if m.call(m.vslot(p.addr(), NativePerson::PRESENT)?, &[p.addr()])? as u8 == 0 {
        return Ok(None);
    }
    let female = p.female(m)?;
    let claim = if role == 1 && show_claim {
        let mut value = 0i32;
        m.call(m.vslot(p.addr(), CLAIM_VALUE)?, &[p.addr(), (&raw mut value) as usize])?;
        let (_, formatted) = game_string::written(m, |out| CLAIM.target().call(m, [out, (&raw const value) as usize]))?;
        text(game_string::localized_with(m, c"HEIR_CLAIM".as_ptr() as usize, &[(c"CLAIM", &formatted)])?)?
    } else {
        GameText::empty()
    };
    let age = AGE.target().call(m, [p.addr()])? as i32;
    let (regency_council, name, age_label) = person_identity(m, c, p, role, female, rules.elective, age)?;
    let traits = if rules.rights && !regency_council {
        let values = containers::pointers(m, p.addr() + TRAITS, 256)?;
        royal::slots(m, c, p, role, age, &values)?
    } else {
        Box::default()
    };
    Ok(Some(Person {
        name,
        claim,
        female,
        age_years: age,
        age: age_label,
        skill_tips: [royal::skill(m, c, role, 0, p.adm(m)?)?, royal::skill(m, c, role, 1, p.dip(m)?)?, royal::skill(m, c, role, 2, p.mil(m)?)?],
        skills: [text(p.adm(m)?.to_string())?, text(p.dip(m)?.to_string())?, text(p.mil(m)?.to_string())?],
        traits,
    }))
}

pub(super) fn occupant(m: &Memory, c: &Ctx, seat: usize) -> GResult<Option<u32>> {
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

#[derive(Debug, PartialEq, Eq)]
enum Crown {
    Heir,
    Consort,
}

fn crown(age: Option<i32>, adult: i32, consort: bool) -> Option<Crown> {
    match age {
        Some(years) if years >= adult => Some(Crown::Heir),
        Some(_) if consort => Some(Crown::Consort),
        _ => None,
    }
}

pub(super) fn capture(m: &Memory, c: &Ctx) -> GResult<Court> {
    let country = c.country;
    let reforms = REFORMS.target().call(m, [country.addr()])?;
    let rules = RoyalRules::read(m, c, reforms)?;
    let show_claim = HAS_MERITOCRACY.target().call(m, [reforms])? as u8 == 0;
    let people = [country.ruler(m)?, country.heir(m)?, country.consort(m)?];
    let member = |role: usize| person(m, c, people[role], role, &rules, show_claim);
    let family = [member(0)?, member(1)?, member(2)?];
    let crown = crown(family[1].as_ref().map(|p| p.age_years), m.i32(m.at(royal::ADULT))?, family[2].is_some());
    let family_tips = royal::family(m, c, people, &family)?;
    let current_focus = m.i32(country.addr() + focus::FOCUS)?;
    let focus = focus::buttons(m, country.addr(), current_focus)?;
    let mut advisors = Vec::new();
    for at in a::seated(m, c)? {
        advisors.push(advisor_tips::capture(m, c, at, true)?)
    }
    let start = advisors.len();
    for at in a::pool(m, c)? {
        advisors.push(advisor_tips::capture(m, c, at, false)?)
    }
    // Equal skills retain the pool's order. Seated advisors keep their places.
    advisors[start..].sort_by_key(|a| std::cmp::Reverse(a.skill_level));
    let seat = |i| advisor_tips::seat(m, c, i);
    let royal = |action| rules.button(m, c, action, family[1].is_some());
    Ok(Court {
        succession: [royal(RoyalAction::Abdicate)?, royal(RoyalAction::Disinherit)?, royal(RoyalAction::Introduce)?],
        extend: royal(RoyalAction::Extend)?,
        support: royal(RoyalAction::Support)?,
        support_dlc: rules.support_dlc,
        heir_crown: crown == Some(Crown::Heir),
        consort_crown: crown == Some(Crown::Consort),
        heir_banner: rules.hereditary,
        consort_banner: HAS_CONSORTS.target().call(m, [reforms])? as u8 != 0,
        show_claim,
        election: if rules.hereditary || rules.monarchy { GameText::empty() } else { election(m, country.addr(), reforms)? },
        absent: if rules.monarchy { [GameText::empty(), local(m, "NO_HEIR")?, local(m, "NO_QUEEN")?] } else { Default::default() },
        no_advisor: local(m, "NO_ADVISOR")?,
        family,
        family_tips,
        current_focus,
        focus,
        advisors: advisors.into_boxed_slice(),
        seats: [seat(0)?, seat(1)?, seat(2)?],
        purchase: local(m, "COUVIEW_PCOST")?,
    })
}

pub(in crate::domain) fn election(m: &Memory, country: usize, reforms: usize) -> GResult<GameText> {
    let when = if m.i32(country + MONARCHISTS)? > 0 {
        local(m, "MONARCHISTS_DURATION")?
    } else if ELECTIONS.target().call(m, [reforms])? as u8 != 0 {
        let years = TERM.target().call(m, [country])? as i32;
        let date = m.i32(country + LAST_ELECTION)?.wrapping_add(years.wrapping_mul(365 * 24));
        text(game_string::written(m, |out| ELECTION_DATE.target().call(m, [&raw const date as usize, out, 0]))?.1)?
    } else {
        return Ok(GameText::empty());
    };
    text([local(m, "NEXT_ELECTION")?.as_bytes(), b": \xa7Y", when.as_bytes(), b"\xa7W\n"].concat())
}

pub(super) fn expand_administration(m: &Memory, c: &Ctx) -> GResult<Action> {
    use eu4_harmony_core_native::objects::{campaign::functions::STATIC_MODIFIERS, RouteOptions};
    let country = c.country.addr();
    let (can, details) = game_string::written(m, |out| EXPAND.target().call(m, [country, out]))?;
    let tip = lines(&[local(m, "EXPAND_ADMINISTRATION")?.as_bytes(), &details])?;
    let written = write("boost_states", Block::new().block("members", Block::new().tag("dummy", c.player.letters())));
    let expand = action(can as u8 != 0, tip, written)?;
    if !expand.enabled {
        return Ok(expand);
    }
    let modifier = m.ptr(STATIC_MODIFIERS.call(m, [])? + ADMINISTRATION)?;
    if modifier == 0 {
        return Err("missing administration modifier".to_string().into());
    }
    let mut cost = 0i32;
    COST.target().call(m, [country, &raw mut cost as usize])?;
    // The formatter takes ownership of the modifier description in its sixth argument.
    let (_, desc) = game_string::with_output(m, |effect| {
        m.call(m.vslot(modifier, crate::economy::STATIC_MODIFIER_DESCRIBE_SLOT)?, &[modifier, effect, 0, 0, 0, RouteOptions::NO_TAG as usize, 0])?;
        game_string::written(m, |out| {
            EXPAND_TEXT.target().call(m, [out, c"EXPAND_ADMINISTRATION_CONFIRM_DESC".as_ptr() as usize, 0, &raw const cost as usize, 0, effect])
        })
    })?;
    Ok(expand.confirmed(local(m, "EXPAND_ADMINISTRATION_CONFIRM_TITLE")?, text(desc)?))
}
