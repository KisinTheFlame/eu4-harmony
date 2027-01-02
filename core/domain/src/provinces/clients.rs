use super::*;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientSetup {
    pub title: GameText,
    pub description: GameText,
    pub default_name: GameText,
    pub city_government: GameText,
    pub city_description: GameText,
    pub revolution_available: bool,
    pub own_dynasty_available: bool,
}

impl ClientSetup {
    pub fn initial(&self) -> Order {
        Order::CreateClientState { name: None, government: 0, local_dynasty: !self.own_dynasty_available }
    }
    pub fn bytes(&self) -> usize {
        self.title.byte_len() + self.description.byte_len() + self.default_name.byte_len() + self.city_government.byte_len() + self.city_description.byte_len()
    }
}
