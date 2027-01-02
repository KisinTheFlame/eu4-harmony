use super::formatting::tip_bytes;
use super::formatting::Tip;
use super::*;
use std::ffi::CStr;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shield {
    pub enemy: Tag,
    pub progress: GameText,
    pub sprite: &'static [u8],
    pub tip: Tip,
    pub enthusiasm: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Participant {
    pub tag: Tag,
    pub name: GameText,
    pub leader: bool,
    pub enthusiasm: i32,
    pub rating: GameText,
    pub exhaustion_text: GameText,
    pub stability_text: GameText,
    pub balance_text: GameText,
    pub participation_text: GameText,
    pub tips: Vec<(&'static CStr, Tip)>,
    pub no_peace: bool,
    pub no_full_ally: bool,
    pub exhaustion: i32,
    pub stability: i32,
    pub balance: i32,
    pub participation: i32,

    pub forces: Forces,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Forces {
    pub infantry: i64,
    pub cavalry: i64,
    pub artillery: i64,
    pub heavy: i64,
    pub light: i64,
    pub galleys: i64,
    pub transports: i64,
    pub losses: [i32; 3],
}

impl Forces {
    pub fn total(rows: &[Participant]) -> Self {
        let mut total = Self::default();
        for row in rows {
            let f = row.forces;
            total.infantry += f.infantry;
            total.cavalry += f.cavalry;
            total.artillery += f.artillery;
            total.heavy += f.heavy;
            total.light += f.light;
            total.galleys += f.galleys;
            total.transports += f.transports;
            for (sum, n) in total.losses.iter_mut().zip(f.losses) {
                *sum += n;
            }
        }
        total
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Battle {
    pub index: usize,
    pub land: bool,
    pub name: GameText,
    pub numbers: GameText,
    pub score: i32,
    pub won: bool,
    pub outcome: GameText,
    pub tips: Vec<(&'static CStr, Tip)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    pub name: GameText,
    pub started: GameText,
    pub date: i32,
    pub max_score: i32,
    pub cb: GameText,
    pub progress: Option<i32>,
    pub can_offer: bool,
    pub surrender: bool,
    pub leadership: bool,
    pub losses: bool,
    pub counts: Vec<(&'static CStr, GameText, Tip)>,
    pub tips: Vec<(&'static CStr, Tip)>,
    pub goal: GameText,

    pub tick_frame: i32,
    pub score: i32,

    pub us: Box<[Participant]>,
    pub them: Box<[Participant]>,
    pub battles: Box<[Battle]>,
}

impl Overview {
    pub fn variable_bytes(&self) -> usize {
        len(&self.name)
            + len(&self.goal)
            + len(&self.started)
            + len(&self.cb)
            + tip_bytes(&self.tips)
            + size_of_val(self.counts.as_slice())
            + self.counts.iter().map(|(_, v, t)| len(v) + t.bytes()).sum::<usize>()
            + size_of_val(self.us.as_ref())
            + size_of_val(self.them.as_ref())
            + self
                .us
                .iter()
                .chain(&self.them)
                .map(|p| {
                    len(&p.name)
                        + len(&p.rating)
                        + len(&p.exhaustion_text)
                        + len(&p.stability_text)
                        + len(&p.balance_text)
                        + len(&p.participation_text)
                        + tip_bytes(&p.tips)
                })
                .sum::<usize>()
            + size_of_val(self.battles.as_ref())
            + self.battles.iter().map(|b| len(&b.name) + len(&b.numbers) + len(&b.outcome) + tip_bytes(&b.tips)).sum::<usize>()
    }
}
