use super::rows;

use super::Tag;
use super::Tip;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shield {
    pub tag: Tag,
    pub tip: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shields {
    pub outgoing: Box<[Shield]>,
    pub incoming: Box<[Shield]>,
    pub transfers: Box<[Shield]>,
}

impl Shields {
    pub fn bytes(&self) -> usize {
        [&self.outgoing, &self.incoming, &self.transfers].into_iter().map(|group| rows(group, |s| s.tip.bytes())).sum()
    }
}
