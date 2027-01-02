use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SuccessionWarKey {
    pub actor: Tag,
    pub subject: Tag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub key: SuccessionWarKey,
    pub valid: bool,
}

impl SuccessionWarKey {
    pub fn matches(self, actor: Tag, subject: Tag) -> bool {
        self.actor.index() == actor.index() && self.subject.index() == subject.index()
    }
}
