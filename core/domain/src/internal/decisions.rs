use super::Choice;
use super::GameText;
use super::Tip;
use crate::commands::DecisionSeed;
/// All four categories are rebuilt together. One signed seed therefore
/// identifies the scopes of every row in this particular list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Binding {
    pub list: u64,
    pub seed: i32,
}

impl Binding {
    pub fn refresh(previous: Option<Self>, list: u64, current: DecisionSeed) -> Self {
        previous.filter(|old| old.list == list).unwrap_or(Self { list, seed: current.0 })
    }

    pub fn seed(self) -> DecisionSeed {
        DecisionSeed(self.seed)
    }
}

/// The four channels travel as their original float bits. The native color
/// object's vtable is supplied only when the GUI applies the tint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Banner {
    pub kind: u32,
    pub rgba: [u32; 4],
    pub flag: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub id: u64,
    pub major: bool,
    pub muted: bool,
    pub title: GameText,
    pub description: Tip,
    pub info: Tip,
    pub targets: Box<[crate::ProvinceId]>,
    pub sprite: GameText,
    pub banner: Banner,
    pub notice: Choice,
    pub select: Choice,
}

impl Row {
    pub fn bytes(&self) -> usize {
        self.title.byte_len()
            + self.description.bytes()
            + self.info.bytes()
            + std::mem::size_of_val(&*self.targets)
            + self.sprite.byte_len()
            + self.notice.bytes()
            + self.select.bytes()
    }
}
