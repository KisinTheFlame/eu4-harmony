use super::len;
use super::rows;
use crate::GameText;

use crate::ConfirmPrompt;
use crate::Tag;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vassals {
    pub enabled: bool,
    pub entries: Box<[Vassal]>,
}

impl Vassals {
    pub fn bytes(&self) -> usize {
        rows(&self.entries, |v| len(&v.name) + len(&v.provinces) + len(&v.tooltip) + v.confirm.as_ref().map_or(0, ConfirmPrompt::bytes))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vassal {
    pub tag: Tag,
    pub name: GameText,
    pub provinces: GameText,
    pub tooltip: GameText,
    pub confirm: Option<ConfirmPrompt>,
}
