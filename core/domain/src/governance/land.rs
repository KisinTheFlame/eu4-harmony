use super::*;
use crate::ProvinceId;
values! {
    EstateEffect {
        text: GameText,
        texture: GameText,
    }
}

values! {
    Estate {
        name: GameText,
        name_tip: Tip,
        land: GameText,
        share_tip: Tip,
        loyalty: GameText,
        loyalty_tip: Tip,
        influence: GameText,
        influence_tip: Tip,
        effects: Box<[EstateEffect]>,
        modifier_tip: Tip,
        count: GameText,
        count_tip: Tip,
        picker_subtitle: GameText,
        privileges: Box<[Privilege]>,
    }
    id: usize,
    icon: i32,
    slice: Slice,
}

impl Storage for ProvinceId {
    fn bytes(&self) -> usize {
        0
    }
}

values! {
    Agenda {
        key: GameText,
        reward: GameText,
        tip: GameText,
        targets: Box<[ProvinceId]>,
    }
    expires: i32,
    icon: i32,
}

values! {
    Estates {
        crown: GameText,
        share_tip: Tip,
        effects: Box<[EstateEffect]>,
        modifier_tip: Tip,
        manage: GameText,
        picker_title: GameText,
        agenda: Option<Agenda>,
        agenda_title: GameText,
        interactions: Box<[Interaction]>,
        estates: Box<[Estate]>,
    }
    slice: Slice,
    has_crown_range: bool,
}
