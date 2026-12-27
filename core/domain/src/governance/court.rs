use super::*;
values! {
    Person {
        name: GameText,
        age: GameText,
        skills: [GameText; 3],
        skill_tips: [Tip; 3],
        claim: GameText,
        traits: Box<[Personality]>,
    }
    female: bool,
    age_years: i32,
}

values! {
    Personality {
        tip: Tip,
        texture: GameText,
    }
    progress: Option<i32>,
}

values! {
    AdvisorModifier {
        text: GameText,
        texture: GameText,
    }
}

values! {
    Advisor {
        name: GameText,
        sprite: GameText,
        title: GameText,
        skill: GameText,
        salary: GameText,
        price: GameText,
        hire: Option<Action>,
        fire: Option<Action>,
        promote: Option<Action>,
        culture: Tip,
        religion: Tip,
        skill_tip: Tip,
        name_tip: Tip,
        effect_tip: Tip,
        button_tip: Tip,
        salary_tip: Tip,
        age_tip: Tip,
        age: GameText,
        home: GameText,
        effect: GameText,
        texture: GameText,
        modifiers: Box<[AdvisorModifier]>,
    }
    id: u32,
    seat: usize,
    skill_level: i32,
    culture_frame: i32,
    religion_frame: i32,
}

values! {
    Seat {
        monthly: GameText,
        power: GameText,
        button: Tip,
        name: Tip,
        culture: Tip,
        religion: Tip,
        gain: Tip,
        progress: Tip,
    }
    progress_frame: i32,
}

impl Seat {
    pub fn empty() -> Self {
        Self {
            monthly: GameText::empty(),
            power: GameText::empty(),
            progress_frame: 1,
            button: Tip::default(),
            name: Tip::default(),
            culture: Tip::default(),
            religion: Tip::default(),
            gain: Tip::default(),
            progress: Tip::default(),
        }
    }
}

values! {
    Court {
        succession: [Option<Action>; 3],
        extend: Option<Action>,
        support: Option<Action>,
        election: GameText,
        absent: [GameText; 3],
        no_advisor: GameText,
        family: [Option<Person>; 3],
        family_tips: [Tip; 3],
        focus: [Action; 3],
        advisors: Box<[Advisor]>,
        seats: [Seat; 3],
        purchase: GameText,
    }
    current_focus: i32,
    support_dlc: bool,
    heir_crown: bool,
    consort_crown: bool,
    heir_banner: bool,
    consort_banner: bool,
    show_claim: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoyalAction {
    Abdicate,
    Extend,
    Disinherit,
    Introduce,
    Support,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Succession {
    pub action: RoyalAction,
    pub ruler: Option<u64>,
    pub heir: Option<u64>,
    pub candidate: Option<u64>,
}

impl Succession {
    pub fn action(self) -> RoyalAction {
        self.action
    }
}
