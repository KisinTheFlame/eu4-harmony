use super::Entry;
use crate::Tip;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chooser {
    pub frame: Option<i32>,
    pub enabled: bool,
    pub tip: Tip,
    pub rows: Box<[Entry]>,
}
