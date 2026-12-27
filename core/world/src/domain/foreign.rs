//! The three country pages share a viewer but have independent demand lifetimes.
//! Only owned values cross the publication boundary.
pub mod acts;
pub(in crate::domain) mod commerce;
mod countries;
pub(in crate::domain) use countries::{PERCENTAGE, SHORT_NAME};
mod dependencies;
pub(in crate::domain) use dependencies::{CONQUEST_OF_PARADISE, EL_DORADO};
pub mod diplomacy;
pub mod merchants;
mod relations;
pub(in crate::domain) use relations::LEAGUE;
pub mod subjects;
pub mod trade;
mod vassals;

use crate::{commands::NativeCommand, country, economy::GameText, Ctx, GResult, Tag, World};
use eu4_harmony_core_native::{memory::Memory, objects::GameSession, points::Point};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Target(u64);
impl Target {
    pub fn new(tag: Tag) -> Self {
        Self(tag.0)
    }
    pub fn tag(self) -> Tag {
        Tag(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tab {
    Actions,
    Opinions,
    Feedback,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Query {
    Empty,
    Diplomacy { target: Target, tab: Tab, rivals: Option<Target> },
    Trade,
    Subjects { selected: Option<Target> },
    SubjectOptions { subject: Target, interaction: u32 },
}
impl Query {
    pub fn variable_bytes(&self) -> usize {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Empty,
    Diplomacy(Box<countries::Diplomacy>),
    Trade(Box<commerce::Trade>),
    Subjects(Box<dependencies::Subjects>),
}
pub use commerce::{Node, Trade, TradeDestination};
pub(in crate::domain) use countries::tech_tip;
pub(in crate::domain) use countries::UNLAWFUL;
pub use countries::{Diplomacy, Opinion, OpinionValue, Outgoing};
pub use dependencies::{Colony, Company, Government, Interaction, Metric, Ongoing, Subject, Subjects};
pub use dependencies::{InteractionAction, SubjectOption};
// The common tab strip asks these questions even while opening a single
// country page. Keep both answers in the same publication as that page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tabs {
    pub subjects: bool,
    pub estates: bool,
}
const COMPANIES: usize = crate::Country::COMPANIES;
pub fn tabs(m: &Memory, c: crate::Country) -> GResult<Tabs> {
    Ok(Tabs {
        subjects: c.overlord(m)?.valid() || c.subjects().len(m, 32768)? != 0 || m.ptr(c.addr() + COMPANIES)? != m.ptr(c.addr() + COMPANIES + 8)?,
        estates: c.estates().len(m, 32768)? != 0,
    })
}
impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Diplomacy(d) => size_of::<Diplomacy>() + d.bytes(),
            Self::Trade(t) => size_of::<Trade>() + t.bytes(),
            Self::Subjects(s) => size_of::<Subjects>() + s.bytes(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    actor: Tag,
    subject: Option<Tag>,
    order: Order,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Order {
    PromoteInvestments { province: super::ProvinceId, active: bool },
    Rival { previous: Tag },
    Feedback { index: usize, checked: bool },
    Written(GameText),
    Interaction(GameText),
    SubjectChoice(Box<dependencies::picker::Selection>),
    Release { colony: bool, play_as: bool },
}
impl Command {
    pub fn release(actor: Tag, subject: Tag, play_as: bool) -> Self {
        Self { actor, subject: Some(subject), order: Order::Release { colony: true, play_as } }
    }
    pub fn release_vassal(actor: Tag, subject: Tag, play_as: bool) -> Self {
        Self { actor, subject: Some(subject), order: Order::Release { colony: false, play_as } }
    }
    pub fn play_as(&self) -> Option<Tag> {
        match self.order {
            Order::Release { play_as: true, .. } => self.subject,
            _ => None,
        }
    }
    fn subject(actor: Tag, subject: Tag, written: String) -> GResult<Self> {
        Ok(Self { actor, subject: Some(subject), order: Order::Interaction(text(written)?) })
    }
    fn bytes(&self) -> usize {
        match &self.order {
            Order::Rival { .. } | Order::Release { .. } | Order::Feedback { .. } | Order::PromoteInvestments { .. } => 0,
            Order::Written(s) | Order::Interaction(s) => len(s),
            Order::SubjectChoice(s) => size_of_val(s.as_ref()) + s.bytes(),
        }
    }
    fn new(actor: Tag, subject: Option<Tag>, written: String) -> GResult<Self> {
        Ok(Self { actor, subject, order: Order::Written(text(written)?) })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub tooltip: GameText,
    pub command: Option<Command>,
}
impl Choice {
    fn bytes(&self) -> usize {
        len(&self.tooltip) + self.command.as_ref().map_or(0, Command::bytes)
    }
}

/// The country pages supply these localized lines when a button has no
/// tooltip in its definition. Shortcuts belong to the control itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ButtonTip {
    pub name: &'static std::ffi::CStr,
    pub main: GameText,
}

fn button_tips(m: &Memory, keys: &[(&'static std::ffi::CStr, &str)]) -> GResult<Box<[ButtonTip]>> {
    keys.iter().map(|&(name, key)| Ok(ButtonTip { name, main: text(eu4_harmony_core_native::game_string::unformatted(m, key)?)? })).collect()
}

fn text(raw: impl AsRef<[u8]>) -> GResult<GameText> {
    GameText::from_bytes(raw).map_err(|_| "foreign page text too long".to_string().into())
}
fn len(t: &GameText) -> usize {
    t.as_bytes().len()
}
fn rows<T>(items: &[T], bytes: impl Fn(&T) -> usize) -> usize {
    size_of_val(items) + items.iter().map(bytes).sum::<usize>()
}

pub fn points() -> Vec<Point> {
    let mut points = trade::points();
    points.extend(merchants::points());
    points.extend(subjects::points());
    points.extend(vassals::points());
    points.extend(diplomacy::points());
    points.extend(countries::points());
    points.extend(relations::points());
    points.extend(dependencies::points());
    points.extend(commerce::points());
    points
        .push(Point::keep(0x821c32, "48 8b 86 80 1a 00 00 48 2b 86 78 1a 00 00", "trade companies enable the subjects tab").uses(&[COMPANIES, COMPANIES + 8]));
    points
}
pub fn evaluate(m: &Memory, world: &World, query: &Query) -> GResult<Snapshot> {
    if query == &Query::Empty {
        return Ok(Snapshot::Empty);
    }
    let player = world.player.seen_as();
    let ctx = Ctx { world: world.world, date: world.date, countries: world.countries, player, country: country(m, world, player)? };
    match *query {
        Query::Empty => Ok(Snapshot::Empty),
        Query::Diplomacy { target, tab, rivals } => countries::read(m, &ctx, target.tag(), tab, rivals.map(Target::tag)).map(Box::new).map(Snapshot::Diplomacy),
        Query::Trade => commerce::read(m, &ctx).map(Box::new).map(Snapshot::Trade),
        Query::SubjectOptions { subject, interaction } => {
            dependencies::read(m, &ctx, Some(subject.tag()), Some(interaction)).map(Box::new).map(Snapshot::Subjects)
        }
        Query::Subjects { selected } => dependencies::read(m, &ctx, selected.map(Target::tag), None).map(Box::new).map(Snapshot::Subjects),
    }
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    if actor != Some(command.actor) || ctx.player.acting() != actor {
        return None;
    }
    let source = country(m, ctx, command.actor).ok()?;
    if let Some(tag) = command.subject {
        let target = country(m, ctx, tag).ok()?;
        if matches!(command.order, Order::Interaction(_) | Order::SubjectChoice(_) | Order::Release { colony: true, .. })
            && target.overlord(m).ok()? != command.actor
        {
            return None;
        }
    }
    let view = Ctx { world: ctx.world, date: ctx.date, countries: ctx.countries, player: command.actor, country: source };
    match &command.order {
        Order::PromoteInvestments { province, active } => {
            let written = dependencies::promotion_command(m, &view, *province, *active).ok()??;
            NativeCommand::from_written(m, &written).ok()
        }
        Order::Feedback { index, checked } => {
            let written = countries::feedback_command(m, &view, command.subject?, *index, *checked).ok()??;
            NativeCommand::from_written(m, &written).ok()
        }
        Order::Rival { previous } => countries::rivals::build(m, source, command.actor, command.subject?, *previous),
        Order::Release { colony: false, play_as } => vassals::command(m, &view, command.subject?, session, *play_as),
        Order::Release { colony: true, play_as } => {
            let tag = command.subject?;
            let target = country(m, ctx, tag).ok()?;
            let kind = eu4_harmony_core_native::objects::campaign::functions::SUBJECT_TYPE.call(m, [target.addr()]).ok()?;
            if kind == 0
                || m.u8(kind + subjects::CAN_RELEASE_AND_PLAY).ok()? == 0
                || (*play_as && !dependencies::can_play(m).ok()?)
                || subjects::MAY_RELEASE.call(m, [source.addr(), 0]).ok()? as u8 == 0
            {
                return None;
            }
            NativeCommand::from_written(m, &subjects::release_command(m, &view, tag).ok()?).ok()
        }
        Order::SubjectChoice(selection) => dependencies::picker::build(m, &view, command.subject?, selection).ok()?,
        Order::Interaction(s) | Order::Written(s) => NativeCommand::from_written(m, std::str::from_utf8(s.as_bytes()).ok()?).ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_remote::merchants::Mission;

    const FRA: Tag = Tag(u64::from_le_bytes(*b"FRA\0\x01\0\0\0"));
    const ENG: Tag = Tag(u64::from_le_bytes(*b"ENG\0\x02\0\0\0"));

    #[test]
    fn only_the_confirmed_country_can_become_the_player() {
        assert_eq!(Command::release(FRA, ENG, false).play_as(), None);
        assert_eq!(Command::release(FRA, ENG, true).play_as(), Some(ENG));
        assert_eq!(Command::release_vassal(FRA, ENG, false).play_as(), None);
        assert_eq!(Command::release_vassal(FRA, ENG, true).play_as(), Some(ENG));
        assert_ne!(Command::release(FRA, ENG, true), Command::release_vassal(FRA, ENG, true));
        assert_eq!(Command::subject(FRA, ENG, "subject".into()).unwrap().play_as(), None);
    }

    #[test]
    fn queries_own_no_buffers_even_with_a_target() {
        for q in [
            Query::Empty,
            Query::Trade,
            Query::Subjects { selected: Some(Target::new(ENG)) },
            Query::SubjectOptions { subject: Target::new(ENG), interaction: 21 },
            Query::Diplomacy { target: Target::new(FRA), tab: Tab::Feedback, rivals: Some(Target::new(Tag::NONE)) },
        ] {
            assert_eq!(q.variable_bytes(), 0);
        }
        assert_eq!(Snapshot::Empty.variable_bytes(), 0);
    }

    #[test]
    fn nested_arrays_commands_and_native_text_are_charged_once() {
        let choice = Choice { tooltip: text([0xa7, b'G', b'1']).unwrap(), command: Some(Command::subject(FRA, ENG, "order".into()).unwrap()) };
        let subject = Subjects {
            selected: Some(ENG),
            interactions: Box::new([Interaction {
                action: InteractionAction::Direct(choice.command.clone()),
                token: 21,
                name: text("action").unwrap(),
                sprite: GameText::empty(),
                can: true,
                ongoing_capable: true,
                tip: choice.tooltip.clone().into(),
            }]),
            tribute: Box::new([choice]),
            ..Default::default()
        };
        assert_eq!(
            Snapshot::Subjects(Box::new(subject)).variable_bytes(),
            size_of::<Subjects>() + size_of::<Interaction>() + size_of::<Choice>() + 6 + 2 * (3 + 5)
        );
    }

    #[test]
    fn dialog_counts_the_choice_preview_and_both_colonial_type_keys() {
        use dependencies::picker::Selection;
        let choice = SubjectOption {
            name: text("row").unwrap(),
            description: text("preview").unwrap(),
            tooltip: text("main").unwrap(),
            delayed_tooltip: text("delay").unwrap(),
            enabled: true,
            command: Some(Command {
                actor: FRA,
                subject: Some(ENG),
                order: Order::SubjectChoice(Box::new(Selection::Change { from: text("old").unwrap(), to: text("new").unwrap() })),
            }),
        };
        let data = Subjects {
            interactions: Box::new([Interaction {
                action: InteractionAction::Dialog(Box::new([choice])),
                token: 0x3bb4,
                name: GameText::empty(),
                sprite: GameText::empty(),
                can: true,
                ongoing_capable: false,
                tip: Default::default(),
            }]),
            ..Default::default()
        };
        assert_eq!(data.bytes(), size_of::<Interaction>() + size_of::<SubjectOption>() + size_of::<Selection>() + 3 + 7 + 4 + 5 + 3 + 3);
    }

    #[test]
    fn trade_counts_empty_labels_and_the_promote_order() {
        let empty = GameText::empty;
        let trade = Trade {
            tips: Default::default(),
            shields: Default::default(),
            promote_delayed: text("base").unwrap(),
            inland: empty(),
            efficiency: empty(),
            range: empty(),
            steering: empty(),
            global: empty(),
            privateer: empty(),
            goods: empty(),
            embargo: empty(),
            income: text("5.01").unwrap(),
            mercantilism: empty(),
            nodes: Box::new([]),
            promote: Choice { tooltip: text("cost").unwrap(), command: Some(Command::new(FRA, None, "promote".into()).unwrap()) },
        };
        assert_eq!(Snapshot::Trade(Box::new(trade)).variable_bytes(), size_of::<Trade>() + 4 + 4 + 7 + 4);
    }

    #[test]
    fn panel_pickers_distinguish_offers_from_cancellations() {
        use crate::domain::dialogs::outgoing::Form;
        for (token, form) in [(0x3323, Form::Share), (0x33c8, Form::Steal), (0x3028, Form::Ships)] {
            assert_eq!(Form::for_action(token, true), Some(form));
        }
        for (token, form) in [(0x33b9, Form::Condottieri), (0x2a25, Form::Subsidies), (0x2e09, Form::Trade)] {
            assert_eq!(Form::for_action(token, true), Some(form));
            assert_eq!(Form::for_action(token, false), None);
        }
    }

    #[test]
    fn merchant_orders_identify_the_mission_and_tribute_identifies_the_subject() {
        for (mission, code) in [(Mission::Collect, 0), (Mission::Steer, 1)] {
            assert_eq!(merchants::send_written(FRA, 183, 8, mission), format!(r#"send_merchant={{ province=183 country="FRA" name=8 type={code} }}"#));
        }
        for code in 0..=5 {
            assert_eq!(
                subjects::set_tribute_written(ENG, subjects::tribute_from_code(code).unwrap()),
                format!(r#"set_tribute_type={{ tribute_type={code} subject_country="ENG" }}"#)
            );
        }
        assert!(subjects::tribute_from_code(6).is_none());
    }
}
