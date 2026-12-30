use super::alerts::AlertSlotId;
use super::alerts::TradeNodeId;
use super::GameText;
use super::MapUnitId;
use super::ProvinceId;
use super::Tag;
use OutlinerCategory::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum OutlinerCategory {
    Provinces = 1,
    Sieges,
    EnemySieges,
    Combats,
    ArmyRecruitments,
    NavyRecruitments,
    ColonistsEnroute,
    BuildingConstructions,
    MissionaryConstructions,
    CultureConstructions,
    CoreConstructions,
    DiplomacyConstructions,
    MerchantConstructions,
    NavalCombat,
    Armies,
    Navies,
    Colonies,
    DisabledAlerts = 0x13,
    AnnexIntegrate,
    RebelFactions,
    SubjectsRebelFactions,
    Estates,
    CentralizeState,
    GreatProjects,
}

pub const CATEGORIES: [OutlinerCategory; 24] = [
    Provinces,
    Sieges,
    EnemySieges,
    Combats,
    ArmyRecruitments,
    NavyRecruitments,
    ColonistsEnroute,
    BuildingConstructions,
    MissionaryConstructions,
    CultureConstructions,
    CoreConstructions,
    DiplomacyConstructions,
    MerchantConstructions,
    NavalCombat,
    Armies,
    Navies,
    Colonies,
    DisabledAlerts,
    AnnexIntegrate,
    RebelFactions,
    SubjectsRebelFactions,
    Estates,
    CentralizeState,
    GreatProjects,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Province(ProvinceId),
    Unit(MapUnitId),
    Country(Tag),
    Alert(AlertSlotId),
    Construction { province: ProvinceId, kind: u32, start: i32, owner: Tag, building: Option<u32> },
    Envoy { province: ProvinceId, id: u32 },
    Colonist { province: ProvinceId, id: Option<u32>, kind: u32 },
    Faction { country: Tag, id: u64 },
    Available { province: ProvinceId, id: u32 },
    Diplomat { id: u32, province: ProvinceId, mission: Option<u32>, automated: bool },
    Estate(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutlinerRowKey {
    pub category: OutlinerCategory,
    pub target: Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    Province(ProvinceId),
    Unit(MapUnitId),
    Diplomacy(Tag),
    Center(ProvinceId),
    Trade(TradeNodeId),
    Page(u8),
    Enable(AlertSlotId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    CancelArmyRecruitment,
    CancelNavyRecruitment,
    RecallMissionary,
    CancelBuilding,
    RecallMerchant,
    RecallDiplomat,
    StopAutomation,
    RecallColonist,
    CancelCulture,
    CancelCore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub key: OutlinerRowKey,
    pub label: GameText,
    pub info: GameText,
    pub progress: Option<u16>,
    pub frame: u8,
    pub tooltip: GameText,
    pub delayed: GameText,
    pub confirmation: Option<super::ConfirmPrompt>,
    pub left: Open,
    pub right: Option<Order>,
}

impl Row {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.label.byte_len()
            + self.info.byte_len()
            + self.tooltip.byte_len()
            + self.delayed.byte_len()
            + self.confirmation.as_ref().map_or(0, super::ConfirmPrompt::bytes)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bucket {
    pub title: GameText,
    pub rows: Box<[Row]>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedOutliner {
    pub buckets: [Bucket; 24],
}

impl PublishedOutliner {
    pub fn for_test(row: Row) -> Self {
        let mut out = Self::default();
        let bucket = index(row.key.category);
        out.buckets[bucket].rows = Box::new([row]);
        out
    }

    pub fn get(&self, category: OutlinerCategory) -> &Bucket {
        &self.buckets[index(category)]
    }
    pub fn variable_bytes(&self) -> usize {
        self.buckets.iter().map(|b| b.title.byte_len() + b.rows.iter().map(Row::bytes).sum::<usize>()).sum()
    }
}

impl OutlinerRowKey {
    pub fn order(self) -> Option<Order> {
        match (self.category, self.target) {
            (ArmyRecruitments, Target::Construction { kind: 0x28c8, .. }) => Some(Order::CancelArmyRecruitment),
            (NavyRecruitments, Target::Construction { kind: 0x28c8, .. }) => Some(Order::CancelNavyRecruitment),
            (BuildingConstructions, Target::Construction { kind: 0x28c7, building: Some(_), .. }) => Some(Order::CancelBuilding),
            (MissionaryConstructions, Target::Construction { kind: 0x28c9, .. }) => Some(Order::RecallMissionary),
            (CoreConstructions, Target::Construction { kind: 0x2dfd, .. }) => Some(Order::CancelCore),
            (CultureConstructions, Target::Construction { kind: 0x2dfe, .. }) => Some(Order::CancelCulture),
            (ColonistsEnroute, Target::Colonist { kind: 0x28c6 | 0x38a2, .. }) => Some(Order::RecallColonist),
            (MerchantConstructions, Target::Envoy { .. }) => Some(Order::RecallMerchant),
            (DiplomacyConstructions, Target::Diplomat { automated: true, .. }) => Some(Order::StopAutomation),
            (DiplomacyConstructions, Target::Diplomat { mission: Some(_), .. }) => Some(Order::RecallDiplomat),
            _ => None,
        }
    }
}

pub fn index(category: OutlinerCategory) -> usize {
    category as usize - 1 - usize::from(category as u8 > 0x12)
}
