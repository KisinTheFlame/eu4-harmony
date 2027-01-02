use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavyUnit {
    pub query: Query,
    pub kind: u8,
    pub category: u8,
    pub name: GameText,
    pub cost: GameText,
    pub amount: GameText,
    pub sailors: GameText,
    pub trade_power: GameText,
    pub hull_size: GameText,
    pub cannons: GameText,
    pub speed: GameText,
    pub tooltip: GameText,
    pub delayed: GameText,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NavyMenu {
    pub limit: GameText,
    pub production: GameText,
    pub units: Box<[NavyUnit]>,
    pub flagship: bool,
    pub templates_dlc: bool,
    pub templates: Box<[Template]>,
    pub template_deletes: Box<[ConfirmPrompt]>,
    pub rows: Box<[Row]>,
    pub base_cost: GameText,
    pub sailors: GameText,
    pub enabled: bool,
    pub tooltip: GameText,
    pub delayed: GameText,
}

impl NavyMenu {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + rows_bytes(&self.rows)
            + size_of_val(&*self.units)
            + self
                .units
                .iter()
                .map(|u| {
                    [&u.name, &u.cost, &u.amount, &u.sailors, &u.trade_power, &u.hull_size, &u.cannons, &u.speed, &u.tooltip, &u.delayed]
                        .into_iter()
                        .map(GameText::byte_len)
                        .sum::<usize>()
                })
                .sum::<usize>()
            + size_of_val(&*self.templates)
            + self.templates.iter().map(|t| t.name.byte_len()).sum::<usize>()
            + size_of_val(&*self.template_deletes)
            + self.template_deletes.iter().map(ConfirmPrompt::bytes).sum::<usize>()
            + self.limit.byte_len()
            + self.production.byte_len()
            + self.base_cost.byte_len()
            + self.sailors.byte_len()
            + self.tooltip.byte_len()
            + self.delayed.byte_len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FlagshipDesign {
    pub province: ProvinceId,
    pub hull: u8,
    pub modifications: [Option<u32>; 3],
}

impl FlagshipDesign {
    pub fn new(province: ProvinceId) -> Self {
        Self { province, hull: 3, modifications: [None; 3] }
    }

    pub fn toggle(&mut self, id: u32) {
        if let Some(index) = self.modifications.iter().position(|&slot| slot == Some(id)) {
            self.modifications[index..].rotate_left(1);
            self.modifications[2] = None;
        } else if let Some(slot) = self.modifications.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(id);
        }
    }

    pub fn valid(&self, max: usize) -> bool {
        (3..=5).contains(&self.hull)
            && self
                .modifications
                .iter()
                .enumerate()
                .all(|(i, slot)| slot.is_none() || (i < max && !self.modifications[..i].contains(&None) && !self.modifications[..i].contains(slot)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagshipModification {
    pub id: u32,
    pub title: GameText,
    pub texture: GameText,
    pub modifier: GameText,
    pub maintenance: GameText,
    pub tooltip: GameText,
    pub effects: GameText,
    pub selected: bool,
    pub enabled: bool,
    pub key: GameText,
    pub upkeep: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Designer {
    pub design: FlagshipDesign,
    pub name: GameText,
    pub province: GameText,
    pub count: GameText,
    pub maintenance: GameText,
    pub maintenance_tip: GameText,
    pub icon_tip: GameText,
    pub trade: GameText,
    pub hull_size: GameText,
    pub cannons: GameText,
    pub speed: GameText,
    pub tooltip: GameText,
    pub enabled: bool,
    pub modifications: Box<[FlagshipModification]>,
    pub actor: Tag,
    pub unit: GameText,
}

impl Designer {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + size_of_val(&*self.modifications)
            + [
                &self.name,
                &self.province,
                &self.count,
                &self.maintenance,
                &self.maintenance_tip,
                &self.icon_tip,
                &self.trade,
                &self.hull_size,
                &self.cannons,
                &self.speed,
                &self.tooltip,
                &self.unit,
            ]
            .into_iter()
            .map(GameText::byte_len)
            .sum::<usize>()
            + self
                .modifications
                .iter()
                .map(|r| [&r.title, &r.texture, &r.modifier, &r.maintenance, &r.tooltip, &r.effects, &r.key].into_iter().map(GameText::byte_len).sum::<usize>())
                .sum::<usize>()
    }

    pub fn build(&self, name: GameText) -> Option<Command> {
        if !self.enabled || !valid_text(&name) {
            return None;
        }
        let keys = self
            .design
            .modifications
            .iter()
            .flatten()
            .map(|id| self.modifications.iter().find(|row| row.id == *id && row.selected).map(|row| row.key.clone()))
            .collect::<Option<Box<[_]>>>()?;
        let order = Order { design: self.design, name, unit: self.unit.clone(), keys };
        Some(Command { actor: self.actor, owner: self.actor, province: Some(self.design.province), action: Action::Flagship(Box::new(order)) })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub design: FlagshipDesign,
    pub unit: GameText,
    pub name: GameText,
    pub keys: Box<[GameText]>,
}

impl Order {
    pub fn bytes(&self) -> usize {
        size_of::<Self>() + self.unit.byte_len() + self.name.byte_len() + size_of_val(&*self.keys) + self.keys.iter().map(GameText::byte_len).sum::<usize>()
    }
}

pub fn valid_text(text: &GameText) -> bool {
    !text.as_bytes().iter().any(|b| matches!(b, b'"' | 0 | b'\r' | b'\n'))
}
