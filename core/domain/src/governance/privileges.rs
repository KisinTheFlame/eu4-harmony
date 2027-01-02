use super::*;
values! {
    Privilege {
        name: GameText,
        sprite: GameText,
        action: Action,
        granted_tip: Tip,
        picker: Option<Box<PickerRow>>,
    }
    id: usize,
    granted: bool,
}

values! {
    PickerRow {
        title: GameText,
        description: GameText,
        modifiers: GameText,
        effects: GameText,
        cooldown: GameText,
        action: Action,
        impacts: [Impact; 4],
    }
}

values! {
    Impact {
        value: GameText,
        tooltip: GameText,
        texture: GameText,
    }
}
