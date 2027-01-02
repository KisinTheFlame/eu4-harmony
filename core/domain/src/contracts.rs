use crate::{builders, development, dialogs, foreign, governance, internal, mechanics, provinces, units, EnvoyCount, EnvoySlotTarget, GameText, SpriteFrame};
pub use eu4_harmony_remote::countries::LegitimacyKind;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Development {
    pub tax: i32,
    pub production: i32,
    pub manpower: i32,
}

/// Strongly typed 1-based province identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProvinceId(u32);

impl ProvinceId {
    pub const fn new(raw: u32) -> Option<Self> {
        if raw == 0 || raw > crate::MAX_PROVINCES as u32 {
            None
        } else {
            Some(Self(raw))
        }
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MapUnitKind {
    Army,
    Navy,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MapUnitId {
    pub kind: MapUnitKind,
    pub id: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainCommand {
    Development(development::Command),
    Governance(governance::Command),
    Foreign(foreign::Command),
    Internal(internal::Command),
    Mechanic(mechanics::Command),
    Provinces(provinces::Command),
    Units(units::Command),
    Builders(builders::Command),
    Dialogs(dialogs::Command),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConfirmDialog {
    #[default]
    DefaultConfirm,
    ViewportHalfOrigin,
    CountryMessage,
}

/// The simulation formats both strings while it owns the objects named in the order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfirmPrompt {
    pub title: GameText,
    pub body: GameText,
    pub dialog: ConfirmDialog,
}

impl ConfirmPrompt {
    pub const fn new(title: GameText, body: GameText) -> Self {
        Self { title, body, dialog: ConfirmDialog::DefaultConfirm }
    }

    pub const fn viewport_half_origin(title: GameText, body: GameText) -> Self {
        Self { title, body, dialog: ConfirmDialog::ViewportHalfOrigin }
    }

    pub const fn country_message(title: GameText, body: GameText) -> Self {
        Self { title, body, dialog: ConfirmDialog::CountryMessage }
    }

    pub const fn is_country_message(&self) -> bool {
        matches!(self.dialog, ConfirmDialog::CountryMessage)
    }

    pub const fn is_viewport_half_origin(&self) -> bool {
        matches!(self.dialog, ConfirmDialog::ViewportHalfOrigin)
    }

    pub fn bytes(&self) -> usize {
        self.title.byte_len() + self.body.byte_len()
    }
}

/// Both parts of a tooltip travel in the same publication.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tip {
    pub main: GameText,
    pub delayed: GameText,
}

impl Tip {
    pub fn is_empty(&self) -> bool {
        self.main.is_empty() && self.delayed.is_empty()
    }

    pub fn new(main: GameText, delayed: GameText) -> Self {
        Self { main, delayed }
    }

    pub fn bytes(&self) -> usize {
        self.main.byte_len() + self.delayed.byte_len()
    }
}

impl From<GameText> for Tip {
    fn from(main: GameText) -> Self {
        Self::new(main, GameText::empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedTopbar {
    pub player_nation_text: GameText,
    pub player_shield_glow: bool,
    pub net_balance_negative: bool,
    pub adm_power_cap: i32,
    pub dip_power_cap: i32,
    pub mil_power_cap: i32,
    pub liberty_desire_milli: Option<i32>,
    pub age_title: GameText,
    pub ages_enabled: bool,
    pub age_icon_frame: SpriteFrame,
    pub in_golden_age: bool,
    pub government_reforms: mechanics::ReformStatus,
    pub score: i32,
    pub score_all_ranks_green: bool,
    pub score_rank_text: GameText,
    pub colonist_targets: Box<[EnvoySlotTarget]>,
    pub merchant_targets: Box<[EnvoySlotTarget]>,
    pub missionary_targets: Box<[EnvoySlotTarget]>,
    pub diplomat_targets: Box<[EnvoySlotTarget]>,
    pub treasury_milli: i64,
    pub manpower: i32,
    pub max_manpower: i32,
    pub sailors: i32,
    pub max_sailors: i32,
    pub stability: i32,
    pub corruption_milli: i32,
    pub prestige_milli: i32,
    pub legitimacy_equivalent_milli: i32,
    pub legitimacy_kind: Option<LegitimacyKind>,
    pub power_projection_milli: i32,
    pub adm_power: i32,
    pub dip_power: i32,
    pub mil_power: i32,
    pub merchants: EnvoyCount,
    pub colonists: EnvoyCount,
    pub diplomats: EnvoyCount,
    pub missionaries: EnvoyCount,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProvinceVisibility {
    #[default]
    TerraIncognita,
    Fogged,
    Visible,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CultureId(pub u32);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProvinceStateFlags(u8);
impl ProvinceStateFlags {
    pub const CAPITAL: u8 = 1;
    pub const ACTOR_CORE: u8 = 2;
    pub const HRE: u8 = 4;
    pub const PORT: u8 = 8;
    pub const UNDER_SIEGE: u8 = 16;
    pub const OCCUPIED: u8 = 32;
    pub const HAS_WINTER: u8 = 64;
    pub const NON_SELECTABLE: u8 = 128;
    pub const fn contains(self, flags: u8) -> bool {
        self.0 & flags == flags
    }
    pub const fn bits(self) -> u8 {
        self.0
    }
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RelationFlags(u32);
impl RelationFlags {
    pub const ALLY: u32 = 1;
    pub const SUBJECT: u32 = 2;
    pub const OVERLORD: u32 = 4;
    pub const RIVAL: u32 = 8;
    pub const AT_WAR: u32 = 16;
    pub const fn bits(self) -> u32 {
        self.0
    }
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }
}

impl PublishedTopbar {
    pub fn variable_bytes(&self) -> usize {
        self.player_nation_text.byte_len()
            + self.age_title.byte_len()
            + self.score_rank_text.byte_len()
            + (self.colonist_targets.len() + self.merchant_targets.len() + self.missionary_targets.len() + self.diplomat_targets.len())
                * size_of::<EnvoySlotTarget>()
    }
}
