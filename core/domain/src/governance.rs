use crate::economy::GameText;
use crate::ConfirmPrompt;
pub use crate::Tip;
pub use court::Advisor;
pub use court::AdvisorModifier;
pub use court::Court;
pub use court::Person;
pub use court::RoyalAction;
pub use court::Seat;
pub use court::Succession;
pub use government_tips::GovernmentTips;
pub use land::Agenda;
pub use land::Estate;
pub use land::EstateEffect;
pub use land::Estates;
pub use modifier_boxes::GovernmentModifier;
pub use privileges::Impact;
pub use privileges::PickerRow;
pub use privileges::Privilege;
pub use revolution::Revolution;
pub use revolution::RevolutionOrder;
pub use revolution::RevolutionSpread;
pub use states_general::StatesGeneral;
pub use states_general::StatesGeneralSide;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Query {
    Empty,
    Court,
    Government,
    Estates,
}

impl Query {
    pub fn variable_bytes(&self) -> usize {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Empty,
    Court(Box<Court>),
    Government(Box<Government>),
    Estates(Box<Estates>),
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Court(v) => v.bytes(),
            Self::Government(v) => v.bytes(),
            Self::Estates(v) => v.bytes(),
        }
    }
}

pub trait Storage {
    fn bytes(&self) -> usize;
}

impl Storage for GameText {
    fn bytes(&self) -> usize {
        self.byte_len()
    }
}

impl<T: Storage> Storage for Box<[T]> {
    fn bytes(&self) -> usize {
        size_of_val(&**self) + self.iter().map(Storage::bytes).sum::<usize>()
    }
}

impl<T: Storage> Storage for Box<T> {
    fn bytes(&self) -> usize {
        size_of::<T>() + (**self).bytes()
    }
}

impl<T: Storage> Storage for Option<T> {
    fn bytes(&self) -> usize {
        self.as_ref().map_or(0, Storage::bytes)
    }
}

impl<T: Storage, const N: usize> Storage for [T; N] {
    fn bytes(&self) -> usize {
        self.iter().map(Storage::bytes).sum()
    }
}

// List allocation counts the inline fields once. Recursively add only
// the payloads whose sizes depend on the published values.
macro_rules! values {
    ($name:ident { $($field:ident : $ty:ty,)* } $($fixed:ident : $primitive:ty,)*) => {
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct $name {
            $(pub $field: $ty,)*
            $(pub $fixed: $primitive,)*
        }
        impl Storage for $name {
            fn bytes(&self) -> usize { 0 $(+ self.$field.bytes())* }
        }
    };
}

impl Storage for ConfirmPrompt {
    fn bytes(&self) -> usize {
        ConfirmPrompt::bytes(self)
    }
}

impl Storage for Tip {
    fn bytes(&self) -> usize {
        Tip::bytes(self)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slice {
    pub weight: i32,
    pub id: i32,
    pub color: [u32; 4],
    pub flag: u8,
}

values! {
    Action {
        tooltip: GameText,
        delayed: GameText,
        command: Command,
        confirm: Option<ConfirmPrompt>,
    }
    enabled: bool,
}

values! {
    CultureModifier {
        texture: GameText,
        label: GameText,
        tip: Tip,
    }
    assimilated: bool,
}

values! {
    CultureRow {
        name_tip: Tip,
        dev_tip: Tip,
        status_tip: Tip,
        name: GameText,
        dev: GameText,
        modifier: Option<CultureModifier>,
        primary: Option<Action>,
        promote: Option<Action>,
        demote: Option<Action>,
    }
    id: i32,
    whole: i32,
    status: i32,
    demote_frame: i32,
    demote_enabled: bool,
}

values! {
    Modifier {
        text: GameText,
        key: GameText,
        tip: Tip,
    }
}

values! {
    Reform {
        name: GameText,
        sprite: GameText,
        action: Action,
    }
    selected: bool,
}

values! {
    Tier {
        name: GameText,
        title: GameText,
        description: GameText,
        modifiers: Option<Box<[ReformModifier]>>,
        reforms: Box<[Reform]>,
    }
}

values! {
    ReformModifier {
        texture: GameText,
        value: GameText,
    }
}

values! {
    Interaction {
        name: GameText,
        sprite: GameText,
        template: GameText,
        bar: Option<PowerBar>,
        action: Action,
    } center: bool,
}

values! {
    PowerBar { tip: Tip, } percent:i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MechanicRow {
    Power { template: GameText, bar: PowerBar },
    Interactions(Box<[Interaction]>),
    StatesGeneral(Box<StatesGeneral>),
}

impl Storage for MechanicRow {
    fn bytes(&self) -> usize {
        match self {
            Self::Power { template, bar } => template.bytes() + bar.bytes(),
            Self::Interactions(items) => items.bytes(),
            Self::StatesGeneral(row) => row.bytes(),
        }
    }
}

values! {
    RankModifier {
        texture: GameText,
        description: GameText,
    }
}

values! {
    Government {
        tips: GovernmentTips,
        revolution: Revolution,
        boxes: Box<[GovernmentModifier]>,
        authority: GameText,
        maximum: GameText,
        name: GameText,
        type_tip: GameText,
        rank_modifiers: Box<[RankModifier]>,
        upgrade: Action,
        strengthen: Action,
        progress: GameText,
        available: GameText,
        next_upgrade: GameText,
        expand: Action,
        primary: GameText,
        slots: GameText,
        accepted: Box<[CultureRow]>,
        other: Box<[CultureRow]>,
        tiers: Box<[Tier]>,
        change: Tip,
        sort_name: GameText,
        sort_development: GameText,
        sort_group: GameText,
        modifier_description: GameText,
        modifiers: Box<[Modifier]>,
        mechanics: Box<[MechanicRow]>,
    }
    progress_percent: i32,
    type_frame: i32,
    authority_enabled: bool,
    gov_kind: usize,
    rank: i32,
    assimilation: bool,
    zeal: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Focus { before: i32, after: i32 },
    Advisor { seat: usize, occupant: Option<u32>, order: AdvisorOrder },
    Succession(Succession),
    Revolution(RevolutionOrder),
    Written(GameText),
    Interaction { mechanic: GameText, interaction: GameText },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvisorOrder {
    Hire(u32),
    Dismiss(u32),
    Fire,
    Promote,
}

impl Storage for Command {
    fn bytes(&self) -> usize {
        match self {
            Self::Written(s) => s.byte_len(),
            Self::Interaction { mechanic, interaction } => mechanic.bytes() + interaction.bytes(),
            _ => 0,
        }
    }
}

impl Action {
    pub fn new(enabled: bool, tooltip: impl Into<Tip>, command: Command) -> Self {
        let Tip { main: tooltip, delayed } = tooltip.into();
        Self { enabled, tooltip, delayed, command, confirm: None }
    }
    pub fn confirmed(mut self, title: GameText, body: GameText) -> Self {
        self.confirm = Some(ConfirmPrompt::new(title, body));
        self
    }
    pub fn confirmed_country_message(mut self, title: GameText, body: GameText) -> Self {
        self.confirm = Some(ConfirmPrompt::country_message(title, body));
        self
    }
}

pub mod court;
pub mod government_tips;
pub mod land;
pub mod modifier_boxes;
pub mod privileges;
pub mod revolution;
pub mod states_general;
