use super::*;
values! {
    StatesGeneralSide {
        sprite: GameText,
        tip: Tip,
    }
}

values! {
    StatesGeneral {
        statists: StatesGeneralSide,
        monarchists: StatesGeneralSide,
        value: GameText,
        tip: GameText,
    }
    balance: i32,
}
