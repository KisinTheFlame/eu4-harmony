//! The displayed choice and its native order share the same identity.
mod controls;
mod formation;
pub(super) mod missions;
pub(super) mod nodes;
pub(super) mod recruit;
pub(super) mod templates;
use super::*;
use crate::{
    commands::{write, Block, NativeCommand},
    domain::CheckedCall,
    Country,
};
use eu4_harmony_core_native::{
    objects::{list, GameSession},
    points::GameFunction,
};
pub use missions::Mission;
pub use nodes::MissionNode;

static DAMAGED: CheckedCall<2> = CheckedCall::direct(0x14670ff, "e8 1c e3 ed fe", "Detach damaged ships");
static UPGRADE: CheckedCall<3> = CheckedCall::direct(0x1482abc, "e8 2f f6 48 ff", "Fleet upgrade eligibility and price");
static ATTACH: CheckedCall<4> = CheckedCall::direct(0x14873fa, "e8 b1 f1 8c ff", "Friendly attachment eligibility");
static TRANSPORTS: CheckedCall<1> = CheckedCall::direct(0x1486438, "e8 33 f9 8b ff", "Count troop ships");
static MARCH: CheckedCall<3> = CheckedCall::direct(0x147da83, "e8 58 2f f0 fe", "Forced march eligibility");
static SPLIT: CheckedCall<2> = CheckedCall::direct(0xd64188, "e8 33 fe ff ff", "Split eligibility");
static MERGE: CheckedCall<4> = CheckedCall::direct(0x13b1603, "e8 58 19 f9 fe", "Merge eligibility");
static DISBAND: CheckedCall<3> = CheckedCall::direct(0x147fc9a, "e8 21 2c ec fe", "Disband eligibility");
static BOARD: CheckedCall<2> = CheckedCall::direct(0x1487146, "e8 25 ed 8c ff", "Transport eligibility");
static BLOCKADE: CheckedCall<3> = CheckedCall::direct(0x145a5d6, "e8 25 ba ee fe", "Detach blockade eligibility");
const MOTHBALL: GameFunction<2> = GameFunction::at(0x90e310);
const SIEGE: GameFunction<3> = GameFunction::at(0x345c60);
// The toolbar restores the caller's stack and tail calls the native predicate.
const SPECIAL: GameFunction<3> = GameFunction::at(0x147e333);
static CATEGORY: CheckedCall<3> = CheckedCall::direct(0x146d4e1, "e8 8a 72 8f ff", "Detach one regiment or ship category");
static SEIZE: CheckedCall<3> = CheckedCall::direct(0x94f5a9, "e8 22 40 9f ff", "Seize colony eligibility");
static BURN: CheckedCall<3> = CheckedCall::direct(0x94f5e4, "e8 f7 46 9f ff", "Burn colony eligibility");
static ATTACK: CheckedCall<3> = CheckedCall::direct(0x94f61f, "e8 cc 4c 9f ff", "Attack natives eligibility");
static SCORCH: CheckedCall<3> = CheckedCall::direct(0x94f65a, "e8 e1 53 9f ff", "Scorch earth eligibility");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xd61900, "b8 d1 29 00 00 c3", "Single regiment or ship transfer order").uses(&[0x29d1]),
        Point::keep(0xd624a0, "b8 55 2e 00 00 c3", "Batch regiment and ship transfer order").uses(&[0x2e55]),
        Point::keep(0xd624e0, "ba d5 29 00 00", "Transferred subunit list").uses(&[0x29d5]),
        Point::keep(0xd620ad, "48 8b 46 10", "Transferred regiment or ship identity").uses(&[Regiment::ID]),
        Point::keep(0x1459bf2, "48 8b 51 20 41 8d 49 01 39 6a 10", "Transfer members of one unit type")
            .uses(&[Regiment::TYPE, eu4_harmony_core_native::objects::UnitType::KIND]),
        SPLIT.point(),
        UPGRADE.point(),
        DAMAGED.point(),
        Point::keep(0x147a247, "c7 43 44 0e 30 00 00", "Upgrade fleet order").uses(&[0x300e]),
        Point::keep(0x1482aac, "ff 50 70", "Fleet for upgrades").uses(&[0x70]),
        MARCH.point(),
        ATTACH.point(),
        CATEGORY.point(),
        Point::keep(SPECIAL, "e9 68 71 ec fe", "Detach special units eligibility"),
        TRANSPORTS.point(),
        Point::keep(0x147da53, "80 b8 01 02 00 00 00", "Forced march status").uses(&[0x201]),
        MERGE.point(),
        DISBAND.point(),
        BOARD.point(),
        BLOCKADE.point(),
        SEIZE.point(),
        BURN.point(),
        ATTACK.point(),
        SCORCH.point(),
        Point::keep(MOTHBALL, "40 53 48 83 ec 60 48 8b da 48 8b 91 e8 00 00 00", "Mothball eligibility"),
        Point::keep(SIEGE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 4c", "Detach siege eligibility"),
    ]
    .into_iter()
    .chain(templates::points())
    .chain(formation::points())
    .chain(controls::points())
    .chain(recruit::points())
    .chain(missions::points())
    .chain(nodes::points())
    .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Reinforce(usize),
    RecruitmentBusy,
    Pick(Mission),
    Area(i32),
    Apply(Mission),
    Target(Mission, i32),
    Retreat { unit: u64, destination: u32 },
    Transfer(u64),
    TransferKind { source: MapUnitId, kind: usize, half: bool },
    Template { index: usize, plan: crate::domain::builders::Composition },
    NewUnit,
    Split,
    ConformToTemplate,
    Merge,
    Disband,
    Consolidate { keep: bool },
    Drill,
    March,
    Embark,
    Attach { target: u64, country: Tag },
    ChooseAttachment,
    Detach,
    AutoTransport,
    Mothball,
    DetachSiege,
    DetachBlockade,
    DetachDamaged,
    Upgrade,
    Stop(Mission),
    DetachSpecial,
    DetachKind(usize),
    Seize,
    Burn,
    Attack,
    Scorch,
    Raid,
    HomeAtWar,
    ForeignArmies,
    Rebel,
    Carpet,
    LandExplore,
    SupplyDepot,
    RefillGarrison,
    AllowAttach,
    GotoSiege,
    DetachObsolete,
    Next,
    Previous,
    Settings,
    Repair,
    Aggression,
    Adjust { index: usize, repair: i32, aggression: i32 },
    FleetMenu,
    Patrol,
    Evade,
    Assign { leader: u64, source: Option<u64> },
    Recruit(usize),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    created: Option<std::sync::Arc<std::sync::OnceLock<MapUnitId>>>,
    /// Complete category in the source unit's own order, including for a half transfer.
    transfer: Box<[u64]>,
    areas: Box<[i32]>,
    targets: Box<[MapUnitId]>,
    action: Action,
    written: GameText,
    previous: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub action: Action,
    pub enabled: bool,
    pub active: bool,
    pub help: GameText,
    pub delayed: GameText,
    pub command: Option<Command>,
    pub confirm: Option<Box<ConfirmPrompt>>,
}
impl Command {
    pub fn transfer_order(&self, half: bool) -> Option<Self> {
        let Action::TransferKind { source, kind, .. } = self.action else { return None };
        if transfer_members(&self.transfer, half).is_empty() {
            return None;
        }
        Some(Self { action: Action::TransferKind { source, kind, half }, ..self.clone() })
    }

    fn validated_transfer<'a>(&self, from: MapUnitId, live: &'a [u64]) -> Option<&'a [u64]> {
        let Action::TransferKind { source, half, .. } = self.action else { return None };
        let members = transfer_members(live, half);
        (source == from && live == &*self.transfer && !members.is_empty()).then_some(members)
    }
    pub fn with_new_unit(mut self, created: std::sync::Arc<std::sync::OnceLock<MapUnitId>>) -> Self {
        self.created = Some(created);
        self
    }
}
impl Choice {
    pub(super) fn bytes(&self) -> usize {
        self.help.byte_len()
            + self.delayed.byte_len()
            + self.confirm.as_ref().map_or(0, |p| size_of::<ConfirmPrompt>() + p.bytes())
            + self.command.as_ref().map_or(0, |c| size_of_val(&*c.areas) + size_of_val(&*c.targets) + size_of_val(&*c.transfer) + c.written.byte_len())
    }
}

type Answer = (usize, Vec<u8>);
struct Menu<'a> {
    m: &'a Memory,
    targets: &'a [MapUnitId],
    entries: &'a mut Vec<Choice>,
}
impl Menu<'_> {
    fn add(&mut self, action: Action, key: &std::ffi::CStr, previous: u64, answer: Answer, written: String) -> GResult<()> {
        self.add_choice(action, key, previous, answer, written, None)
    }
    fn add_choice(
        &mut self,
        action: Action,
        key: &std::ffi::CStr,
        previous: u64,
        answer: Answer,
        written: String,
        confirm: Option<Box<ConfirmPrompt>>,
    ) -> GResult<()> {
        let (ok, reason) = answer;
        let enabled = ok as u8 != 0;
        let mut help = tooltips::localized(self.m, key)?;
        let delayed = if matches!(action, Action::DetachKind(_)) {
            help = [b"\xa7Y".as_slice(), &help, b"\xa7!"].concat();
            let reason = trim(self.m, &reason)?;
            if reason.is_empty() {
                text(game_string::localized_with(self.m, c"DETACH_SUBS_OF_TYPE_DESC".as_ptr() as usize, &[(c"KEY", b"$KEY$")])?)?
            } else {
                reason
            }
        } else {
            tooltips::description(self.m, action, reason)?
        };
        let command = if enabled {
            Some(Command {
                created: None,
                transfer: Box::default(),
                areas: Box::default(),
                action,
                targets: self.targets.into(),
                previous,
                written: text(written.into_bytes())?,
            })
        } else {
            None
        };
        self.entries.push(Choice { action, enabled, active: previous != 0, help: text(help)?, delayed, command, confirm });
        Ok(())
    }
}
fn split(id: u64, count: usize) -> String {
    write("split_unit", Block::new().id("unit", id).word("value", count.div_ceil(2)))
}
fn spend(actor: Tag, unit: u64, category: u32) -> String {
    let power = Block::new().word("data", unit as u32 as i32).word("second", (unit >> 32) as i32).word("category", category).word("skill", 2);
    write("spend_power_command", Block::new().tag("country", actor.letters()).block("power", power))
}
fn consolidate(id: u64, keep: bool) -> String {
    let mut b = Block::new().id("unit", id);
    if keep {
        b = b.block("empty", (0..23).fold(Block::new(), |b, _| b.value("yes")))
    }
    write("consolidate", b)
}
fn toggle(name: &str, key: &str, id: u64, on: bool) -> String {
    let b = Block::new().id("unit", id);
    write(name, if on { b.word(key, "yes") } else { b })
}

pub(super) fn actions(m: &Memory, ctx: &World, owner: Country, u: Unit, id: MapUnitId) -> GResult<Box<[Choice]>> {
    use Action::*;
    let country = owner.addr();
    let mut entries = vec![];
    let menu = &mut Menu { m, targets: &[id], entries: &mut entries };
    menu.entries.push(formation::choice(m, u, id)?);
    let at = u.addr();
    let n = u.regiments().len(m, MAX_ROWS)?;
    let unit = || Block::new().id("unit", id.id);
    for (kind, key) in [c"INFANTRY", c"CAVALRY", c"ARTILLERY", c"HEAVY_SHIP", c"LIGHT_SHIP", c"GALLEY", c"TRANSPORT"].into_iter().enumerate() {
        if (kind < 3) == (id.kind == MapUnitKind::Army) {
            menu.add(
                DetachKind(kind),
                key,
                0,
                game_string::written(m, |t| CATEGORY.target().call(m, [at, kind, t]))?,
                write("detach_subunit", unit().word("type", kind)),
            )?;
        }
    }
    let can = n > 1 && SPLIT.target().call(m, [at, 0])? as u8 != 0;
    menu.add(Split, c"UNIT_SPLIT_HALF", 0, (can as usize, vec![]), split(id.id, n))?;
    let (allowed, reason) = game_string::written(m, |t| DISBAND.target().call(m, [country, at, t]))?;
    let confirm = (allowed as u8 != 0).then(|| confirmations::disband(m, owner, u, id.kind)).transpose()?;
    menu.add_choice(Disband, c"DISBAND_UNIT", 0, (allowed, tooltips::disband(m, u, reason)?), write("disband_unit", unit()), confirm)?;
    menu.entries.push(tooltips::conform(m, ctx, owner, u, id.kind)?);
    if id.kind == MapUnitKind::Army {
        let marching = m.u8(at + 0x201)? != 0;
        menu.add(DetachSpecial, c"UNIT_DETACH_MERC", 0, game_string::written(m, |t| SPECIAL.call(m, [country, at, t]))?, write("detach_merc", unit()))?;
        let allowed = if marching { (1, vec![]) } else { game_string::written(m, |t| MARCH.target().call(m, [country, at, t]))? };
        menu.add(March, c"FORCED_MARCH_TITLE", marching as u64, allowed, write("toggle_force_march", unit()))?;
        let location = u.location(m)?.ok_or_else(|| "missing army province".to_string())?.id(m)?;
        for (action, category, key, check) in [
            (Seize, 10, c"UNIT_SEIZE_COLONY", &SEIZE),
            (Burn, 11, c"BURN_COLONY", &BURN),
            (Attack, 12, c"UNIT_ATTACK_NATIVS", &ATTACK),
            (Scorch, 13, c"SCORCH_EARTH_TITLE", &SCORCH),
        ] {
            menu.add(
                action,
                key,
                location as u64,
                game_string::written(m, |t| check.target().call(m, [country, at, t]))?,
                spend(u.owner(m)?, id.id, category),
            )?;
        }
        let company = u.company(m)? != 0;
        for keep in [false, true] {
            let leave = company || keep;
            let check = m.vslot(at, 0x148)?;
            menu.add(
                Consolidate { keep },
                c"CONSOLIDATE_BUTTON",
                0,
                game_string::written(m, |t| m.call(check, &[at, leave as usize, t]))?,
                consolidate(id.id, leave),
            )?;
        }
        let drilling = movement::current_mission(m, u)? == Some(movement::ArmyMissionKind::Drilling);
        let mut out = 0u8;
        menu.add(
            Drill,
            if drilling { c"DISABLE_ARMY_DRILL" } else { c"ENABLE_ARMY_DRILL" },
            drilling as u64,
            game_string::written(m, |t| movement::MAY_DRILL.call(m, [at, t, std::ptr::from_mut(&mut out) as usize]))?,
            write("drill_army_mission", unit().word("reason", 54)),
        )?;
        let aboard = u.to_transport(m)?;
        menu.add(
            Embark,
            if aboard { c"DISCONNECT_TO_SHIP" } else { c"CONNECT_TO_SHIP" },
            aboard as u64,
            game_string::written(m, |t| BOARD.target().call(m, [at, t]))?,
            toggle("connect_to_ship_command", "do_connect_to_ship", id.id, !aboard),
        )?;
    } else {
        let fleet = m.call(m.vslot(at, 0x70)?, &[at])?;
        let mut price = 0i32;
        let answer = game_string::written(m, |t| UPGRADE.target().call(m, [fleet, std::ptr::from_mut(&mut price) as usize, t]))?;
        let upgrade = crate::commands::type_name(m, 0x300e).ok_or_else(|| "missing fleet upgrade order".to_string())?;
        // The dialog calls the same fleet check with an empty string and zero price.
        let confirm = (answer.0 as u8 != 0).then(|| confirmations::upgrade(m, &answer.1)).transpose()?;
        menu.add_choice(Upgrade, c"UPGRADE_SHIPS", price as u64, answer, write(&upgrade, unit()), confirm)?;
        menu.add(DetachDamaged, c"UNIT_DETACH_DAMAGED", 0, (DAMAGED.target().call(m, [country, at])?, vec![]), write("detach_damaged", unit()))?;
        let off = u.mothballed(m)?;
        menu.add(
            Mothball,
            c"MOTHBALL_TITLE",
            off as u64,
            game_string::written(m, |t| MOTHBALL.call(m, [at, t]))?,
            toggle("mothball_command", "connect_to_ship_command", id.id, !off),
        )?;
        let auto = u.auto_transport(m)?;
        let transports = TRANSPORTS.target().call(m, [at])? as i32;
        let mut reason = vec![];
        if off {
            reason.extend(game_string::localized(m, c"TRADE_MOTHBALLED".as_ptr() as usize)?);
        }
        if transports == 0 {
            if !reason.is_empty() {
                reason.push(b'\n');
            }
            reason.extend(game_string::localized(m, c"AUTO_TRANSPORT_NO_COG".as_ptr() as usize)?);
        }
        menu.add(
            AutoTransport,
            if auto { c"STOP_AUTO_TRANSFER_MODE" } else { c"START_AUTO_TRANSFER_MODE" },
            auto as u64,
            ((!off && transports != 0) as usize, reason),
            write("toggle_auto_transfer", unit()),
        )?;
        menu.add(
            DetachBlockade,
            c"UNIT_DETACH_BLOCKADE",
            0,
            game_string::written(m, |t| BLOCKADE.target().call(m, [country, at, t]))?,
            write("detach_blockade", unit()),
        )?;
    }
    menu.add(DetachSiege, c"UNIT_DETACH_SIEGE", 0, game_string::written(m, |t| SIEGE.call(m, [country, at, t]))?, write("detach_siege", unit()))?;
    controls::choices(m, owner, u, id, &mut entries)?;
    Ok(entries.into_boxed_slice())
}

fn attach_order(source: u64, target: u64) -> String {
    write("attach_unit", Block::new().id("unit", source).id("target", target))
}
pub(super) fn attachments(m: &Memory, u: Unit, id: MapUnitId, entries: &mut Vec<Choice>) -> GResult<()> {
    if let Some(parent) = u.attached_to(m)? {
        let mut menu = Menu { m, targets: &[id], entries };
        return menu.add(Action::Detach, c"UNIT_DETACH", parent.id(m)?, (1, vec![]), write("detach_unit", Block::new().id("unit", id.id)));
    }
    let Some(location) = u.location(m)? else { return Ok(()) };
    let start = entries.len();
    for other in location.units().read(m, movement::MAX_UNITS)? {
        let mut any = 0u8;
        if other == u || ATTACH.target().call(m, [u.addr(), other.addr(), 0, std::ptr::from_mut(&mut any) as usize])? as u8 == 0 {
            continue;
        }
        let Some(target) = movement::identity(m, other)? else { continue };
        if entries.len() - start >= MAX_SELECTED {
            return Err("too many attachment candidates".to_string().into());
        }
        let action = Action::Attach { target: target.id, country: other.owner(m)? };
        let command = Command {
            created: None,
            transfer: Box::default(),
            areas: Box::default(),
            targets: Box::new([id]),
            action,
            previous: location.id(m)? as u64,
            written: text(attach_order(id.id, target.id).into_bytes())?,
        };
        let help = text(game_string::read(m, other.addr() + 0x148)?)?;
        entries.push(Choice { action, help, delayed: GameText::empty(), enabled: true, active: false, command: Some(command), confirm: None });
    }
    let enabled = entries.len() != start;
    let reason = if enabled { vec![] } else { tooltips::red_dash(m, c"NO_TARGETS_TO_ATTACH_TO")? };
    entries.push(Choice {
        confirm: None,
        action: Action::ChooseAttachment,
        help: text(tooltips::localized(m, c"UNIT_ATTACH")?)?,
        delayed: tooltips::description(m, Action::ChooseAttachment, reason)?,
        enabled,
        active: false,
        command: None,
    });
    Ok(())
}

pub(in crate::domain) fn merge_order(ids: &[MapUnitId]) -> String {
    write("merge_units", ids.iter().fold(Block::new(), |order, id| order.id("unit", id.id)))
}

/// Both views check the same list in command order. A refusal may have no text.
pub(in crate::domain) fn merge_refusal(m: &Memory, c: Country, selection: &[(MapUnitId, Unit)]) -> GResult<Option<Vec<u8>>> {
    if selection.len() < 2 {
        return Ok(Some(tooltips::red_dash(m, c"NO_REORGANISE_SINGLE_UNIT")?));
    }
    let mut nodes = vec![[0usize; list::NODE_SIZE / size_of::<usize>()]; selection.len()];
    let mut header = [0usize; list::SIZE / size_of::<usize>()];
    let ptrs: Vec<_> = nodes.iter().map(|n| n.as_ptr() as usize).collect();
    for (i, &(_, u)) in selection.iter().enumerate() {
        nodes[i][list::ITEM / 8] = u.addr();
        nodes[i][list::PREVIOUS / 8] = if i == 0 { 0 } else { ptrs[i - 1] };
        nodes[i][list::NEXT / 8] = ptrs.get(i + 1).copied().unwrap_or(0);
    }
    header[list::HEAD / 8] = ptrs[0];
    header[list::TAIL / 8] = ptrs[ptrs.len() - 1];
    header[list::COUNT / 8] = selection.len();
    let check = |reason| MERGE.target().call(m, [c.addr(), header.as_ptr() as usize, reason, 0]);
    if check(0)? as u8 != 0 {
        return Ok(None);
    }
    let (_, reason) = game_string::written(m, check)?;
    Ok(Some(reason))
}

pub(super) fn merge(m: &Memory, c: Country, selection: &[(MapUnitId, Unit)]) -> GResult<Choice> {
    let ids: Vec<_> = selection.iter().map(|&(id, _)| id).collect();
    let answer = merge_refusal(m, c, selection)?.map_or((1, vec![]), |reason| (0, reason));
    let mut entries = vec![];
    Menu { m, targets: &ids, entries: &mut entries }.add(Action::Merge, c"MERGE_UNITS", 0, answer, merge_order(&ids))?;
    Ok(entries.remove(0))
}

pub(super) fn leaders(m: &Memory, ctx: &World, c: Country, u: Unit, id: MapUnitId, leaders: &mut Vec<Commander>, entries: &mut Vec<Choice>) -> GResult<()> {
    use crate::domain::internal::{self, recruitment::generals};
    if !tooltips::may_choose(m, u)? {
        return Ok(());
    }
    let current = commander(m, u)?.map_or(0, |l| l.id);
    let assign = |leader| write("assign_leader", Block::new().id("leader", leader).id("unit", id.id));
    let mut menu = Menu { m, targets: &[id], entries };
    if let Some(l) = u.leader(m)?.filter(|_| current != 0) {
        menu.add(
            Action::Assign { leader: 0, source: None },
            c"NO_LEADER",
            current,
            game_string::written(m, |t| native_leaders::MAY_LEAVE.call(m, [l.addr(), t]))?,
            assign(0),
        )?;
    }
    for candidate in commanders::eligible(m, c, u, id.kind)? {
        let leader = candidate.row.id;
        let action = Action::Assign { leader, source: candidate.source };
        let command = if candidate.allowed {
            Some(Command {
                created: None,
                transfer: Box::default(),
                action,
                targets: Box::new([id]),
                areas: Box::default(),
                previous: current,
                written: text(assign(leader).into_bytes())?,
            })
        } else {
            None
        };
        menu.entries.push(Choice {
            action,
            enabled: true,
            active: false,
            help: candidate.tip.main,
            delayed: candidate.tip.delayed,
            command,
            confirm: candidate.confirm,
        });
        leaders.push(candidate.row);
    }
    let context = crate::Ctx { country: c, player: u.owner(m)?, date: ctx.date, world: ctx.world, countries: ctx.countries };
    for (index, option) in generals::recruit(m, &context)?.into_iter().chain(generals::royal(m, &context)?).enumerate() {
        let enabled = option.command.is_some();
        let matches_domain = (id.kind == MapUnitKind::Navy) == matches!(index, 1 | 3);
        let action = Action::Recruit(index);
        let command = match option.command {
            Some(internal::Command::Written(written)) if matches_domain => {
                Some(Command { created: None, transfer: Box::default(), areas: Box::default(), targets: Box::new([id]), action, previous: 0, written })
            }
            _ => None,
        };
        menu.entries.push(Choice { action, enabled, active: false, help: option.title, delayed: option.detail, command, confirm: None });
    }
    Ok(())
}

fn transfer_members(ids: &[u64], half: bool) -> &[u64] {
    if half {
        &ids[..ids.len() / 2]
    } else {
        ids
    }
}

fn single_transfer_text(order: &str, field: &str, destination: u64, row: u64) -> String {
    write(order, Block::new().id("unit", destination).id(field, row))
}

fn transfer_text(order: &str, field: &str, destination: u64, rows: &[u64]) -> String {
    use std::fmt::Write;
    let mut line = format!("{order}={{ unit={{ id={} type={} }} {field}={{", (destination >> 32) as i32, destination as i32);
    for &row in rows {
        write!(line, " {{ id={} type={} }}", (row >> 32) as i32, row as i32).unwrap();
    }
    line.push_str(" } }");
    line
}

fn transfer_kind(source: MapUnitId, destination: MapUnitId, rows: &[Subunit], kind: usize) -> Command {
    Command {
        created: None,
        transfer: rows.iter().filter(|row| row.kind == kind).map(|row| row.id).collect(),
        areas: Box::default(),
        targets: Box::new([source, destination]),
        action: Action::TransferKind { source, kind, half: false },
        previous: 0,
        written: GameText::empty(),
    }
}
fn eligible_pair(m: &Memory, source: Unit, destination: Unit) -> GResult<bool> {
    Ok(source != destination
        && source.location(m)?.is_some()
        && source.location(m)? == destination.location(m)?
        && source.battle(m)?.is_none()
        && destination.battle(m)?.is_none()
        && !movement::locked(m, source)?
        && !movement::locked(m, destination)?
        && !movement::retreating(m, source)?
        && !movement::retreating(m, destination)?
        && source.company(m)? == 0
        && destination.company(m)? == 0)
}
pub(super) fn transfers(m: &Memory, selection: &[(MapUnitId, Unit)], cards: &[Card], out: &mut Vec<Choice>) -> GResult<()> {
    let [a, b] = selection else { return Ok(()) };
    if a.0.kind != b.0.kind || !eligible_pair(m, a.1, b.1)? {
        return Ok(());
    }
    let order = crate::commands::type_name(m, 0x29d1).ok_or_else(|| "missing transfer order".to_string())?;
    let field = crate::commands::type_name(m, 0x29d5).ok_or_else(|| "missing sub_unit field".to_string())?;
    let help = text(tooltips::localized(m, c"UNIT_REORG_TRANSFER")?)?;
    let row_help = text(tooltips::localized(m, c"TRANSFER_SUB")?)?;
    let row_delayed = text(tooltips::localized(m, c"TRANSFER_SUB_DRO")?)?;
    for (card, destination) in cards.iter().zip([b.0, a.0]) {
        let kinds = if card.id.kind == MapUnitKind::Army { 0..3 } else { 3..7 };
        for kind in kinds {
            let command = transfer_kind(card.id, destination, &card.rows, kind);
            out.push(Choice {
                action: command.action,
                active: false,
                enabled: true,
                command: Some(command),
                help: help.clone(),
                delayed: GameText::empty(),
                confirm: None,
            });
        }
        for row in &card.rows {
            let action = Action::Transfer(row.id);
            let command = Command {
                created: None,
                transfer: Box::default(),
                areas: Box::default(),
                targets: Box::new([card.id, destination]),
                action,
                previous: 0,
                written: text(single_transfer_text(&order, &field, destination.id, row.id).into_bytes())?,
            };
            out.push(Choice {
                action,
                active: false,
                enabled: true,
                command: Some(command),
                help: row_help.clone(),
                delayed: row_delayed.clone(),
                confirm: None,
            });
        }
    }
    Ok(())
}

pub(in crate::domain) fn checked_unit(m: &Memory, actor: Tag, id: MapUnitId, allow_empty: bool) -> Option<Unit> {
    let holder = eu4_harmony_core_native::objects::army_rva::FIND_ID.call(m, [std::ptr::from_ref(&id.id) as usize]).ok()?;
    let unit = Unit::from_addr(holder.checked_sub(Unit::ID_HOLDER)?)?;
    (movement::identity(m, unit).ok()?? == id && unit.owner(m).ok()? == actor && (allow_empty || unit.regiments().len(m, MAX_ROWS).ok()? > 0)).then_some(unit)
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    if actor.is_none() || actor != ctx.player.acting() {
        return None;
    }
    let actor = actor?;
    let country = crate::country(m, ctx, actor).ok()?;
    let mut units = Vec::with_capacity(command.targets.len());
    for &id in &command.targets {
        let unit = checked_unit(m, actor, id, matches!(command.action, Action::Transfer(_) | Action::TransferKind { .. }))?;
        units.push((id, unit));
    }
    if command.action == Action::NewUnit {
        let [(id, u)] = units.as_slice() else { return None };
        let current = formation::choice(m, *u, *id).ok()?.command?;
        if current.previous != command.previous {
            return None;
        }
        let new = formation::create(m, *u, id.kind).ok()?;
        if let Some(slot) = &command.created {
            slot.set(new.id).ok()?;
        }
        return Some(new.command);
    }
    if let Action::Stop(menu) = command.action {
        let [(id, _)] = units.as_slice() else { return None };
        let kind = match menu {
            Mission::Suppress => movement::ArmyMissionKind::RebelHunt,
            Mission::Siege => movement::ArmyMissionKind::CarpetSiege,
            _ => return None,
        };
        return NativeCommand::cancel_unit_mission(m, ctx, actor, *id, kind).ok();
    }
    if let Action::Retreat { unit, destination } = command.action {
        let [(id, u)] = units.as_slice() else { return None };
        let battle = u.battle(m).ok()??;
        if unit != id.id || battle.settled(m).ok()? || m.u32(battle.addr() + 0x14).ok()? as u64 != command.previous || !combat::may_retreat(m, battle).ok()? {
            return None;
        }
        return retreat(m, ctx, actor, *id, destination);
    }
    let same = |choice: &Choice| choice.command.as_ref() == Some(command);
    let current = match units.as_slice() {
        [(from, source), (to, destination)] if matches!(command.action, Action::Transfer(_) | Action::TransferKind { .. }) => {
            if from.kind != to.kind || !eligible_pair(m, *source, *destination).ok()? || tooltips::reorganize(m, &units).ok()?.is_some() {
                return None;
            }
            let rows = source.regiments().slots(m, MAX_ROWS).ok()?;
            if let Action::TransferKind { kind, .. } = command.action {
                let mut live = Vec::new();
                for row in rows.into_iter().flatten() {
                    if row.r#type(m).ok()??.kind(m).ok()? as usize == kind {
                        live.push(m.u64(row.addr() + Regiment::ID).ok()?);
                    }
                }
                let members = command.validated_transfer(*from, &live)?;
                let order = crate::commands::type_name(m, 0x2e55)?;
                let field = crate::commands::type_name(m, 0x29d5)?;
                return NativeCommand::from_written(m, &transfer_text(&order, &field, to.id, members)).ok();
            }
            let Action::Transfer(row) = command.action else { return None };
            rows.into_iter().flatten().any(|r| m.u64(r.addr() + Regiment::ID) == Ok(row))
        }
        [(id, unit)] if matches!(command.action, Action::Assign { .. } | Action::Recruit(_)) => {
            let mut entries = vec![];
            leaders(m, ctx, country, *unit, *id, &mut vec![], &mut entries).ok()?;
            entries.iter().any(same)
        }
        [(id, unit)] if matches!(command.action, Action::Attach { .. } | Action::Detach) => {
            let mut entries = vec![];
            attachments(m, *unit, *id, &mut entries).ok()?;
            entries.iter().any(same)
        }
        [(id, unit)] if matches!(command.action, Action::Reinforce(_)) => {
            let mut entries = Vec::new();
            recruit::choices(m, country, *unit, *id, &mut entries).ok()?;
            entries.iter().any(same)
        }
        [(id, unit)] if matches!(command.action, Action::Target(..) | Action::Apply(_)) => {
            let (Action::Target(menu, _) | Action::Apply(menu)) = command.action else { return None };
            if menu == Mission::Fleet {
                missions::recheck_stop(m, *unit, *id).as_ref() == Some(command)
            } else if menu.selects_node() {
                let Action::Target(_, index) = command.action else { return None };
                nodes::recheck(m, ctx, *unit, *id, menu, index).as_ref() == Some(command)
            } else if menu.selects_region() || matches!(menu, Mission::Coast | Mission::Circumnavigate) {
                let Action::Target(_, index) = command.action else { return None };
                missions::regions::recheck(m, country, *unit, *id, menu, index).as_ref() == Some(command)
            } else {
                let mut entries = Vec::new();
                missions::choices(m, *unit, *id, Some(menu), &command.areas, &mut entries).ok()?;
                entries.iter().any(same)
            }
        }
        [(id, unit)] => actions(m, ctx, country, *unit, *id).ok()?.iter().any(same),
        [_, _, ..] if command.action == Action::Merge => same(&merge(m, country, &units).ok()?),
        _ => false,
    };
    if !current {
        return None;
    }
    NativeCommand::from_written(m, std::str::from_utf8(command.written.as_bytes()).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transfer_posts_one_batch_in_source_order_and_rejects_a_changed_group() {
        let left = MapUnitId { kind: MapUnitKind::Navy, id: (1 << 32) | 54 };
        let right = MapUnitId { id: (2 << 32) | 54, ..left };
        let ship = |id: u64| (id << 32) | 77;
        let rows = [(6, 8), (3, 1), (6, 5), (6, 3), (6, 4), (6, 7)].map(|(kind, id)| Subunit { id: ship(id), kind, ..Default::default() });
        let group = transfer_kind(left, right, &rows, 6);
        let all = group.transfer_order(false).unwrap();
        let half = group.transfer_order(true).unwrap();
        let ids = [8, 5, 3, 4, 7].map(ship);
        assert_eq!(all.validated_transfer(left, &ids), Some(&ids[..]));
        assert_eq!(&*half.targets, &[left, right]);
        let first = half.validated_transfer(left, &ids).unwrap();
        assert_eq!(first, &ids[..2]);
        assert_eq!(
            transfer_text("transfer_subunits", "sub_unit", half.targets[1].id, first),
            "transfer_subunits={ unit={ id=2 type=54 } sub_unit={ { id=8 type=77 } { id=5 type=77 } } }"
        );
        assert!(half.validated_transfer(right, &ids).is_none());
        assert!(half.validated_transfer(left, &ids[..4]).is_none());
        assert!(half.validated_transfer(left, &[5, 8, 3, 4, 7].map(ship)).is_none());
        let back = transfer_kind(right, left, &rows, 3);
        assert_eq!(&*back.targets, &[right, left]);
        assert!(back.transfer_order(true).is_none());
        assert!(back.transfer_order(false).is_some());
        let empty = transfer_kind(right, left, &rows, 4);
        assert!(empty.transfer_order(true).is_none());
        assert!(empty.transfer_order(false).is_none());
    }

    #[test]
    fn a_single_row_and_a_batch_of_one_use_different_sub_unit_blocks() {
        let destination = (12u64 << 32) | 54;
        let row = (17u64 << 32) | 50;
        assert_eq!(
            single_transfer_text("transfer_subunit", "sub_unit", destination, row),
            "transfer_subunit={ unit={ id=12 type=54 } sub_unit={ id=17 type=50 } }"
        );
        assert_eq!(
            transfer_text("transfer_subunits", "sub_unit", destination, &[row]),
            "transfer_subunits={ unit={ id=12 type=54 } sub_unit={ { id=17 type=50 } } }"
        );
    }

    #[test]
    fn orders_preserve_both_id_words_and_toggle_direction() {
        let id = (12u64 << 32) | 54;
        assert_eq!(attach_order(id, (13u64 << 32) | 54), "attach_unit={ unit={ id=12 type=54 } target={ id=13 type=54 } }");
        assert_eq!(split(id, 9), "split_unit={ unit={ id=12 type=54 } value=5 }");
        assert_eq!(consolidate(id, true).matches("yes").count(), 23);
        assert_eq!(consolidate(id, false), "consolidate={ unit={ id=12 type=54 } }");
        assert!(toggle("mothball_command", "connect_to_ship_command", id, true).contains("connect_to_ship_command=yes"));
        assert!(!toggle("mothball_command", "connect_to_ship_command", id, false).contains("connect_to_ship_command"));
    }
}

#[cfg(test)]
#[test]
fn counts_nested_allocations_once() {
    let army = MapUnitId { kind: MapUnitKind::Army, id: 7 };
    let q = Query {
        selected: Box::new([army]),
        combat: ViewBinding::from_binding(1),
        leaders: true,
        mission: None,
        areas: Box::new([1, 2]),
        basis: Box::new([army, MapUnitId { kind: MapUnitKind::Navy, id: 7 }]),
        cards: Box::new([army]),
    };
    assert_eq!(q.variable_bytes(), 2 * size_of::<i32>() + 4 * size_of::<MapUnitId>());
    let name = GameText::from_bytes(b"test").unwrap();
    let mut page = Snapshot::default();
    assert_eq!(page.variable_bytes(), 0);
    page.selection = q.cards;
    page.close_unit = Tip::new(name.clone(), name.clone());
    page.center_unit = name.clone().into();
    page.select_unit = Tip::new(name.clone(), name.clone());
    page.deselect_all = Tip::new(name.clone(), name.clone());
    page.reorganize = Tip::new(name.clone(), name.clone());
    page.reorg_select = name.clone().into();
    page.reorg_tips[1] = name.clone();
    page.actions = Box::new([Choice {
        confirm: Some(Box::new(ConfirmPrompt { title: name.clone(), body: name.clone() })),
        action: Action::Disband,
        active: false,
        enabled: true,
        help: name.clone(),
        delayed: name.clone(),
        command: Some(Command {
            created: None,
            transfer: Box::new([13, 14, 15]),
            areas: Box::default(),
            action: Action::Disband,
            targets: Box::new([MapUnitId { kind: MapUnitKind::Army, id: 7 }]),
            written: name.clone(),
            previous: 0,
        }),
    }]);
    page.leaders = Box::new([Commander { name: name.clone(), ..Default::default() }]);
    page.battle = Some(Box::new(BattleView {
        location: name.clone(),
        attacker: Side {
            troops: Box::new([Subunit { name: name.clone(), help: name.clone(), delayed: name, ..Default::default() }]),
            formation: Formation { front: Box::new([None, Some(0)]), ..Default::default() },
            ..Default::default()
        },
        ..Default::default()
    }));
    assert_eq!(
        page.variable_bytes(),
        size_of::<MapUnitId>()
            + size_of::<Choice>()
            + size_of::<MapUnitId>()
            + size_of::<Commander>()
            + size_of::<BattleView>()
            + size_of::<Subunit>()
            + 2 * size_of::<Option<usize>>()
            + size_of::<ConfirmPrompt>()
            + 21 * 4
            + 3 * size_of::<u64>()
    );
}

fn retreat<'m>(m: &'m Memory, ctx: &World, actor: Tag, unit: MapUnitId, destination: u32) -> Option<NativeCommand<'m>> {
    let goal = crate::domain::ProvinceId::new(destination)?;
    let order = movement::UnitMove::Direct { unit, shift: false, force_transport: false };
    let movement::MoveOutcome::Command(cmd) = NativeCommand::move_units(m, ctx, actor, goal, &order, |_, _| false, &[]).ok()? else { return None };
    Some(cmd)
}
pub(super) fn retreats(m: &Memory, ctx: &World, b: eu4_harmony_core_native::objects::Battle, number: u32, out: &mut Vec<Choice>) -> GResult<()> {
    let Some(actor) = ctx.player.acting() else { return Ok(()) };
    let provinces = crate::province_array(m, ctx.world)?;
    for side in 0..2 {
        let Some(s) = b.sides().get(m, side)? else { continue };
        for u in s.units().read(m, MAX_ROWS)? {
            if u.owner(m)? != actor || u.battle(m)? != Some(b) {
                continue;
            }
            let Some(id) = movement::identity(m, u)? else { continue };
            let Some(location) = u.location(m)? else { continue };
            let Some(g) = location.geometry(m)? else { continue };
            let name = game_string::read(m, u.addr() + 0x148)?;
            let mut seen = std::collections::BTreeSet::new();
            for edge in g.adjacent().read(m, MAX_SELECTED)? {
                let destination = edge.to(m)? as u32;
                if !seen.insert(destination) || destination == location.id(m)? as u32 {
                    continue;
                }
                let Some(goal) = provinces.get(destination as usize) else { continue };
                let Some(check) = retreat(m, ctx, actor, id, destination) else { continue };
                check.destroy_locally()?;
                let action = Action::Retreat { unit: id.id, destination };
                let mut help = name.clone();
                help.extend(b" - ");
                help.extend(place(m, goal)?.as_bytes());
                out.push(Choice {
                    confirm: None,
                    action,
                    enabled: true,
                    active: false,
                    help: text(help)?,
                    delayed: GameText::empty(),
                    command: Some(Command {
                        created: None,
                        transfer: Box::default(),
                        action,
                        previous: number as u64,
                        written: GameText::empty(),
                        targets: Box::new([id]),
                        areas: Box::default(),
                    }),
                });
                if out.len() >= MAX_ROWS {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}
