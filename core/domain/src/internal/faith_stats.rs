use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Secondary {
    pub name: GameText,
    pub frame: i32,
    pub tip: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cardinal {
    pub id: u64,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubModifier {
    pub slot: u64,
    pub sprite: GameText,
    pub texture: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub conversion: [GameText; 2],
    pub modifiers: Box<[Entry]>,
    pub sub_modifiers: Box<[SubModifier]>,
    pub subject_conversion: bool,
    pub cardinals: Box<[Cardinal]>,
    pub sort: [Tip; 4],
    pub current: Tip,
    pub secondary: Option<Secondary>,
    pub unity: i32,
    pub unity_icon: Tip,
    pub unity_value: Tip,
    pub strength: Tip,
    pub tolerance: Tip,
    pub frames: [i32; 3],
    pub icons: [Tip; 3],
    pub values: [Tip; 3],
    pub controller: Option<Tag>,
    pub controller_tip: Tip,
    pub influence: Tip,
    pub open_papacy: Tip,
    pub no_cardinals: Option<Tip>,
    pub desire: Tip,
    pub desire_label: GameText,
    pub resistance: Tip,
    pub resistance_label: GameText,
}

impl Header {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.conversion.iter().map(GameText::byte_len).sum::<usize>()
            + self.sort.iter().map(Tip::bytes).sum::<usize>()
            + entries(&self.modifiers)
            + size_of_val(&*self.sub_modifiers)
            + self.sub_modifiers.iter().map(|s| s.sprite.byte_len() + s.texture.byte_len() + s.tip.bytes()).sum::<usize>()
            + size_of_val(&*self.cardinals)
            + self.cardinals.iter().map(|c| c.tip.bytes()).sum::<usize>()
            + self.current.bytes()
            + self.secondary.as_ref().map_or(0, |s| s.name.byte_len() + s.tip.bytes())
            + self.unity_icon.bytes()
            + self.unity_value.bytes()
            + self.strength.bytes()
            + self.tolerance.bytes()
            + self.icons.iter().chain(&self.values).map(Tip::bytes).sum::<usize>()
            + self.controller_tip.bytes()
            + self.resistance.bytes()
            + self.resistance_label.byte_len()
            + self.influence.bytes()
            + self.open_papacy.bytes()
            + self.no_cardinals.as_ref().map_or(0, Tip::bytes)
            + self.desire.bytes()
            + self.desire_label.byte_len()
    }
}
