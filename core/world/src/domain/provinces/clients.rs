use super::*;
use crate::{
    domain::CheckedCall,
    scripted_gui::{ScriptedHost, ScriptedHostScope, ScriptedProvince},
};
use eu4_harmony_core_native::{
    game_heap,
    objects::{campaign::functions::SUBJECT_TYPE, Country, NativeString, ValVec, World as NativeWorld},
};

static CITY_GOVERNMENT: CheckedCall<2> = CheckedCall::direct(0x1364667, "e8 74 fc 43 ff", "Trading city government name");
static CITY_DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x13646b2, "e8 09 fd 43 ff", "Trading city government description");
const NAMES: usize = 0x233d8a8;
const KEY: usize = 0x10;
static NEIGHBORS: CheckedCall<4> = CheckedCall::direct(0x13815b9, "e8 02 fd ff ff", "Adjacent client states");
static CAN_CREATE: CheckedCall<1> = CheckedCall::direct(0x1381740, "e8 2b c5 05 ff", "Client state limit");
static DYNASTY: CheckedCall<1> = CheckedCall::direct(0x136412b, "e8 80 88 44 ff", "Ruling dynasty available");
static DEFAULT_NAME: CheckedCall<3> = CheckedCall::direct(0x136436b, "e8 d0 23 e9 fe", "Client state name rule");
static SUBJECT_NAME: CheckedCall<2> = CheckedCall::direct(0x136383e, "e8 7d db 7b ff", "Subject type name");
pub(super) fn points() -> Vec<Point> {
    vec![
        CITY_GOVERNMENT.point(),
        CITY_DESCRIPTION.point(),
        NEIGHBORS.point(),
        CAN_CREATE.point(),
        DYNASTY.point(),
        DEFAULT_NAME.point(),
        SUBJECT_NAME.point(),
        Point::keep(0x1381627, "49 8b 92 c8 0b 00 00", "Client state overlord").uses(&[Country::CLIENT_OVERLORD]),
        Point::keep(0x1364358, "49 81 c0 b8 23 00 00", "Client names in use").uses(&[NativeWorld::CLIENT_NAMES]),
        Point::keep(0x1364364, "48 8b 0d 3d 95 fd 00", "Client name rules").uses(&[NAMES]),
        Point::keep(0x1364370, "48 8d 50 10", "Client name localisation key").uses(&[KEY]),
        Point::keep(0x2b3250, "b8 7d 30 00 00", "Add provinces to client state"),
        Point::keep(0x2b32a7, "ba 33 28 00 00", "Client province key"),
        Point::keep(0x2b333b, "ba 9d 28 00 00", "Client tag key"),
    ]
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientSetup {
    pub title: GameText,
    pub description: GameText,
    pub default_name: GameText,
    pub city_government: GameText,
    pub city_description: GameText,
    pub revolution_available: bool,
    pub own_dynasty_available: bool,
}
impl ClientSetup {
    pub(super) fn trading_city(&mut self, m: &Memory, reform: usize) -> GResult<()> {
        if reform != 0 {
            self.city_government = text(game_string::written(m, |out| CITY_GOVERNMENT.target().call(m, [reform, out]))?.1)?;
            self.city_description = text(game_string::written(m, |out| CITY_DESCRIPTION.target().call(m, [reform, out]))?.1)?;
        }
        Ok(())
    }
    pub(super) fn initial(&self) -> Order {
        Order::CreateClientState { name: None, government: 0, local_dynasty: !self.own_dynasty_available }
    }
    pub(super) fn bytes(&self) -> usize {
        self.title.byte_len() + self.description.byte_len() + self.default_name.byte_len() + self.city_government.byte_len() + self.city_description.byte_len()
    }
}

fn default_name(m: &Memory, ctx: &Ctx, page: &Page) -> GResult<GameText> {
    let scope = ScriptedHostScope::province(page.owner, ScriptedProvince::some(page.province.get()));
    let mut host = ScriptedHost::new(m, scope)?;
    let rules = m.ptr(m.at(NAMES))?;
    if rules != 0 {
        let rule = DEFAULT_NAME.target().call(m, [rules, host.root_scope_addr(), ctx.world.addr() + NativeWorld::CLIENT_NAMES])?;
        if rule != 0 {
            let key = NativeString::from_addr(rule + KEY).unwrap().read(m)?;
            if !key.is_empty() {
                let name = host.expand_localisation_bytes(key.as_slice())?;
                if !name.is_empty() {
                    return Ok(name);
                }
            }
        }
    }
    text(details::province_name(page))
}

fn candidates(m: &Memory, ctx: &Ctx, p: Province, owner: Tag) -> GResult<Vec<Tag>> {
    let mut vector = [0usize; 3];
    let at = vector.as_mut_ptr() as usize;
    let result = NEIGHBORS.target().call(m, [at, owner.0 as usize, p.addr(), 1]).and_then(|_| ValVec::<Tag>::from_addr(at).unwrap().read(m, 32768));
    game_heap::free_vector(m, vector)?;
    let mut tags = result?;
    let culture = p.culture(m)?;
    for tag in ctx.country.subjects().read(m, 32768)? {
        let subject = crate::country(m, ctx, tag)?;
        if subject.client_overlord(m)?.index() == owner.index() && subject.primary_culture(m)? == culture && !tags.iter().any(|t| t.index() == tag.index()) {
            tags.push(tag);
        }
    }
    Ok(tags)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let mut create = false;
    if page.overview.client_allowed {
        let tags = candidates(m, ctx, p, page.owner)?;
        create = CAN_CREATE.target().call(m, [ctx.country.addr()])? as u8 != 0;
        page.overview.client_allowed = create || !tags.is_empty();
        page.client_setup.title = details::name(m, "CS_TOOLTIP")?;
        page.client_setup.description =
            text(game_string::localized_with(m, c"CS_ADD_PROVINCE_DESC".as_ptr() as usize, &[(c"PROVINCE", details::province_name(page))])?)?;
        for tag in tags {
            let name = details::country_name(m, tag)?;
            let kind = SUBJECT_TYPE.call(m, [crate::country(m, ctx, tag)?.addr()])?;
            let subject = if kind == 0 { Vec::new() } else { game_string::written(m, |out| SUBJECT_NAME.target().call(m, [kind, out]))?.1 };
            let tip = text(game_string::localized_with(m, c"CS_ADD_TO_STATE_TIP".as_ptr() as usize, &[(c"NAME", &name)])?)?;
            let title = details::name(m, "CS_CONFIRM_ADD_PROVINCE_TITLE")?;
            let body = text(game_string::localized_with(
                m,
                c"CS_CONFIRM_ADD_PROVINCE_DESC".as_ptr() as usize,
                &[(c"PROVINCE", details::province_name(page)), (c"COUNTRY", &name), (c"SUBJECTTYPE", &subject)],
            )?)?;
            page.publish_choice(Action::AddClientState(tag), tip.into(), Some(Order::AddClientState(tag)), Some(ConfirmPrompt { title, body }));
        }
    }
    if create || page.overview.trading_city == Some(true) {
        page.client_setup.default_name = default_name(m, ctx, page)?;
    }
    if create {
        let owner = ctx.country.addr();
        page.client_setup.revolution_available = crate::flags::GOVERNMENT_FLAG.call(m, [owner])? as u8 != 0;
        page.client_setup.own_dynasty_available = DYNASTY.target().call(m, [crate::domain::REFORMS.target().call(m, [owner])?])? as u8 != 0;
        let title = details::name(m, "CS_NEW_TITLE")?;
        let body = text(game_string::localized_with(m, c"CS_NEW_DESC".as_ptr() as usize, &[(c"PROVINCE", details::province_name(page))])?)?;
        page.publish_choice(Action::CreateClientState, title.clone().into(), Some(page.client_setup.initial()), Some(ConfirmPrompt { title, body }));
    }
    Ok(())
}

pub(super) fn add(m: &Memory, tag: Tag, province: ProvinceId) -> Option<NativeCommand<'_>> {
    let key = |n| crate::commands::type_name(m, n);
    let fields = Block::new().word(&key(0x2833)?, province.get()).tag(&key(0x289d)?, tag.letters());
    NativeCommand::from_written(m, &write(&key(0x307d)?, fields)).ok()
}
