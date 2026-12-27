use super::rows;
use super::GameText;
use super::Tag;
use crate::dialogs::formatting::Tip;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statuses {
    pub rows: Box<[Status]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub sprite: GameText,
    pub tip: Tip,
    pub shields: Box<[Shield]>,
    pub template: &'static [u8],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shield {
    pub tag: Tag,
    pub enabled: bool,
    pub tip: Tip,
    pub progress: Option<i32>,
    pub value: Option<GameText>,
}

impl Statuses {
    pub fn bytes(&self) -> usize {
        rows(&self.rows, |r| r.sprite.byte_len() + r.tip.bytes() + rows(&r.shields, |s| s.tip.bytes() + s.value.as_ref().map_or(0, GameText::byte_len)))
    }
}
