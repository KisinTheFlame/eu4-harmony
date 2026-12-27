/// A country tag, a u64: three letters, then at these bit positions the
/// country's index (i16), its kind (u8) and a byte that is nonzero when the
/// tag is valid.
pub mod tag {
    pub const INDEX: usize = 32;
    pub const KIND: usize = 48;
    pub const VALID: usize = 56;
    pub const OBSERVE: u8 = 7;
    /// The kind of rebel factions.
    pub const REBELS: u8 = 7;
}

/// Country tag as stored by the game (see [`tag`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tag(pub u64);
impl Tag {
    pub const NONE: Self = Self(0x2d2d2d);
    pub fn index(self) -> i16 {
        (self.0 >> tag::INDEX) as u16 as i16
    }
    pub fn kind(self) -> u8 {
        (self.0 >> tag::KIND) as u8
    }
    pub fn valid(self) -> bool {
        self.0 >> tag::VALID != 0
    }
    /// A real country (not a rebel faction or an empty tag).
    pub fn normal(self) -> bool {
        self.valid() && self.index() > 0 && self.kind() != tag::REBELS
    }
    pub fn letters(self) -> [u8; 3] {
        let b = self.0.to_le_bytes();
        [b[0], b[1], b[2]]
    }
}
pub const MAX_COUNTRY_TAG_SLOTS: usize = 32_767;
pub const MAX_PROVINCES: usize = 50_000;
/// The player of a game going on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Player {
    /// The player plays this country.
    Plays(Tag),
    /// Observe mode: the player plays no country. `own` is the observer's
    /// tag, `in_view` the country in view, if any.
    Observes { own: Tag, in_view: Option<Tag> },
}

impl Player {
    /// The player's own tag. A session lasts while it does: a change of the
    /// country in view leaves it as it is (ADR
    /// observe-mode-acts-as-the-country-in-view).
    pub fn own(self) -> Tag {
        match self {
            Self::Plays(country) => country,
            Self::Observes { own, .. } => own,
        }
    }

    /// The country remote control and extensions act as: the one played, or
    /// the one in view; none while the player observes with none in view.
    pub fn acting(self) -> Option<Tag> {
        match self {
            Self::Plays(country) => Some(country),
            Self::Observes { in_view, .. } => in_view,
        }
    }

    pub fn observing(self) -> bool {
        matches!(self, Self::Observes { .. })
    }

    /// The tag the game takes for the player's country, as its getter
    /// (`0x811b20`) gives it: the fog of war is that country's, and with
    /// none, the observer's, which hides nothing.
    pub fn seen_as(self) -> Tag {
        self.acting().unwrap_or(self.own())
    }
}
/// How many envoys of a kind a country has in total and how many are free.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnvoyCount {
    pub total: u32,
    pub free: u32,
}
