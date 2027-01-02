use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rite {
    Convert,
    Secondary,
    Deity,
    Cult,
    Icon,
    Aspect,
    Anglican,
    Jewish,
    Ancestor,
    Scholar,
    Harmonize,
    Fervor,
    Blessing,
    Guru,
    Teaching,
    Reform,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub ancestors: Option<Box<ancestors::Ancestors>>,
    pub kind: Rite,
    pub title: GameText,
    pub items: Box<[Entry]>,
    pub button: Tip,
    pub current: Tip,
    pub current_name: GameText,
    pub current_effect: GameText,
    pub current_frame: Option<i32>,
    pub row_tips: Box<[Tip]>,
    pub icon_tips: Box<[Tip]>,
    pub enabled: bool,
    pub fervor: Option<Box<FervorValues>>,
    pub holy_sites: Box<[HolySite]>,
    pub conversion_modifiers: Box<[Box<[Entry]>]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HolySite {
    pub destination: Option<crate::ProvinceId>,
    pub name: GameText,
    pub tip: Tip,
    pub held: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FervorValues {
    pub change: GameText,
    pub value: GameText,
    pub change_tip: Tip,
    pub value_tip: Tip,
}

impl Options {
    pub fn new(kind: Rite, items: Vec<Entry>) -> Self {
        Self {
            kind,
            ancestors: None,
            title: GameText::empty(),
            items: items.into_boxed_slice(),
            button: Tip::default(),
            current: Tip::default(),
            current_name: GameText::empty(),
            current_effect: GameText::empty(),
            current_frame: None,
            row_tips: Box::default(),
            icon_tips: Box::default(),
            enabled: true,
            fervor: None,
            holy_sites: Box::default(),
            conversion_modifiers: Box::default(),
        }
    }

    pub fn bytes(&self) -> usize {
        entries(&self.items)
            + self.ancestors.as_deref().map_or(0, ancestors::Ancestors::bytes)
            + self.title.byte_len()
            + self.button.bytes()
            + self.current.bytes()
            + self.current_name.byte_len()
            + self.current_effect.byte_len()
            + std::mem::size_of_val(&*self.row_tips)
            + self.row_tips.iter().map(Tip::bytes).sum::<usize>()
            + std::mem::size_of_val(&*self.icon_tips)
            + self.icon_tips.iter().map(Tip::bytes).sum::<usize>()
            + std::mem::size_of_val(&*self.holy_sites)
            + self.holy_sites.iter().map(|s| s.name.byte_len() + s.tip.bytes()).sum::<usize>()
            + std::mem::size_of_val(&*self.conversion_modifiers)
            + self.conversion_modifiers.iter().map(|rows| entries(rows)).sum::<usize>()
            + self
                .fervor
                .as_ref()
                .map_or(0, |v| std::mem::size_of::<FervorValues>() + v.change.byte_len() + v.value.byte_len() + v.change_tip.bytes() + v.value_tip.bytes())
    }
}
