use crate::{CapacityError, ScriptedNameError, Tag};
pub use crate::{
    GameText, ScriptedControlName, ShieldAtlasSlot, ShieldFlagColor, ShieldPatternTextureId, ShieldVisual, ShieldVisualMode, SpriteFrame, MAX_SCRIPTED_NAME_LEN,
};
/// Optional province target for scripted GUI evaluation and button clicks.
///
/// Vanilla represents an absent province target as `-1` and a targeted province
/// as a non-negative province ID (`0x149bd50`, `0x149af80`, `0x149ae80`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptedProvince(Option<u32>);

impl ScriptedProvince {
    /// No province target (`-1` at the native ABI boundary).
    pub const NONE: Self = Self(None);

    /// Wraps a non-negative province ID; values above `i32::MAX as u32` are
    /// rejected as `None` because the game tests signed non-negativity.
    pub const fn some(id: u32) -> Self {
        if id <= i32::MAX as u32 {
            Self(Some(id))
        } else {
            Self(None)
        }
    }

    /// Converts a raw signed province argument from game memory (`< 0` means none).
    pub const fn from_raw(province_id: i32) -> Self {
        if province_id >= 0 {
            Self(Some(province_id as u32))
        } else {
            Self(None)
        }
    }

    /// The targeted province ID, if any.
    pub const fn id(self) -> Option<u32> {
        self.0
    }

    /// Raw signed integer passed to native scripted GUI functions (`-1` when absent).
    pub const fn to_raw(self) -> i32 {
        match self.0 {
            Some(id) => id as i32,
            None => -1,
        }
    }
}

/// Payload of a native `click_custom_button` command (`0x998d0`, size `0x88`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClickCustomButton {
    /// Player / acting country (`FROM`, stored at command `+0x80`), distinct
    /// from the session sender stamped at `+0x38`.
    pub from: Tag,
    /// Exact scripted button definition name (stored at command `+0x60`).
    pub button_name: ScriptedControlName,
    /// Optional target country (`+0x54`).
    pub target_country: Tag,
    /// Optional province ID (`+0x50`, `-1` when absent).
    pub province: ScriptedProvince,
}

impl ClickCustomButton {
    fn key(&self) -> (u64, &ScriptedControlName, u64, ScriptedProvince) {
        (self.from.0, &self.button_name, self.target_country.0, self.province)
    }
}

impl Ord for ClickCustomButton {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

impl PartialOrd for ClickCustomButton {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl std::hash::Hash for ClickCustomButton {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.key().hash(state);
    }
}

impl ClickCustomButton {
    /// Builds a `click_custom_button` payload following `0x149ae80`: copies
    /// `from` into `target_country` only when neither a valid `target_country`
    /// nor a non-negative `province` is present.
    pub fn for_host(from: Tag, button_name: impl Into<ScriptedControlName>, target_country: Tag, province: ScriptedProvince) -> Self {
        let effective_target = if !target_country.valid() && province.id().is_none() { from } else { target_country };
        Self { from, button_name: button_name.into(), target_country: effective_target, province }
    }

    /// Builds a `click_custom_button` payload keeping `target_country` and
    /// `province` exactly as supplied without applying the `from` fallback.
    pub fn exact(from: Tag, button_name: impl Into<ScriptedControlName>, target_country: Tag, province: ScriptedProvince) -> Self {
        Self { from, button_name: button_name.into(), target_country, province }
    }
}
/// Host scope arguments passed by a GUI panel to scripted refresh (`0x149bd50`),
/// hover (`0x149af80`), and click (`0x149ae80`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ScriptedHostScope {
    /// Acting player country (`FROM`), or `country in view` when observing.
    pub from: Tag,
    /// Optional target country (`ROOT` when `target_country.valid()`).
    pub target_country: Tag,
    /// Optional target province (`ROOT` when `!target_country.valid()` and present).
    pub province: ScriptedProvince,
}

impl ScriptedHostScope {
    fn key(&self) -> (u64, u64, ScriptedProvince) {
        (self.from.0, self.target_country.0, self.province)
    }
}

impl Ord for ScriptedHostScope {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

impl PartialOrd for ScriptedHostScope {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl std::hash::Hash for ScriptedHostScope {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.key().hash(state);
    }
}

impl ScriptedHostScope {
    /// Player-scoped host (`ROOT = FROM = from`, `target_country = ---`, `province = -1`).
    pub const fn has_province(self) -> bool {
        self.province.id().is_some()
    }
    pub const fn player(from: Tag) -> Self {
        Self { from, target_country: Tag::NONE, province: ScriptedProvince::NONE }
    }

    /// Target-country host (such as `countrydiplomacyview` or `countrymissionsview`).
    pub const fn target_country(from: Tag, target_country: Tag) -> Self {
        Self { from, target_country, province: ScriptedProvince::NONE }
    }

    /// Province-scoped host (such as `province_window`, `state_window`, or `siege`).
    pub const fn province(from: Tag, province: ScriptedProvince) -> Self {
        Self { from, target_country: Tag::NONE, province }
    }

    /// General constructor taking explicit `from`, `target_country`, and `province`.
    pub const fn new(from: Tag, target_country: Tag, province: ScriptedProvince) -> Self {
        Self { from, target_country, province }
    }

    /// Builds a `click_custom_button` command payload for `button_name`,
    /// copying `from` into `target_country` only when both `target_country`
    /// is invalid and `province` is absent (`0x149ae80`).
    pub fn click_payload(self, button_name: impl Into<ScriptedControlName>) -> ClickCustomButton {
        ClickCustomButton::for_host(self.from, button_name, self.target_country, self.province)
    }
}

/// Kind of a hoverable scripted control inside a GUI window definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScriptedControlKind {
    /// `custom_button` or `custom_shield` (GUI definition `+0x2a0`, lookup `0xdc5e30`).
    Button,
    /// `custom_text_box` (GUI definition `+0x2b8`, lookup `0xdc60b0`).
    TextBox,
    /// `custom_icon` (GUI definition `+0x2d0`, lookup `0xdc6330`).
    Icon,
}

/// Visual payload of a visible `custom_button` or `custom_shield`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptedButtonAppearance {
    /// Ordinary `custom_button` with a signed sprite frame from `0xdc78c0`.
    Frame(SpriteFrame),
    /// `custom_shield` (`vtable[+0x40]() != 0`) displaying the design resolved from
    /// `global_event_target` (`0x76f3e0`) and `open_country` (`+0x1b0`).
    Shield { visual: ShieldVisual, open_country: bool },
}

/// Refresh evaluation outcome for a `custom_button` or `custom_shield`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptedButtonEval {
    /// Definition absent from `common/custom_gui`; leave the element untouched.
    MissingDefinition,
    /// `potential` (`+0x30`) failed; hide the button and set its hidden byte (`+0x100`).
    Hidden,
    /// `potential` passed; show the button before setting `enabled` (`trigger` `+0x100`)
    /// and applying `appearance`.
    Visible { enabled: bool, appearance: ScriptedButtonAppearance },
}

/// Refresh evaluation outcome for a `custom_text_box`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptedTextBoxEval {
    /// Definition absent from `common/custom_gui`; leave the element untouched.
    MissingDefinition,
    /// `potential` (`+0x30`) failed; hide the text box and set byte `+0x19c`.
    Hidden,
    /// `potential` passed; show the text box and assign expanded `text`
    /// (resolved using the element's own name as localisation key).
    Visible { text: GameText },
}

/// Refresh evaluation outcome for a `custom_icon`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptedIconEval {
    /// Definition absent from `common/custom_gui`; leave the element untouched.
    MissingDefinition,
    /// `potential` (`+0x30`) failed; hide the icon.
    Hidden,
    /// `potential` passed; show the icon and apply signed `frame` (`0xdc78c0`).
    Visible { frame: SpriteFrame },
}

/// Whether to evaluate the descendants of a child window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CustomWindowGate {
    Unscripted,
    Passing,
    HiddenByPotential,
    MissingDefinition,
}
impl CustomWindowGate {
    pub const fn is_scripted(self) -> bool {
        !matches!(self, Self::Unscripted)
    }
    pub const fn subtree_evaluated(self) -> bool {
        matches!(self, Self::Unscripted | Self::Passing)
    }
}

/// The root has depth zero. Each child consumes one level.
pub const MAX_SCRIPTED_GUI_DEPTH: usize = 16;
/// Includes all child windows, even those whose potential fails.
pub const MAX_SCRIPTED_GUI_CONTROLS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptedTreeError {
    Capacity(CapacityError),
    Name(ScriptedNameError),
}
impl ScriptedWindowTreeSpec {
    pub fn has_spare_capacity(&self) -> bool {
        self.buttons.capacity() > self.buttons.len()
            || self.text_boxes.capacity() > self.text_boxes.len()
            || self.icons.capacity() > self.icons.len()
            || self.children.capacity() > self.children.len()
            || self.children.iter().any(|child| child.subtree.has_spare_capacity())
    }

    /// Count controls and child windows before allocating results or calling the game.
    pub fn validate_bounds(&self) -> Result<usize, ScriptedTreeError> {
        self.checked_bounds()
    }

    pub fn checked_bounds(&self) -> Result<usize, ScriptedTreeError> {
        let mut remaining = MAX_SCRIPTED_GUI_CONTROLS;
        self.validate_level(0, &mut remaining)?;
        Ok(MAX_SCRIPTED_GUI_CONTROLS - remaining)
    }

    fn validate_level(&self, depth: usize, remaining: &mut usize) -> Result<(), ScriptedTreeError> {
        self.charge_level(depth, remaining).map_err(ScriptedTreeError::Capacity)?;
        for name in self.buttons.iter().chain(&self.text_boxes).chain(&self.icons) {
            name.check_payload().map_err(ScriptedTreeError::Name)?;
        }
        for child in &self.children {
            child.name.check_payload().map_err(ScriptedTreeError::Name)?;
            child.subtree.validate_level(depth + 1, remaining)?;
        }
        Ok(())
    }

    pub fn charge_level(&self, depth: usize, remaining: &mut usize) -> Result<(), CapacityError> {
        if depth > MAX_SCRIPTED_GUI_DEPTH {
            return Err(CapacityError { limit: MAX_SCRIPTED_GUI_DEPTH, requested: depth });
        }
        for count in [self.buttons.len(), self.text_boxes.len(), self.icons.len(), self.children.len()] {
            let Some(left) = remaining.checked_sub(count) else {
                return Err(CapacityError { limit: MAX_SCRIPTED_GUI_CONTROLS, requested: MAX_SCRIPTED_GUI_CONTROLS - *remaining + count });
            };
            *remaining = left;
        }
        Ok(())
    }
}

/// Pure-data specification of scripted controls and child windows extracted
/// from an effective `.gui` window definition tree (`window + 0xe0`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptedWindowTreeSpec {
    /// `custom_button` and `custom_shield` names at this window level (`+0x2a0`).
    pub buttons: Vec<ScriptedControlName>,
    /// `custom_text_box` names at this window level (`+0x2b8`).
    pub text_boxes: Vec<ScriptedControlName>,
    /// `custom_icon` names at this window level (`+0x2d0`).
    pub icons: Vec<ScriptedControlName>,
    /// Child sub-windows in GUI traversal order.
    pub children: Vec<ScriptedChildWindowSpec>,
}

/// Specification of a child sub-window inside [`ScriptedWindowTreeSpec`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptedChildWindowSpec {
    /// Element name of the child window (`custom_window` name when `is_scripted` is `true`).
    pub name: ScriptedControlName,
    /// Whether this child window is gated by a `custom_window` definition (`0xdc65b0`).
    /// Unscripted container sub-windows always recurse into `subtree`; scripted
    /// `custom_window` children recurse **only** when their definition exists and
    /// `potential` holds (`0x149c430`–`0x149c495`), skipping hidden descendants.
    pub is_scripted: bool,
    /// Scripted controls and nested sub-windows owned by this child window.
    pub subtree: ScriptedWindowTreeSpec,
}

/// Evaluated state of a named `custom_button` or `custom_shield`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedButtonEval {
    pub name: ScriptedControlName,
    pub eval: ScriptedButtonEval,
}

/// Evaluated state of a named `custom_text_box`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedTextBoxEval {
    pub name: ScriptedControlName,
    pub eval: ScriptedTextBoxEval,
}

/// Evaluated state of a named `custom_icon`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedIconEval {
    pub name: ScriptedControlName,
    pub eval: ScriptedIconEval,
}

/// Evaluated state of a [`ScriptedChildWindowSpec`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptedChildWindowEval {
    pub name: ScriptedControlName,
    pub gate: CustomWindowGate,
    /// Present exactly when the gate allows evaluation.
    pub subtree: Option<ScriptedWindowTreeEval>,
}

/// Evaluated state of a [`ScriptedWindowTreeSpec`] at one window level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptedWindowTreeEval {
    pub buttons: Vec<NamedButtonEval>,
    pub text_boxes: Vec<NamedTextBoxEval>,
    pub icons: Vec<NamedIconEval>,
    pub children: Vec<ScriptedChildWindowEval>,
}

impl ScriptedWindowTreeEval {
    pub fn variable_bytes(&self) -> usize {
        let buttons = self.buttons.iter().map(|v| v.name.byte_len());
        let icons = self.icons.iter().map(|v| v.name.byte_len());
        let texts = self.text_boxes.iter().map(|v| {
            v.name.byte_len()
                + match &v.eval {
                    ScriptedTextBoxEval::Visible { text } => text.byte_len(),
                    _ => 0,
                }
        });
        let children = self.children.iter().map(|v| v.name.byte_len() + v.subtree.as_ref().map_or(0, Self::variable_bytes));
        buttons.chain(icons).chain(texts).chain(children).sum()
    }

    /// Match each result to its definition in order, including skipped children.
    pub fn validate_against(&self, spec: &ScriptedWindowTreeSpec) -> Result<(), &'static str> {
        if self.buttons.iter().map(|v| &v.name).ne(&spec.buttons)
            || self.text_boxes.iter().map(|v| &v.name).ne(&spec.text_boxes)
            || self.icons.iter().map(|v| &v.name).ne(&spec.icons)
            || self.children.len() != spec.children.len()
        {
            return Err("scripted controls differ from their definitions");
        }
        for (child, expected) in self.children.iter().zip(&spec.children) {
            if child.name != expected.name || child.gate.is_scripted() != expected.is_scripted {
                return Err("unexpected scripted child window");
            }
            match (child.gate.subtree_evaluated(), &child.subtree) {
                (true, Some(sub)) => sub.validate_against(&expected.subtree)?,
                (false, None) => {}
                _ => return Err("child window contents disagree with its gate"),
            }
        }
        Ok(())
    }
}

/// Native 4-byte tooltip aggregate flags at `+0x40` (`[1, 0, 0, 1]` by default).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HoverFlags([u8; 4]);

impl HoverFlags {
    pub const fn from_bytes(bytes: [u8; 4]) -> Self {
        Self(bytes)
    }
    pub const fn to_bytes(self) -> [u8; 4] {
        self.0
    }
    /// Default presentation flags initialized by `0x14154ba` (`0x0100_0001` LE)
    /// and left unchanged by `0x149af80` and `0x149b6d0`.
    pub const DEFAULT: Self = Self([1, 0, 0, 1]);

    /// Wraps raw 4-byte native tooltip presentation flags read at the game boundary.
    pub const fn from_raw(bytes: [u8; 4]) -> Self {
        Self(bytes)
    }

    /// Converts these presentation flags into the raw 4-byte representation for native memory.
    pub const fn to_raw(self) -> [u8; 4] {
        self.0
    }
}

impl Default for HoverFlags {
    fn default() -> Self {
        Self::DEFAULT
    }
}
