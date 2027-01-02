use super::GameText;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub picker_title: GameText,
    pub enacted_title: GameText,
    pub enacted_effect: GameText,
}

impl View {
    pub fn bytes(&self) -> usize {
        self.picker_title.byte_len() + self.enacted_title.byte_len() + self.enacted_effect.byte_len()
    }
}
