//! Runtime operations needed by projection. The host owns the bus and live
//! drawing state. No lock or borrowed panel state may span a native call.
use crate::{
    actions::{ButtonPress, Receivers, TimeControl},
    HostedDialog, ShieldHighlight, UnitSelection,
};
use eu4_harmony_core_domain::publication::*;
use eu4_harmony_core_domain::{
    alerts::TradeNodeId,
    builders::Table,
    dialogs::{outgoing::Action, OfferId, Rule},
    input::{DisplayedObjectId, GameCursor, HostWindowId, IdlerId},
};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::DiplomaticAction;
use std::{collections::BTreeMap, rc::Rc, sync::OnceLock};

static HOST: OnceLock<&'static dyn PanelHost> = OnceLock::new();

pub fn install_host(host: &'static dyn PanelHost) {
    assert!(HOST.set(host).is_ok(), "panel host already installed");
}

pub(crate) fn host() -> &'static dyn PanelHost {
    #[cfg(test)]
    {
        &*crate::testing::TEST_HOST
    }
    #[cfg(not(test))]
    {
        *HOST.get().expect("panel host not installed")
    }
}

pub type LedgerSearch = Box<dyn FnMut(Vec<u8>) -> bool>;

/// Publication, binding and input ownership.
pub trait PanelBus {
    fn acquire(&'static self) -> Option<Rc<PanelLease<'static>>>;
    fn active_context(&self) -> Option<WorldContext>;
    fn next_binding_lifetime(&self) -> BindingLifetime;
    fn next_input_serial(&self) -> InputSerial;
    fn note_world_dirty(&self, revision: Revision);
    fn register_demand(&self, context: PublicationRoot, key: DemandKey, binding: BindingLifetime, intent: IntentSerial) -> Result<DemandHandle, DemandError>;
    fn invalidate_binding(&self, binding: BindingLifetime);
    fn capture_press(&self, binding: BindingLifetime) -> Option<PressStamp>;
    fn validate_press(&self, stamp: PressStamp, binding: BindingLifetime) -> bool;
    fn ticket_status(&self, ticket: Ticket) -> Option<TicketStatus>;
    fn reserve_admission_orders(&self, count: usize) -> Option<u64>;
    fn set_pending_gui_head_order(&self, order: Option<u64>);
    fn submit(&self, input: OrderedInput) -> Result<Ticket, SubmitRefusal>;
    fn submit_batch(&self, inputs: Vec<OrderedInput>) -> Result<Vec<Ticket>, SubmitRefusal>;
    fn submit_batch_with_first_order(&self, inputs: Vec<OrderedInput>, first: Option<u64>) -> Result<Vec<Ticket>, SubmitRefusal>;
}

/// The GUI pass owns nesting and projection. The host drains receipts before
/// acquisition and prepares native windows after the pass pins its lease.
/// Both calls can reenter the GUI and must stop if current() becomes false.
pub trait PanelHost: Send + Sync + PanelBus + PanelActions + AlertBanners + Dialogs + MapInteraction + Presentation + Extensions {
    fn drawing_on(&self) -> bool;
    fn game_path(&self) -> bool;
    fn simulation_offload_disabled(&self) -> bool;
    fn on_main(&self) -> bool;
    fn on_sim(&self) -> bool;
    fn on_sim_work(&self) -> bool;
    fn has_normal_lease(&self) -> bool;
    fn live_single_player_idler(&self) -> Option<usize>;
    fn drain(&self, m: &Memory, current: &dyn Fn() -> bool);
    fn prepare_windows(&self, m: &Memory, idler: usize, lease: &PanelLease<'_>, frame: bool, current: &dyn Fn() -> bool) -> bool;
    fn bump_gui_reuse_epoch(&self);
    fn clear_gui_queue(&self);
    fn reset_map(&self);

    #[cfg(any(test, feature = "testing"))]
    fn reset_for_test(&self) {
        panic!("no test runtime")
    }
}

/// Receivers, time controls and questions.
pub trait PanelActions {
    fn receivers(&self) -> &Receivers;
    fn event_posted(&self, m: &Memory, host: HostWindowId, lifetime: BindingLifetime, pending: QuestionId);
    fn reserve_window_pause_hold(&self, owner: HostWindowId);
    fn defer_native_pause_removal(&self, owner: HostWindowId);
    fn time_published(&self, root: PublicationRoot);
    fn timeline(&self, m: &Memory, idler: IdlerId) -> bool;
    fn time_click(&self, m: &Memory, idler: IdlerId, control: TimeControl, button: Option<ButtonPress<'_>>, serial: InputSerial) -> Result<(), SubmitRefusal>;
    fn enqueue_time(&self, control: TimeControl, stamp: PressStamp, serial: InputSerial) -> Result<Ticket, SubmitRefusal>;
    fn hide_banners(&self, m: &Memory, idler: IdlerId);
    fn invalidate_time(&self);
    fn project_time(&self, m: &Memory, idler: IdlerId, lease: &PanelLease<'_>) -> bool;
}

/// Alert banners.
pub trait AlertBanners {
    fn seed_alerts(&self, m: &Memory, idler: usize);
    fn prepare_alerts(&self, m: &Memory, idler: usize) -> bool;
    fn reset_alerts(&self);
    fn capture_alert(&self, button: usize) -> Option<PressStamp>;
    fn alert_owns_button(&self, button: usize) -> bool;
    fn release_alert(&self, m: &Memory, idler: usize, button: usize, right: bool, stamp: PressStamp) -> Result<(), String>;
    fn dispatch_alert(&self, m: &Memory, idler: usize, stamp: PressStamp, action: AlertAction);
    fn enable_alert(&self, m: &Memory, idler: usize, slot: AlertSlotId) -> Result<(), String>;
    fn open_trade(&self, m: &Memory, idler: usize, id: TradeNodeId) -> Result<(), String>;
    #[cfg(feature = "dev")]
    fn alert_roots(&self, m: &Memory, idler: usize) -> Result<Vec<usize>, String>;
}

/// Dialogs and simulation-owned readers.
pub trait Dialogs {
    fn hosted_dialog(&self, at: usize) -> Option<HostedDialog>;
    fn hosted_offer(&self, at: usize) -> Option<OfferId>;
    fn retire_offer(&self, key: OfferId);
    fn window_has_action(&self, window: HostWindowId) -> bool;
    fn trigger_window_action(&self, window: HostWindowId) -> bool;
    fn accept_country_message(&self, m: &Memory, at: usize) -> Result<(), String>;
    fn follow_shield(&self, m: &Memory, button: usize) -> Result<(), String>;
    fn recording_effects(&self) -> bool;
    fn simulation_goto(&self, m: &Memory, message: usize) -> Result<bool, String>;
    fn close_map(&self, m: &Memory) -> bool;
    fn dismiss(&self, m: &Memory, idler: usize) -> Result<(), String>;
    fn formatting(&self, owner: usize, selector: usize) -> bool;
    fn read_action(&self, m: &Memory, action: DiplomaticAction) -> Result<Action, String>;
    fn read_offer(&self, m: &Memory, action: DiplomaticAction, rule: Rule) -> Result<OfferId, String>;
    fn identify_table(&self, rows: usize, value: usize) -> Option<Table>;
}

/// Map interaction and selection.
pub trait MapInteraction {
    fn center(&self, m: &Memory, idler: usize, id: ProvinceId) -> Result<(), String>;
    fn goto_province(&self, m: &Memory, idler: usize, id: ProvinceId) -> Result<(), String>;
    fn highlight_provinces(&self, m: &Memory, idler: usize, provinces: &[ProvinceId]) -> Result<(), String>;
    fn clear_province_highlights(&self, m: &Memory, idler: usize, respect_tutorial: bool) -> Result<(), String>;
    fn province(&self, m: &Memory, idler: usize, pos: GameCursor) -> Result<Option<ProvinceId>, String>;
    fn select_map_province(&self, root: PublicationRoot, id: ProvinceId);
    fn selected_province(&self) -> Option<ProvinceId>;
    fn clear_map(&self, m: &Memory, idler: usize, root: PublicationRoot) -> Result<bool, String>;
    fn select_map_unit(&self, root: PublicationRoot, unit: MapUnitId);
    fn select_map_units(&self, root: PublicationRoot, units: &[MapUnitId]);
    fn gui_selected_units(&self, p: &PublicationData) -> Vec<MapUnitId>;
    fn replace_map_units(&self, source: MapUnitId, ids: &[MapUnitId]) -> bool;
    fn edit_map_units(&self, change: UnitSelection) -> bool;
    fn cycle_units(&self, m: &Memory, idler: usize, source: MapUnitId, target: MapUnitId) -> Result<(), String>;
    fn project_shortcuts(&self, m: &Memory, idler: usize, lease: &PanelLease<'_>, valid: &dyn Fn() -> bool) -> Result<(), String>;
}

/// Tooltips, flags and input.
pub trait Presentation {
    fn with_shield_flags(&self, m: &Memory, idler: usize, run: &mut dyn FnMut());
    fn bind_shields(&self, sequence: PublicationSeq, host: HostWindowId, entries: BTreeMap<DisplayedObjectId, ShieldHighlight>);
    fn host_window_hover(&self, m: &Memory, window: HostWindowId, out: usize, hit: DisplayedObjectId, scope: ScriptedHostScope) -> Result<bool, String>;
    fn invalidate_hover_element(&self, hit: DisplayedObjectId);
    fn invalidate_hover_window(&self, host: HostWindowId);
    fn note_gui_displayed_revision(&self, root: PublicationRoot);
    fn reset_tooltip(&self);
    fn read_element_shortcut_key(&self, m: &Memory, hit: DisplayedObjectId) -> Result<Vec<u8>, String>;
    fn ledger_search(&self, query: Vec<u8>, simplified_chinese: bool) -> Option<LedgerSearch>;
    fn country_matches(&self, name: &[u8], query: &[u8]) -> bool;
    fn game_cursor(&self, m: &Memory) -> Option<GameCursor>;
    fn modifiers_held(&self) -> HeldModifiers;
    fn play_named_sound_once(&self, m: &Memory, name: &[u8]) -> Result<bool, String>;
}

/// Extension windows.
pub trait Extensions {
    fn refresh_army_panel(&self, m: &Memory, panel: usize);
    fn close_extension_panels(&self);
    fn set_selected_army_id(&self, id: Option<u64>);
    fn army_panel_extensions_ready(&self, target: Option<u64>, observing: bool) -> bool;
}
