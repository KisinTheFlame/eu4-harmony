//! Scripted GUI hosts request pure evaluations of their effective `.gui`
//! trees. Only results for the current host binding and leased publication
//! can update live controls. The native signal still runs its other receivers
//! in order, including the two independent shield actions.

mod demand;
use super::widgets::{Button, FrameTarget, Icon, Label, WidgetPass};
#[cfg(test)]
pub(in crate::drawing) use demand::refresh;
#[cfg(test)]
use eu4_harmony_core_native::objects::gui::functions::TEXT_SET;
#[cfg(test)]
mod tests;

use super::{with_active_lease, DisplayedObjectId, GuiPassGuard, HostWindowId, ShieldHelperId};
use crate::drawing::{
    actions::{admitted_signal, custom_button_order, BoundAction, ReceiverState},
    publication::{
        BindingLifetime, ClickCustomButton, ContentKey, CustomControlKind, CustomWindowGate, PublicationLease, PublicationSeq, ScriptedButtonAppearance,
        ScriptedButtonEval, ScriptedChildWindowSpec, ScriptedControlName, ScriptedControlRef, ScriptedHostScope, ScriptedIconEval, ScriptedProvince,
        ScriptedTextBoxEval, ScriptedWindowTreeEval, ScriptedWindowTreeSpec, ShieldFlagColor, ShieldPatternTextureId, ShieldVisual, ShieldVisualMode,
        MAX_SCRIPTED_GUI_CONTROLS, MAX_SCRIPTED_GUI_DEPTH, MAX_SCRIPTED_NAME_LEN,
    },
    tooltip::{invalidate_hover_element, invalidate_hover_window},
    SPEED_UP,
};
pub(in crate::drawing) use demand::{host_name, window_name};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    mid_hook::Replace,
    objects::{campaign::Tag, gui, GuiWindow},
    points::{GameFunction, Point},
    speed_up,
};

use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

pub(super) const UPDATE_SCRIPTED_WINDOW: GameFunction<4> = GameFunction::at(0x149bd50);
const BIND_SCRIPTED_BUTTONS: usize = 0xdecf00;
const READ_RECEIVERS: usize = 0xdecf55;
const CHECK_RECEIVERS: usize = 0xdecf5c;
const NEXT_BUTTON: usize = 0xdecf7f;
const POST_CUSTOM_BUTTON: usize = 0x149ae80;
const MISSIONS_SCRIPTED_CLICK: usize = 0xfc2a60;

/// Offsets on a live `CGuiWindow` and its effective `.gui` definition.
pub const WINDOW_DEFINITION: usize = 0xe0;
pub const DEF_SUBWINDOWS_HEAD: usize = 0x240;
pub const SUBWINDOW_NODE_NEXT: usize = 0x28;
pub const DEF_IS_CUSTOM_WINDOW: usize = 0xd8;
pub const DEF_BUTTONS_DATA: usize = 0x2a8;
pub const DEF_BUTTONS_COUNT: usize = 0x2b4;
pub const DEF_TEXTBOXES_DATA: usize = 0x2c0;
pub const DEF_TEXTBOXES_COUNT: usize = 0x2cc;
pub const DEF_ICONS_DATA: usize = 0x2d8;
pub const DEF_ICONS_COUNT: usize = 0x2e4;

/// Virtual slots on `CGuiWindow` and child controls used by `0x149bd50`.
pub const WIN_FIND_BUTTON_SLOT: usize = 0x70;
pub const WIN_FIND_TEXTBOX_SLOT: usize = 0xa0;
pub const WIN_FIND_ICON_SLOT: usize = 0xd0;
pub const WIN_FIND_SUBWINDOW_SLOT: usize = 0x180;

pub const CTRL_ENABLE_SLOT: usize = 0x80;
pub const CTRL_SHOW_SLOT: usize = 0x88;
pub const CTRL_HIDE_SLOT: usize = 0x90;
pub const CTRL_SET_FRAME_SLOT: usize = 0xa8;
const SHIELD_BUTTON_DISPLAY_TAG_INDEX: usize = 0x27c;
const SHIELD_BUTTON_MAIN_NODE: usize = 0x290;
const SHIELD_NODE_TAG_INDEX: usize = 0x248;
const SHIELD_NODE_CLEAR_QWORD: usize = 0x240;
const SHIELD_NODE_ATLAS_SLOT: usize = 0x228;
pub(in crate::drawing) use eu4_harmony_core_native::objects::campaign::globals::FLAG_PATTERN_CATALOG;
pub(in crate::drawing) const RESOLVE_FLAG_PATTERN_TEXTURE: GameFunction<3> = GameFunction::at(0x4531f0);
pub const CTRL_ALLOW_RIGHT_CLICK_SLOT: usize = 0x170;
pub const SHIELD_SET_INDEX_SLOT: usize = 0x1b0;
pub const BUTTON_SHIELD_NODE_SLOT: usize = 0x2c0;
pub const CTRL_SCRIPT_HIDE_SLOT: usize = 0x2f8;
pub const CTRL_SCRIPT_CLEAR_HIDE_SLOT: usize = 0x300;

pub const BUTTON_PROHIBIT_SHOW: usize = 0x100;
pub const BUTTON_SAVED_SHIELD_TAG: usize = 0x298;
pub(super) const TEXTBOX_SCRIPT_HIDDEN: usize = 0x19c;

/// Masked shield (`0x10f`) graphics node slots and pure-value layout offsets.
pub const SHIELD_NODE_TYPE_SLOT: usize = 0x278;
pub const SHIELD_TYPE_KIND_OFFSET: usize = 0x08;
pub const MASKED_SHIELD_KIND: u32 = 0x10f;
pub const SHIELD_COLOR_0: usize = 0x258;
pub const SHIELD_COLOR_1: usize = 0x280;
pub const SHIELD_COLOR_2: usize = 0x2a8;
pub const SHIELD_COLOR_3: usize = 0x2d8;
pub const SHIELD_COLOR_RGBA_OFFSET: usize = 0x08;
pub const SHIELD_COLOR_WHITE_OFFSET: usize = 0x18;
pub const SHIELD_EMBLEM_INDEX: usize = 0x2c8;
pub const SHIELD_COLONIAL_BLEND: usize = 0x2f8;
pub const SHIELD_PREPARED_TEXTURE: usize = 0x300;

/// Signal emitter and linked list offsets on buttons/shields.
pub const BUTTON_SIGNAL_EMITTER: usize = 0xc8;
pub const BUTTON_SIGNAL_HEAD: usize = 0xd0;
pub const SIGNAL_SUBSCRIBE_SLOT: usize = 0x08;
pub const SIGNAL_UNSUBSCRIBE_SLOT: usize = 0x10;
pub const SIGNAL_NODE_RECEIVER: usize = 0x00;
pub const SIGNAL_NODE_NEXT: usize = 0x10;

/// Idler shield helper (`[idler + 0x58]`) and its two receivers.
pub const IDLER_SHIELD_HELPER: usize = 0x58;
pub const SHIELD_OPEN_COUNTRY_RECEIVER: usize = 0x278;
pub const SHIELD_RIGHT_CLICK_RECEIVER: usize = 0x358;

/// Host scope offsets on `countrymissionsview` and `countrydiplomacyview`.
pub const MISSIONS_TARGET_COUNTRY: usize = 0x1d0;
pub const MISSIONS_FROM_COUNTRY: usize = 0x1d8;
pub const DIPLOMACY_TARGET_COUNTRY: usize = 0x138;
pub use eu4_harmony_core_native::objects::gui::diplomacy_page::VIEWER as DIPLOMACY_FROM_COUNTRY;

/// Six host window offsets checked by the corresponding click handlers'
/// instruction bytes, five province pointers and one trade node subobject.
pub const COLONISATION_PROVINCE_PTR: usize = 0x560;
pub const STATE_WINDOW_PROVINCE_PTR: usize = 0x958;
pub const PROVINCE_WINDOW_PROVINCE_PTR: usize = 0x20;
pub const BUILDINGS_WINDOW_PROVINCE_PTR: usize = 0x58;
pub const SIEGE_PROVINCE_PTR: usize = 0x48;
pub const TRADE_NODE_VIEW_SUB: usize = 0xf8;

// Share the same bound across all lists and layers, including containers
// without a script and entries that no longer resolve to a live element.
#[derive(Default)]
struct Traversal {
    windows: BTreeMap<HostWindowId, VisitedWindow>,
    count: usize,
}

struct VisitedWindow {
    parent: HostWindowId,
    active: bool,
}

impl Traversal {
    fn charge(&mut self, count: i32) -> Result<usize> {
        let n = usize::try_from(count).map_err(|_| "negative scripted GUI list size")?;
        self.count = self.count.saturating_add(n);
        if self.count > MAX_SCRIPTED_GUI_CONTROLS {
            return Err("scripted GUI window tree exceeds maximum control count".into());
        }
        Ok(n)
    }

    fn child(&mut self, depth: usize) -> Result<()> {
        if depth >= MAX_SCRIPTED_GUI_DEPTH {
            return Err("scripted GUI window tree exceeds maximum recursion depth".into());
        }
        self.charge(1)?;
        Ok(())
    }
}
const MAX_SIGNAL_NODES: usize = 64;
const MAX_BOUND_CONTROLS: usize = 4096;

static REPLACEMENTS: AtomicU64 = AtomicU64::new(0);

pub fn scripted_window_replacements() -> u64 {
    REPLACEMENTS.load(Ordering::Relaxed)
}

pub(in crate::drawing) fn record_scripted_window_replacement() {
    if !speed_up::game_path(&SPEED_UP) {
        REPLACEMENTS.fetch_add(1, Ordering::Relaxed);
    }
}

pub(in crate::drawing) fn count_click() {
    record_scripted_window_replacement();
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(
            UPDATE_SCRIPTED_WINDOW,
            "48 85 c9 0f 84 37 0a 00 00 48 89 5c 24 10 44 89 4c 24 20",
            "update scripted window controls",
            &UPDATE_SCRIPTED_WINDOW_HOOK,
        ),
        Point::keep(BIND_SCRIPTED_BUTTONS, "48 85 c9 0f 84 d1 00 00 00 48 89 74 24 18 57 48 83 ec 20", "bind scripted button receivers"),
        Point::mid_hook(READ_RECEIVERS, "48 8b 88 d0 00 00 00", "remember scripted buttons before the first projection", &SCRIPTED_RECEIVERS)
            .uses(&[BUTTON_SIGNAL_HEAD]),
        Point::keep(CHECK_RECEIVERS, "48 85 c9 74 0e", "check existing scripted button receivers"),
        Point::keep(NEXT_BUTTON, "48 83 c3 20 48 3b dd", "advance past a scripted button"),
        Point::keep(RESOLVE_FLAG_PATTERN_TEXTURE, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 41 54 41 55 41 56", "resolve custom flag pattern texture"),
        Point::keep(0x10b529e, "48 8b 0d 63 86 28 01", "custom flag pattern catalog").uses(&[FLAG_PATTERN_CATALOG]),
        Point::keep(0x15aed4f, "48 8b 89 90 02 00 00 48 8b 01 ff 90 58 02 00 00 89 bb 7c 02 00 00", "shield main node and displayed tag index")
            .uses(&[SHIELD_BUTTON_MAIN_NODE, SHIELD_BUTTON_DISPLAY_TAG_INDEX]),
        Point::keep(0x13a944a, "89 91 48 02 00 00", "shield node tag index").uses(&[SHIELD_NODE_TAG_INDEX]),
        Point::keep(0x13a9486, "48 c7 83 40 02 00 00 00 00 00 00 ff c8 89 83 28 02 00 00", "clear shield node data and store atlas slot")
            .uses(&[SHIELD_NODE_CLEAR_QWORD, SHIELD_NODE_ATLAS_SLOT]),
        Point::replace_hook(
            POST_CUSTOM_BUTTON,
            "48 85 c9 0f 84 e9 00 00 00 48 89 5c 24 10 48 89 6c 24 18",
            "post custom button click with host scopes",
            &POST_CUSTOM_BUTTON_HOOK,
        ),
        // Player and papacy construct the command inline. The other hosts
        // read simulation state before reaching the shared command helper.
        Point::replace_hook(0xdeade0, "48 89 5c 24 18 48 89 4c 24 08 55 56 57 41 56 41 57 48", "player scripted click", &PLAYER_CLICK),
        Point::replace_hook(0x12c9b70, "48 89 5c 24 08 55 56 57 41 56 41 57 48 83 ec 50 48", "papacy scripted click", &PAPACY_CLICK),
        Point::replace_hook(0x1014970, "48 8b 05 01 b5 32 01 4c 8b d2 80 b8 66 1e 00 00", "technology scripted click", &TECHNOLOGY_CLICK),
        Point::replace_hook(0x12bf6c0, "40 53 48 83 ec 20 48 8b 49 28 48 8b da 48 8d 54", "parliament scripted click", &PARLIAMENT_CLICK),
        Point::replace_hook(0xe395a0, "48 8b 81 60 05 00 00 4c 8b d2 48 85 c0 74 4b", "colonisation scripted click", &COLONISATION_CLICK)
            .uses(&[COLONISATION_PROVINCE_PTR]),
        Point::replace_hook(0x1343c10, "48 8b 81 58 09 00 00 4c 8b d2 48 8b 91 a0 09 00 00", "state scripted click", &STATE_CLICK)
            .uses(&[STATE_WINDOW_PROVINCE_PTR]),
        Point::replace_hook(0x136d620, "48 8b 41 20 4c 8b d2 44 8b 48 20 48 8b 05 46 28 fd 00", "province scripted click", &PROVINCE_CLICK)
            .uses(&[PROVINCE_WINDOW_PROVINCE_PTR]),
        Point::replace_hook(0x138dc30, "48 8b 41 58 4c 8b d2 44 8b 48 20 48 8b 05 36 22 fb 00", "buildings scripted click", &BUILDINGS_CLICK)
            .uses(&[BUILDINGS_WINDOW_PROVINCE_PTR]),
        Point::replace_hook(0x13ac970, "48 8b 41 48 4c 8b d2 48 85 c0 74 4b 48 8b 15 f5 34 f9 00", "siege scripted click", &SIEGE_CLICK)
            .uses(&[SIEGE_PROVINCE_PTR]),
        Point::replace_hook(0x13d1a10, "48 8b 81 f8 00 00 00 4c 8b d2 48 8b 15 57 e4 f6 00", "trade node scripted click", &TRADE_NODE_CLICK)
            .uses(&[TRADE_NODE_VIEW_SUB]),
        Point::keep(
            MISSIONS_SCRIPTED_CLICK,
            "4c 8b 81 d0 01 00 00 48 8b c2 48 8b 91 d8 01 00 00 41 b9 ff ff ff ff",
            "countrymissionsview scripted button click scopes",
        )
        .uses(&[MISSIONS_TARGET_COUNTRY, MISSIONS_FROM_COUNTRY]),
        Point::keep(
            0x149bf64usize,
            "48 8b 8b e0 00 00 00 48 89 4c 24 20 48 85 c9 0f 84 27 05 00 00 4c 8b a9 a8 02 00 00 48 63 81 b4 02 00 00",
            "scripted window definition and button name array",
        )
        .uses(&[WINDOW_DEFINITION, DEF_BUTTONS_DATA, DEF_BUTTONS_COUNT]),
        Point::keep(0x149bfa0usize, "48 8b 03 49 8b d5 48 8b cb ff 50 70", "find scripted button in window").uses(&[WIN_FIND_BUTTON_SLOT]),
        Point::keep(
            0x149c012usize,
            "49 8b 07 49 8b cf ff 90 00 03 00 00 49 8b 07 49 8b cf ff 90 88 00 00 00 49 8b 07 48 8b 80 80 00 00 00",
            "clear prohibition and show scripted button before setting eligibility",
        )
        .uses(&[CTRL_SCRIPT_CLEAR_HIDE_SLOT, CTRL_SHOW_SLOT, CTRL_ENABLE_SLOT]),
        Point::keep(0x15938a0usize, "c6 81 00 01 00 00 00 c3", "clear button script-hide prohibition byte").uses(&[BUTTON_PROHIBIT_SHOW]),
        Point::keep(
            0x149c0fcusize,
            "49 8b 07 48 8d 54 24 30 49 8b cf ff 90 18 02 00 00 48 c1 eb 20 0f bf d3 49 8b 07 49 8b cf ff 90 b0 01 00 00 49 8d 9f c8 00 00 00",
            "set custom shield country index and signal emitter",
        )
        .uses(&[SHIELD_SET_INDEX_SLOT, BUTTON_SIGNAL_EMITTER]),
        Point::keep(0x10b56dbusize, "ff 90 c0 02 00 00 48 8b 16 49 8d 8e 98 02 00 00", "query shield graphics node and saved tag field on button")
            .uses(&[BUTTON_SHIELD_NODE_SLOT, BUTTON_SAVED_SHIELD_TAG]),
        Point::keep(
            0x13a9500usize,
            "8b 42 08 89 81 d8 02 00 00 0f 10 42 10 0f 11 81 e0 02 00 00 0f b6 42 20 88 81 f0 02 00 00",
            "write fourth colonial color fields onto masked shield node",
        )
        .uses(&[SHIELD_COLOR_3]),
        Point::keep(0x149c0ca, "48 8b 41 58 48 89 44 24 28", "shield helper on the in-game idler").uses(&[IDLER_SHIELD_HELPER]),
        Point::keep(0x10b506e, "ff 90 78 02 00 00 81 78 08 0f 01 00 00", "masked shield graphics type").uses(&[SHIELD_NODE_TYPE_SLOT, SHIELD_TYPE_KIND_OFFSET]),
        Point::keep(0x10b52e9, "89 87 58 02 00 00 41 0f 10 46 10 0f 11 87 60 02 00 00 41 0f b6 46 20 88 87 70 02 00 00", "first shield color")
            .uses(&[SHIELD_COLOR_0]),
        Point::keep(0x10b5309, "89 87 80 02 00 00 0f 10 45 10 0f 11 87 88 02 00 00 0f b6 45 20 88 87 98 02 00 00", "second shield color")
            .uses(&[SHIELD_COLOR_1]),
        Point::keep(0x10b5327, "89 87 a8 02 00 00 0f 10 46 10 0f 11 87 b0 02 00 00 0f b6 46 20 88 87 c0 02 00 00", "third shield color")
            .uses(&[SHIELD_COLOR_2]),
        Point::keep(0x10b50b3usize, "c7 87 f8 02 00 00 00 00 00 3f", "set half blend weight for colonial shield tint").uses(&[SHIELD_COLONIAL_BLEND]),
        Point::keep(0x10b523busize, "c7 87 c8 02 00 00 ff ff ff ff", "clear emblem index for standard atlas shield").uses(&[SHIELD_EMBLEM_INDEX]),
        Point::keep(0x149c120usize, "49 8d 9f c8 00 00 00 4c 8b 64 24 28 49 8d 94 24 78 02 00 00 48 8b 43 08", "custom shield open-country receiver on helper")
            .uses(&[BUTTON_SIGNAL_EMITTER, SHIELD_OPEN_COUNTRY_RECEIVER]),
        Point::keep(0x149c17fusize, "49 8d 94 24 58 03 00 00 48 8b 43 08", "custom shield right-click receiver on helper").uses(&[SHIELD_RIGHT_CLICK_RECEIVER]),
        Point::keep(0x149c1aausize, "49 8b 07 b2 01 49 8b cf ff 90 70 01 00 00", "enable right clicks on custom shield").uses(&[CTRL_ALLOW_RIGHT_CLICK_SLOT]),
        Point::keep(0x149c1f0usize, "4c 8b b1 c0 02 00 00 4c 63 a9 cc 02 00 00", "scripted window text box name array")
            .uses(&[DEF_TEXTBOXES_DATA, DEF_TEXTBOXES_COUNT]),
        Point::keep(0x149c210usize, "48 8b 03 49 8b d6 48 8b cb ff 90 a0 00 00 00", "find scripted text box in window").uses(&[WIN_FIND_TEXTBOX_SLOT]),
        Point::keep(0x149c271usize, "41 c6 87 9c 01 00 00 00 49 8b 07 49 8b cf ff 90 88 00 00 00", "clear flag and show scripted text box")
            .uses(&[TEXTBOX_SCRIPT_HIDDEN, CTRL_SHOW_SLOT]),
        Point::keep(0x149c2f3usize, "4c 8b a1 d8 02 00 00 48 63 81 e4 02 00 00", "scripted window icon name array").uses(&[DEF_ICONS_DATA, DEF_ICONS_COUNT]),
        Point::keep(0x149c329usize, "ff 90 d0 00 00 00", "find scripted icon in window").uses(&[WIN_FIND_ICON_SLOT]),
        Point::keep(
            0x149c383usize,
            "49 8b 06 49 8b ce ff 90 00 03 00 00 49 8b 06 49 8b ce ff 90 88 00 00 00 49 8b 06 48 8b 98 a8 00 00 00",
            "clear prohibition, show, and set frame on scripted icon",
        )
        .uses(&[CTRL_SCRIPT_CLEAR_HIDE_SLOT, CTRL_SHOW_SLOT, CTRL_SET_FRAME_SLOT]),
        Point::keep(0x149c3d9usize, "48 8b 99 40 02 00 00", "scripted window subwindow linked list head").uses(&[DEF_SUBWINDOWS_HEAD]),
        Point::keep(0x149c3f0usize, "49 8b 45 00 41 b0 01 48 8b d3 49 8b cd ff 90 80 01 00 00", "find subwindow instance in window")
            .uses(&[WIN_FIND_SUBWINDOW_SLOT]),
        Point::keep(0x149c40fusize, "48 8b 88 e0 00 00 00 80 b9 d8 00 00 00 00", "check subwindow custom_window byte")
            .uses(&[WINDOW_DEFINITION, DEF_IS_CUSTOM_WINDOW]),
        Point::keep(0x149c461usize, "41 80 bf f5 00 00 00 00 75 0d 49 8d 4f 30 48 8b 01 ff 90 88 00 00 00", "show passing custom_window via +0x30").uses(&[
            GuiWindow::OPEN,
            GuiWindow::GUI,
            CTRL_SHOW_SLOT,
        ]),
        Point::keep(0x149c48dusize, "48 8b 43 28 48 8b d8", "advance to next subwindow definition node").uses(&[SUBWINDOW_NODE_NEXT]),
        Point::keep(0x149c791usize, "49 8b 07 49 8b cf ff 90 90 00 00 00 41 c6 87 9c 01 00 00 01", "hide failing scripted text box and set +0x19c")
            .uses(&[CTRL_HIDE_SLOT, TEXTBOX_SCRIPT_HIDDEN]),
        Point::keep(
            0x149c7bbusize,
            "41 80 bf f5 00 00 00 00 0f 84 c4 fc ff ff 49 8d 4f 30 48 8b 01 ff 90 90 00 00 00",
            "hide failing custom_window via +0x30 and skip subtree",
        )
        .uses(&[GuiWindow::OPEN, GuiWindow::GUI, CTRL_HIDE_SLOT]),
    ]
}

/// Extracts the scripted host scope from GUI-owned `countrymissionsview` fields
/// (`target = [page + 0x1d0]`, `from = [page + 0x1d8]`, `province = None`),
/// matching `0xfc2a60`.
pub fn extract_missions_host_scope(m: &Memory, missions_page: HostWindowId) -> Result<ScriptedHostScope> {
    let addr = missions_page.addr();
    let target = Tag(m.u64(addr + MISSIONS_TARGET_COUNTRY)?);
    let from = Tag(m.u64(addr + MISSIONS_FROM_COUNTRY)?);
    Ok(ScriptedHostScope::target_country(from, target))
}

/// Extracts the scripted host scope from GUI-owned `countrydiplomacyview` fields
/// (`target = [page + 0x138]`, `from = [page + 0x148]`, `province = None`).
pub fn extract_diplomacy_host_scope(m: &Memory, diplomacy_page: HostWindowId) -> Result<ScriptedHostScope> {
    let addr = diplomacy_page.addr();
    let target = Tag(m.u64(addr + DIPLOMACY_TARGET_COUNTRY)?);
    let from = Tag(m.u64(addr + DIPLOMACY_FROM_COUNTRY)?);
    Ok(ScriptedHostScope::target_country(from, target))
}
/// Metadata recorded on the GUI for a live control projected by
/// [`apply_scripted_window`], supporting press-to-release rebind verification
/// and exact hover intent capture (including disabled buttons).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundScriptedControl {
    pub control: DisplayedObjectId,
    owner_window: HostWindowId,
    publication: PublicationSeq,
    pub host_window: HostWindowId,
    pub kind: CustomControlKind,
    pub name: ScriptedControlName,
    pub scope: ScriptedHostScope,
    pub lifetime: BindingLifetime,
    pub visible: bool,
    pub eligible: bool,
    pub(in crate::drawing) open_country: bool,
    pub click: Option<ClickCustomButton>,
    pub(in crate::drawing) bound_action: Option<BoundAction>,
}

impl BoundScriptedControl {
    fn expire(&mut self) {
        self.visible = false;
        self.eligible = false;
        self.click = None;
        self.bound_action = None;
    }
}

// Registration precedes the first refresh. Keep only comparison keys here,
// even for buttons that have never had a successful projection.
static SCRIPTED_BUTTONS: Mutex<BTreeMap<DisplayedObjectId, HostWindowId>> = Mutex::new(BTreeMap::new());

pub(in crate::drawing) fn remember_button(button: DisplayedObjectId, host: HostWindowId) -> std::result::Result<(), crate::drawing::actions::Refusal> {
    let mut buttons = SCRIPTED_BUTTONS.lock().unwrap_or_else(|e| e.into_inner());
    if buttons.len() >= MAX_BOUND_CONTROLS && !buttons.contains_key(&button) {
        return Err(crate::drawing::actions::Refusal::Full);
    }
    buttons.insert(button, host);
    Ok(())
}

mid_hook! {
    SCRIPTED_RECEIVERS(ctx) -> Check = CHECK_RECEIVERS, Skip = NEXT_BUTTON => {
        if !speed_up::game_path(&SPEED_UP)
            && remember_button(DisplayedObjectId::from_addr(ctx.rax), HostWindowId::from_addr(ctx.rsi)).is_err()
        {
            // Never install a native scripted receiver we cannot identify.
            log_once!("drawing: scripted button registration table is full");
            return Exit::Skip;
        }
        ctx.rcx = eu4_harmony_core_native::hooked_memory().ptr(ctx.rax + BUTTON_SIGNAL_HEAD).unwrap_or(0);
        Exit::Check
    }
}

#[derive(Clone, Copy)]
struct ProjectedWindow {
    visuals: u64,
    root: HostWindowId,
    parent: HostWindowId,
    publication: PublicationSeq,
    scope: ScriptedHostScope,
    lifetime: BindingLifetime,
    active: bool,
}

static PROJECTED_WINDOWS: Mutex<BTreeMap<HostWindowId, ProjectedWindow>> = Mutex::new(BTreeMap::new());

fn current_projection(sequence: PublicationSeq) -> bool {
    with_active_lease(|lease| !lease.is_revoked() && lease.sequence() == sequence) == Some(true)
}
fn projected_window(host: HostWindowId) -> Option<ProjectedWindow> {
    let w = *PROJECTED_WINDOWS.lock().unwrap_or_else(|e| e.into_inner()).get(&host)?;
    (w.active && current_projection(w.publication)).then_some(w)
}

fn registered_window(button: DisplayedObjectId) -> Option<HostWindowId> {
    SCRIPTED_BUTTONS.lock().unwrap_or_else(|e| e.into_inner()).get(&button).copied()
}

pub fn missing_scripted_button_snapshot(button: DisplayedObjectId) -> bool {
    if let Some(bound) = bound_scripted_control(button) {
        return !bound.visible || !bound.eligible;
    }
    // A scripted .gui receiver can have no common/custom_gui entry.
    registered_window(button).is_some_and(|host| projected_window(host).is_none())
}

fn receiver_order(m: &Memory, button: DisplayedObjectId, province_slot: Option<usize>) -> Result<Option<BoundAction>> {
    if button.is_null() {
        return Ok(None);
    }
    // Only colonisation and siege have this early exit. Never follow the pointer.
    if let Some(slot) = province_slot {
        if m.ptr(slot)? == 0 {
            return Ok(None);
        }
    }
    if let Some(b) = bound_scripted_control(button) {
        if !b.visible || !b.eligible || b.bound_action.is_none() || live_button_name(m, button)?.as_ref() != Some(&b.name) {
            return Ok(None);
        }
        return Ok(b.bound_action);
    }
    let Some(w) = registered_window(button).and_then(projected_window) else { return Ok(None) };
    Ok(live_button_name(m, button)?.map(|name| custom_button_order(w.scope.click_payload(name), w.lifetime)))
}

pub(in crate::drawing) fn current_receiver_order(
    m: &Memory,
    button: DisplayedObjectId,
    lifetime: BindingLifetime,
    command: &ClickCustomButton,
) -> Option<BoundAction> {
    // Resolve the registration before touching a possibly retired address.
    let current = if let Some(bound) = bound_scripted_control(button) { bound.lifetime } else { projected_window(registered_window(button)?)?.lifetime };
    let addr = button.addr();
    if current != lifetime
        || m.u8(addr + gui::GuiElement::DEAD).ok()? != 0
        || m.u8(addr + gui::GuiElement::VISIBLE).ok()? == 0
        || m.u8(addr + BUTTON_PROHIBIT_SHOW).ok()? != 0
        || m.u8(addr + gui::GuiButton::TRANSPARENT).ok()? != 0
        || m.i32(addr + gui::GuiButton::STATE).ok()? == gui::GuiButton::STATE_DISABLED
    {
        return None;
    }
    receiver_order(m, button, None).ok()?.filter(|order| order.lifetime() == lifetime && order.custom_button_command() == Some(command))
}

fn live_button_name(m: &Memory, button: DisplayedObjectId) -> Result<Option<ScriptedControlName>> {
    let name_ptr = m.call(m.vslot(button.addr(), gui::GuiElement::NAME)?, &[button.addr()])?;
    if name_ptr == 0 || m.u64(name_ptr + game_string::SIZE)? > MAX_SCRIPTED_NAME_LEN as u64 {
        return Ok(None);
    }
    let name = read_name(m, name_ptr)?;
    Ok((!name.is_empty()).then_some(name))
}

fn read_name(m: &Memory, ptr: usize) -> Result<ScriptedControlName> {
    if ptr == 0 || m.u64(ptr + game_string::SIZE)? > MAX_SCRIPTED_NAME_LEN as u64 {
        return Err("invalid scripted GUI name length".into());
    }
    ScriptedControlName::try_from_bytes(game_string::read(m, ptr)?).map_err(|e| e.to_string())
}

fn scripted_click(button: usize, province_slot: Option<usize>) -> Replace {
    if !super::uses_ordered_inputs() {
        return Replace::Original;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let _pass = GuiPassGuard::enter(&m, None);
    let button = DisplayedObjectId::from_addr(button);
    match admitted_signal(|order, c| c.object == button && order.custom_button_command().is_some()) {
        ReceiverState::Consumed => {}
        ReceiverState::Admitted(press) => {
            press.order.submit_receiver_with_slot(&m, button, press.credential.press_stamp, 0, province_slot);
        }
        ReceiverState::Standalone => match receiver_order(&m, button, province_slot) {
            Ok(Some(order)) => {
                let stamp = super::world_executor().capture_press(order.lifetime());
                order.submit_receiver_with_slot(&m, button, stamp, 0, province_slot);
            }
            Ok(None) => {}
            Err(error) => log_once!("drawing: scripted click validation failed: {error}"),
        },
    }
    Replace::Return
}

eu4_harmony_core_native::replace_hook! {
    POST_CUSTOM_BUTTON_HOOK(ctx) => { scripted_click(ctx.rcx, None) }
}

// Each entry needs its own original trampoline for reference runs.
macro_rules! host_click {
    ($hook:ident) => {
        eu4_harmony_core_native::replace_hook! {
            $hook(ctx) => { scripted_click(ctx.rdx, None) }
        }
    };
}

host_click!(PLAYER_CLICK);
host_click!(PAPACY_CLICK);
host_click!(TECHNOLOGY_CLICK);
host_click!(PARLIAMENT_CLICK);
host_click!(STATE_CLICK);
host_click!(PROVINCE_CLICK);
host_click!(BUILDINGS_CLICK);
host_click!(TRADE_NODE_CLICK);

eu4_harmony_core_native::replace_hook! {
    COLONISATION_CLICK(ctx) => { scripted_click(ctx.rdx, Some(ctx.rcx + COLONISATION_PROVINCE_PTR)) }
}

eu4_harmony_core_native::replace_hook! {
    SIEGE_CLICK(ctx) => { scripted_click(ctx.rdx, Some(ctx.rcx + SIEGE_PROVINCE_PTR)) }
}

static LIVE_CONTROLS: Mutex<BTreeMap<DisplayedObjectId, BoundScriptedControl>> = Mutex::new(BTreeMap::new());

#[cfg(feature = "dev")]
pub(super) fn control_hosts() -> Vec<HostWindowId> {
    LIVE_CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).values().flat_map(|b| [b.owner_window, b.host_window]).collect()
}

#[cfg(feature = "dev")]
pub(super) fn displayed_binding(id: DisplayedObjectId, root: super::PublicationRoot) -> bool {
    let Some(sequence) = super::pass::display_sequence() else { return false };
    LIVE_CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).get(&id).is_some_and(|b| {
        b.publication == sequence
            && b.visible
            && b.eligible
            && b.click.is_some()
            && b.bound_action.as_ref().is_some_and(|a| a.lifetime() == b.lifetime && super::actions::live_order(a, id, root))
    })
}

pub fn bound_scripted_control(control: DisplayedObjectId) -> Option<BoundScriptedControl> {
    let mut binding = LIVE_CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).get(&control).cloned()?;
    if !current_projection(binding.publication) {
        binding.expire();
    }
    Some(binding)
}

/// Removes a destroyed GUI button/element from the live scripted control table
/// and invalidates any hover presentation pinned to it.
pub fn scripted_control_destroyed(control: DisplayedObjectId) {
    if control.is_null() {
        return;
    }
    super::actions::panel_button_destroyed(control);
    super::tooltips::retire_element(control);
    let owner = SCRIPTED_BUTTONS.lock().unwrap_or_else(|e| e.into_inner()).remove(&control);
    let bound = LIVE_CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).remove(&control);
    // A replacement can have exactly the same address and definition. Retire
    // the host's lifetime even if its next tree compares equal. A button with
    // no common/custom_gui definition still has its registered receiver.
    let host = bound.map(|b| b.host_window).or_else(|| {
        let owner = owner?;
        let windows = PROJECTED_WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        Some(windows.get(&owner).map_or(owner, |w| w.root))
    });
    if let Some(host) = host {
        demand::remove(host);
        expire_bindings(host);
    }
    invalidate_hover_element(control);
}

/// Retire exactly the destroyed subtree, including skipped children that
/// still own registered receivers. Siblings survive a child teardown.
pub fn scripted_window_destroyed(host_window: HostWindowId) {
    if host_window.is_null() {
        return;
    }
    let mut removed = std::collections::BTreeSet::from([host_window]);
    {
        let mut windows = PROJECTED_WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let before = removed.len();
            for (&id, w) in windows.iter() {
                if w.root == host_window || removed.contains(&w.parent) {
                    removed.insert(id);
                }
            }
            if before == removed.len() {
                break;
            }
        }
        windows.retain(|id, _| !removed.contains(id));
    }
    let mut doomed = std::collections::BTreeSet::new();
    SCRIPTED_BUTTONS.lock().unwrap_or_else(|e| e.into_inner()).retain(|&id, host| {
        if removed.contains(host) {
            doomed.insert(id);
            return false;
        }
        true
    });
    LIVE_CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).retain(|&id, bound| {
        if removed.contains(&bound.owner_window) || removed.contains(&bound.host_window) || doomed.contains(&id) {
            doomed.insert(id);
            return false;
        }
        true
    });
    super::actions::retire_hosts(|host| removed.contains(&host));
    for host in removed {
        super::tooltips::retire_host(host);
        demand::remove(host);
        invalidate_hover_window(host);
    }
    for ctrl in doomed {
        invalidate_hover_element(ctrl);
    }
}

// Keep the identities on a miss. A deferred native click must still
// recognize the stale controls until the next projection or destruction.
fn expire_bindings(host_window: HostWindowId) {
    for w in PROJECTED_WINDOWS.lock().unwrap_or_else(|e| e.into_inner()).values_mut().filter(|w| w.root == host_window) {
        w.active = false;
    }
    let mut live = LIVE_CONTROLS.lock().unwrap_or_else(|e| e.into_inner());
    for binding in live.values_mut().filter(|b| b.host_window == host_window) {
        binding.expire();
    }
    drop(live);
    invalidate_hover_window(host_window);
}

pub(in crate::drawing) fn reset() {
    demand::reset();
    let windows = std::mem::take(&mut *PROJECTED_WINDOWS.lock().unwrap_or_else(|e| e.into_inner()));
    let buttons = std::mem::take(&mut *SCRIPTED_BUTTONS.lock().unwrap_or_else(|e| e.into_inner()));
    let controls = std::mem::take(&mut *LIVE_CONTROLS.lock().unwrap_or_else(|e| e.into_inner()));
    for host in windows.into_keys() {
        invalidate_hover_window(host);
    }
    for control in buttons.into_keys().chain(controls.into_keys()) {
        invalidate_hover_element(control);
    }
}

/// Replaces only the host's scripted button click receiver at its existing
/// position in `button + 0xd0`, leaving every other receiver (such as the
/// shield helper's open-country `+0x278` and right-click `+0x358` receivers)
/// and their order untouched.
pub fn replace_shield_script_receiver(m: &Memory, button: DisplayedObjectId, old_script_receiver: usize, new_script_receiver: usize) -> Result<bool> {
    if button.is_null() || old_script_receiver == 0 || new_script_receiver == 0 {
        return Ok(false);
    }
    let mut node = m.ptr(button.addr() + BUTTON_SIGNAL_HEAD)?;
    let mut steps = 0;
    while node != 0 && steps < MAX_SIGNAL_NODES {
        if m.ptr(node + SIGNAL_NODE_RECEIVER)? == old_script_receiver {
            m.write(node + SIGNAL_NODE_RECEIVER, &new_script_receiver.to_le_bytes())?;
            return Ok(true);
        }
        node = m.ptr(node + SIGNAL_NODE_NEXT)?;
        steps += 1;
    }
    Ok(false)
}

fn signal_list_contains(m: &Memory, button: usize, receiver: usize) -> Result<bool> {
    let mut node = m.ptr(button + BUTTON_SIGNAL_HEAD)?;
    let mut steps = 0;
    while node != 0 && steps < MAX_SIGNAL_NODES {
        if m.ptr(node + SIGNAL_NODE_RECEIVER)? == receiver {
            return Ok(true);
        }
        node = m.ptr(node + SIGNAL_NODE_NEXT)?;
        steps += 1;
    }
    Ok(false)
}

unsafe fn call_vslot_0(m: &Memory, obj: usize, slot: usize) -> Result<usize> {
    let fn_addr = m.vslot(obj, slot)?;
    let func: unsafe extern "C" fn(usize) -> usize = unsafe { std::mem::transmute(fn_addr) };
    Ok(unsafe { func(obj) })
}

unsafe fn call_vslot_1(m: &Memory, obj: usize, slot: usize, a1: usize) -> Result<usize> {
    let fn_addr = m.vslot(obj, slot)?;
    let func: unsafe extern "C" fn(usize, usize) -> usize = unsafe { std::mem::transmute(fn_addr) };
    Ok(unsafe { func(obj, a1) })
}

unsafe fn call_vslot_2(m: &Memory, obj: usize, slot: usize, a1: usize, a2: usize) -> Result<usize> {
    let fn_addr = m.vslot(obj, slot)?;
    let func: unsafe extern "C" fn(usize, usize, usize) -> usize = unsafe { std::mem::transmute(fn_addr) };
    Ok(unsafe { func(obj, a1, a2) })
}

fn write_shield_color(m: &Memory, node: usize, base_offset: usize, color: &ShieldFlagColor) -> Result<()> {
    m.write(node + base_offset, &color.kind.to_le_bytes())?;
    let mut rgba_bytes = [0u8; 16];
    for (i, word) in color.rgba.iter().enumerate() {
        rgba_bytes[i * 4..(i + 1) * 4].copy_from_slice(&word.to_le_bytes());
    }
    m.write(node + base_offset + SHIELD_COLOR_RGBA_OFFSET, &rgba_bytes)?;
    m.write(node + base_offset + SHIELD_COLOR_WHITE_OFFSET, &[color.white])?;
    Ok(())
}

fn is_masked_shield_node(m: &Memory, node: usize) -> Result<bool> {
    if node == 0 || m.vslot(node, SHIELD_NODE_TYPE_SLOT)? == 0 {
        return Ok(false);
    }
    let ty = unsafe { call_vslot_0(m, node, SHIELD_NODE_TYPE_SLOT)? };
    Ok(ty != 0 && m.u32(ty + SHIELD_TYPE_KIND_OFFSET)? == MASKED_SHIELD_KIND)
}

fn standard_atlas_block() -> [u8; 32] {
    let mut block = [0u8; 32];
    block[16..24].fill(0xff);
    block
}

fn pattern_block(m: &Memory, texture_id: ShieldPatternTextureId) -> Result<[u8; 32]> {
    let mut block = standard_atlas_block();
    if m.base == 0 && m.u8(m.at(RESOLVE_FLAG_PATTERN_TEXTURE)).unwrap_or(0) == 0 {
        // Only a synthetic image without a resolver uses the ID as a marker.
        block[..4].copy_from_slice(&texture_id.0.to_le_bytes());
        return Ok(block);
    }
    let catalog = m.ptr(m.at(FLAG_PATTERN_CATALOG))?;
    if catalog != 0 && RESOLVE_FLAG_PATTERN_TEXTURE.call(m, [catalog, texture_id.0 as usize, block.as_mut_ptr() as usize])? as u8 == 0 {
        // Only AL is defined. Discard even partial writes on failure.
        return Ok(standard_atlas_block());
    }
    Ok(block)
}

fn project_shield_nodes(m: &Memory, button: usize, visual: &ShieldVisual) -> Result<()> {
    // The native +0x130 dereferences the main node unconditionally and asks
    // the country manager to translate negative indices in 0x13a9440.
    let index = i32::from(visual.displayed_tag_index).to_le_bytes();
    m.write(button + BUTTON_SAVED_SHIELD_TAG, &visual.original_tag.0.to_le_bytes())?;
    m.write(button + SHIELD_BUTTON_DISPLAY_TAG_INDEX, &index)?;
    let main = m.ptr(button + SHIELD_BUTTON_MAIN_NODE)?;
    if is_masked_shield_node(m, main)? {
        let slot = i32::try_from(visual.displayed_atlas_slot.0).map_err(|_| "shield atlas slot exceeds signed range")?;
        m.write(main + SHIELD_NODE_TAG_INDEX, &index)?;
        m.write(main + SHIELD_NODE_CLEAR_QWORD, &0u64.to_le_bytes())?;
        m.write(main + SHIELD_NODE_ATLAS_SLOT, &slot.to_le_bytes())?;
    }

    let node = if m.vslot(button, BUTTON_SHIELD_NODE_SLOT)? == 0 { 0 } else { unsafe { call_vslot_0(m, button, BUTTON_SHIELD_NODE_SLOT)? } };
    // 0x10b5291 warms the texture cache even when the button has no node.
    let (colors, emblem, block) = match visual.mode {
        ShieldVisualMode::StandardAtlas => ([ShieldFlagColor::DEFAULT; 3], -1, standard_atlas_block()),
        ShieldVisualMode::CustomPattern { colors, emblem, texture_id } => (colors, emblem, pattern_block(m, texture_id)?),
    };
    if is_masked_shield_node(m, node)? {
        write_shield_color(m, node, SHIELD_COLOR_3, &visual.colonial_tint.unwrap_or_default())?;
        if visual.colonial_tint.is_some() {
            m.write(node + SHIELD_COLONIAL_BLEND, &0.5_f32.to_le_bytes())?;
        }
        for (offset, color) in [SHIELD_COLOR_0, SHIELD_COLOR_1, SHIELD_COLOR_2].into_iter().zip(colors) {
            write_shield_color(m, node, offset, &color)?;
        }
        m.write(node + SHIELD_EMBLEM_INDEX, &emblem.to_le_bytes())?;
        m.write(node + SHIELD_PREPARED_TEXTURE, &block)?;
    }
    Ok(())
}

fn apply_pure_shield_visual(m: &Memory, button: usize, visual: &ShieldVisual) -> Result<()> {
    // Only CGuiButton has storage for the saved tag at +0x298.
    if m.vslot(button, gui::GuiButton::SET_COUNTRY)? == m.at(gui::functions::SET_COUNTRY) {
        project_shield_nodes(m, button, visual)?;
    }
    let orig_idx = i32::from(visual.original_tag.index());
    unsafe { call_vslot_1(m, button, SHIELD_SET_INDEX_SLOT, orig_idx as isize as usize)? };
    Ok(())
}

#[derive(Clone, Copy)]
struct ControlList {
    data: usize,
    count: usize,
    find: usize,
    kind: CustomControlKind,
}

const BUTTONS: ControlList = ControlList { data: DEF_BUTTONS_DATA, count: DEF_BUTTONS_COUNT, find: WIN_FIND_BUTTON_SLOT, kind: CustomControlKind::Button };
const TEXT_BOXES: ControlList =
    ControlList { data: DEF_TEXTBOXES_DATA, count: DEF_TEXTBOXES_COUNT, find: WIN_FIND_TEXTBOX_SLOT, kind: CustomControlKind::TextBox };
const ICONS: ControlList = ControlList { data: DEF_ICONS_DATA, count: DEF_ICONS_COUNT, find: WIN_FIND_ICON_SLOT, kind: CustomControlKind::Icon };

struct LiveControl {
    id: DisplayedObjectId,
    name: ScriptedControlName,
}

impl ControlList {
    fn elements<'a>(self, m: &'a Memory, owner: usize, def: usize, traversal: &mut Traversal) -> Result<impl Iterator<Item = Result<LiveControl>> + 'a> {
        let start = m.ptr(def + self.data)?;
        let count = traversal.charge(m.i32(def + self.count)?)?;
        if count != 0 && start == 0 {
            return Err("scripted control list has no data".into());
        }
        Ok((0..count).filter_map(move |i| {
            let entry = start + i * game_string::OBJECT;
            match unsafe { call_vslot_1(m, owner, self.find, entry) } {
                Ok(0) => None,
                Ok(addr) => Some(read_name(m, entry).map(|name| LiveControl { id: DisplayedObjectId::from_addr(addr), name })),
                Err(error) => Some(Err(error)),
            }
        }))
    }
}

pub fn extract_scripted_window_tree_spec(m: &Memory, host: HostWindowId) -> Result<Option<ScriptedWindowTreeSpec>> {
    if host.is_null() || m.ptr(host.addr() + WINDOW_DEFINITION)? == 0 {
        return Ok(None);
    }
    let spec = extract_subtree_spec(m, host.addr(), 0, &mut Traversal::default(), &mut |_, _| Ok(()))?;
    Ok(Some(spec))
}

/// Names may repeat across windows. Confirm the actual hit element by identity,
/// using exactly the live definitions that feed the refresh request.
pub(in crate::drawing) fn scripted_control_at(m: &Memory, host: HostWindowId, element: DisplayedObjectId) -> Result<Option<ScriptedControlRef>> {
    if host.is_null() || element.is_null() || m.ptr(host.addr() + WINDOW_DEFINITION)? == 0 {
        return Ok(None);
    }
    let mut matched = None;
    extract_subtree_spec(m, host.addr(), 0, &mut Traversal::default(), &mut |kind, control| {
        if control.id == element && matched.is_none() {
            let name = ContentKey::from_bytes(&control.name).map_err(|e| e.to_string())?;
            matched = Some(ScriptedControlRef { kind, name });
        }
        Ok(())
    })?;
    Ok(matched)
}

fn extract_subtree_spec(
    m: &Memory,
    owner: usize,
    depth: usize,
    total: &mut Traversal,
    visit: &mut impl FnMut(CustomControlKind, &LiveControl) -> Result<()>,
) -> Result<ScriptedWindowTreeSpec> {
    let def = m.ptr(owner + WINDOW_DEFINITION)?;
    let mut spec = ScriptedWindowTreeSpec::default();
    for (list, names) in [(BUTTONS, &mut spec.buttons), (TEXT_BOXES, &mut spec.text_boxes), (ICONS, &mut spec.icons)] {
        for resolved in list.elements(m, owner, def, total)? {
            let control = resolved?;
            visit(list.kind, &control)?;
            names.push(control.name);
        }
    }
    let mut sub_node = m.ptr(def + DEF_SUBWINDOWS_HEAD)?;
    while sub_node != 0 {
        total.child(depth)?;
        let child = unsafe { call_vslot_2(m, owner, WIN_FIND_SUBWINDOW_SLOT, sub_node, 1)? };
        if child != 0 {
            let child_def = m.ptr(child + WINDOW_DEFINITION)?;
            if child_def != 0 {
                let is_scripted = m.u8(child_def + DEF_IS_CUSTOM_WINDOW)? != 0;
                let name = read_name(m, sub_node)?;
                let subtree = extract_subtree_spec(m, child, depth + 1, total, visit)?;
                spec.children.push(ScriptedChildWindowSpec { name, is_scripted, subtree });
            }
        }
        sub_node = m.ptr(sub_node + SUBWINDOW_NODE_NEXT)?;
    }
    Ok(spec)
}

#[derive(Clone, Copy)]
struct Projection {
    host: HostWindowId,
    scope: ScriptedHostScope,
    lifetime: BindingLifetime,
    publication: PublicationSeq,
}

impl Projection {
    fn control(self, owner_window: HostWindowId, control: LiveControl, kind: CustomControlKind, visible: bool) -> BoundScriptedControl {
        BoundScriptedControl {
            control: control.id,
            owner_window,
            host_window: self.host,
            publication: self.publication,
            kind,
            name: control.name,
            scope: self.scope,
            lifetime: self.lifetime,
            visible,
            eligible: visible,
            open_country: false,
            click: None,
            bound_action: None,
        }
    }
}

fn apply_scripted_window(m: &Memory, shield_helper: ShieldHelperId, projection: Projection, eval: &ScriptedWindowTreeEval) -> Result<bool> {
    let host_window = projection.host;
    let mut traversal = Traversal::default();
    traversal.windows.insert(host_window, VisitedWindow { parent: host_window, active: true });
    let mut staged = Vec::new();
    let binding = demand::lookup(host_window).map(|d| d.binding());
    let valid = || demand::lookup(host_window).map(|d| d.binding()) == binding;
    let mut pass = WindowPass {
        widgets: WidgetPass::new(m, &valid),
        m,
        shield_helper,
        projection,
        traversal: &mut traversal,
        staged: &mut staged,
        visuals: DefaultHasher::new(),
    };
    pass.apply_subtree(host_window, eval, 0)?;
    pass.widgets.check()?;
    // Compare what the frame displays independently of the publication's
    // revision. Only the drawing reuse hint uses this digest. Admission and
    // projection always compare full identities and consume the current lease.
    let mut visuals = pass.visuals;
    for bound in &staged {
        (bound.control, bound.kind, bound.visible, bound.eligible).hash(&mut visuals);
    }
    let visuals = visuals.finish();
    let changed;

    // Install the newly projected controls for `host_window` with explicit
    // capacity check (never calling `.clear()` on other live windows), and
    // invalidate hover pins for any control on `host_window` that was removed
    // or rebound to a new lifetime/scope.
    let mut rebound_hovers = Vec::new();
    {
        let mut live = LIVE_CONTROLS.lock().unwrap_or_else(|e| e.into_inner());
        let existing_for_host = live.values().filter(|c| c.host_window == host_window).count();
        let net_total = live.len().saturating_sub(existing_for_host).saturating_add(staged.len());
        if net_total > MAX_BOUND_CONTROLS {
            return Err("bound scripted control table is full".into());
        }
        let mut windows = PROJECTED_WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        if windows.len() + traversal.windows.keys().filter(|id| !windows.contains_key(id)).count() > MAX_BOUND_CONTROLS {
            return Err("projected window table is full".into());
        }
        changed = windows.get(&host_window).is_none_or(|w| !w.active || w.visuals != visuals);
        for w in windows.values_mut().filter(|w| w.root == host_window) {
            w.active = false;
        }
        for (id, VisitedWindow { parent, active }) in traversal.windows {
            windows.insert(
                id,
                ProjectedWindow {
                    visuals,
                    root: host_window,
                    parent,
                    publication: projection.publication,
                    scope: projection.scope,
                    lifetime: projection.lifetime,
                    active,
                },
            );
        }
        let mut old_for_host = BTreeMap::new();
        live.retain(|&id, bound| {
            if bound.host_window == host_window {
                old_for_host.insert(id, bound.clone());
                false
            } else {
                true
            }
        });
        for item in staged {
            if let Some(prev) = old_for_host.remove(&item.control) {
                if prev.lifetime != item.lifetime || prev.scope != item.scope || prev.name != item.name || prev.kind != item.kind || !item.visible {
                    rebound_hovers.push(item.control);
                }
            }
            let id = item.control;
            if live.insert(id, item).is_some() {
                rebound_hovers.push(id);
            }
        }
        // Any control previously on `host_window` that was skipped (e.g. inside
        // a newly hidden `custom_window` subtree) is also invalidated.
        rebound_hovers.extend(old_for_host.into_keys());
    }
    for ctrl in rebound_hovers {
        invalidate_hover_element(ctrl);
    }
    Ok(changed)
}

struct WindowPass<'a> {
    widgets: WidgetPass<'a>,
    visuals: DefaultHasher,
    m: &'a Memory,
    shield_helper: ShieldHelperId,
    projection: Projection,
    traversal: &'a mut Traversal,
    staged: &'a mut Vec<BoundScriptedControl>,
}

impl WindowPass<'_> {
    fn apply_subtree(&mut self, owner: HostWindowId, eval: &ScriptedWindowTreeEval, depth: usize) -> Result<()> {
        let m = self.m;
        let addr = owner.addr();
        let def = m.ptr(addr + WINDOW_DEFINITION)?;
        if def == 0 {
            return Err("scripted host definition disappeared".into());
        }
        let mut buttons = eval.buttons.iter();
        for resolved in BUTTONS.elements(m, addr, def, self.traversal)? {
            let control = resolved?;
            let result = buttons.next().filter(|item| item.name == control.name).ok_or("scripted button changed")?;
            let button = control.id.addr();
            match &result.eval {
                ScriptedButtonEval::MissingDefinition => {}
                ScriptedButtonEval::Hidden => {
                    self.widgets.scripted(button, false)?;
                    self.staged.push(self.projection.control(owner, control, CustomControlKind::Button, false));
                }
                ScriptedButtonEval::Visible { enabled, appearance } => {
                    let kind = match appearance {
                        ScriptedButtonAppearance::Frame(frame) => {
                            frame.hash(&mut self.visuals);
                            CustomControlKind::Button
                        }
                        ScriptedButtonAppearance::Shield { visual, .. } => {
                            visual.hash(&mut self.visuals);
                            CustomControlKind::Shield
                        }
                    };
                    self.apply_button(button, *enabled, appearance)?;
                    let mut bound = self.projection.control(owner, control, kind, true);
                    bound.eligible = *enabled;
                    bound.open_country = matches!(appearance, ScriptedButtonAppearance::Shield { open_country: true, .. });
                    if *enabled {
                        let payload = bound.scope.click_payload(bound.name.clone());
                        bound.bound_action = Some(custom_button_order(payload.clone(), bound.lifetime));
                        bound.click = Some(payload);
                    }
                    self.staged.push(bound);
                }
            }
        }

        let mut text_boxes = eval.text_boxes.iter();
        for resolved in TEXT_BOXES.elements(m, addr, def, self.traversal)? {
            let control = resolved?;
            let result = text_boxes.next().filter(|item| item.name == control.name).ok_or("scripted text box changed")?;
            let textbox = control.id.addr();
            let visible = match &result.eval {
                ScriptedTextBoxEval::MissingDefinition => continue,
                ScriptedTextBoxEval::Hidden => {
                    self.widgets.visible(textbox, false)?;
                    m.write(textbox + TEXTBOX_SCRIPT_HIDDEN, &[1])?;
                    false
                }
                ScriptedTextBoxEval::Visible { text } => {
                    text.hash(&mut self.visuals);
                    m.write(textbox + TEXTBOX_SCRIPT_HIDDEN, &[0])?;
                    self.widgets.visible(textbox, true)?;
                    self.widgets.text(Label(textbox), text.as_bytes())?;
                    true
                }
            };
            self.staged.push(self.projection.control(owner, control, CustomControlKind::TextBox, visible));
        }
        let mut icons = eval.icons.iter();
        for resolved in ICONS.elements(m, addr, def, self.traversal)? {
            let control = resolved?;
            let result = icons.next().filter(|item| item.name == control.name).ok_or("scripted icon changed")?;
            let icon = control.id.addr();
            let visible = match result.eval {
                ScriptedIconEval::MissingDefinition => continue,
                ScriptedIconEval::Hidden => {
                    self.widgets.scripted(icon, false)?;
                    false
                }
                ScriptedIconEval::Visible { frame } => {
                    frame.hash(&mut self.visuals);
                    self.widgets.scripted(icon, true)?;
                    self.widgets.frame(FrameTarget::Icon(Icon(icon)), frame.raw())?;
                    true
                }
            };
            self.staged.push(self.projection.control(owner, control, CustomControlKind::Icon, visible));
        }
        let mut children = eval.children.iter();
        let mut sub_node = m.ptr(def + DEF_SUBWINDOWS_HEAD)?;
        while sub_node != 0 {
            self.traversal.child(depth)?;
            let child = unsafe { call_vslot_2(m, addr, WIN_FIND_SUBWINDOW_SLOT, sub_node, 1)? };
            if child != 0 {
                let child_def = m.ptr(child + WINDOW_DEFINITION)?;
                if child_def != 0 {
                    let name = read_name(m, sub_node)?;
                    let sub = children.next().filter(|item| item.name == name).ok_or("scripted child changed")?;
                    if sub.gate.is_scripted() != (m.u8(child_def + DEF_IS_CUSTOM_WINDOW)? != 0) {
                        return Err("scripted child gate changed".into());
                    }
                    let id = HostWindowId::from_addr(child);
                    (id, sub.gate).hash(&mut self.visuals);
                    self.traversal.windows.insert(id, VisitedWindow { parent: owner, active: sub.gate.subtree_evaluated() });
                    match sub.gate {
                        CustomWindowGate::MissingDefinition => {}
                        CustomWindowGate::HiddenByPotential => {
                            if m.u8(child + GuiWindow::OPEN)? != 0 {
                                self.widgets.window(child, false)?;
                            }
                        }
                        CustomWindowGate::Passing | CustomWindowGate::Unscripted => {
                            if sub.gate == CustomWindowGate::Passing && m.u8(child + GuiWindow::OPEN)? == 0 {
                                self.widgets.window(child, true)?;
                            }
                            self.apply_subtree(id, sub.subtree.as_ref().ok_or("missing scripted subtree")?, depth + 1)?;
                        }
                    }
                }
            }
            sub_node = m.ptr(sub_node + SUBWINDOW_NODE_NEXT)?;
        }
        if buttons.next().is_some() || text_boxes.next().is_some() || icons.next().is_some() || children.next().is_some() {
            return Err("scripted control disappeared".into());
        }
        Ok(())
    }

    fn apply_button(&self, button: usize, trigger: bool, appearance: &ScriptedButtonAppearance) -> Result<()> {
        let m = self.m;
        let shield_helper = self.shield_helper;
        // Passing `potential`: clear prohibition (`+0x300`), show (`+0x88`)
        // *before* writing trigger eligibility (`+0x80`).

        self.widgets.scripted(button, true)?;
        self.widgets.enabled(Button(button), trigger)?;

        match appearance {
            ScriptedButtonAppearance::Frame(frame) => {
                self.widgets.frame(FrameTarget::Button(Button(button)), frame.raw())?;
            }
            ScriptedButtonAppearance::Shield { visual, open_country, .. } => {
                apply_pure_shield_visual(m, button, visual)?;
                if !shield_helper.is_null() {
                    let helper = shield_helper.addr();
                    let emitter = button + BUTTON_SIGNAL_EMITTER;
                    let open_receiver = helper + SHIELD_OPEN_COUNTRY_RECEIVER;
                    let has_open = signal_list_contains(m, button, open_receiver)?;
                    if *open_country && !has_open {
                        unsafe { call_vslot_1(m, emitter, SIGNAL_SUBSCRIBE_SLOT, open_receiver)? };
                    } else if !*open_country && has_open {
                        unsafe { call_vslot_1(m, emitter, SIGNAL_UNSUBSCRIBE_SLOT, open_receiver)? };
                    }
                    let right_receiver = helper + SHIELD_RIGHT_CLICK_RECEIVER;
                    if !signal_list_contains(m, button, right_receiver)? {
                        unsafe {
                            call_vslot_1(m, emitter, SIGNAL_SUBSCRIBE_SLOT, right_receiver)?;
                            call_vslot_1(m, button, CTRL_ALLOW_RIGHT_CLICK_SLOT, 1)?;
                        }
                    }
                }
                // `0x149c1b8..0x149c1ca` re-clears prohibition and re-shows after shield updates.
                self.widgets.scripted(button, true)?;
            }
        }

        Ok(())
    }
}
/// Reads the GUI-owned `[idler + 0x58]` shield helper address from the cached
/// panel roots.
fn gui_owned_shield_helper(m: &Memory) -> ShieldHelperId {
    let idler = super::gui_idler_addr();
    if idler == 0 {
        return ShieldHelperId::NONE;
    }
    ShieldHelperId::from_addr(m.ptr(idler + IDLER_SHIELD_HELPER).unwrap_or(0))
}

pub(super) fn reproject(m: &Memory, lease: &PublicationLease<'_>) -> bool {
    demand::reproject(m, lease)
}

pub(super) fn reproject_host(m: &Memory, host: HostWindowId, lease: &PublicationLease<'_>) {
    demand::reproject_host(m, host, lease);
}

pub(super) fn prepare_host_scope(m: &Memory, host: HostWindowId, scope: ScriptedHostScope) {
    demand::prepare_scope(m, host, scope);
}

eu4_harmony_core_native::replace_hook! {
    UPDATE_SCRIPTED_WINDOW_HOOK(ctx) => {
        if !super::uses_ordered_inputs() {
            return Replace::Original;
        }
        let host = HostWindowId::from_addr(ctx.rcx);
        if host.is_null() {
            return Replace::Return;
        }
        let scope = ScriptedHostScope::new(Tag(ctx.rdx as u64), Tag(ctx.r8 as u64), ScriptedProvince::from_raw(ctx.r9 as i32));
        let m = eu4_harmony_core_native::hooked_memory();
        let _pass = GuiPassGuard::enter(&m,None);
        demand::refresh(&m,host,scope);
        Replace::Return
    }
}
