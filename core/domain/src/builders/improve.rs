use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImproveRule {
    pub index: usize,
    pub button: Choice,
    pub diplomats: Box<[AutomatedDiplomat]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutomatedDiplomat {
    pub id: i32,
    pub tooltip: GameText,
    pub delayed: GameText,
    pub orders: Box<[Command]>,
}

impl ImproveRule {
    pub fn bytes(&self) -> usize {
        self.button.bytes()
            + size_of_val(&*self.diplomats)
            + self.diplomats.iter().map(|d| d.tooltip.byte_len() + d.delayed.byte_len() + size_of_val(&*d.orders)).sum::<usize>()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Assign(usize),
    Release(Assignment),
    Recall(Assignment),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub index: usize,
    pub id: i32,
    pub recall: Option<Mission>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mission {
    pub destination: Option<ProvinceId>,
    pub kind: u32,
}

impl Assignment {
    pub fn orders(self, actor: Tag) -> Box<[Command]> {
        let release = Order::Release(self).command(actor);
        if self.recall.is_some() {
            Box::new([release, Order::Recall(self).command(actor)])
        } else {
            Box::new([release])
        }
    }
}

impl Order {
    pub fn command(self, actor: Tag) -> Command {
        Command { owner: actor, actor, province: None, action: Action::Automate(self) }
    }
}
