//! Simulation-side evaluator for `common/custom_gui` scripted controls, child
//! windows, hover tooltips, and `click_custom_button` payloads
//! (ADR publish-game-data-for-interface-reads, docs/game/scripts/scripted-gui.md).
//!
//! Shares one pair of scopes (`FROM` + `ROOT`) and one `0x1face0` localisation
//! formatter across a host window's controls, matching `0x149bd50` (refresh),
//! `0x149af80` (window hover), `0x149b6d0` (name-only hover fallback), and
//! `0x149ae80` (button click payload).

pub use crate::commands::{AsScriptedName, ClickCustomButton, ScriptedControlName, ScriptedProvince, MAX_SCRIPTED_NAME_LEN};
pub use crate::economy::{GameText, SpriteFrame};
pub use crate::flags::{ShieldAtlasSlot, ShieldFlagColor, ShieldPatternTextureId, ShieldVisual, ShieldVisualMode};
use crate::Fail;
use crate::{
    conditions::Scope,
    economy::{ensure_paragraph_break, COMPLETE_PARAGRAPH_BREAK},
    fail,
    scripted_name::validate_scripted_name_bytes,
    GResult, NativeWorld, Status, Tag,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::globals, world::scope, RouteOptions},
    points::{GameFunction, Point},
};
use std::ffi::CString;

/// Global pointer to the loaded `CScriptableGuiDatabase` (`[0x242bee0]`).
pub const SCRIPTED_GUI_DB: usize = 0x242bee0;

/// `() -> db`: initializes on first call and returns `[0x242bee0]` (`0xdc6890`).
pub const GET_SCRIPTED_GUI_DB: GameFunction<0> = GameFunction::at(0xdc6890);
/// `(db, &std::string, u8) -> def`: looks up a `custom_button` or `custom_shield` (`0xdc5e30`).
pub const FIND_CUSTOM_BUTTON: GameFunction<3> = GameFunction::at(0xdc5e30);
/// `(db, &std::string, u8) -> def`: looks up a `custom_text_box` (`0xdc60b0`).
pub const FIND_CUSTOM_TEXT_BOX: GameFunction<3> = GameFunction::at(0xdc60b0);
/// `(db, &std::string, u8) -> def`: looks up a `custom_icon` (`0xdc6330`).
pub const FIND_CUSTOM_ICON: GameFunction<3> = GameFunction::at(0xdc6330);
/// `(db, &std::string, u8) -> def`: looks up a `custom_window` (`0xdc65b0`).
pub const FIND_CUSTOM_WINDOW: GameFunction<3> = GameFunction::at(0xdc65b0);

/// `(def, scope) -> i32`: resolves a button or icon sprite frame by
/// `frame_variable` or conditional frame clauses (`0xdc78c0`).
pub const CHOOSE_SCRIPTED_FRAME: GameFunction<2> = GameFunction::at(0xdc78c0);
/// `(world, flag_id) -> record`: looks up a global event target record by ID (`0x76f3e0`).
pub const FIND_GLOBAL_EVENT_TARGET: GameFunction<2> = GameFunction::at(0x76f3e0);

/// `(formatter) -> formatter`: constructs a `0x340`-byte localisation scope
/// formatter (`0x1face0`).
pub const MAKE_SCOPE_FORMATTER: GameFunction<1> = GameFunction::at(0x1face0);
/// `(formatter, out_str, input_str) -> out_str`: expands bracketed expressions
/// against the formatter's linked scope, taking ownership of `input_str` via
/// `formatter + 0x08` (`0xb78d50`).
pub const EXPAND_BRACKETED_TEXT: GameFunction<3> = GameFunction::at(0xb78d50);

/// Common scripted definition offsets (`0xdc5a70`, `0xdc5b80`, `0xdc5cd0`).
const DEF_POTENTIAL: usize = 0x30;
const DEF_TOOLTIP_KEY: usize = 0xa8;
const BUTTON_TRIGGER: usize = 0x100;
const BUTTON_EFFECT: usize = 0x178;
const SHIELD_OPEN_COUNTRY: usize = 0x1b0;
const SHIELD_EVENT_TARGET_ID: usize = 0x1b8;

/// Scripted definition and effect virtual slots.
const DEF_IS_SHIELD_SLOT: usize = 0x40;
const DEF_SHIELD_TAG_SLOT: usize = 0x48;
const EFFECT_DESCRIBE_SLOT: usize = 0x58;

/// Country tag offset inside a `0x28`-byte global event target record (`0xdc7bf0`).
const EVENT_TARGET_TAG: usize = 0x14;

/// `0x1face0` scope formatter layout (`0x340` bytes total).
const FORMATTER_SIZE: usize = 0x340;
const FORMATTER_STRING: usize = 0x08;
const FORMATTER_KIND: usize = 0x28;
const FORMATTER_CURRENT_OBJ: usize = 0x30;
const FORMATTER_ROOT_LINK: usize = 0x338;

/// Temporary event target vectors cleaned up after hover effect descriptions (`0x6fb0e0`).
const SCOPE_TEMP_TARGETS_BEGIN: usize = scope::VECTORS[2];
const SCOPE_TEMP_TARGETS_END: usize = SCOPE_TEMP_TARGETS_BEGIN + size_of::<usize>();
const WORLD_TEMP_TARGETS_BEGIN: usize = 0x23e8;
const WORLD_TEMP_TARGETS_END: usize = 0x23f0;

#[repr(C, align(16))]
struct AlignedBytes<const N: usize>([u8; N]);

impl<const N: usize> AlignedBytes<N> {
    const fn zeroed() -> Self {
        Self([0; N])
    }

    fn addr(&mut self) -> usize {
        self.0.as_mut_ptr() as usize
    }
}

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(GET_SCRIPTED_GUI_DB, "48 83 ec 28 48 8b 05 45 56 66 01 48 85 c0", "get scripted GUI database").uses(&[SCRIPTED_GUI_DB]),
        Point::keep(FIND_CUSTOM_BUTTON, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 44 88 44 24 18 55", "find custom button or shield definition"),
        Point::keep(FIND_CUSTOM_TEXT_BOX, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 44 88 44 24 18 55", "find custom text box definition"),
        Point::keep(FIND_CUSTOM_ICON, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 44 88 44 24 18 55", "find custom icon definition"),
        Point::keep(FIND_CUSTOM_WINDOW, "48 89 5c 24 10 44 88 44 24 18 48 89 4c 24 08 55 56 57", "find `custom_window` definition"),
        Point::keep(CHOOSE_SCRIPTED_FRAME, "40 56 48 83 ec 20 48 83 b9 f0 00 00 00 00 48 8b f2 4c 8b c1", "choose scripted sprite frame"),
        Point::keep(FIND_GLOBAL_EVENT_TARGET, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 48 8d 6c 24 d0", "find global event target by flag id"),
        Point::keep(
            0xdc7bf0usize,
            "40 53 48 83 ec 20 48 8b da 0f b7 91 b8 01 00 00 48 8b 0d 71 82 57 01 e8 d4 77 9a ff 48 85 c0 74 10 48 8b 40 14",
            "custom shield global event target tag lookup",
        )
        .uses(&[SHIELD_EVENT_TARGET_ID, EVENT_TARGET_TAG]),
        Point::keep(
            MAKE_SCOPE_FORMATTER,
            "48 83 ec 28 33 d2 48 c7 41 20 0f 00 00 00 48 89 51 08 48 8d 05 c7 ae a4 01 48 89 51 18 48 89 91 38 03 00 00",
            "construct scope formatter",
        )
        .uses(&[FORMATTER_STRING, FORMATTER_ROOT_LINK]),
        Point::keep(0x1fad09usize, "c7 41 28 11 00 00 00", "initialize scope formatter kind").uses(&[FORMATTER_KIND]),
        Point::keep(0x1fcd02usize, "48 89 41 30", "clear scope formatter current object").uses(&[FORMATTER_CURRENT_OBJ]),
        Point::keep(EXPAND_BRACKETED_TEXT, "4c 89 44 24 18 48 89 54 24 10 55 53 56 57 41 54 41 55 41 56 41 57", "expand bracketed localisation expressions"),
        Point::keep(0xdc5cf2usize, "48 8d 9f 00 01 00 00", "custom button trigger offset").uses(&[BUTTON_TRIGGER]),
        Point::keep(0x149b3d9usize, "48 8d 90 a8 00 00 00", "custom control tooltip key offset").uses(&[DEF_TOOLTIP_KEY]),
        Point::keep(0x149b31fusize, "48 8d bb 78 01 00 00 48 8b 07 48 8b 58 58", "custom button effect description slot")
            .uses(&[BUTTON_EFFECT, EFFECT_DESCRIBE_SLOT]),
        Point::keep(0x149c076usize, "49 8b 04 24 49 8b cc ff 50 40", "custom button is_shield slot").uses(&[DEF_IS_SHIELD_SLOT]),
        Point::keep(0x149c0d3usize, "45 0f b6 b4 24 b0 01 00 00 49 8b 04 24 48 8d 95 e0 00 00 00 49 8b cc ff 50 48", "custom shield open_country and tag slot")
            .uses(&[SHIELD_OPEN_COUNTRY, DEF_SHIELD_TAG_SLOT]),
        Point::keep(0x6fb0f9usize, "48 8b 81 98 00 00 00", "read the start of scope temporary event targets").uses(&[SCOPE_TEMP_TARGETS_BEGIN]),
        Point::keep(0x6fb100usize, "48 89 81 a0 00 00 00", "reset the end of scope temporary event targets").uses(&[SCOPE_TEMP_TARGETS_END]),
        Point::keep(0x6fb10eusize, "48 8b 81 e8 23 00 00 48 89 81 f0 23 00 00", "clear world temporary event targets")
            .uses(&[WORLD_TEMP_TARGETS_BEGIN, WORLD_TEMP_TARGETS_END]),
    ]
}

pub use eu4_harmony_core_domain::scripted_gui::*;
impl From<ScriptedTreeError> for Fail {
    fn from(error: ScriptedTreeError) -> Self {
        match error {
            ScriptedTreeError::Capacity(cap) => cap.into(),
            ScriptedTreeError::Name(err) => err.into(),
        }
    }
}

/// Simulation-side hover tooltip result for a scripted control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptedHoverResult {
    /// `true` when a matching definition in `common/custom_gui` handled the hit.
    pub handled: bool,
    /// Expanded main tooltip text (`definition + 0xa8`).
    pub main: GameText,
    /// Delayed tooltip text (mode-0 trigger lines + paragraph break + effect
    /// description for buttons/shields; empty for text boxes and icons).
    pub delayed: GameText,
    /// Native tooltip presentation flags (`[1, 0, 0, 1]`).
    pub flags: HoverFlags,
}

impl ScriptedHoverResult {
    /// Unhandled hover result with empty strings and default presentation flags.
    pub fn unhandled() -> Self {
        Self { handled: false, main: GameText::default(), delayed: GameText::default(), flags: HoverFlags::DEFAULT }
    }
}

/// Resolves a `global_event_target` country tag by flag ID through `0x76f3e0`
/// (`0xdc7bf0`), returning the invalid `---` tag on a miss.
pub fn resolve_global_event_target_tag(m: &Memory, world: NativeWorld, flag_id: i16) -> GResult<Tag> {
    let record = FIND_GLOBAL_EVENT_TARGET.call(m, [world.addr(), flag_id as isize as usize])?;
    if record == 0 {
        return Ok(Tag(RouteOptions::NO_TAG));
    }
    Ok(Tag(m.u64(record + EVENT_TARGET_TAG)?))
}

/// Drop guard ensuring temporary event targets written during effect tooltip
/// descriptions (`world + 0x23e8..+0x23f0` and `from_scope + 0x98..+0xa0`) are
/// cleared on every exit path (`0x6fb0e0`).
struct TempEventTargetCleanup<'m> {
    m: &'m Memory,
    from_scope_addr: usize,
}

impl Drop for TempEventTargetCleanup<'_> {
    fn drop(&mut self) {
        if self.from_scope_addr != 0 {
            if let Ok(begin) = self.m.ptr(self.from_scope_addr + SCOPE_TEMP_TARGETS_BEGIN) {
                let _ = self.m.write(self.from_scope_addr + SCOPE_TEMP_TARGETS_END, &begin.to_le_bytes());
            }
        }
        if let Ok(world_addr) = self.m.ptr(self.m.at(globals::WORLD)) {
            if world_addr != 0 {
                if let Ok(begin) = self.m.ptr(world_addr + WORLD_TEMP_TARGETS_BEGIN) {
                    let _ = self.m.write(world_addr + WORLD_TEMP_TARGETS_END, &begin.to_le_bytes());
                }
            }
        }
    }
}

/// Shared host evaluation context holding one pair of `FROM` and `ROOT` scopes
/// (with zeroed random words) and an on-demand `0x1face0` scope formatter for a
/// single window refresh or hover pass.
pub struct ScriptedHost<'m> {
    m: &'m Memory,
    host: ScriptedHostScope,
    // `root_scope` borrows `from_scope` via `+0x18`; field order drops `formatter`
    // explicitly in `Drop`, then `root_scope`, then `from_scope`.
    formatter: Box<AlignedBytes<FORMATTER_SIZE>>,
    formatter_ready: bool,
    root_scope: Box<Scope<'m>>,
    from_scope: Box<Scope<'m>>,
}

pub(crate) fn expand_text_in_country_scope(m: &Memory, tag: Tag, raw: &[u8]) -> GResult<Vec<u8>> {
    let mut host = ScriptedHost::new(m, ScriptedHostScope::player(tag))?;
    let _cleanup = TempEventTargetCleanup { m, from_scope_addr: host.from_scope_addr() };
    let formatter = host.ensure_formatter()?;
    Ok(game_string::with_string(m, raw, |input| game_string::written(m, |out| EXPAND_BRACKETED_TEXT.call(m, [formatter, out, input])).map(|(_, text)| text))?)
}

impl<'m> ScriptedHost<'m> {
    /// Builds fresh `FROM` and `ROOT` scopes (random words zeroed) for `host`:
    /// a valid `target_country` wins as `ROOT`, then a non-negative `province`,
    /// then `from` (`0x149bd50`, `0x149af80`).
    pub fn new(m: &'m Memory, host: ScriptedHostScope) -> GResult<Self> {
        let (from_scope, root_scope) = if host.target_country.valid() {
            Scope::with_country_from(m, host.target_country, host.from)?
        } else if let Some(prov_id) = host.province.id() {
            Scope::province_with_country_from(m, prov_id, host.from)?
        } else {
            Scope::with_country_from(m, host.from, host.from)?
        };
        Ok(Self { m, host, formatter: Box::new(AlignedBytes::zeroed()), formatter_ready: false, root_scope, from_scope })
    }

    /// Host scope arguments this evaluator was constructed with.
    pub const fn host_scope(&self) -> ScriptedHostScope {
        self.host
    }

    /// Raw address of the active `ROOT` scope (`CEventScope*`).
    pub(crate) fn root_scope_addr(&mut self) -> usize {
        self.root_scope.address()
    }

    /// Raw address of the linked `FROM` scope (`CEventScope*`).
    #[expect(clippy::wrong_self_convention, reason = "FROM names the game's linked scope paired with ROOT")]
    fn from_scope_addr(&mut self) -> usize {
        self.from_scope.address()
    }

    fn ensure_formatter(&mut self) -> GResult<usize> {
        let fmt_addr = self.formatter.addr();
        if !self.formatter_ready {
            let root_addr = self.root_scope_addr();
            MAKE_SCOPE_FORMATTER.call(self.m, [fmt_addr])?;
            self.m.write(fmt_addr + FORMATTER_KIND, &0u32.to_le_bytes())?;
            self.m.write(fmt_addr + FORMATTER_CURRENT_OBJ, &root_addr.to_le_bytes())?;
            self.m.write(fmt_addr + FORMATTER_ROOT_LINK, &root_addr.to_le_bytes())?;
            self.formatter_ready = true;
        }
        Ok(fmt_addr)
    }

    /// Looks up `key` through `0x14b34a0` and expands bracketed expressions
    /// (`[Root.GetName]`, customizable localisation, etc.) through `0x1face0` +
    /// `0xb78d50` against this host's `ROOT` scope.
    pub fn expand_localisation(&mut self, key: &str) -> GResult<GameText> {
        self.expand_localisation_bytes(key)
    }

    /// Expand a localisation key without decoding game text.
    pub fn expand_localisation_bytes(&mut self, key: impl AsScriptedName) -> GResult<GameText> {
        let bytes = key.as_scripted_name();
        let key_bytes = bytes.as_ref();
        validate_scripted_name_bytes(key_bytes)?;
        let c_key = CString::new(key_bytes).map_err(|e| e.to_string())?;
        self.expand_localisation_cstr_ptr(c_key.as_ptr() as usize)
    }

    fn expand_localisation_cstr_ptr(&mut self, key_cstr_addr: usize) -> GResult<GameText> {
        let fmt_addr = self.ensure_formatter()?;
        let mut raw_str = game_string::empty();
        let mut out_str = game_string::empty();
        let raw_addr = raw_str.as_mut_ptr() as usize;
        let out_addr = out_str.as_mut_ptr() as usize;

        let lookup_res = game_string::LOCALIZE_AT.call(self.m, [raw_addr, key_cstr_addr, 0, 0]);
        if let Err(e) = lookup_res {
            let _ = game_string::destroy_checked(self.m, raw_addr);
            return Err(e.into());
        }

        // `0xb78d50` moves `raw_addr` into `formatter + 0x08` and writes expanded text into `out_addr`.
        let expand_res = EXPAND_BRACKETED_TEXT.call(self.m, [fmt_addr, out_addr, raw_addr]).and_then(|_| game_string::read(self.m, out_addr));
        let _ = game_string::destroy_checked(self.m, out_addr);
        let _ = game_string::destroy_checked(self.m, raw_addr);
        Ok(GameText::from_vec(expand_res?)?)
    }

    fn expand_definition_tooltip_key(&mut self, def_addr: usize) -> GResult<GameText> {
        self.expand_localisation_bytes(game_string::read(self.m, def_addr + DEF_TOOLTIP_KEY)?)
    }

    fn lookup_definition(&self, lookup: GameFunction<3>, name: impl AsScriptedName) -> GResult<Option<usize>> {
        let name_bytes = name.as_scripted_name();
        validate_scripted_name_bytes(&name_bytes)?;
        let db = GET_SCRIPTED_GUI_DB.call(self.m, [])?;
        if db == 0 {
            return Ok(None);
        }
        let (_, def_addr) = with_temp_game_string(self.m, &name_bytes, |name_str_addr| lookup.call(self.m, [db, name_str_addr, 0]))?;
        Ok((def_addr != 0).then_some(def_addr))
    }

    /// Evaluates a `custom_button` or `custom_shield` definition by `name`
    /// (`0x149bfb8`–`0x149c120`).
    pub fn evaluate_button(&mut self, name: impl AsScriptedName) -> GResult<ScriptedButtonEval> {
        let Some(def) = self.lookup_definition(FIND_CUSTOM_BUTTON, name)? else {
            return Ok(ScriptedButtonEval::MissingDefinition);
        };
        if !self.root_scope.holds(def + DEF_POTENTIAL)? {
            return Ok(ScriptedButtonEval::Hidden);
        }
        let enabled = self.root_scope.holds(def + BUTTON_TRIGGER)?;
        let is_shield = self.m.call(self.m.vslot(def, DEF_IS_SHIELD_SLOT)?, &[def])? & 0xff != 0;
        let appearance = if is_shield {
            let open_country = self.m.u8(def + SHIELD_OPEN_COUNTRY)? != 0;
            let mut out_tag = RouteOptions::NO_TAG;
            let tag_ptr = self.m.call(self.m.vslot(def, DEF_SHIELD_TAG_SLOT)?, &[def, &mut out_tag as *mut u64 as usize])?;
            let tag = if tag_ptr != 0 { Tag(self.m.u64(tag_ptr)?) } else { Tag(out_tag) };
            let Some(world) = NativeWorld::current(self.m)? else { return fail(Status::NotInGame, "no world") };
            let visual = crate::flags::resolve_shield_visual(self.m, world, tag)?;
            ScriptedButtonAppearance::Shield { visual, open_country }
        } else {
            let scope_addr = self.root_scope.address();
            let frame = SpriteFrame::from_raw(CHOOSE_SCRIPTED_FRAME.call(self.m, [def, scope_addr])? as i32);
            ScriptedButtonAppearance::Frame(frame)
        };
        Ok(ScriptedButtonEval::Visible { enabled, appearance })
    }

    /// Evaluates a `custom_text_box` definition by `name`, expanding `name` as
    /// the localisation key when `potential` passes (`0x149c1f0`–`0x149c330`).
    pub fn evaluate_text_box(&mut self, name: impl AsScriptedName) -> GResult<ScriptedTextBoxEval> {
        let bytes = name.as_scripted_name();
        let Some(def) = self.lookup_definition(FIND_CUSTOM_TEXT_BOX, bytes.as_ref())? else {
            return Ok(ScriptedTextBoxEval::MissingDefinition);
        };
        if !self.root_scope.holds(def + DEF_POTENTIAL)? {
            return Ok(ScriptedTextBoxEval::Hidden);
        }
        let text = self.expand_localisation_bytes(bytes.as_ref())?;
        Ok(ScriptedTextBoxEval::Visible { text })
    }

    /// Evaluates a `custom_icon` definition by `name` (`0x149c340`–`0x149c420`).
    pub fn evaluate_icon(&mut self, name: impl AsScriptedName) -> GResult<ScriptedIconEval> {
        let Some(def) = self.lookup_definition(FIND_CUSTOM_ICON, name)? else {
            return Ok(ScriptedIconEval::MissingDefinition);
        };
        if !self.root_scope.holds(def + DEF_POTENTIAL)? {
            return Ok(ScriptedIconEval::Hidden);
        }
        let scope_addr = self.root_scope.address();
        let frame = SpriteFrame::from_raw(CHOOSE_SCRIPTED_FRAME.call(self.m, [def, scope_addr])? as i32);
        Ok(ScriptedIconEval::Visible { frame })
    }

    /// Evaluates a `custom_window` child definition by `name` (`0x149c430`–`0x149c495`).
    pub fn evaluate_window(&mut self, name: impl AsScriptedName) -> GResult<CustomWindowGate> {
        let Some(def) = self.lookup_definition(FIND_CUSTOM_WINDOW, name)? else {
            return Ok(CustomWindowGate::MissingDefinition);
        };
        if !self.root_scope.holds(def + DEF_POTENTIAL)? {
            return Ok(CustomWindowGate::HiddenByPotential);
        }
        Ok(CustomWindowGate::Passing)
    }

    /// Evaluates one level of a [`ScriptedWindowTreeSpec`] in this host's shared
    /// scopes, recursing into unscripted child windows and `Passing` scripted
    /// `custom_window` children with fresh `ScriptedHost` scopes (`0x149bd50`,
    /// `0x149c495`), and skipping the entire subtree of any `MissingDefinition`
    /// or `HiddenByPotential` scripted child window.
    pub fn evaluate_tree_level(&mut self, spec: &ScriptedWindowTreeSpec) -> GResult<ScriptedWindowTreeEval> {
        let mut remaining = spec.validate_bounds()?;
        self.evaluate_level(spec, 0, &mut remaining)
    }

    fn evaluate_level(&mut self, spec: &ScriptedWindowTreeSpec, depth: usize, remaining: &mut usize) -> GResult<ScriptedWindowTreeEval> {
        spec.charge_level(depth, remaining)?;
        let mut buttons = Vec::with_capacity(spec.buttons.len());
        for name in &spec.buttons {
            buttons.push(NamedButtonEval { name: name.clone(), eval: self.evaluate_button(name)? });
        }
        let mut text_boxes = Vec::with_capacity(spec.text_boxes.len());
        for name in &spec.text_boxes {
            text_boxes.push(NamedTextBoxEval { name: name.clone(), eval: self.evaluate_text_box(name)? });
        }
        let mut icons = Vec::with_capacity(spec.icons.len());
        for name in &spec.icons {
            icons.push(NamedIconEval { name: name.clone(), eval: self.evaluate_icon(name)? });
        }
        let mut children = Vec::with_capacity(spec.children.len());
        for child in &spec.children {
            let gate = if child.is_scripted { self.evaluate_window(&child.name)? } else { CustomWindowGate::Unscripted };
            let subtree =
                if gate.subtree_evaluated() { Some(ScriptedHost::new(self.m, self.host)?.evaluate_level(&child.subtree, depth + 1, remaining)?) } else { None };
            children.push(ScriptedChildWindowEval { name: child.name.clone(), gate, subtree });
        }
        Ok(ScriptedWindowTreeEval { buttons, text_boxes, icons, children })
    }

    /// Evaluates hover tooltip content for a control of known `kind` (`0x149af80`).
    pub fn evaluate_hover(&mut self, kind: ScriptedControlKind, name: impl AsScriptedName) -> GResult<ScriptedHoverResult> {
        let lookup = match kind {
            ScriptedControlKind::Button => FIND_CUSTOM_BUTTON,
            ScriptedControlKind::TextBox => FIND_CUSTOM_TEXT_BOX,
            ScriptedControlKind::Icon => FIND_CUSTOM_ICON,
        };
        let Some(def) = self.lookup_definition(lookup, name)? else {
            return Ok(ScriptedHoverResult::unhandled());
        };
        self.evaluate_hover_for_definition(kind, def)
    }

    /// Evaluates hover tooltip content by element `name` alone, probing button,
    /// text box, and icon definitions in order (`0x149b6d0`).
    pub fn evaluate_hover_by_name(&mut self, name: impl AsScriptedName) -> GResult<ScriptedHoverResult> {
        let bytes = name.as_scripted_name();
        for (kind, lookup) in [
            (ScriptedControlKind::Button, FIND_CUSTOM_BUTTON),
            (ScriptedControlKind::TextBox, FIND_CUSTOM_TEXT_BOX),
            (ScriptedControlKind::Icon, FIND_CUSTOM_ICON),
        ] {
            if let Some(def) = self.lookup_definition(lookup, bytes.as_ref())? {
                return self.evaluate_hover_for_definition(kind, def);
            }
        }
        Ok(ScriptedHoverResult::unhandled())
    }

    fn evaluate_hover_for_definition(&mut self, kind: ScriptedControlKind, def: usize) -> GResult<ScriptedHoverResult> {
        let main = self.expand_definition_tooltip_key(def)?;
        let delayed = match kind {
            ScriptedControlKind::TextBox | ScriptedControlKind::Icon => GameText::default(),
            ScriptedControlKind::Button => self.evaluate_button_delayed_tooltip(def)?,
        };
        Ok(ScriptedHoverResult { handled: true, main, delayed, flags: HoverFlags::DEFAULT })
    }

    fn evaluate_button_delayed_tooltip(&mut self, def: usize) -> GResult<GameText> {
        let from_addr = self.from_scope_addr();
        let _cleanup = TempEventTargetCleanup { m: self.m, from_scope_addr: from_addr };

        // 1. Mode-0 trigger lines: keeps native formatting and visits all direct children (`0x149b2a2`).
        let mut delayed = self.root_scope.formatted_lines(def + BUTTON_TRIGGER)?;

        // 2. Paragraph break on non-empty trigger text (`0x1705610` at `0x149b31a`).
        if !delayed.is_empty() {
            let (_, broken) = game_string::written(self.m, |out| -> GResult<()> {
                if delayed.len() <= game_string::INLINE {
                    unsafe { game_string::set_inline(out as *mut u8, &delayed) };
                } else {
                    game_string::append_checked(self.m, out, &delayed)?;
                }
                COMPLETE_PARAGRAPH_BREAK.call(self.m, [out])?;
                Ok(())
            })
            .or_else(|_| -> GResult<((), Vec<u8>)> {
                let mut copy = delayed.clone();
                ensure_paragraph_break(&mut copy);
                Ok(((), copy))
            })?;
            delayed = broken;
        }

        // 3. Effect block description (`(def + 0x178)->vtable[+0x58]` at `0x149b376`).
        //    Note: `0x5ede10` destroys its 5th argument (`empty_prefix`) before returning.
        let effect_addr = def + BUTTON_EFFECT;
        let root_addr = self.root_scope.address();
        let describe_fn = self.m.vslot(effect_addr, EFFECT_DESCRIBE_SLOT)?;
        let mut empty_prefix = game_string::empty();
        let prefix_addr = empty_prefix.as_mut_ptr() as usize;
        let (_, effect_lines) = game_string::written(self.m, |out| self.m.call(describe_fn, &[effect_addr, out, root_addr, 0, prefix_addr, 0, 0]))?;
        delayed.extend_from_slice(&effect_lines);

        Ok(GameText::from_vec(delayed)?)
    }
}

impl Drop for ScriptedHost<'_> {
    fn drop(&mut self) {
        if self.formatter_ready {
            let fmt_str = self.formatter.addr() + FORMATTER_STRING;
            if let Err(e) = game_string::destroy_checked(self.m, fmt_str) {
                log!("scripted_gui: failed to destroy scope formatter string: {e}");
            }
        }
    }
}

/// Evaluates an entire host window's [`ScriptedWindowTreeSpec`] in GUI
/// traversal order (`0x149bd50`), sharing one `FROM` + `ROOT` scope pair and
/// `0x1face0` formatter per traversed window level and skipping the subtree of
/// any `custom_window` with a `MissingDefinition` or `HiddenByPotential` gate.
pub fn evaluate_window_tree(m: &Memory, host: ScriptedHostScope, spec: &ScriptedWindowTreeSpec) -> GResult<ScriptedWindowTreeEval> {
    let mut remaining = spec.validate_bounds()?;
    ScriptedHost::new(m, host)?.evaluate_level(spec, 0, &mut remaining)
}

/// Evaluates hover tooltip content for a single scripted control of known `kind`
/// with fresh host scopes.
pub fn evaluate_scripted_hover(m: &Memory, host: ScriptedHostScope, kind: ScriptedControlKind, name: impl AsScriptedName) -> GResult<ScriptedHoverResult> {
    let mut session = ScriptedHost::new(m, host)?;
    session.evaluate_hover(kind, name)
}

/// Evaluates hover tooltip content by element `name` alone (`0x149b6d0`) with
/// fresh host scopes.
pub fn evaluate_scripted_hover_by_name(m: &Memory, host: ScriptedHostScope, name: impl AsScriptedName) -> GResult<ScriptedHoverResult> {
    let mut session = ScriptedHost::new(m, host)?;
    session.evaluate_hover_by_name(name)
}

fn with_temp_game_string<T>(m: &Memory, bytes: &[u8], f: impl FnOnce(usize) -> eu4_harmony_core_base::Result<T>) -> GResult<((), T)> {
    let mut slot = game_string::empty();
    let at = slot.as_mut_ptr() as usize;
    let init = if bytes.len() <= game_string::INLINE {
        unsafe { game_string::set_inline(at as *mut u8, bytes) };
        Ok(())
    } else {
        game_string::append_checked(m, at, bytes)
    };
    if let Err(e) = init {
        let _ = game_string::destroy_checked(m, at);
        return Err(e.into());
    }
    let out = f(at);
    game_string::destroy_checked(m, at)?;
    Ok(((), out?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conditions::{EVALUATE, LINES, SCOPE, SCOPE_DESTROY};
    use eu4_harmony_core_native::{
        objects::{campaign::tag, world::scope},
        test_image::{Image, Object as TestObject},
    };
    use std::ffi::CStr;

    fn make_tag(letters: &[u8; 3], index: i16, valid: bool) -> Tag {
        let mut bytes = [0u8; 8];
        bytes[..3].copy_from_slice(letters);
        let raw = u64::from_le_bytes(bytes) | (index as u16 as u64) << tag::INDEX | (u64::from(valid)) << tag::VALID;
        Tag(raw)
    }

    extern "C" fn fake_scope_init(scope: usize, country: usize, province: usize, random_seed: usize) -> usize {
        assert_eq!(random_seed, 0, "scripted GUI scopes must zero random words");
        unsafe {
            ((scope + scope::FROM) as *mut usize).write_unaligned(scope);
            ((scope + scope::PROVINCE) as *mut u32).write_unaligned(province as u32);
            ((scope + scope::COUNTRY) as *mut u64).write_unaligned(country as u64);
            ((scope + scope::SEED) as *mut u32).write_unaligned(0);
            ((scope + scope::FIRST_CURSOR) as *mut u32).write_unaligned(0);
            ((scope + scope::SECOND_CURSOR) as *mut u32).write_unaligned(0);
        }
        scope
    }

    extern "C" fn fake_scope_destroy(_scope: usize) -> usize {
        0
    }

    extern "C" fn fake_str_destroy(s: usize) -> usize {
        unsafe { game_string::truncate(s as *mut u8, 0) };
        0
    }

    extern "C" fn fake_make_formatter(fmt: usize) -> usize {
        unsafe {
            std::ptr::write_bytes(fmt as *mut u8, 0, FORMATTER_SIZE);
            *((fmt + FORMATTER_STRING + game_string::CAPACITY) as *mut usize) = game_string::INLINE;
        }
        fmt
    }

    extern "C" fn fake_localize(out: usize, key: usize, _vals: usize, _count: usize) -> usize {
        let k = unsafe { CStr::from_ptr(key as *const i8) }.to_bytes();
        let tpl: &[u8] = match k {
            b"MISSION_BTN_TT" => b"Preview [Root]",
            b"caf\xe9" => b"Coffee",
            b"custom_box_1" => b"Prov=[Prov]",
            other => panic!("unexpected key {other:?}"),
        };
        unsafe { game_string::set_inline(out as *mut u8, tpl) };
        out
    }

    extern "C" fn fake_expand(fmt: usize, out: usize, input: usize) -> usize {
        let root_scope = unsafe { *((fmt + FORMATTER_CURRENT_OBJ) as *const usize) };
        let root_link = unsafe { *((fmt + FORMATTER_ROOT_LINK) as *const usize) };
        assert_eq!(root_scope, root_link);
        let root_tag = Tag(unsafe { ((root_scope + scope::COUNTRY) as *const u64).read_unaligned() });
        let root_prov = unsafe { ((root_scope + scope::PROVINCE) as *const u32).read_unaligned() };
        let raw = unsafe { game_string::text(input as *const u8) }.to_vec();
        // Formatter takes ownership of `input`.
        unsafe { game_string::truncate(input as *mut u8, 0) };
        let rendered = if raw == b"Preview [Root]" {
            let l = root_tag.letters();
            format!("Preview {}{}{}", l[0] as char, l[1] as char, l[2] as char)
        } else if raw == b"Prov=[Prov]" {
            format!("Prov={root_prov}")
        } else {
            String::from_utf8_lossy(&raw).into_owned()
        };
        unsafe { game_string::set_inline(out as *mut u8, rendered.as_bytes()) };
        out
    }

    // In our fake trigger blocks, we store a boolean pass flag at `block + 0x0`
    // and an optional mode-0 line snippet inline at `block + 0x8`!
    extern "C" fn fake_evaluate(block: usize, scope: usize) -> usize {
        let from_scope = unsafe { *((scope + scope::FROM) as *const usize) };
        assert_ne!(from_scope, 0);
        usize::from(unsafe { *(block as *const u8) } != 0)
    }

    extern "C" fn fake_lines(block: usize, out: usize, _scope: usize, negated: usize, indent: usize, mode: usize) -> usize {
        assert_eq!((negated, indent, mode), (0, 0, 0), "hover must request mode 0 for all direct trigger lines");
        let text = unsafe { game_string::text((block + 8) as *const u8) };
        let mut formatted = vec![0xa3];
        formatted.extend_from_slice(text);
        unsafe { game_string::set_inline(out as *mut u8, &formatted) };
        out
    }

    extern "C" fn fake_paragraph_break(s: usize) -> usize {
        let mut cur = unsafe { game_string::text(s as *const u8) }.to_vec();
        ensure_paragraph_break(&mut cur);
        unsafe { game_string::set_inline(s as *mut u8, &cur) };
        0
    }

    static TEMP_WORLD_ADDR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    extern "C" fn fake_effect_describe(_effect: usize, out: usize, scope: usize, indent: usize, empty_prefix: usize, p6: usize, p7: usize) -> usize {
        assert_eq!((indent, p6, p7), (0, 0, 0));
        // Native `0x5ede10` consumes `empty_prefix` and can push temporary event targets
        // into `world + 0x23e8..+0x23f0` and `from_scope + 0x98..+0xa0`:
        fake_str_destroy(empty_prefix);
        let from_scope = unsafe { *((scope + scope::FROM) as *const usize) };
        unsafe {
            *((from_scope + SCOPE_TEMP_TARGETS_BEGIN) as *mut usize) = 0x5000;
            *((from_scope + SCOPE_TEMP_TARGETS_END) as *mut usize) = 0x5050;
        }
        let world = TEMP_WORLD_ADDR.load(std::sync::atomic::Ordering::SeqCst);
        if world != 0 {
            unsafe {
                *((world + WORLD_TEMP_TARGETS_BEGIN) as *mut usize) = 0x9000;
                *((world + WORLD_TEMP_TARGETS_END) as *mut usize) = 0x9078;
            }
        }
        unsafe { game_string::set_inline(out as *mut u8, b"Gain 50 ADM") };
        out
    }

    extern "C" fn fake_choose_frame(_def: usize, scope: usize) -> usize {
        let prov = unsafe { *((scope + scope::PROVINCE) as *const u32) };
        if prov > 0 {
            prov as usize
        } else {
            3
        }
    }

    extern "C" fn fake_is_not_shield(_def: usize) -> usize {
        0
    }

    extern "C" fn fake_is_shield(_def: usize) -> usize {
        1
    }

    static SHIELD_TARGET_TAG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    extern "C" fn fake_shield_tag(_def: usize, out_tag: usize) -> usize {
        unsafe { *(out_tag as *mut u64) = SHIELD_TARGET_TAG.load(std::sync::atomic::Ordering::SeqCst) };
        out_tag
    }

    extern "C" fn fake_find_global_target(_world: usize, flag_id: usize) -> usize {
        static mut RECORD: [u64; 5] = [0; 5];
        if flag_id == 7 {
            unsafe {
                let ptr = std::ptr::addr_of_mut!(RECORD) as *mut u8;
                (ptr.add(EVENT_TARGET_TAG) as *mut u64).write_unaligned(SHIELD_TARGET_TAG.load(std::sync::atomic::Ordering::SeqCst));
                ptr as usize
            }
        } else {
            0
        }
    }

    thread_local! {
        static FAKE_BUTTON_DEF: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        static FAKE_SHIELD_DEF: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        static FAKE_TEXT_DEF: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        static FAKE_ICON_DEF: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        static FAKE_WINDOW_DEF: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    extern "C" fn fake_get_db() -> usize {
        0x1234_0000
    }

    extern "C" fn fake_find_button(_db: usize, name: usize, _unused: usize) -> usize {
        let n = unsafe { game_string::text(name as *const u8) };
        match n {
            b"mission_btn" => FAKE_BUTTON_DEF.with(|c| c.get()),
            b"emperor_shield" => FAKE_SHIELD_DEF.with(|c| c.get()),
            b"must_skip_in_hidden_subtree" => panic!("descendants of a hidden or missing `custom_window` must never be evaluated"),
            _ => 0,
        }
    }

    extern "C" fn fake_find_text(_db: usize, name: usize, _unused: usize) -> usize {
        let n = unsafe { game_string::text(name as *const u8) };
        if n == b"custom_box_1" || n == b"caf\xe9" {
            FAKE_TEXT_DEF.with(|c| c.get())
        } else {
            0
        }
    }

    extern "C" fn fake_find_icon(_db: usize, name: usize, _unused: usize) -> usize {
        let n = unsafe { game_string::text(name as *const u8) };
        if n == b"custom_ico" {
            FAKE_ICON_DEF.with(|c| c.get())
        } else {
            0
        }
    }

    extern "C" fn fake_find_window(_db: usize, name: usize, _unused: usize) -> usize {
        let n = unsafe { game_string::text(name as *const u8) };
        if n == b"sub_win" {
            FAKE_WINDOW_DEF.with(|c| c.get())
        } else {
            0
        }
    }

    #[test]
    fn scripted_keys_preserve_game_text_in_sorted_and_hashed_sets() {
        use std::collections::{BTreeSet, HashSet};
        fn check<T: Clone + Ord + std::hash::Hash>(key: T) {
            assert!(BTreeSet::from([key.clone()]).contains(&key));
            assert!(HashSet::from([key.clone()]).contains(&key));
        }
        let raw = b"caf\xe9".as_slice();
        let name = ScriptedControlName::from(raw);
        assert_eq!(name, ScriptedControlName::from("caf\u{e9}"));
        assert_eq!(name.byte_len(), 4);
        let scope = ScriptedHostScope::player(make_tag(b"FRA", 1, true));
        let click = scope.click_payload(&name);
        assert_eq!(click.button_name.as_bytes(), raw);
        let spec = ScriptedWindowTreeSpec { buttons: vec![name], ..Default::default() };
        assert_eq!(spec.buttons[0].as_bytes(), raw);
        check(spec);
        check(scope);
        check(click);
        check(HoverFlags::DEFAULT);
        check(GameText::from_bytes(raw).unwrap());
    }

    #[test]
    fn tree_checks_game_text_bytes_even_in_unscripted_children() {
        for invalid in [b"bad\0name".to_vec(), vec![b'x'; MAX_SCRIPTED_NAME_LEN + 1]] {
            let mut spec = ScriptedWindowTreeSpec { buttons: vec![vec![0xe9; MAX_SCRIPTED_NAME_LEN].into()], ..Default::default() };
            assert_eq!(spec.validate_bounds().unwrap(), 1);
            spec.icons.push(invalid.clone().into());
            assert_eq!(Fail::from(spec.validate_bounds().unwrap_err()).status, Status::InvalidArgument);
            spec.icons.clear();
            spec.children.push(ScriptedChildWindowSpec { name: invalid.into(), is_scripted: false, subtree: Default::default() });
            assert_eq!(Fail::from(spec.validate_bounds().unwrap_err()).status, Status::InvalidArgument);
        }
    }

    #[test]
    fn bounds_include_all_descendants_before_native_evaluation() {
        let mut spec = ScriptedWindowTreeSpec::default();
        for _ in 0..MAX_SCRIPTED_GUI_DEPTH {
            let child = ScriptedChildWindowSpec { name: "child".into(), is_scripted: true, subtree: spec };
            spec = ScriptedWindowTreeSpec { children: vec![child], ..Default::default() };
        }
        assert_eq!(spec.validate_bounds().unwrap(), MAX_SCRIPTED_GUI_DEPTH);
        let mut too_deep = ScriptedWindowTreeSpec::default();
        too_deep.children.push(ScriptedChildWindowSpec { name: "extra".into(), is_scripted: false, subtree: spec.clone() });
        spec.children[0].subtree.icons = vec!["icon".into(); MAX_SCRIPTED_GUI_CONTROLS - MAX_SCRIPTED_GUI_DEPTH];
        assert_eq!(spec.validate_bounds().unwrap(), MAX_SCRIPTED_GUI_CONTROLS);
        spec.buttons.push("extra".into());
        let image = Image::new();
        let scope = ScriptedHostScope::player(make_tag(b"FRA", 1, true));
        for invalid in [too_deep, spec] {
            assert_eq!(Fail::from(invalid.validate_bounds().unwrap_err()).status, Status::InvalidArg);
            assert_eq!(evaluate_window_tree(image.memory(), scope, &invalid).unwrap_err().status, Status::InvalidArg);
        }
    }

    #[test]
    fn host_scopes_select_target_country_then_province_then_player_and_evaluate_all_controls_and_hover() {
        let fra = make_tag(b"FRA", 1, true);
        let cas = make_tag(b"CAS", 2, true);
        let hab = make_tag(b"HAB", 3, true);
        SHIELD_TARGET_TAG.store(hab.0, std::sync::atomic::Ordering::SeqCst);

        use eu4_harmony_core_native::objects::CountryManager;
        let manager = TestObject::new(0x200).points_to(CountryManager::LIST, TestObject::new(32)).i32(CountryManager::COUNT, 4);
        let world_obj = TestObject::new(0x2500)
            .points_to(crate::flags::WORLD_OPTIONS, TestObject::new(0x48))
            .u64(WORLD_TEMP_TARGETS_BEGIN, 0x9000)
            .u64(WORLD_TEMP_TARGETS_END, 0x9000);
        TEMP_WORLD_ADDR.store(world_obj.at(), std::sync::atomic::Ordering::SeqCst);

        let effect_vtable = TestObject::new(0x60).u64(EFFECT_DESCRIBE_SLOT, fake_effect_describe as *const () as usize as u64);
        let btn_vtable = TestObject::new(0x50).u64(DEF_IS_SHIELD_SLOT, fake_is_not_shield as *const () as usize as u64);
        let shield_vtable = TestObject::new(0x50)
            .u64(DEF_IS_SHIELD_SLOT, fake_is_shield as *const () as usize as u64)
            .u64(DEF_SHIELD_TAG_SLOT, fake_shield_tag as *const () as usize as u64);

        let btn_def = TestObject::new(0x1d0)
            .u64(0, btn_vtable.at() as u64)
            .u8(DEF_POTENTIAL, 1)
            .string(DEF_TOOLTIP_KEY, "MISSION_BTN_TT")
            .u8(BUTTON_TRIGGER, 0) // potential true, trigger false -> Visible { enabled: false }
            .string(BUTTON_TRIGGER + 8, "no At peace")
            .u64(BUTTON_EFFECT, effect_vtable.at() as u64);
        let shield_def = TestObject::new(0x1d0).u64(0, shield_vtable.at() as u64).u8(DEF_POTENTIAL, 1).u8(BUTTON_TRIGGER, 1).u8(SHIELD_OPEN_COUNTRY, 1);
        let text_def = TestObject::new(0x100).u8(DEF_POTENTIAL, 1).string(DEF_TOOLTIP_KEY, "MISSION_BTN_TT");
        let icon_def = TestObject::new(0x100).u8(DEF_POTENTIAL, 1);
        let hidden_win_def = TestObject::new(0x100).u8(DEF_POTENTIAL, 0);

        FAKE_BUTTON_DEF.with(|c| c.set(btn_def.at()));
        FAKE_SHIELD_DEF.with(|c| c.set(shield_def.at()));
        FAKE_TEXT_DEF.with(|c| c.set(text_def.at()));
        FAKE_ICON_DEF.with(|c| c.set(icon_def.at()));
        FAKE_WINDOW_DEF.with(|c| c.set(hidden_win_def.at()));

        let image = Image::new();
        image
            .u64(globals::WORLD, world_obj.at() as u64)
            .u64(globals::COUNTRY_MANAGER, manager.at() as u64)
            .function(SCOPE.rva(), fake_scope_init as *const ())
            .function(SCOPE_DESTROY.rva(), fake_scope_destroy as *const ())
            .function(EVALUATE.rva(), fake_evaluate as *const ())
            .function(LINES.rva(), fake_lines as *const ())
            .function(game_string::DESTROY_AT.rva(), fake_str_destroy as *const ())
            .function(game_string::LOCALIZE_AT.rva(), fake_localize as *const ())
            .function(MAKE_SCOPE_FORMATTER.rva(), fake_make_formatter as *const ())
            .function(EXPAND_BRACKETED_TEXT.rva(), fake_expand as *const ())
            .function(COMPLETE_PARAGRAPH_BREAK.rva(), fake_paragraph_break as *const ())
            .function(CHOOSE_SCRIPTED_FRAME.rva(), fake_choose_frame as *const ())
            .function(FIND_GLOBAL_EVENT_TARGET.rva(), fake_find_global_target as *const ())
            .function(GET_SCRIPTED_GUI_DB.rva(), fake_get_db as *const ())
            .function(FIND_CUSTOM_BUTTON.rva(), fake_find_button as *const ())
            .function(FIND_CUSTOM_TEXT_BOX.rva(), fake_find_text as *const ())
            .function(FIND_CUSTOM_ICON.rva(), fake_find_icon as *const ())
            .function(FIND_CUSTOM_WINDOW.rva(), fake_find_window as *const ());
        let m = image.memory();

        // 1. Target-country precedence over province: valid `CAS` wins as ROOT even if province 183 is passed.
        let target_scope = ScriptedHostScope::new(fra, cas, ScriptedProvince::some(183));
        let mut host = ScriptedHost::new(m, target_scope).unwrap();
        let oversized = ScriptedWindowTreeSpec { icons: vec!["a".into(); MAX_SCRIPTED_GUI_CONTROLS + 1], ..Default::default() };
        assert_eq!(host.evaluate_tree_level(&oversized).unwrap_err().status, Status::InvalidArg);
        for invalid in [b"bad\0key".to_vec(), vec![b'x'; MAX_SCRIPTED_NAME_LEN + 1]] {
            assert_eq!(host.expand_localisation_bytes(&invalid).unwrap_err().status, Status::InvalidArgument);
            assert_eq!(host.evaluate_button(&invalid).unwrap_err().status, Status::InvalidArgument);
        }
        assert_eq!(host.evaluate_text_box(b"caf\xe9").unwrap(), ScriptedTextBoxEval::Visible { text: GameText::from_bytes(b"Coffee").unwrap() });
        assert_eq!(
            host.evaluate_button("mission_btn").unwrap(),
            ScriptedButtonEval::Visible { enabled: false, appearance: ScriptedButtonAppearance::Frame(SpriteFrame::from_raw(3)) }
        );
        assert_eq!(
            host.evaluate_button("emperor_shield").unwrap(),
            ScriptedButtonEval::Visible {
                enabled: true,
                appearance: ScriptedButtonAppearance::Shield { visual: ShieldVisual::from_nonnegative_tag(hab).unwrap(), open_country: true }
            }
        );
        assert_eq!(host.evaluate_button("unknown_btn").unwrap(), ScriptedButtonEval::MissingDefinition);
        assert_eq!(host.evaluate_window("sub_win").unwrap(), CustomWindowGate::HiddenByPotential);

        // Hover on `mission_btn`: expands `[Root]` -> `CAS`, keeps mode-0 trigger line + `\n\n` + effect description,
        // and cleans up `world + 0x23e8..+0x23f0` temporary event targets on return!
        let hover = host.evaluate_hover(ScriptedControlKind::Button, "mission_btn").unwrap();
        assert!(hover.handled);
        assert_eq!(hover.flags, HoverFlags::DEFAULT);
        assert_eq!(hover.main.as_bytes(), b"Preview CAS");
        assert_eq!(hover.delayed.as_bytes(), b"\xa3no At peace\n\nGain 50 ADM");
        assert_eq!(
            m.ptr(world_obj.at() + WORLD_TEMP_TARGETS_END).unwrap(),
            m.ptr(world_obj.at() + WORLD_TEMP_TARGETS_BEGIN).unwrap(),
            "temporary event targets on world+0x23e8 must be cleaned up on hover exit"
        );
        let from_addr = host.from_scope_addr();
        assert_eq!(
            m.ptr(from_addr + SCOPE_TEMP_TARGETS_END).unwrap(),
            m.ptr(from_addr + SCOPE_TEMP_TARGETS_BEGIN).unwrap(),
            "temporary event targets on from_scope+0x98 must be cleaned up on hover exit"
        );

        // 2. Province ROOT + Country FROM scope (`province_with_country_from`):
        let prov_scope = ScriptedHostScope::province(fra, ScriptedProvince::some(183));
        let mut prov_host = ScriptedHost::new(m, prov_scope).unwrap();
        assert_eq!(prov_host.evaluate_text_box("custom_box_1").unwrap(), ScriptedTextBoxEval::Visible { text: GameText::from_bytes(b"Prov=183").unwrap() });
        assert_eq!(prov_host.evaluate_icon("custom_ico").unwrap(), ScriptedIconEval::Visible { frame: SpriteFrame::from_raw(183) });
        // Click payload on province host preserves invalid target country + province 183 (no fallback to FROM).
        let click_prov = prov_scope.click_payload("mission_btn");
        assert!(!click_prov.target_country.valid());
        assert_eq!(click_prov.province.to_raw(), 183);

        // 3. Player-only fallback scope (`ROOT = FROM = FRA`):
        let player_scope = ScriptedHostScope::player(fra);
        let hover_fallback = evaluate_scripted_hover_by_name(m, player_scope, "mission_btn").unwrap();
        assert!(hover_fallback.handled);
        assert_eq!(hover_fallback.main.as_bytes(), b"Preview FRA");
        let click_player = player_scope.click_payload("mission_btn");
        assert_eq!(click_player.target_country, fra);
        assert_eq!(click_player.province.to_raw(), -1);

        // Global event target direct lookup helper (`0x76f3e0`):
        let nw = NativeWorld::from_addr(world_obj.at()).unwrap();
        assert_eq!(resolve_global_event_target_tag(m, nw, 7).unwrap(), hab);
        assert_eq!(resolve_global_event_target_tag(m, nw, 99).unwrap(), Tag(RouteOptions::NO_TAG));

        // 4. Whole-window tree evaluation: unscripted child window recurses, while hidden and missing
        // `custom_window` children skip their entire subtrees (never evaluating `must_skip_in_hidden_subtree`).
        let tree_spec = ScriptedWindowTreeSpec {
            buttons: vec!["mission_btn".into()],
            text_boxes: Vec::new(),
            icons: Vec::new(),
            children: vec![
                ScriptedChildWindowSpec {
                    name: "plain_container".into(),
                    is_scripted: false,
                    subtree: ScriptedWindowTreeSpec {
                        buttons: Vec::new(),
                        text_boxes: vec!["custom_box_1".into()],
                        icons: vec!["custom_ico".into()],
                        children: Vec::new(),
                    },
                },
                ScriptedChildWindowSpec {
                    name: "sub_win".into(),
                    is_scripted: true,
                    subtree: ScriptedWindowTreeSpec {
                        buttons: vec!["must_skip_in_hidden_subtree".into()],
                        text_boxes: Vec::new(),
                        icons: Vec::new(),
                        children: Vec::new(),
                    },
                },
                ScriptedChildWindowSpec {
                    name: "missing_win".into(),
                    is_scripted: true,
                    subtree: ScriptedWindowTreeSpec {
                        buttons: vec!["must_skip_in_hidden_subtree".into()],
                        text_boxes: Vec::new(),
                        icons: Vec::new(),
                        children: Vec::new(),
                    },
                },
            ],
        };
        let tree_eval = evaluate_window_tree(m, prov_scope, &tree_spec).unwrap();
        assert_eq!(tree_eval.buttons.len(), 1);
        assert_eq!(tree_eval.children[0].gate, CustomWindowGate::Unscripted);
        assert!(tree_eval.children[0].subtree.is_some());
        assert_eq!(tree_eval.children[1].gate, CustomWindowGate::HiddenByPotential);
        assert!(tree_eval.children[1].subtree.is_none());
        assert_eq!(tree_eval.children[2].gate, CustomWindowGate::MissingDefinition);
        assert!(tree_eval.children[2].subtree.is_none());
        assert_eq!(HoverFlags::from_raw([1, 0, 0, 1]).to_raw(), [1, 0, 0, 1]);
    }
}
