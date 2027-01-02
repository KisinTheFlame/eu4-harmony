use crate::economy::GameText;
use crate::Tag;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub princes: GameText,
    pub free_cities: GameText,
    pub status_sprite: GameText,
    pub diet_location: GameText,
    pub official: i32,
    pub heretic: i32,
    pub status: u32,
    pub empty_electors: u8,
    pub leagues: bool,
    pub may_vote: bool,
    pub candidates: Vec<Candidate>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub country: Tag,
    pub name: GameText,
    pub opinion: i16,
    pub value: GameText,
    pub vote: super::Choice,
}

impl View {
    pub fn bytes(&self) -> usize {
        self.princes.byte_len()
            + self.free_cities.byte_len()
            + self.status_sprite.byte_len()
            + self.diet_location.byte_len()
            + self.candidates.capacity() * size_of::<Candidate>()
            + self.candidates.iter().map(|c| c.name.byte_len() + c.value.byte_len() + c.vote.bytes()).sum::<usize>()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub elector: bool,
    pub free_city: bool,
    pub vote_on_cooldown: bool,
    pub toggle: Option<Box<ReformVote>>,
    pub revoke: Option<Box<super::Choice>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReformVote {
    pub supports: bool,
    pub choice: super::Choice,
}

impl Entry {
    pub fn bytes(&self) -> usize {
        self.toggle.as_ref().map_or(0, |vote| size_of::<ReformVote>() + vote.choice.bytes())
            + self.revoke.as_ref().map_or(0, |choice| size_of::<super::Choice>() + choice.bytes())
    }

    pub fn choices(&self) -> impl Iterator<Item = &super::Choice> {
        self.toggle.iter().map(|vote| &vote.choice).chain(self.revoke.as_deref())
    }
}
