use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nation {
    pub tag: Tag,
    pub name: GameText,
    pub groups: u16,
    pub viewer: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub kind: u32,
    pub number: i32,
    pub wide: i64,
    pub help: GameText,
    pub delayed: GameText,
    pub rgba: [u32; 4],
    pub color_type: u32,
    pub color_empty: bool,
    pub text: GameText,
    pub flags: Box<[Tag]>,
    pub image: GameText,
    pub frame: i32,
    pub enabled: bool,
    pub state: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub nation: Option<usize>,
    pub cells: Box<[Cell]>,
    pub series: Box<[i32]>,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ledger {
    pub table: Table,
    pub filters: Box<[GameText]>,
    pub years: Option<[i32; 5]>,
    pub nations: Box<[Nation]>,
    pub lines: Box<[Line]>,
}

impl Ledger {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(&*self.filters)
            + self.filters.iter().map(GameText::byte_len).sum::<usize>()
            + size_of_val(&*self.nations)
            + self.nations.iter().map(|n| n.name.byte_len()).sum::<usize>()
            + size_of_val(&*self.lines)
            + self.lines.iter().map(|l| size_of_val(&*l.cells) + size_of_val(&*l.series) + l.cells.iter().map(Cell::bytes).sum::<usize>()).sum::<usize>()
    }
}

impl Cell {
    pub fn bytes(&self) -> usize {
        size_of_val(&*self.flags) + self.image.byte_len() + self.text.byte_len() + self.help.byte_len() + self.delayed.byte_len()
    }
    pub fn key(&self) -> i64 {
        if matches!(self.kind, 13..=15) {
            self.wide
        } else {
            i64::from(self.number)
        }
    }
}
