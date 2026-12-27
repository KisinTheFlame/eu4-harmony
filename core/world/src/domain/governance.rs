//! Values owned by one publication. Native definitions and people stay on the
//! simulation thread. Commands carry the displayed subject across a rebind.
use crate::{commands::NativeCommand, economy::GameText, Ctx, GResult, Tag, World};
use eu4_harmony_core_native::{game_string, memory::Memory, objects::GameSession, points::Point};
use std::ffi::CString;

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

trait Storage {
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
pub mod advisors;

// The capability catalog collects these shared checks once, also
// when drawing is disabled. Keep their existing group entry points.
pub use advisors::points as advisors_points;
pub use cultures::points as cultures_points;
pub use estates::points as estates_points;
pub use focus::points as focus_points;
pub use mechanics::points as mechanics_points;
pub use reforms::points as reforms_points;
mod advisor_tips;
pub(super) use advisor_tips::texture as modifier_texture;
mod court;
pub(in crate::domain) use court::{election, CLAIM, CLAIM_VALUE, ELECTIVE, HEREDITARY, RIGHTS};
mod royal;
pub use court::{Advisor, AdvisorModifier, Court, Person, RoyalAction, Seat, Succession};
pub mod cultures;
pub mod estates;
pub mod focus;
mod government;
mod government_tips;
mod modifier_boxes;
mod revolution;
mod states_general;
pub(in crate::domain) use government::{government_frame, government_title};
pub use government_tips::GovernmentTips;
pub use modifier_boxes::GovernmentModifier;
pub(in crate::domain) use modifier_boxes::FILES;
pub use revolution::{Revolution, RevolutionOrder, RevolutionSpread};
pub use states_general::{StatesGeneral, StatesGeneralSide};
mod land;
pub mod mechanics;
pub mod reforms;
#[cfg(test)]
mod tests;

mod privileges;
mod rank;
pub(in crate::domain) mod reform_tips;
mod stats;
use crate::domain::ConfirmPrompt;
pub use crate::domain::Tip;
pub use land::{Agenda, Estate, EstateEffect, Estates};
pub use privileges::{Impact, PickerRow, Privilege};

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
    CultureRow {
        name_tip: Tip,
        dev_tip: Tip,
        status_tip: Tip,
        name: GameText,
        dev: GameText,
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
    }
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

fn text(s: impl AsRef<[u8]>) -> GResult<GameText> {
    GameText::from_bytes(s).map_err(|_| "governance text exceeds the publication limit".to_string().into())
}
fn loc(m: &Memory, key: &std::ffi::CStr, values: &[(&std::ffi::CStr, &[u8])]) -> GResult<GameText> {
    text(game_string::localized_with(m, key.as_ptr() as usize, values)?)
}
fn local(m: &Memory, key: &str) -> GResult<GameText> {
    let name = CString::new(key).map_err(|_| "invalid localisation key".to_string())?;
    text(game_string::localized(m, name.as_ptr() as usize)?)
}
fn lines(parts: &[&[u8]]) -> GResult<GameText> {
    text(parts.iter().copied().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(&b'\n'))
}
impl Action {
    fn new(enabled: bool, tooltip: impl Into<Tip>, command: Command) -> Self {
        let Tip { main: tooltip, delayed } = tooltip.into();
        Self { enabled, tooltip, delayed, command, confirm: None }
    }
    fn confirmed(mut self, title: GameText, body: GameText) -> Self {
        self.confirm = Some(ConfirmPrompt { title, body });
        self
    }
}
fn action(enabled: bool, tooltip: impl Into<Tip>, written: String) -> GResult<Action> {
    Ok(Action::new(enabled, tooltip, Command::Written(text(written)?)))
}
pub fn points() -> Vec<Point> {
    let mut p = court::points();
    p.extend(advisor_tips::points());
    p.extend(royal::points());
    p.extend(government::points());
    p.extend(government_tips::points());
    p.extend(modifier_boxes::points());
    p.extend(revolution::points());
    p.extend(states_general::points());
    p.extend(land::points());
    p.extend(privileges::points());
    p.extend(rank::points());
    p.extend(reform_tips::points());
    p.extend(stats::points());
    p
}
fn context(m: &Memory, w: &World) -> GResult<Ctx> {
    let player = w.player.acting().ok_or_else(|| "no country in view".to_string())?;
    Ok(Ctx { world: w.world, date: w.date, countries: w.countries, player, country: crate::country(m, w, player)? })
}
pub fn evaluate(m: &Memory, w: &World, q: &Query) -> GResult<Snapshot> {
    if *q == Query::Empty {
        return Ok(Snapshot::Empty);
    }
    let ctx = context(m, w)?;
    Ok(match q {
        Query::Empty => Snapshot::Empty,
        Query::Court => Snapshot::Court(Box::new(court::capture(m, &ctx)?)),
        Query::Government => Snapshot::Government(Box::new(government::capture(m, &ctx)?)),
        Query::Estates => Snapshot::Estates(Box::new(land::capture(m, &ctx)?)),
    })
}
pub fn build_command<'m>(m: &'m Memory, w: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    let ctx = context(m, w).ok()?;
    if actor != Some(ctx.player) {
        return None;
    }
    let written = match command {
        Command::Succession(order) => court::succession_order(m, &ctx, *order).ok()??,
        Command::Revolution(order) => revolution::order(m, &ctx, *order).ok()??,
        Command::Interaction { mechanic, interaction } => government::interaction_order(m, &ctx, mechanic, interaction).ok()??,
        Command::Written(s) => std::str::from_utf8(s.as_bytes()).ok()?.to_owned(),
        Command::Focus { before, after } => {
            if m.i32(ctx.country.addr() + focus::FOCUS).ok()? != *before || focus::MAY_CHANGE.call(m, [ctx.country.addr(), 0]).ok()? as u8 == 0 {
                return None;
            }
            focus::written(ctx.player.letters(), *after)
        }
        Command::Advisor { seat, occupant, order } => court::order(m, &ctx, *seat, *occupant, *order).ok()??,
    };
    NativeCommand::from_written(m, &written).ok()
}
