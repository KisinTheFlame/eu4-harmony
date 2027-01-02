use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disaster {
    pub id: u64,
    pub frame: i32,
    pub sprite: GameText,
    pub icon: Tip,
    pub progress: Tip,
}

impl Disaster {
    pub fn bytes(&self) -> usize {
        self.sprite.byte_len() + self.icon.bytes() + self.progress.bytes()
    }
}
