//! Values owned by one publication. Native definitions and people stay on the
//! simulation thread. Commands carry the displayed subject across a rebind.
pub mod advisors;

// The capability catalog collects these shared checks once, also
// when drawing is disabled. Keep their existing group entry points.
pub use advisors::points as advisors_points;
pub use cultures::points as cultures_points;
pub use estates::points as estates_points;
pub use focus::points as focus_points;
pub use mechanics::points as mechanics_points;
pub use reforms::points as reforms_points;
mod court;
pub use court::{RoyalAction, Succession};
pub mod cultures;
pub mod estates;
pub mod focus;
mod government;
mod land;
pub mod mechanics;
pub mod reforms;
#[cfg(test)]
mod tests;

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
values! {
    Action {
        tooltip: GameText,
        command: Command,
    }
    enabled: bool,
}
values! {
    Person {
        name: GameText,
        age: GameText,
        skills: [GameText; 3],
        claim: GameText,
        traits: Box<[GameText]>,
    }
}
values! {
    Advisor {
        name: GameText,
        sprite: GameText,
        title: GameText,
        skill: GameText,
        salary: GameText,
        price: GameText,
        hire: Option<Action>,
        fire: Option<Action>,
        promote: Option<Action>,
    }
    id: u32,
    seat: usize,
}
values! {
    Court {
        succession: [Action; 3],
        confirm: GameText,
        family: [Option<Person>; 3],
        focus: [Action; 3],
        advisors: Box<[Advisor]>,
        power: [GameText; 3],
    }
    current_focus: i32,
}
values! {
    CultureRow {
        name: GameText,
        dev: GameText,
        primary: Option<Action>,
        promote: Option<Action>,
        demote: Option<Action>,
    }
    id: i32,
    whole: i32,
    status: i32,
}
values! {
    Modifier {
        text: GameText,
    }
    index: i32,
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
        reforms: Box<[Reform]>,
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
    PowerBar { label:GameText, } percent:i32,
}
values! {
    Mechanic {
        name: GameText,
        powers: Box<[GameText]>,
        interactions: Box<[Interaction]>,
    }
}
values! {
    Government {
        authority: GameText,
        maximum: GameText,
        name: GameText,
        upgrade: Action,
        strengthen: Action,
        progress: GameText,
        available: GameText,
        primary: GameText,
        slots: GameText,
        accepted: Box<[CultureRow]>,
        other: Box<[CultureRow]>,
        tiers: Box<[Tier]>,
        modifier_summary: GameText,
        modifiers: Box<[Modifier]>,
        mechanics: Box<[Mechanic]>,
    }
    progress_percent: i32,
    rank: i32,
    assimilation: bool,
    zeal: bool,
}
values! {
    Privilege {
        effects: GameText,
        name: GameText,
        sprite: GameText,
        action: Action,
    }
    id: usize,
    granted: bool,
}
values! {
    Estate {
        name: GameText,
        land: GameText,
        loyalty: GameText,
        influence: GameText,
        effects: Box<[GameText]>,
        count: GameText,
        privileges: Box<[Privilege]>,
    }
    id: usize,
    icon: i32,
}
values! {
    Estates {
        crown: GameText,
        effects: Box<[GameText]>,
        agenda: GameText,
        requirements: GameText,
        interactions: Box<[Interaction]>,
        estates: Box<[Estate]>,
    }
    agenda_icon: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Focus { before: i32, after: i32 },
    Advisor { seat: usize, occupant: Option<u32>, order: AdvisorOrder },
    Succession(Succession),
    Written(GameText),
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
            _ => 0,
        }
    }
}

fn text(s: impl AsRef<[u8]>) -> GResult<GameText> {
    GameText::from_bytes(s).map_err(|_| "governance text exceeds the publication limit".to_string().into())
}
fn local(m: &Memory, key: &str) -> GResult<GameText> {
    let name = CString::new(key).map_err(|_| "invalid localisation key".to_string())?;
    text(game_string::localized(m, name.as_ptr() as usize)?)
}
fn lines(parts: &[&[u8]]) -> GResult<GameText> {
    text(parts.iter().copied().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(&b'\n'))
}
fn action(enabled: bool, tooltip: GameText, written: String) -> GResult<Action> {
    Ok(Action { enabled, tooltip, command: Command::Written(text(written)?) })
}
fn check(m: &Memory, call: impl FnOnce(usize) -> Result<usize, String>, name: &GameText, written: String) -> GResult<Action> {
    let (can, why) = game_string::written(m, call)?;
    action(can as u8 != 0, lines(&[name.as_bytes(), &why])?, written)
}
pub fn points() -> Vec<Point> {
    let mut p = court::points();
    p.extend(government::points());
    p.extend(land::points());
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
