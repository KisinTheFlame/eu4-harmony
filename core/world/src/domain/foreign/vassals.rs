//! Countries the player can create from cores, in the game's list order.
use super::{
    countries::{name, INTEREST_LIST},
    dependencies::values::FORMAT_FIXED,
    len, rows, text,
};
use crate::{
    commands::NativeCommand,
    country,
    domain::{governance::cultures::culture, internal::missionaries::PROGRESS_SEPARATOR, CheckedCall, ConfirmPrompt},
    economy::{GameText, MAX_GAME_TEXT_BYTES},
    Country, Ctx, GResult, ProvinceArray, Tag,
};
use eu4_harmony_core_native::{
    game_heap, game_string,
    memory::Memory,
    objects::{list, GameSession, ProvinceGeometry, Religion, ValList},
    points::Point,
};

static CANDIDATES: CheckedCall<2> = CheckedCall::direct(0xf0d36c, "e8 af fd 45 ff", "Countries releasable as vassals");
static MAY_CREATE: CheckedCall<2> = CheckedCall::direct(0xf11b0b, "e8 50 bb 45 ff", "May create vassals");
static KARMA: CheckedCall<3> = CheckedCall::direct(0xede33e, "e8 5d c2 51 ff", "Karma change from released development");
static USES_KARMA: CheckedCall<1> = CheckedCall::direct(0xede372, "e8 d9 02 ba ff", "Show karma in the vassal list");
static RELEASE_DESCRIPTION: CheckedCall<6> = CheckedCall::direct(0xedcf3b, "e8 b0 8f 91 ff", "Name and provinces of a released country");
static RELEASE_RELIGION: CheckedCall<1> = CheckedCall::direct(0xedcf8c, "e8 bf fd 50 ff", "Religion of a released country");
static RELEASE_DETAIL: CheckedCall<4> = CheckedCall::direct(0xedcfaa, "e8 01 b0 1b ff", "Released country's religion or culture");
const RELEASE_CLASS: usize = 0x1c55f40;
const RELEASE_TOKEN: usize = 0x2991;
const ALLOW_HANDOVER: usize = 0x80d;

pub(super) fn points() -> Vec<Point> {
    vec![
        CANDIDATES.point(),
        MAY_CREATE.point(),
        KARMA.point(),
        USES_KARMA.point(),
        RELEASE_DESCRIPTION.point(),
        RELEASE_RELIGION.point(),
        RELEASE_DETAIL.point(),
        Point::keep(0xf0d4e0, "48 8b 59 10 ba 20 00 00 00", "Release each temporary vassal list node").uses(&[list::NEXT, list::NODE_SIZE]),
        Point::keep(0xedd417, "c7 40 44 91 29 00 00", "Release vassal command").uses(&[RELEASE_TOKEN]),
        Point::keep(0xedd426, "48 8d 05 13 8b d7 00 48 89 03 48 89 4b 50 48 89 53 58", "Release command stores the vassal before the overlord")
            .uses(&[RELEASE_CLASS]),
        Point::keep(0xedd4ab, "80 b8 0d 08 00 00 00", "Controller change after creating a vassal").uses(&[ALLOW_HANDOVER]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vassals {
    pub enabled: bool,
    pub entries: Box<[Vassal]>,
}
impl Vassals {
    pub(super) fn bytes(&self) -> usize {
        rows(&self.entries, |v| len(&v.name) + len(&v.provinces) + len(&v.tooltip) + v.confirm.as_ref().map_or(0, ConfirmPrompt::bytes))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vassal {
    pub tag: Tag,
    pub name: GameText,
    pub provinces: GameText,
    pub tooltip: GameText,
    pub confirm: Option<ConfirmPrompt>,
}

// The list owns a game-heap node per tag. Drain it before any country
// formatting, even if collecting the list or reading an item fails.
fn candidates(m: &Memory, source: Country) -> GResult<Vec<Tag>> {
    let mut list = [0usize; list::SIZE / size_of::<usize>()];
    let mut error = CANDIDATES.target().call(m, [source.addr(), list.as_mut_ptr() as usize]).err();
    let mut tags = Vec::new();
    let mut nodes = std::collections::HashSet::new();
    let mut node = list[0];
    while node != 0 {
        if nodes.len() >= 32768 || !nodes.insert(node) {
            return Err("invalid releasable country list".to_string().into());
        }
        let next = m.ptr(node + list::NEXT);
        match m.u64(node + list::ITEM) {
            Ok(value) => tags.push(Tag(value)),
            Err(e) => error = Some(e),
        }
        if let Err(e) = game_heap::delete(m, node, list::NODE_SIZE) {
            error = Some(e);
        }
        node = next?;
    }
    if let Some(e) = error {
        return Err(e.into());
    }
    Ok(tags)
}

#[derive(Default)]
struct Cores {
    count: usize,
    occupied: bool,
    development: i32,
    colored: Vec<u8>,
    plain: Vec<u8>,
}
fn colored(out: &mut Vec<u8>, name: &[u8], occupied: bool) {
    out.extend_from_slice(if occupied { b"\xa7R" } else { b"\xa7Y" });
    out.extend_from_slice(name);
    out.extend_from_slice(b"\xa7!");
}
impl Cores {
    fn push(&mut self, name: &[u8], occupied: bool) {
        let separator: &[u8] = if self.count == 0 { b" " } else { b", " };
        self.colored.extend_from_slice(separator);
        colored(&mut self.colored, name, occupied);
        self.plain.extend_from_slice(separator);
        self.plain.extend_from_slice(name);
        self.occupied |= occupied;
        self.count += 1;
    }

    fn read(m: &Memory, ctx: &Ctx, target: Country, map: ProvinceArray, karma: bool) -> GResult<Self> {
        let mut result = Self::default();
        let capital = ctx.country.capital_id(m)?;
        let cores = ValList::<u32>::from_addr(target.addr() + INTEREST_LIST).ok_or_else(|| "missing vassal cores".to_string())?;
        for id in cores.read(m, map.count)? {
            let p = map.get(id as usize).ok_or_else(|| "invalid vassal province".to_string())?;
            if p.owner(m)?.index() != ctx.player.index() || p.id(m)? == capital {
                continue;
            }
            let geometry = p.geometry(m)?.ok_or_else(|| "missing vassal province name".to_string())?;
            result.push(&game_string::read(m, geometry.addr() + ProvinceGeometry::NAME)?, p.controller(m)?.index() != ctx.player.index());
            if result.colored.len() > MAX_GAME_TEXT_BYTES {
                return Err("vassal province list too long".to_string().into());
            }
            if karma {
                let d = crate::domain::development(m, p)?;
                result.development = result.development.wrapping_add(d.tax).wrapping_add(d.production).wrapping_add(d.manpower);
            }
        }
        Ok(result)
    }

    fn description(&self, m: &Memory, source: Country, karma: bool) -> GResult<GameText> {
        let mut out = if self.count <= 3 {
            let mut label = game_string::localized(m, c"VASSALPROV".as_ptr() as usize)?;
            label.extend_from_slice(&self.colored);
            label
        } else {
            let mut number = Vec::new();
            colored(&mut number, self.count.to_string().as_bytes(), self.occupied);
            game_string::localized_with(m, c"VASSALPROVNUM".as_ptr() as usize, &[(c"NUMBER", &number)])?
        };
        if karma {
            let mut change = 0i32;
            KARMA.target().call(m, [source.addr(), &raw mut change as usize, &raw const self.development as usize])?;
            if change != 0 {
                let magnitude = change.wrapping_abs();
                let mut buf = [0u8; 64];
                FORMAT_FIXED.call(m, [buf.as_mut_ptr() as usize, &raw const magnitude as usize, 0, 0])?;
                let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
                let key = if change > 0 { c"KARMA_INCREASE" } else { c"KARMA_DECREASE" };
                out.push(b' ');
                out.extend(game_string::localized_with(m, key.as_ptr() as usize, &[(c"VAL", &buf[..end])])?);
            }
        }
        text(out)
    }

    // The row's native hover also highlights cores on the live map. Run
    // just its localisation calls and append the same list in core order.
    fn tooltip(&self, m: &Memory, country: &GameText) -> GResult<GameText> {
        let mut out = Vec::new();
        if self.occupied {
            out.extend(game_string::localized(m, c"RELEASE_VASSAL_ALL_PROVS_REQ".as_ptr() as usize)?);
            out.push(b'\n');
        }
        out.extend(game_string::localized_with(m, c"VASSALSELECT".as_ptr() as usize, &[(c"NAME", country.as_bytes())])?);
        out.extend_from_slice(&self.colored);
        text(out)
    }

    fn confirm(&self, m: &Memory, target: Country, country: &GameText) -> GResult<ConfirmPrompt> {
        let mut body = game_string::with_string(m, country.as_bytes(), |name| {
            game_string::with_string(m, &self.plain, |list| {
                game_string::written(m, |out| RELEASE_DESCRIPTION.target().call(m, [out, c"HRE_LEAVE_RELEASE".as_ptr() as usize, 0, name, 0, list]))
                    .map(|(_, body)| body)
            })
        })?;
        let religion = Religion::from_addr(RELEASE_RELIGION.target().call(m, [target.addr()])?).ok_or_else(|| "missing release religion".to_string())?;
        let culture = target.primary_culture(m)?.ok_or_else(|| "missing release culture".to_string())?;
        let separator = game_string::read(m, m.at(PROGRESS_SEPARATOR))?;
        for (key, var, value) in
            [(c"RELEASE_RELIGION", c"RELIGION", religion.addr() + Religion::NAME), (c"RELEASE_CULTURE", c"CULTURE", culture.addr() + culture::NAME)]
        {
            body.extend_from_slice(&separator);
            body.extend(game_string::written(m, |out| RELEASE_DETAIL.target().call(m, [out, key.as_ptr() as usize, var.as_ptr() as usize, value]))?.1);
        }
        body.extend_from_slice(&separator);
        body.extend_from_slice(&separator);
        body.extend(game_string::localized(m, c"RELEASE_REFORMS".as_ptr() as usize)?);
        Ok(ConfirmPrompt { title: text(game_string::localized(m, c"CREATEVASSAL".as_ptr() as usize)?)?, body: text(body)? })
    }
}

pub(super) fn read(m: &Memory, ctx: &Ctx) -> GResult<Vassals> {
    let enabled = MAY_CREATE.target().call(m, [ctx.country.addr(), 0])? as u8 != 0;
    let mut entries = Vec::new();
    if enabled {
        let map = crate::province_array(m, ctx.world)?;
        let religion = ctx.country.state_religion(m)?.ok_or_else(|| "missing state religion".to_string())?;
        let karma = USES_KARMA.target().call(m, [religion.addr()])? as u8 != 0;
        for tag in candidates(m, ctx.country)? {
            let target = country(m, ctx, tag)?;
            let name = name(m, target)?;
            let cores = Cores::read(m, ctx, target, map, karma)?;
            entries.push(Vassal {
                tag,
                provinces: cores.description(m, ctx.country, karma)?,
                tooltip: cores.tooltip(m, &name)?,
                confirm: (!cores.occupied).then(|| cores.confirm(m, target, &name)).transpose()?,
                name,
            });
        }
    }
    Ok(Vassals { enabled, entries: entries.into() })
}

pub(super) fn command<'m>(m: &'m Memory, ctx: &Ctx, tag: Tag, session: GameSession, play_as: bool) -> Option<NativeCommand<'m>> {
    if (play_as && m.u8(session.addr() + ALLOW_HANDOVER).ok()? == 0)
        || MAY_CREATE.target().call(m, [ctx.country.addr(), 0]).ok()? as u8 == 0
        || !candidates(m, ctx.country).ok()?.contains(&tag)
    {
        return None;
    }
    let target = country(m, ctx, tag).ok()?;
    let cores = Cores::read(m, ctx, target, crate::province_array(m, ctx.world).ok()?, false).ok()?;
    if cores.occupied || cores.count == 0 {
        return None;
    }
    NativeCommand::two_countries(m, RELEASE_CLASS, RELEASE_TOKEN as u32, tag, ctx.player).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_cores_keep_game_bytes_order_and_occupation() {
        let mut cores = Cores::default();
        cores.push(b"Labourd", false);
        cores.push(b"Alen\xe7on", true);
        assert!(cores.occupied);
        assert_eq!(cores.count, 2);
        assert_eq!(cores.colored, b" \xa7YLabourd\xa7!, \xa7RAlen\xe7on\xa7!");
        assert_eq!(cores.plain, b" Labourd, Alen\xe7on");
    }

    #[test]
    fn candidate_list_preserves_full_tags_and_frees_each_node() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn supply(first: usize, out: &mut usize) -> usize {
            *out = first;
            first
        }
        extern "C" fn release(node: &mut usize, size: usize) -> usize {
            *node = size;
            0
        }
        let image = Image::new();
        image.function(CANDIDATES.target().rva(), supply as *const ()).function(game_heap::DELETE.rva(), release as *const ());
        let tags = [Tag(u64::from_le_bytes(*b"GAS\0\x07\0\0\x01")), Tag(u64::from_le_bytes(*b"WLS\0\x08\0\0\x01"))];
        let last = Object::new(list::NODE_SIZE).u64(list::ITEM, tags[1].0);
        let first = Object::new(list::NODE_SIZE).u64(list::ITEM, tags[0].0).u64(list::NEXT, last.at() as u64);
        let m = image.memory();
        assert_eq!(candidates(m, Country::from_addr(first.at()).unwrap()).unwrap(), tags);
        for node in [first, last] {
            assert_eq!(m.ptr(node.at()).unwrap(), list::NODE_SIZE);
        }
    }
}
