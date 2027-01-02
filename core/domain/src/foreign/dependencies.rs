use super::len;
use super::rows;
use super::Choice;

use super::Command;
use super::GameText;
use crate::ConfirmPrompt;
use crate::Tag;
use crate::Tip;
pub use companies::Company;
pub use details::Government;
pub use picker::SubjectOption;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Subjects {
    pub buttons: Box<[super::ButtonTip]>,
    pub actor_name: GameText,
    pub title: GameText,
    pub has_overlord: bool,
    pub has_subjects_or_companies: bool,
    pub overlord: Option<OverlordInfo>,
    pub info: values::Info,
    pub can_set_mil_focus: bool,
    pub may_release_colony: bool,
    pub focus: Box<[Focus]>,
    pub entries: Box<[Subject]>,
    pub companies: Box<[Company]>,
    pub selected: Option<Tag>,
    pub details: Option<details::Details>,
    pub interactions: Box<[Interaction]>,
    pub tribute: Box<[Choice]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlordInfo {
    pub title: GameText,
    pub liberty: Metric,
    pub tribute: Option<GameText>,
    pub interactions: GameText,
    pub ongoing: Box<[Ongoing]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub button: GameText,
    pub allowed: bool,
    pub choice: Choice,
    pub all: Box<[Command]>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metric {
    pub label: GameText,
    pub tip: Tip,
}

impl Metric {
    pub fn bytes(&self) -> usize {
        len(&self.label) + self.tip.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Subject {
    pub tag: Tag,
    pub customize: Option<GameText>,
    pub name: GameText,
    pub kind: GameText,
    pub sprite: GameText,
    pub provinces: GameText,
    pub tip: Tip,
    pub relation: i16,
    pub opinion: Metric,
    pub troops: i32,
    pub army: Metric,
    pub income: i32,
    pub payment: Metric,
    pub efficiency_sort: i32,
    pub tariff: Option<Metric>,
    pub liberty: i32,
    pub desire: Metric,
    pub focus: i32,
    pub show_mil_focus: bool,
    pub focus_tip: Tip,
    pub isolationism_frame: Option<i32>,
    pub tribute_frame: Option<i32>,
    pub tribute_tip: Tip,
    pub treasure_fleet: Option<i32>,
    pub bonus: Option<Tip>,
    pub bonus_active: bool,
    pub bonus_sort: i32,
    pub trade_power: i32,
    pub ongoing: Box<[Ongoing]>,
    pub release: Option<Colony>,
    pub accepts_focus: bool,
    pub owned: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ongoing {
    pub token: u32,
    pub name: GameText,
    pub sprite: GameText,
    pub tip: Tip,
}

impl Ongoing {
    pub fn bytes(&self) -> usize {
        len(&self.name) + len(&self.sprite) + self.tip.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colony {
    pub tooltip: GameText,
    pub confirm: Option<ConfirmPrompt>,
    pub can_play: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvinceChoice {
    pub id: u32,
    pub name: GameText,
    pub choice: Choice,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InteractionAction {
    Direct(Option<Command>),
    Customize,
    Provinces(Box<[ProvinceChoice]>),
    Dialog(Box<[SubjectOption]>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interaction {
    pub action: InteractionAction,
    pub token: u32,
    pub name: GameText,
    pub ongoing_capable: bool,
    pub sprite: GameText,
    pub tip: Tip,
    pub can: bool,
}

impl Subjects {
    pub fn bytes(&self) -> usize {
        rows(&self.buttons, |t| len(&t.main))
            + len(&self.actor_name)
            + len(&self.title)
            + self.info.bytes()
            + self
                .overlord
                .as_ref()
                .map_or(0, |o| len(&o.title) + o.liberty.bytes() + o.tribute.as_ref().map_or(0, len) + len(&o.interactions) + rows(&o.ongoing, Ongoing::bytes))
            + self.details.as_ref().map_or(0, details::Details::bytes)
            + rows(&self.focus, |f| len(&f.button) + f.choice.bytes() + rows(&f.all, Command::bytes))
            + rows(&self.companies, Company::bytes)
            + rows(&self.entries, |s| {
                len(&s.name)
                    + len(&s.kind)
                    + len(&s.sprite)
                    + len(&s.provinces)
                    + s.customize.as_ref().map_or(0, len)
                    + s.tip.bytes()
                    + s.opinion.bytes()
                    + s.army.bytes()
                    + s.payment.bytes()
                    + s.desire.bytes()
                    + s.tariff.as_ref().map_or(0, Metric::bytes)
                    + s.focus_tip.bytes()
                    + s.tribute_tip.bytes()
                    + s.bonus.as_ref().map_or(0, Tip::bytes)
                    + rows(&s.ongoing, Ongoing::bytes)
                    + s.release.as_ref().map_or(0, |c| len(&c.tooltip) + c.confirm.as_ref().map_or(0, ConfirmPrompt::bytes))
            })
            + rows(&self.interactions, |i| {
                len(&i.name)
                    + len(&i.sprite)
                    + i.tip.bytes()
                    + match &i.action {
                        InteractionAction::Direct(command) => command.as_ref().map_or(0, Command::bytes),
                        InteractionAction::Customize => 0,
                        InteractionAction::Provinces(p) => rows(p, |e| len(&e.name) + e.choice.bytes()),
                        InteractionAction::Dialog(p) => rows(p, SubjectOption::bytes),
                    }
            })
            + rows(&self.tribute, Choice::bytes)
    }
}

pub mod companies;
pub mod details;
pub mod picker;
pub mod values;
