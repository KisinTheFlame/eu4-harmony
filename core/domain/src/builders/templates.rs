use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Composition {
    pub fleet: bool,
    pub provinces: u16,
    pub counts: [u16; 4],
    pub option: bool,
}

impl Composition {
    pub fn new(fleet: bool) -> Self {
        Self { fleet, provinces: 1, counts: [0; 4], option: false }
    }
    pub fn valid(self) -> bool {
        self.provinces > 0 && (self.fleet || self.counts[3] == 0) && self.counts.iter().any(|&v| v != 0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub name: GameText,
    pub plan: Composition,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TemplateSummary {
    pub templates: Box<[Template]>,
    pub unlocked: [bool; 4],
    pub max_provinces: u16,
    pub cost: i32,
    pub maintenance: i32,
    pub manpower: i32,
    pub cannons: i32,
    pub days: i32,
    pub days_unit: GameText,
}

impl TemplateSummary {
    pub fn bytes(&self) -> usize {
        size_of_val(&*self.templates) + self.templates.iter().map(|t| t.name.byte_len()).sum::<usize>() + self.days_unit.byte_len()
    }
}

impl Template {
    pub fn save(&self, actor: Tag) -> Option<Command> {
        if !self.plan.valid() || safe(&self.name).is_none() {
            return None;
        }
        Some(Command { actor, owner: actor, province: None, action: Action::Save(self.clone()) })
    }

    pub fn delete(&self, actor: Tag) -> Option<Command> {
        if !self.plan.valid() || safe(&self.name).is_none() {
            return None;
        }
        Some(Command { actor, owner: actor, province: None, action: Action::DeleteTemplate(self.clone()) })
    }
}

pub fn safe(name: &GameText) -> Option<&str> {
    let s = std::str::from_utf8(name.as_bytes()).ok()?;
    (!s.trim().is_empty() && !s.contains(['"', '\\', '\r', '\n', '\0'])).then_some(s)
}
