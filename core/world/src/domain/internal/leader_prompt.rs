//! Both recruitment surfaces ask the simulation for one confirmation at a
//! time. The dialog rolls a private generator, never the campaign generator.
use super::{
    ancestors::MONARCH_ID, leaders, localized, recruitment::generals, text, Command, Ctx, GResult, GameText, Memory, NativeCommand, Point, Tag, World,
};
use crate::{
    commands::{movement::SETTING, write, Block},
    domain::{development::DRILLING, units, CheckedCall, MapUnitId, MapUnitKind},
    economy::{
        localized as fill,
        Value::{Integer, Text},
    },
};
use eu4_harmony_core_native::{
    game_string, game_text,
    objects::campaign::globals::{SEED, SEEDED},
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::atomic::{AtomicU64, Ordering},
};

static FIXED_SEED: AtomicU64 = AtomicU64::new(0);

/// Overrides the wall-clock fallback seed when `SEEDED` is unset (`fixed-rng-seed`).
pub fn set_fixed_seed(seed: Option<u32>) {
    let raw = seed.map_or(0, |s| (1u64 << 32) | u64::from(s));
    FIXED_SEED.store(raw, Ordering::Release);
}

fn fixed_seed() -> Option<u32> {
    let raw = FIXED_SEED.load(Ordering::Acquire);
    ((raw >> 32) != 0).then_some(raw as u32)
}

static INIT: CheckedCall<2> = CheckedCall::direct(0x144ad5e, "e8 ed c1 07 00", "Seed the leader dialog's random generator");
static STEP: CheckedCall<1> = CheckedCall::direct(0x144adaa, "e8 01 c4 07 00", "Draw from the leader dialog's random generator");
static SEX: CheckedCall<2> = CheckedCall::direct(0x144adbb, "e8 90 95 ec fe", "Roll the leader's sex");
static NAME: CheckedCall<8> = CheckedCall::direct(0x144ae35, "e8 56 8f ec fe", "Generate a country's leader name");
const PRESTIGE: usize = 0x233f840;
const INDEX: usize = 0x9c0;
const ATTEMPTS: usize = 50;

pub(super) fn points() -> Vec<Point> {
    vec![
        INIT.point(),
        STEP.point(),
        SEX.point(),
        NAME.point(),
        Point::keep(0x144ad3f, "44 38 25 7a d4 f0 00 74 08 8b 15 76 d4 f0 00", "Use a fixed seed for leader names").uses(&[SEEDED, SEED]),
        Point::keep(0x14c6fb6, "c7 83 c0 09 00 00 00 00 00 00", "Random generator cursor after the state array").uses(&[INDEX]),
        Point::keep(0x144ad2e, "44 89 a5 60 09 00 00 c7 85 64 09 00 00 01 00 00 00", "Leader generator cursor and final word"),
        Point::keep(0x144af49, "83 ff 32", "Retry a repeated leader name").uses(&[ATTEMPTS]),
        Point::keep(0x144b1ca, "8b 05 70 46 ef 00", "Prestige for converting a consort").uses(&[PRESTIGE]),
        Point::keep(0x144b740, "80 3d dd 47 ef 00 00", "Leader naming DLC switch").uses(&[DRILLING]),
        Point::keep(0x144b684, "e8 67 09 42 ff", "Leader confirmation effect list"),
        Point::keep(0xb815bd, "e8 2e aa ce ff", "Military tooltip uses the same leader effect list"),
        Point::keep(0x30750f, "c7 40 44 c1 28 00 00", "Create leader command token"),
        Point::keep(0x86d4c6, "ba ba 28 00 00", "Create leader kind key"),
        Point::keep(0x86d53c, "ba 6a 2b 00 00", "Create leader sex key"),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Request {
    // Four recruit buttons followed by ruler, heir and consort.
    index: usize,
    unit: Option<MapUnitId>,
    previous: u64,
    clicked: u32,
}

fn fingerprint(name: &[u8]) -> u64 {
    let mut hash = DefaultHasher::new();
    name.hash(&mut hash);
    hash.finish()
}

impl Request {
    pub fn new(index: usize, unit: Option<MapUnitId>) -> Option<Self> {
        (index < 7 && unit.is_none_or(|u| (u.kind == MapUnitKind::Navy) == matches!(index, 1 | 3))).then(|| Self {
            index,
            unit,
            previous: fingerprint(&[]),
            clicked: 0,
        })
    }

    // Use the instant of the click for every evaluation of the same demand.
    pub fn at_click(self, time: std::time::SystemTime) -> Self {
        Self { clicked: time.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as u32, ..self }
    }

    pub fn reroll(self, previous: &[u8]) -> Self {
        Self { previous: fingerprint(previous), ..self }
    }

    fn kind(self) -> usize {
        self.index.min(4)
    }

    fn naming(self, m: &Memory) -> GResult<bool> {
        Ok(self.kind() != 4 && SETTING.call(m, [m.at(DRILLING)])? as u8 != 0)
    }

    fn available(self, m: &Memory, ctx: &Ctx) -> GResult<bool> {
        if self.unit.is_some_and(|id| units::checked_unit(m, ctx.player, id, false).is_none()) {
            return Ok(false);
        }
        Ok(self.kind() == 4 || leaders::CAN_RECRUIT.call(m, [ctx.country.addr(), self.kind()])? as u8 != 0)
    }

    fn royal(self, m: &Memory, ctx: &Ctx) -> GResult<Option<Royal>> {
        let person = match self.index {
            4 => ctx.country.ruler(m)?,
            5 => ctx.country.heir(m)?,
            6 => ctx.country.consort(m)?,
            _ => return Ok(None),
        };
        let Some(person) = person else { return Ok(None) };
        let Some(Command::Written(order)) = generals::royal(m, ctx)?[self.index - 4].command.take() else { return Ok(None) };
        Ok(Some(Royal { id: m.u64(person.addr() + MONARCH_ID)?, order }))
    }
}

struct Royal {
    id: u64,
    order: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub title: GameText,
    pub description: GameText,
    pub random_tip: GameText,
    pub name_tip: GameText,
    pub order: Order,
}

impl Form {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>() + self.title.byte_len() + self.description.byte_len() + self.random_tip.byte_len() + self.name_tip.byte_len() + self.order.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    request: Request,
    royal: Option<u64>,
    pub name: Option<GameText>,
    female: bool,
}

impl Order {
    pub fn request(&self) -> Request {
        self.request
    }

    pub(super) fn bytes(&self) -> usize {
        self.name.as_ref().map_or(0, GameText::byte_len)
    }

    fn recruit(&self, tag: [u8; 3]) -> Option<String> {
        let kind = self.request.kind();
        if kind == 4 {
            return None;
        }
        let name = self.name.as_ref().map_or(&[][..], GameText::as_bytes);
        if name.iter().any(|b| matches!(b, b'"' | 0 | b'\r' | b'\n')) {
            return None;
        }
        // 0x86d580 reads "leader" and "is_female" on this command.
        Some(write(
            "create_leader",
            Block::new()
                .tag("country", tag)
                .word("leader", kind)
                .quoted("name", game_text::to_utf8(name))
                .word("is_female", if self.female { "yes" } else { "no" }),
        ))
    }

    pub(super) fn build<'m>(&self, m: &'m Memory, world: &World, actor: Tag) -> Option<NativeCommand<'m>> {
        let ctx = Ctx { player: actor, country: crate::country(m, world, actor).ok()?, world: world.world, countries: world.countries, date: world.date };
        if !self.request.available(m, &ctx).ok()? || self.request.naming(m).ok()? != self.name.is_some() {
            return None;
        }
        if let Some(id) = self.royal {
            let royal = self.request.royal(m, &ctx).ok()??;
            if royal.id != id {
                return None;
            }
            return NativeCommand::from_written(m, std::str::from_utf8(royal.order.as_bytes()).ok()?).ok();
        }
        NativeCommand::from_written(m, &self.recruit(actor.letters())?).ok()
    }
}

fn roll(m: &Memory, ctx: &Ctx, request: Request) -> GResult<Roll> {
    let seed = if m.u8(m.at(SEEDED))? != 0 {
        m.u32(m.at(SEED))?
    } else if let Some(fixed) = fixed_seed() {
        fixed
    } else {
        request.clicked
    };
    let mut state = [0u32; INDEX / 4 + 2];
    state[INDEX / 4 + 1] = 1;
    let rng = state.as_mut_ptr() as usize;
    INIT.target().call(m, [rng, seed as usize])?;
    let next = || STEP.target().call(m, [rng]);
    let c = ctx.country.addr();
    let mut female = SEX.target().call(m, [c, next()?])? as u8;
    let mut name = Vec::new();
    for _ in 0..ATTEMPTS {
        let first = next()?;
        let last = next()?;
        let initial = female;
        name = game_string::with_output(m, |surname| {
            game_string::written(m, |out| NAME.target().call(m, [c, out, first, last, &raw mut female as usize, surname, 0, initial as usize]))
        })?
        .1;
        if fingerprint(&name) != request.previous {
            break;
        }
    }
    Ok(Roll { name: text(name)?, female: female != 0 })
}

struct Roll {
    name: GameText,
    female: bool,
}

fn description(m: &Memory, ctx: &Ctx, request: Request, roll: Option<&Roll>) -> GResult<GameText> {
    let key = [
        c"CONFIRM_LEADER_DESC_GENERAL",
        c"CONFIRM_LEADER_DESC_ADMIRAL",
        c"CONFIRM_LEADER_DESC_CONQ",
        c"CONFIRM_LEADER_DESC_EXPLORER",
        c"CONFIRM_LEADER_DESC_RULER",
        c"CONFIRM_LEADER_DESC_HEIR",
        c"CONFIRM_LEADER_DESC_CONSORT",
    ][request.index];
    let head = match request.index {
        6 => fill(m, key, [(c"PRESTIGE", Integer(m.i32(m.at(PRESTIGE))?))])?,
        4 | 5 => fill(m, key, [])?,
        kind => {
            let cost = leaders::POWER_COST.call(m, [ctx.player.0 as usize, leaders::LEADER_SPENDING + kind, 0, 0])? as i32;
            fill(m, key, [(c"COST", Integer(cost))])?
        }
    };
    // 0xb814c0 describes the same 0x86bff0 list in the same country scope.
    // It only adds a line break for nonempty effects. 0x144b000 always does.
    let mut body = generals::effects(m, ctx, request.kind(), &[])?;
    if body.is_empty() {
        body.push(b'\n');
    }
    let mut result = head.into_bytes();
    result.extend(body);
    if let Some(roll) = roll {
        let pronoun = localized(m, if roll.female { "CAP_S_F_PRONOUN" } else { "CAP_S_M_PRONOUN" })?;
        result.push(b'\n');
        result.extend_from_slice(fill(m, c"NAME_LEADER_DESCRIPTION", [(c"PRONOUN", Text(pronoun.as_bytes()))])?.as_bytes());
    }
    text(result)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, request: Request) -> GResult<Option<Form>> {
    if !request.available(m, ctx)? {
        return Ok(None);
    }
    let royal = request.royal(m, ctx)?.map(|r| r.id);
    if request.kind() == 4 && royal.is_none() {
        return Ok(None);
    }
    let generated = request.naming(m)?.then(|| roll(m, ctx, request)).transpose()?;
    let tip = |key| if generated.is_some() { localized(m, key) } else { Ok(GameText::empty()) };
    Ok(Some(Form {
        title: localized(m, "CONFIRM_LEADER_TITLE")?,
        description: description(m, ctx, request, generated.as_ref())?,
        random_tip: tip("ND_RANDOM_NAME")?,
        name_tip: tip("LEADER_NAME")?,
        order: Order { request, royal, female: generated.as_ref().is_some_and(|r| r.female), name: generated.map(|r| r.name) },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Country, CountryTable, NativeWorld};
    use eu4_harmony_core_native::test_image::Image;

    #[test]
    fn naming_uses_a_private_seed_and_retries_matching_names_without_rerolling_sex() {
        extern "C" fn init(cursor: &mut u32, seed: u32) -> usize {
            *cursor = seed;
            0
        }
        extern "C" fn step(cursor: &mut u32) -> usize {
            *cursor += 1;
            *cursor as usize
        }
        extern "C" fn female(_: usize, n: usize) -> usize {
            usize::from(n == 41)
        }
        extern "C" fn name(_: usize, out: usize, first: usize, last: usize, sex: &mut u8, _: usize, mode: usize, initial: usize) -> usize {
            let value: &[u8] = match (first, last, *sex, mode, initial) {
                (42, 43, 1, 0, 1) => b"Marie",
                (44, 45, 1, 0, 1) => b"Jeanne",
                _ => b"?",
            };
            unsafe { game_string::set_inline(out as *mut u8, value) };
            out
        }
        extern "C" fn enabled(at: &u8) -> usize {
            usize::from(*at)
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image
            .i32(SEEDED, 1)
            .i32(SEED, 40)
            .i32(DRILLING, 0)
            .function(SETTING.rva(), enabled as *const ())
            .function(INIT.target().rva(), init as *const ())
            .function(STEP.target().rva(), step as *const ())
            .function(SEX.target().rva(), female as *const ())
            .function(NAME.target().rva(), name as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let m = image.memory();
        let ctx = Ctx {
            country: Country::from_addr(1).unwrap(),
            world: NativeWorld::from_addr(1).unwrap(),
            countries: CountryTable::from_addr(1).unwrap(),
            player: Tag(0x415246),
            date: 0,
        };
        let request = Request::new(0, None).unwrap();
        assert!(!request.naming(m).unwrap());
        image.i32(DRILLING, 1);
        for i in 0..7 {
            assert_eq!(Request::new(i, None).unwrap().naming(m).unwrap(), i < 4);
        }
        let first = roll(m, &ctx, request).unwrap();
        assert!(first.female);
        assert_eq!(first.name.as_bytes(), b"Marie");
        image.i32(SEEDED, 0);
        set_fixed_seed(None);
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(40);
        let second = roll(m, &ctx, request.reroll(first.name.as_bytes()).at_click(at)).unwrap();
        assert!(second.female);
        assert_eq!(second.name.as_bytes(), b"Jeanne");
        set_fixed_seed(Some(40));
        let fixed = roll(m, &ctx, request.at_click(std::time::UNIX_EPOCH)).unwrap();
        set_fixed_seed(None);
        assert_eq!(fixed.name.as_bytes(), b"Marie");
    }

    #[test]
    fn the_picker_only_offers_the_right_leader_kinds_and_royals_keep_their_role() {
        let unit = |kind| Some(MapUnitId { kind, id: 1 });
        for i in 0..7 {
            let naval = matches!(i, 1 | 3);
            assert_eq!(Request::new(i, unit(MapUnitKind::Navy)).is_some(), naval);
            assert_eq!(Request::new(i, unit(MapUnitKind::Army)).is_some(), !naval);
            assert_eq!(Request::new(i, None).unwrap().kind(), i.min(4));
        }
        assert!(Request::new(7, None).is_none());
    }

    #[test]
    fn confirmation_preserves_game_text_sex_and_command_keys() {
        let mut order = Order { request: Request::new(3, None).unwrap(), royal: None, name: None, female: false };
        assert_eq!(order.recruit(*b"FRA").unwrap(), r#"create_leader={ country="FRA" leader=3 name="" is_female=no }"#);
        order.name = Some(text(game_text::from_str("Éléonore 李")).unwrap());
        order.female = true;
        assert_eq!(order.recruit(*b"FRA").unwrap(), r#"create_leader={ country="FRA" leader=3 name="Éléonore 李" is_female=yes }"#);
        order.name = Some(text(b"bad\"name".to_vec()).unwrap());
        assert!(order.recruit(*b"FRA").is_none());
        order.request = Request::new(4, None).unwrap();
        assert!(order.recruit(*b"FRA").is_none());
    }
}
