use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shinto {
    pub isolationism: Isolationism,
    pub possible: Box<[Incident]>,
    pub active: Box<[Incident]>,
    pub past: Box<[Incident]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Isolationism {
    pub frame: i32,
    pub value: GameText,
    pub mechanic: Tip,
    pub current: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incident {
    pub frame: i32,
    pub tip: Tip,
}

impl Shinto {
    pub fn bytes(&self) -> usize {
        let levels = &self.isolationism;
        size_of::<Self>()
            + levels.value.byte_len()
            + levels.mechanic.bytes()
            + levels.current.bytes()
            + [&self.possible, &self.active, &self.past]
                .into_iter()
                .map(|rows| std::mem::size_of_val(&**rows) + rows.iter().map(|row| row.tip.bytes()).sum::<usize>())
                .sum::<usize>()
    }
}
