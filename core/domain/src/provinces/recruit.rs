use super::*;
use std::ffi::CStr;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recruitment {
    pub army: RecruitmentPanel,
    pub navy: RecruitmentPanel,
    pub queue: Vec<QueuedUnit>,
    pub label: GameText,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecruitmentPanel {
    pub limit: GameText,
    pub headers: Vec<(&'static CStr, Tip)>,
    pub units: Vec<RecruitmentRow>,
    pub flagship: Option<RecruitmentRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedUnit {
    pub mercenary: bool,
    pub name: GameText,
    pub date: GameText,
    pub frame: i32,
    pub cancel: Action,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecruitmentRow {
    pub recruit: Option<Action>,
    pub enabled: bool,
    pub banner: Tip,
    pub values: Vec<(&'static CStr, RecruitmentValue, Tip)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecruitmentValue {
    Frame(i32),
    Label(GameText),
}

impl Recruitment {
    pub fn bytes(&self) -> usize {
        self.label.byte_len()
            + self.queue.capacity() * size_of::<QueuedUnit>()
            + self.queue.iter().map(|q| q.name.byte_len() + q.date.byte_len()).sum::<usize>()
            + [&self.army, &self.navy]
                .into_iter()
                .map(|p| {
                    p.limit.byte_len()
                        + p.headers.capacity() * size_of::<(&CStr, Tip)>()
                        + p.headers.iter().map(|h| h.1.bytes()).sum::<usize>()
                        + p.units.capacity() * size_of::<RecruitmentRow>()
                        + p.units
                            .iter()
                            .chain(&p.flagship)
                            .map(|row| {
                                row.banner.bytes()
                                    + row.values.capacity() * size_of::<(&CStr, RecruitmentValue, Tip)>()
                                    + row
                                        .values
                                        .iter()
                                        .map(|(_, v, t)| {
                                            t.bytes()
                                                + match v {
                                                    RecruitmentValue::Frame(_) => 0,
                                                    RecruitmentValue::Label(label) => label.byte_len(),
                                                }
                                        })
                                        .sum::<usize>()
                            })
                            .sum::<usize>()
                })
                .sum::<usize>()
    }
}
