//! Country pages evaluated with the simulation's world access. Native handles
//! stay within evaluation. The GUI receives text, identities and explicit orders.
use crate::{
    commands::{DecisionSeed, NativeCommand},
    economy::GameText,
    Ctx, GResult, ScriptedControlName, Tag, World,
};
pub use eu4_harmony_core_domain::internal::{
    Category, Choice, Command, Conversion, Decisions, Entry, Faction, Military, MissionTarget, Query, Religion, Snapshot, Stability,
};
use eu4_harmony_core_native::{game_string, memory::Memory, objects::GameSession, points::Point};
use std::ffi::CString;
use {ancestors::PickExt, aspects::ChangeExt, leader_prompt::OrderExt as _, rebels::OrderExt as _};

// The capability registry still calls each shared points() exactly once.
pub use decisions::points as decisions_points;
pub use denominations::points as denominations_points;
pub use faith::points as faith_points;
pub use leaders::points as leaders_points;
pub use missionaries::points as missionaries_points;
pub use missions::points as missions_points;
pub use naval_doctrines::points as naval_doctrines_points;
pub use piety::points as piety_points;
pub use policies::points as policies_points;
pub use stability::points as stability_points;
pub mod ancestors;
pub mod aspects;
mod conversion;
pub(in crate::domain) mod council;
pub mod decisions;
pub mod denominations;
pub mod faith;
mod faith_stats;
pub(in crate::domain) mod highlights;
pub mod shinto;
pub use faith_stats::SubModifier;
pub(in crate::domain) mod scales;
pub use scales::{Gauge, Kind as GaugeKind};
mod forces;
mod forts;
pub use forts::Forts;
pub mod leader_prompt;
pub mod leaders;
pub mod missionaries;
pub mod missions;
pub mod naval_doctrines;
pub mod piety;
pub mod policies;
pub(in crate::domain) mod recruitment;
pub use recruitment::{UnitPicker, UnitRow};
mod rites;
pub mod stability;
pub use rites::{Options, Rite};
mod disasters;
pub mod expansion;
pub mod rebels;
pub(in crate::domain) mod tooltip;
mod tree;
pub use super::Tip;
use tooltip::{effect_lines, trim};
pub use tree::{Cell, Mission, MissionSignature, Tree};

pub(in crate::domain) trait ChoiceExt: Sized {
    fn new(title: GameText, detail: GameText, order: Option<String>) -> GResult<Self>;
    fn confirmed(self, title: GameText, body: GameText) -> Self;
    fn confirmed_country_message(self, title: GameText, body: GameText) -> Self;
}
impl ChoiceExt for Choice {
    fn new(title: GameText, detail: GameText, order: Option<String>) -> GResult<Self> {
        Ok(Self { title, detail, command: order.map(|s| text(s.into_bytes()).map(Command::Written)).transpose()?, confirm: None })
    }
    fn confirmed(mut self, title: GameText, body: GameText) -> Self {
        if self.command.is_some() {
            self.confirm = Some(super::ConfirmPrompt::new(title, body));
        }
        self
    }
    fn confirmed_country_message(mut self, title: GameText, body: GameText) -> Self {
        if self.command.is_some() {
            self.confirm = Some(super::ConfirmPrompt::country_message(title, body));
        }
        self
    }
}

pub fn points() -> Vec<Point> {
    [
        tree::points(),
        highlights::points(),
        ancestors::points(),
        shinto::points(),
        rebels::points(),
        tooltip::points(),
        aspects::points(),
        // The capability registry is absent from world-only tests.
        #[cfg(test)]
        denominations::points(),
        #[cfg(test)]
        missionaries::points(),
        #[cfg(test)]
        stability::points(),
        council::points(),
        forces::points(),
        forts::points(),
        recruitment::points(),
        recruitment::generals::points(),
        leader_prompt::points(),
        conversion::points(),
        faith_stats::points(),
        scales::points(),
        rites::points(),
        expansion::points(),
        disasters::points(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn text(bytes: Vec<u8>) -> GResult<GameText> {
    Ok(GameText::from_vec(bytes).map_err(|_| "country page text exceeds capacity".to_string())?)
}
fn number(value: impl ToString) -> GResult<GameText> {
    text(value.to_string().into_bytes())
}
fn percent(milli: i32) -> GResult<GameText> {
    number(format!("{:.1}%", f64::from(milli) / 10.0))
}
fn localized(m: &Memory, key: &str) -> GResult<GameText> {
    let key = CString::new(key).map_err(|e| e.to_string())?;
    text(game_string::localized(m, key.as_ptr() as usize)?)
}
fn balance(m: &Memory, value: i32, precision: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| super::mechanics::SIGNED_BALANCE.call(m, [out, &raw const value as usize, precision, 1, 0]))?.1)
}
fn subject_kind(m: &Memory, c: crate::Country) -> GResult<Option<eu4_harmony_core_native::objects::SubjectType>> {
    use eu4_harmony_core_native::objects::{campaign::functions::SUBJECT_TYPE, SubjectType};
    Ok(SubjectType::from_addr(SUBJECT_TYPE.call(m, [c.addr()])?))
}
fn province_name(m: &Memory, p: crate::Province) -> GResult<GameText> {
    match p.geometry(m)? {
        Some(g) => text(game_string::read(m, g.addr() + eu4_harmony_core_native::objects::ProvinceGeometry::NAME)?),
        None => number(p.id(m)?),
    }
}
fn modifier(m: &Memory, ctx: &Ctx, key: &str) -> GResult<i32> {
    let index = crate::modifiers::indices(m, &[key.to_owned()])?[0];
    crate::modifiers::value(m, crate::modifiers::values(m, ctx.country.addr())?, index)
}

pub fn evaluate(m: &Memory, world: &World, query: &Query) -> GResult<Snapshot> {
    let Some(player) = world.player.acting() else { return Ok(Snapshot::Empty) };
    if *query == Query::Empty {
        return Ok(Snapshot::Empty);
    }
    let ctx = Ctx { player, country: crate::country(m, world, player)?, world: world.world, countries: world.countries, date: world.date };
    Ok(match query {
        Query::Empty => Snapshot::Empty,
        Query::Missions(target) => Snapshot::Missions(tree::capture(m, &ctx, target.tag())?),
        Query::Decisions => Snapshot::Decisions(council::capture(m, &ctx, None)?),
        Query::BoundDecisions(binding) => Snapshot::Decisions(council::capture(m, &ctx, Some(*binding))?),
        Query::Religion | Query::ReligionWithSubjects => Snapshot::Religion(conversion::capture(m, &ctx, *query == Query::ReligionWithSubjects)?),
        Query::Stability | Query::StabilityWithSubjects => Snapshot::Stability(expansion::capture(m, &ctx, *query == Query::StabilityWithSubjects)?),
        Query::Military => Snapshot::Military(Box::new(forces::capture(m, &ctx)?)),
        Query::Leader(request) => leader_prompt::capture(m, &ctx, *request)?.map_or(Snapshot::Empty, |form| Snapshot::Leader(Box::new(form))),
    })
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    let actor = actor.filter(|a| Some(*a) == ctx.player.acting())?;
    match command {
        Command::Leader(order) => order.build(m, ctx, actor),
        Command::PickAncestor(pick) => pick.build(m, ctx, actor).ok()?,
        Command::ClaimDefender { religion, holder } => {
            let country = crate::country(m, ctx, actor).ok()?;
            let viewer = Ctx { player: actor, country, world: ctx.world, countries: ctx.countries, date: ctx.date };
            if country.state_religion(m).ok()??.index(m).ok()? != *religion
                || faith::defender_of(m, &viewer).ok()? != *holder
                || faith::MAY_CLAIM.call(m, [country.addr(), 1, 0]).ok()? as u8 == 0
            {
                return None;
            }
            NativeCommand::from_written(m, &faith::command(actor)).ok()
        }
        Command::Rebel(order) => order.build(m, ctx, actor),
        Command::Written(text) => NativeCommand::from_written(m, std::str::from_utf8(text.as_bytes()).ok()?).ok(),
        Command::Aspect(change) => {
            let country = crate::country(m, ctx, actor).ok()?;
            let written = change.checked_order(m, country, actor).ok()??;
            NativeCommand::from_written(m, &written).ok()
        }
        Command::Decision { name, seed } => NativeCommand::execute_decision(m, ctx, actor, name, *seed).ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn fixed_queries_charge_no_variable_storage() {
        for query in [
            Query::Empty,
            Query::Military,
            Query::Religion,
            Query::ReligionWithSubjects,
            Query::Stability,
            Query::StabilityWithSubjects,
            Query::Decisions,
            Query::Missions(MissionTarget::new(Tag(3))),
        ] {
            assert_eq!(query.variable_bytes(), 0);
        }
        assert_eq!(Snapshot::Empty.variable_bytes(), 0);
    }

    #[test]
    fn decision_seed_is_part_of_identity_but_not_variable_storage() {
        let cmd = |n| Command::Decision { name: ScriptedControlName::try_from_str("reform").unwrap(), seed: DecisionSeed(n) };
        assert_ne!(cmd(1), cmd(2));
        let row = Entry {
            id: 7,
            frame: 1,
            values: Box::new([number(123).unwrap()]),
            choice: Choice { title: number(12).unwrap(), detail: number(4).unwrap(), command: Some(cmd(2)), confirm: None },
        };
        let mut policies = std::array::from_fn(|_| Category::default());
        policies[2].cost = number(10).unwrap();
        policies[1].active = Box::new([row.clone()]);
        policies[0].available = Box::new([row.clone()]);
        policies[1].count_tip = Tip::new(number(12).unwrap(), number(34).unwrap());
        let decision = decisions::Row { select: row.choice.clone(), title: number(42).unwrap(), info: Tip::from(number(123).unwrap()), ..Default::default() };
        let s = Snapshot::Decisions(Decisions {
            binding: Default::default(),
            policies: Box::new(policies),
            modifiers: Box::new([row]),
            decisions: Box::new([decision]),
            vacant: Tip::default(),
            vacant_free: Tip::from(number(9).unwrap()),
            no_policy: GameText::empty(),
        });
        assert_eq!(
            s.variable_bytes(),
            size_of::<[Category; 3]>()
                + 3 * (size_of::<Entry>() + size_of::<GameText>() + 3 + 2 + 1 + 6)
                + 2
                + 4
                + size_of::<decisions::Row>()
                + 2
                + 1
                + 6
                + 2
                + 3
                + 1
        );
    }

    #[test]
    fn mission_publication_counts_arrows_countries_tooltips_and_order_text() {
        use tree::MissionCountry;
        let choice = Choice::new(number(7).unwrap(), number(123).unwrap(), Some("complete".into())).unwrap();
        let node = Mission {
            targets: Box::new([super::super::ProvinceId::new(1).unwrap()]),
            key: number(12).unwrap(),
            icon: number(34).unwrap(),
            cell: Cell { column: 1, row: 1 },
            completed: false,
            eligible: true,
            unlocked: true,
            highlight: false,
            title: number(56).unwrap(),
            overview: choice,
            conditions: Tip::from(number(78).unwrap()),
            rewards: Tip::from(number(90).unwrap()),
            country: Some(Tip::from(number(12).unwrap())),
            requirements: Box::new([Cell::default()]),
        };
        let countries = [Tag(1), Tag(2)].map(|tag| MissionCountry { tag, tip: Tip { main: number(3).unwrap(), delayed: number(456).unwrap() } });
        let s = Snapshot::Missions(Tree {
            title: number(123).unwrap(),
            signature: Default::default(),
            target: Tag(1),
            countries: Box::new(countries),
            nodes: Box::new([node]),
            empty_cells: Box::new([Cell { column: 1, row: 0 }]),
        });
        assert_eq!(
            s.variable_bytes(),
            size_of::<Mission>() + 2 * size_of::<MissionCountry>() + 2 * size_of::<Cell>() + size_of::<super::super::ProvinceId>() + 35
        );
    }

    #[test]
    fn orders_keep_the_actor_target_and_toggle_direction() {
        let fra = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        let eng = Tag(u64::from_le_bytes(*b"ENG\0\0\0\0\0"));
        assert_eq!(forces::fort_order(fra, true), r#"mothball_all={ tag="FRA" mothball=yes }"#);
        assert_eq!(forces::fort_order(fra, false), r#"mothball_all={ tag="FRA" }"#);
        assert_eq!(missionaries::written(eng, fra, 18, true), r#"send_missionary={ country="ENG" owned_by="FRA" location=18 cancel=yes }"#);
        assert_eq!(stability::native_policy_written(eng, 3), r#"set_native_policy={ country="ENG" policy=3 }"#);
        assert!(Choice::new(GameText::empty(), GameText::empty(), None).unwrap().command.is_none());
    }

    #[test]
    fn choice_confirmation_attaches_only_to_executable_orders_with_matching_dialog_kind() {
        use eu4_harmony_core_domain::ConfirmDialog;
        let disabled = Choice::new(GameText::empty(), GameText::empty(), None).unwrap().confirmed(number(12).unwrap(), number(34).unwrap());
        assert!(disabled.confirm.is_none());

        let default_confirm =
            Choice::new(GameText::empty(), GameText::empty(), Some("cmd".into())).unwrap().confirmed(number(12).unwrap(), number(345).unwrap());
        let p1 = default_confirm.confirm.as_ref().unwrap();
        assert_eq!(p1.dialog, ConfirmDialog::DefaultConfirm);
        assert!(!p1.is_country_message());
        assert_eq!(p1.bytes(), 5);

        let country_msg = Choice::new(GameText::empty(), GameText::empty(), Some("cmd".into()))
            .unwrap()
            .confirmed_country_message(number(12).unwrap(), number(3456).unwrap());
        let p2 = country_msg.confirm.as_ref().unwrap();
        assert_eq!(p2.dialog, ConfirmDialog::CountryMessage);
        assert!(p2.is_country_message());
        assert_eq!(p2.bytes(), 6);
    }
}
