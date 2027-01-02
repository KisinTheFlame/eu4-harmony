use super::*;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnitPicker {
    pub caption: GameText,
    pub active: bool,
    pub tooltip: Tip,
    pub description: GameText,
    pub rows: Box<[UnitRow]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitRow {
    pub id: u64,
    pub name: GameText,
    pub selection: Choice,
    pub level: i32,
    pub required: GameText,
    pub level_tip: Tip,
    pub pips: [UnitPip; 6],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitPip {
    pub frame: i32,
    pub tooltip: Tip,
}

impl UnitPicker {
    pub fn bytes(&self) -> usize {
        self.caption.byte_len()
            + self.tooltip.bytes()
            + self.description.byte_len()
            + std::mem::size_of_val(&*self.rows)
            + self
                .rows
                .iter()
                .map(|row| {
                    row.name.byte_len()
                        + row.selection.bytes()
                        + row.required.byte_len()
                        + row.level_tip.bytes()
                        + row.pips.iter().map(|p| p.tooltip.bytes()).sum::<usize>()
                })
                .sum::<usize>()
    }

    pub fn visible_rows(&self, outdated: bool) -> impl Iterator<Item = &UnitRow> {
        let mut top = 0;
        self.rows.iter().filter(move |row| {
            if top == 0 {
                top = row.level;
            }
            outdated || row.selection.command.is_none() || row.level == top
        })
    }
}
