use super::super::len;
use super::GameText;
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Header {
    pub capital: Option<crate::ProvinceId>,
    pub glow: bool,
    pub hre: bool,
    pub rank: i32,
    pub title: GameText,
    pub religion: i32,
    pub secondary: Option<i32>,
    pub school: Option<GameText>,
    pub tech_group: i32,
    pub personality: i32,
    pub ruler: GameText,
    pub ruler_gender: Option<i32>,
    pub ruler_adm: GameText,
    pub ruler_dip: GameText,
    pub ruler_mil: GameText,
    pub heir: Option<GameText>,
    pub heir_gender: Option<i32>,
    pub heir_info: Option<GameText>,
    pub election: Option<GameText>,
    pub cultures: GameText,
    pub improve: GameText,
    pub slots: GameText,
    pub reputation: GameText,
    pub towards: Option<Direction>,
    pub from: Option<Direction>,
    pub ideas: GameText,
    pub policies: GameText,
    pub revanchism: GameText,
    pub score: GameText,
    pub corruption: GameText,
    pub spy: GameText,
    pub prestige: GameText,
    pub stability: GameText,
    pub adm: GameText,
    pub dip: GameText,
    pub mil: GameText,
    pub forces: Forces,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Direction {
    pub opinion: GameText,
    pub attitude: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Forces {
    pub land: GameText,
    pub navy: GameText,
    pub manpower: GameText,
}

impl Header {
    pub fn bytes(&self) -> usize {
        [
            &self.title,
            &self.ruler,
            &self.ruler_adm,
            &self.ruler_dip,
            &self.ruler_mil,
            &self.cultures,
            &self.improve,
            &self.slots,
            &self.reputation,
            &self.ideas,
            &self.policies,
            &self.revanchism,
            &self.score,
            &self.corruption,
            &self.spy,
            &self.prestige,
            &self.stability,
            &self.adm,
            &self.dip,
            &self.mil,
            &self.forces.land,
            &self.forces.navy,
            &self.forces.manpower,
        ]
        .into_iter()
        .map(len)
        .sum::<usize>()
            + [&self.school, &self.heir, &self.heir_info, &self.election].into_iter().flatten().map(len).sum::<usize>()
            + [&self.towards, &self.from].into_iter().flatten().map(|d| len(&d.opinion)).sum::<usize>()
    }
}
