use super::GameText;
use super::MapUnitId;
use super::ProvinceId;
use super::Tag;
pub const COUNT: usize = 0x72;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd, Hash)]
pub struct AlertSlotId(u8);

impl AlertSlotId {
    pub fn new(index: usize) -> Option<Self> {
        (index < COUNT).then_some(Self(index as u8))
    }
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Index in the current world's inline trade node array. No native address
/// survives publication or a change of world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeNodeId(usize);

impl TradeNodeId {
    pub fn from_slot(index: usize) -> Self {
        Self(index)
    }
    pub const fn slot_index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlertAction {
    CountryPage(u8),
    Diplomacy(Tag),
    MacrobuilderTab(u8),
    CycleCountries(Box<[Tag]>),
    CycleProvinces(Box<[ProvinceId]>),
    CenterProvinces(Box<[ProvinceId]>),
    CenterProvince(ProvinceId),
    CycleUnits(Box<[MapUnitId]>),
    CycleTradeNodes(Box<[TradeNodeId]>),
    OpenTradeNode(TradeNodeId),
    SelectProvince(ProvinceId),
    Window(AlertSlotId),
    None,
}

impl AlertAction {
    pub fn bytes(&self) -> usize {
        match self {
            Self::CycleCountries(ids) => size_of_val(&**ids),
            Self::CycleTradeNodes(ids) => size_of_val(&**ids),
            Self::CycleUnits(ids) => size_of_val(&**ids),
            Self::CycleProvinces(ids) | Self::CenterProvinces(ids) => size_of_val(&**ids),
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TargetCounts {
    pub countries: u32,
    pub provinces: u32,
    pub groups: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlay {
    pub sprite: GameText,
    pub hidden: bool,
    pub frame: u32,
    pub scale_bits: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decoration {
    pub overlay: Option<Overlay>,
    pub alternate_banner: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub slot: AlertSlotId,
    pub priority: u8,
    pub frame: u8,
    pub decoration: Decoration,
    pub instant: GameText,
    pub delayed: GameText,
    pub flags: [u8; 4],
    pub counts: TargetCounts,
    pub count_text: GameText,
    pub action: AlertAction,
}

impl Alert {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.count_text.byte_len()
            + self.instant.byte_len()
            + self.delayed.byte_len()
            + self.action.bytes()
            + self.decoration.overlay.as_ref().map_or(0, |o| o.sprite.byte_len())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishedAlerts {
    pub active: Box<[Alert]>,
    pub tutorial: bool,
}

impl PublishedAlerts {
    pub fn for_test(row: Alert) -> Self {
        Self { active: Box::new([row]), tutorial: false }
    }

    pub fn active(&self) -> &[Alert] {
        &self.active
    }
    pub fn get(&self, slot: AlertSlotId) -> Option<&Alert> {
        self.active.binary_search_by_key(&slot, |a| a.slot).ok().map(|i| &self.active[i])
    }
    pub fn variable_bytes(&self) -> usize {
        self.active.iter().map(Alert::bytes).sum()
    }
}
