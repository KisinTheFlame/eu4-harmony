use super::*;
use Mission::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mission {
    Templates(MapUnitId),
    Retreat,
    Fleet,
    Trade,
    Privateer,
    Pirates,
    Hunt,
    Blockade,
    Intercept,
    Explore,
    Coast,
    Circumnavigate,
    Suppress,
    Siege,
}

impl Command {
    pub fn matches_fleet_picker(&self, selection: &[MapUnitId], menu: Option<Mission>) -> bool {
        let Action::Target(kind, _) = self.action else { return false };
        let expected = if kind.exploration_type().is_some() { Explore } else { kind };
        (expected.selects_node() || expected.selects_region()) && menu == Some(expected) && self.targets.as_ref() == selection
    }
}

impl Mission {
    pub fn selects_node(self) -> bool {
        matches!(self, Trade | Privateer | Pirates)
    }

    pub fn selects_region(self) -> bool {
        matches!(self, Explore | Hunt | Blockade | Intercept)
    }

    pub fn fleet_type(self) -> Option<usize> {
        Some(match self {
            Fleet => 0,
            Trade => 1,
            Privateer => 2,
            Pirates => 3,
            Explore => 5,
            Hunt => 7,
            Blockade => 8,
            Intercept => 9,
            _ => return None,
        })
    }
}

pub mod regions;
