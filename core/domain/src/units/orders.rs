use super::*;
pub use missions::Mission;
pub use nodes::MissionNode;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Reinforce(usize),
    RecruitmentBusy,
    Pick(Mission),
    Area(i32),
    Apply(Mission),
    Target(Mission, i32),
    Retreat { unit: u64, destination: u32 },
    Transfer(u64),
    TransferKind { source: MapUnitId, kind: usize, half: bool },
    Template { index: usize, plan: crate::builders::Composition },
    NewUnit,
    Split,
    ConformToTemplate,
    Merge,
    Disband,
    Consolidate { keep: bool },
    Drill,
    March,
    Embark,
    Attach { target: u64, country: Tag },
    ChooseAttachment,
    Detach,
    AutoTransport,
    Mothball,
    DetachSiege,
    DetachBlockade,
    DetachDamaged,
    Upgrade,
    Stop(Mission),
    DetachSpecial,
    DetachKind(usize),
    Seize,
    Burn,
    Attack,
    Scorch,
    Raid,
    HomeAtWar,
    ForeignArmies,
    Rebel,
    Carpet,
    LandExplore,
    SupplyDepot,
    RefillGarrison,
    AllowAttach,
    GotoSiege,
    DetachObsolete,
    Next,
    Previous,
    Settings,
    Repair,
    Aggression,
    Adjust { index: usize, repair: i32, aggression: i32 },
    FleetMenu,
    Patrol,
    Evade,
    Assign { leader: u64, source: Option<u64> },
    Recruit(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub created: Option<std::sync::Arc<std::sync::OnceLock<MapUnitId>>>,
    /// Complete category in the source unit's own order, including for a half transfer.
    pub transfer: Box<[u64]>,
    pub areas: Box<[i32]>,
    pub targets: Box<[MapUnitId]>,
    pub action: Action,
    pub written: GameText,
    pub previous: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub action: Action,
    pub enabled: bool,
    pub active: bool,
    pub help: GameText,
    pub delayed: GameText,
    pub command: Option<Command>,
    pub confirm: Option<Box<ConfirmPrompt>>,
}

impl Command {
    pub fn transfer_order(&self, half: bool) -> Option<Self> {
        let Action::TransferKind { source, kind, .. } = self.action else { return None };
        if transfer_members(&self.transfer, half).is_empty() {
            return None;
        }
        Some(Self { action: Action::TransferKind { source, kind, half }, ..self.clone() })
    }

    pub fn validated_transfer<'a>(&self, from: MapUnitId, live: &'a [u64]) -> Option<&'a [u64]> {
        let Action::TransferKind { source, half, .. } = self.action else { return None };
        let members = transfer_members(live, half);
        (source == from && live == &*self.transfer && !members.is_empty()).then_some(members)
    }
    pub fn with_new_unit(mut self, created: std::sync::Arc<std::sync::OnceLock<MapUnitId>>) -> Self {
        self.created = Some(created);
        self
    }
}

impl Choice {
    pub fn bytes(&self) -> usize {
        self.help.byte_len()
            + self.delayed.byte_len()
            + self.confirm.as_ref().map_or(0, |p| size_of::<ConfirmPrompt>() + p.bytes())
            + self.command.as_ref().map_or(0, |c| size_of_val(&*c.areas) + size_of_val(&*c.targets) + size_of_val(&*c.transfer) + c.written.byte_len())
    }
}

pub mod missions;
pub mod nodes;
pub mod templates;

pub fn transfer_members(ids: &[u64], half: bool) -> &[u64] {
    if half {
        &ids[..ids.len() / 2]
    } else {
        ids
    }
}
