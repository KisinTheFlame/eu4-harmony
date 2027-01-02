use super::Choice;
use super::GameText;
use super::Tip;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Personality {
    pub texture: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: u64,
    pub location: Option<crate::ProvinceId>,
    pub name: GameText,
    pub assignment: GameText,
    pub overview: Tip,
    pub kind: Tip,
    pub frame: i32,
    pub female: bool,
    pub pips: [i32; 4],
    pub personality: Option<Personality>,
    pub dismiss: Choice,
    pub detach: Choice,
}

impl Row {
    pub fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.assignment.byte_len()
            + self.overview.bytes()
            + self.kind.bytes()
            + self.personality.as_ref().map_or(0, |p| p.texture.byte_len() + p.tip.bytes())
            + self.dismiss.bytes()
            + self.detach.bytes()
    }
}
