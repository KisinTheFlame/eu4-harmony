//! The province list includes projects under construction and unbuilt sites.
//! All instance, definition and construction lookups stay on the simulation.
use super::*;
use crate::{
    domain::CheckedCall,
    economy::{localized, Value},
};
use eu4_harmony_core_native::{
    containers,
    objects::{Construction, GreatProject, GreatProjectDef, GreatProjects, PtrVec},
};

mod descriptions;

const LOCAL_PROJECTS: usize = 0x3c8;
const DEFINITIONS: usize = 0x48;
const COUNT: usize = 0x54;
const STRIDE: usize = 0x1d38;
const EXISTS: usize = 0x58;
const UPGRADE: usize = 0x60;
const MOVE_TO_CAPITAL: usize = 0x98;
const KIND: usize = 0x98;
const LIMIT: usize = 10000;

static CONSTRUCTION: CheckedCall<2> = CheckedCall::direct(0x139b26d, "e8 9e 06 68 ff", "First great project construction");
static DATABASE: CheckedCall<0> = CheckedCall::direct(0x139b33c, "e8 bf f6 43 ff", "Great project definitions");
static LOOKUP: CheckedCall<2> = CheckedCall::direct(0x139b3c3, "e8 98 7c 43 ff", "Look up a great project by definition");
static BUILD: CheckedCall<5> = CheckedCall::direct(0x1399ef1, "e8 da aa 43 ff", "Great project build requirements");
static MANPOWER: CheckedCall<2> = CheckedCall::direct(0x139a84c, "e8 9f 52 ec fe", "Manpower boost requirements");
static MONEY: CheckedCall<2> = CheckedCall::direct(0x139aa44, "e8 a7 51 ec fe", "Money boost requirements");

pub(super) fn points() -> Vec<Point> {
    let mut points = descriptions::points();
    points.extend([
        CONSTRUCTION.point(),
        DATABASE.point(),
        LOOKUP.point(),
        BUILD.point(),
        MANPOWER.point(),
        MONEY.point(),
        Point::keep(0x139b2a9, "4c 8b b1 c8 03 00 00 4c 8b a1 d0 03 00 00", "Great projects in province order").uses(&[LOCAL_PROJECTS]),
        Point::keep(0x139b34b, "48 8b 78 48 48 63 40 54 48 69 e8 38 1d 00 00", "Great project database array").uses(&[DEFINITIONS, COUNT, STRIDE]),
        Point::keep(0x1399cda, "ff 52 58", "Great project exists").uses(&[EXISTS]),
        Point::keep(0x1399de2, "ff 50 60", "Great project upgrade requirements").uses(&[UPGRADE]),
        Point::keep(0x1399d9f, "ff 90 98 00 00 00", "Great project move requirements").uses(&[MOVE_TO_CAPITAL]),
        Point::keep(0x1399ace, "48 8b 88 88 00 00 00", "Great project builder").uses(&[Construction::BUILDER]),
        Point::keep(0x1399ae6, "48 39 88 80 00 00 00", "Great project construction definition").uses(&[Construction::MAKES]),
        Point::keep(0x1399b36, "6b 47 30 64", "Great project progress").uses(&[Construction::PROGRESS]),
        Point::keep(0x1398569, "0f b6 8b 98 00 00 00", "Great project construction kind").uses(&[KIND]),
        Point::keep(0x13986dd, "ff 90 b8 00 00 00", "Great project completion for cancellation").uses(&[construction::COMPLETION]),
        Point::keep(0x13986ee, "8b 0d 68 53 fa 00", "Great project refund threshold").uses(&[prompts::REFUND_THRESHOLD]),
        Point::keep(0x1398a89, "48 8b 4a 38", "Province of the canceled project").uses(&[Construction::PROVINCE]),
        Point::keep(0x1397819, "41 c7 41 44 65 3b 00 00", "Construct great project command"),
        Point::keep(0x1397783, "41 c7 41 44 64 3b 00 00", "Upgrade great project command"),
        Point::keep(0x1398af9, "c7 43 44 68 3b 00 00", "Cancel great project command"),
        Point::keep(0x13983a3, "c7 43 44 69 3b 00 00", "Boost great project command"),
    ]);
    points
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boost {
    Manpower,
    Money,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRow {
    pub name: GameText,
    pub sprite: GameText,
    pub picture: Tip,
    pub present: bool,
    pub tier: Option<u8>,
    pub tiers: [Tip; 4],
    pub build: Option<Action>,
    pub relocate: Option<Action>,
    pub money: Option<Action>,
    pub manpower: Option<Action>,
    pub progress: Option<ProgressBar>,
}

impl ProjectRow {
    pub(super) fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.sprite.byte_len()
            + self.picture.bytes()
            + self.tiers.iter().map(Tip::bytes).sum::<usize>()
            + self.progress.as_ref().map_or(0, |bar| bar.tip.bytes() + bar.cancel_tip.byte_len())
    }
}

struct Site<'a> {
    m: &'a Memory,
    ctx: &'a Ctx,
    province: Province,
    manager: GreatProjects,
    construction: Option<Construction>,
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, province: Province, page: &mut Page) -> GResult<()> {
    let Some(manager) = ctx.world.great_projects(m)? else { return Ok(()) };
    let construction = Construction::from_addr(CONSTRUCTION.target().call(m, [province.addr(), 8])?);
    let building = construction.map(|c| c.makes(m)).transpose()?.and_then(GreatProjectDef::from_addr);
    let site = Site { m, ctx, province, manager, construction };
    let local = PtrVec::<GreatProjectDef>::from_addr(province.addr() + LOCAL_PROJECTS).unwrap().read(m, LIMIT)?;
    let database = DATABASE.target().call(m, [])?;
    if database == 0 {
        return Ok(());
    }
    let data = m.ptr(database + DEFINITIONS)?;
    let count = containers::bounded(m.i32(database + COUNT)?, LIMIT)?;
    if data == 0 {
        return Ok(());
    }
    // 0x139b1d0 orders the active construction first, then local projects,
    // then available sites in database order. An unaffordable site still
    // appears. Only the button check includes the cost.
    let candidates = building.into_iter().chain(local.iter().copied().filter(|&d| Some(d) != building));
    for def in candidates {
        let Some(offset) = def.addr().checked_sub(data) else { continue };
        if offset.is_multiple_of(STRIDE) && offset / STRIDE < count {
            site.row(page, def, (offset / STRIDE) as u32, local.contains(&def))?;
        }
    }
    for index in 0..count {
        let def = GreatProjectDef::from_addr(data + index * STRIDE).unwrap();
        if Some(def) == building || local.contains(&def) {
            continue;
        }
        // This check also calls the instance's enabled and existence slots.
        if BUILD.target().call(m, [def.addr(), ctx.country.addr(), province.addr(), 0, 1])? as u8 != 0 {
            site.row(page, def, index as u32, false)?;
        }
    }
    Ok(())
}

impl Site<'_> {
    fn row(&self, page: &mut Page, def: GreatProjectDef, index: u32, present: bool) -> GResult<()> {
        let Self { m, ctx, province, .. } = *self;
        let Some(project) = GreatProject::from_addr(LOOKUP.target().call(m, [self.manager.addr(), def.addr()])?) else { return Ok(()) };
        if project.definition(m)? != Some(def) {
            return Ok(());
        }
        let key = def.key().key(m)?;
        let name = text(game_string::read(m, def.addr() + prompts::PROJECT_NAME)?)?;
        let exists = m.call(m.vslot(project.addr(), EXISTS)?, &[project.addr()])? as u8 != 0;
        let mut row = ProjectRow {
            sprite: text([b"GFX_great_project_".as_slice(), key.as_bytes()].concat())?,
            picture: self.picture(project, &name)?,
            name,
            present,
            tier: None,
            tiers: Default::default(),
            build: None,
            relocate: None,
            money: None,
            manpower: None,
            progress: None,
        };
        let mut active = None;
        if let Some(c) = self.construction {
            if c.makes(m)? == def.addr() && c.builder(m)?.index() == ctx.player.index() && c.province(m)? == Some(province) {
                active = Some(c);
                let kind = m.u8(c.addr() + KIND)?;
                let refund = prompts::refund(construction::completion(m, c)?, m.i32(m.at(prompts::REFUND_THRESHOLD))?);
                let cancel = Action::CancelProject { index, start: c.start(m)?, kind, refund };
                let prompt = self.cancel_prompt(def, c, kind, refund, &row.name, page)?;
                let tip = self.cancel_tip(c)?;
                row.progress = Some(ProgressBar {
                    action: cancel,
                    percent: construction::percent(c.progress(m)?),
                    icon: 0,
                    tip: self.progress_tip(c)?,
                    cancel_tip: tip.main.clone(),
                });
                page.offer(cancel, tip, Some(order(cancel, &key, page.province, ctx.player)), Some(prompt))?;
            }
        }
        if !exists {
            let build = Action::BuildProject(index);
            row.build = Some(build);
            let allowed = BUILD.target().call(m, [def.addr(), ctx.country.addr(), province.addr(), 0, 0])? as u8 != 0;
            let written = allowed.then(|| order(build, &key, page.province, ctx.player));
            let prompt = allowed.then(|| self.build_prompt(def, &row.name, page)).transpose()?;
            page.offer(build, self.build_tip(def)?, written, prompt)?;
        } else {
            let tier = project.tier(m)?;
            row.tier = Some(tier);
            row.tiers = self.tier_tips(def, tier, present)?;
            // A project being moved can be listed outside its home province.
            let home = crate::province_array(m, ctx.world)?.get(project.province(m)? as usize);
            if let Some(home) = home {
                let owner = home.owner(m)?.index();
                if owner == ctx.player.index() || ctx.country.subjects().read(m, 4096)?.iter().any(|s| s.index() == owner) {
                    let upgrade = Action::Upgrade(index, tier);
                    row.build = Some(upgrade);
                    let allowed = m.call(m.vslot(project.addr(), UPGRADE)?, &[project.addr(), ctx.country.addr(), 0, 0])? as u8 != 0;
                    let written = allowed.then(|| order(upgrade, &key, page.province, ctx.player));
                    let prompt = allowed.then(|| prompts::upgrade(m, ctx, page, project, def)).transpose()?;
                    let tip = if present { self.upgrade_tip(project)? } else { self.build_tip(def)? };
                    page.offer(upgrade, tip, written, prompt)?;
                    if let Some(capital) = ctx.country.capital(m)? {
                        if capital != home {
                            let destination = ProvinceId::new(capital.id(m)? as u32).ok_or_else(|| "missing capital ID".to_string())?;
                            let relocate = Action::Move(index, tier);
                            row.relocate = Some(relocate);
                            let allowed =
                                m.call(m.vslot(project.addr(), MOVE_TO_CAPITAL)?, &[project.addr(), ctx.country.addr(), capital.addr(), 0, 0])? as u8 != 0;
                            let written = allowed.then(|| order(relocate, &key, destination, ctx.player));
                            let prompt = allowed.then(|| prompts::move_to_capital(m, capital, def)).transpose()?;
                            let tip = if present { self.move_tip(project, capital)? } else { Tip::default() };
                            page.offer(relocate, tip, written, prompt)?;
                        }
                    }
                    row.manpower = Some(self.boost(page, index, &key, active, Boost::Manpower)?);
                    row.money = Some(self.boost(page, index, &key, active, Boost::Money)?);
                }
            }
        }
        page.projects.push(row);
        Ok(())
    }

    fn boost(&self, page: &mut Page, index: u32, key: &str, active: Option<Construction>, payment: Boost) -> GResult<Action> {
        let m = self.m;
        let start = active.map(|c| c.start(m)).transpose()?;
        let ordinary = Action::BoostProject { index, start, payment, shift: false };
        let (allowed, reason) = if let Some(c) = active {
            let check = match payment {
                Boost::Manpower => &MANPOWER,
                Boost::Money => &MONEY,
            };
            let (allowed, reason) = game_string::written(m, |out| check.target().call(m, [c.addr(), out]))?;
            (allowed as u8 != 0, text(reason)?)
        } else {
            (false, localized(m, c"CANNOT_BOOST_PROGRESS_NO_CONSTRUCTION", [])?)
        };
        let prices = descriptions::Prices::read(m, payment)?;
        let tip = Tip::new(prices.tip(m)?, reason);
        let written = allowed.then(|| order(ordinary, key, page.province, page.actor));
        let prompt = allowed.then(|| prices.prompt(m, false)).transpose()?;
        page.offer(ordinary, tip, written, prompt)?;
        if allowed {
            let shifted = Action::BoostProject { index, start, payment, shift: true };
            page.offer(shifted, Tip::default(), Some(order(shifted, key, page.province, page.actor)), Some(prices.prompt(m, true)?))?;
        }
        Ok(ordinary)
    }
}

fn order(action: Action, key: &str, target: ProvinceId, actor: Tag) -> String {
    let project = Block::new().quoted("great_projects", key).word("province", target.get());
    let actor = actor.letters();
    let (verb, fields) = match action {
        Action::BuildProject(_) => ("constructgreatproject", project),
        Action::Move(..) => ("move_great_project", project),
        Action::Upgrade(..) => ("upgrade_great_project", project),
        Action::BoostProject { payment, shift, .. } => {
            let kind = u8::from(payment == Boost::Money) + 2 * u8::from(shift);
            ("boost_great_project", project.word("type", kind))
        }
        Action::CancelProject { .. } => {
            return write("cancel_great_project", Block::new().tag("country", actor).word("province", target.get()).quoted("great_projects", key));
        }
        _ => unreachable!("only project actions have project orders"),
    };
    write(verb, fields.tag("builder", actor))
}
