use super::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Column {
    Name,
    Merchant,
    Indicator,
    IncomeModifier,
    PowerModifier,
    Income,
    Ships,
    Province,
    #[default]
    Power,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BuildingColumn {
    Name,
    Cost,
    Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BuildingSort(pub(super) TableSort<BuildingColumn>);

impl Default for BuildingSort {
    fn default() -> Self {
        Self(TableSort::new(BuildingColumn::Name, false))
    }
}

impl BuildingSort {
    pub(super) fn select(&mut self, column: BuildingColumn) {
        self.0.toggle(column, |c| c == BuildingColumn::Cost);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StateSort {
    pub(super) column: u8,
    pub(super) reverse_mask: u16,
}

impl Default for StateSort {
    fn default() -> Self {
        Self { column: 1, reverse_mask: 0 }
    }
}

impl StateSort {
    pub(super) fn select(&mut self, column: u8) {
        if self.column == column {
            self.reverse_mask ^= 1 << column;
        } else {
            self.column = column;
        }
    }
    pub(super) fn order(self) -> TableSort<u8> {
        TableSort::new(self.column, (self.reverse_mask & (1 << self.column)) != 0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Local {
    State(bool),
    History(bool),
    ToggleState,
    SelectProvince(ProvinceId),
    TradeNode { id: eu4_harmony_core_domain::alerts::TradeNodeId, center: Option<ProvinceId> },
    Buildings,
    OpenBuildings,
    BuildingList(bool),
    SortBuildings(BuildingColumn),
    SortState(u8),
    Institutions,
    Goods,
    Diplomacy(panels::Tag),
    Siege(ProvinceId),
    ClientStates,
    Flagship(ProvinceId),
    Objectives,
    Recruit(Recruitment),
    Cultures,
    Minorities(MinorityPicker),
    Edicts,
    PickMerchant(bool),
    Transfer,
    Sort(Column),
    Close,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Settings {
    pub(super) state: bool,
    pub(super) history: bool,
    pub(super) buildings: bool,
    pub(super) buildings_button_synced: bool,
    pub(super) building_list: bool,
    pub(super) building_sort: BuildingSort,
    pub(super) state_sort: StateSort,
    pub(super) institutions: bool,
    pub(super) goods: bool,
    pub(super) client_states: bool,
    pub(super) objectives: bool,
    pub(super) recruit: Subpanel<Recruitment>,
    pub(super) cultures: bool,
    pub(super) minorities: MinorityPicker,
    pub(super) edicts: bool,
    pub(super) picking_merchant: Subpanel<bool>,
    pub(super) transfer: bool,
    pub(super) trade_sort: TableSort<Column>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            state: false,
            history: false,
            buildings: true,
            buildings_button_synced: false,
            building_list: false,
            building_sort: BuildingSort::default(),
            state_sort: StateSort::default(),
            institutions: false,
            goods: false,
            client_states: false,
            objectives: false,
            recruit: Subpanel::Closed,
            cultures: false,
            minorities: MinorityPicker::Closed,
            edicts: false,
            picking_merchant: Subpanel::Closed,
            transfer: false,
            trade_sort: TableSort::new(Column::Power, true),
        }
    }
}
impl Settings {
    pub(super) fn preserved_across_selection(self) -> Self {
        Self {
            state: self.state,
            history: self.history,
            buildings: self.buildings,
            buildings_button_synced: self.buildings_button_synced,
            institutions: self.institutions,
            ..Self::default()
        }
    }
    pub(super) fn preserved_across_close(self) -> Self {
        Self {
            state: self.state,
            history: false,
            buildings: self.buildings,
            buildings_button_synced: self.buildings_button_synced,
            institutions: self.institutions,
            ..Self::default()
        }
    }
    pub(super) fn apply(&mut self, action: Local) {
        match action {
            Local::History(open) => self.history = open,
            Local::Minorities(picker) => self.minorities = picker,
            Local::State(on) => {
                self.state = on;
                self.buildings_button_synced = true;
                self.edicts = false;
                if !self.state && self.buildings {
                    self.institutions = false;
                }
            }
            Local::ToggleState => {
                self.state = !self.state;
                self.buildings_button_synced = true;
                self.edicts = false;
                if !self.state && self.buildings {
                    self.institutions = false;
                }
            }
            Local::SelectProvince(_) => {
                self.state = false;
                self.edicts = false
            }
            Local::TradeNode { .. } | Local::Siege(_) | Local::Diplomacy(_) | Local::Flagship(_) => {}
            Local::ClientStates => self.client_states = !self.client_states,
            Local::Objectives => self.objectives = !self.objectives,
            Local::Recruit(Recruitment::Mercenaries) => self.recruit.close(),
            Local::Recruit(mode) => {
                self.cultures = false;
                self.transfer = false;
                self.recruit.toggle(mode);
            }
            Local::Edicts => self.edicts = !self.edicts,
            Local::PickMerchant(collect) => self.picking_merchant = Subpanel::Open(collect),
            Local::SortBuildings(column) => self.building_sort.select(column),
            Local::SortState(column) => self.state_sort.select(column),
            Local::BuildingList(open) => self.building_list = open,
            Local::Buildings => {
                self.building_list = false;
                self.buildings = !self.buildings;
                self.buildings_button_synced = true;
                self.institutions = false
            }
            Local::OpenBuildings => {
                self.building_list = false;
                self.buildings = true;
                self.buildings_button_synced = true;
                self.institutions = false
            }
            Local::Institutions => {
                self.building_list = false;
                self.institutions = !self.institutions;
                if self.institutions {
                    self.history = false;
                }
            }
            Local::Goods => self.goods = !self.goods,
            Local::Transfer => {
                self.recruit.close();
                self.cultures = false;
                self.transfer = !self.transfer;
            }
            Local::Cultures => {
                self.recruit.close();
                self.transfer = false;
                self.cultures = !self.cultures;
            }
            Local::Sort(column) => self.trade_sort.toggle(column, |c| c != Column::Name),
            Local::Close => *self = self.preserved_across_close(),
        }
    }
    pub(super) fn detail(self) -> Detail {
        if self.state {
            if self.edicts {
                Detail::Edicts
            } else {
                Detail::State
            }
        } else if self.buildings && self.institutions {
            Detail::BuildingsAndInstitutions
        } else if self.buildings {
            Detail::Buildings
        } else if self.institutions {
            Detail::Institutions
        } else {
            Detail::Main
        }
    }
    pub(super) fn sorted(self, rows: &[CountryRow]) -> Vec<&CountryRow> {
        self.trade_sort.sorted(
            rows,
            |column, a, b| match column {
                Column::Name => a.name.as_bytes().cmp(b.name.as_bytes()),
                Column::Merchant => (a.merchant, a.indicator).cmp(&(b.merchant, b.indicator)),
                Column::Indicator => a.indicator.cmp(&b.indicator),
                Column::IncomeModifier => a.income_modifier.cmp(&b.income_modifier),
                Column::PowerModifier => a.power_modifier.cmp(&b.power_modifier),
                Column::Income => a.income.cmp(&b.income),
                Column::Ships => a.ships.cmp(&b.ships),
                Column::Province => a.province.cmp(&b.province),
                Column::Power => a.power.cmp(&b.power),
            },
            |a, b| a.tag.0.cmp(&b.tag.0),
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Recruitment {
    Army,
    Navy,
    Mercenaries,
}
