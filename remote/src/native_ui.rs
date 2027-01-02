//! Read-only inspection of live native EU4 GUI windows and child controls for
//! developer builds (`dev` feature). Never compiled into player builds; never
//! mutates UI state or bypasses input.
use serde::{Deserialize, Serialize};

group! {
    /// Read-only inspection of live native EU4 windows and child controls
    /// (developer builds only).
    "native_ui": NativeUiRequest, NativeUiAnswer;

    /// Finds a live native window on the in-game idler's window list
    /// (optionally descending into a named subwindow) and reports its open
    /// state plus the visibility and focus state of named child controls.
    remote_anywhere Window "window" {
        /// Root window name (e.g. `"provinceview"`).
        window: String,
        /// Optional subwindow name inside `window` (e.g. `"top_section_window"`).
        subwindow: Option<String>,
        /// Optional comma-separated child control names to inspect.
        controls: Option<String>,
    } -> NativeWindowState, "found, open, dead, and controls (name, kind, visible, dead, disabled, focused)";

    /// Snapshots live windows, their controls and container rows in parent-first order.
    remote_anywhere Tree "tree" {
        /// Optional window name. Matches roots first, then nested windows.
        window: Option<String>,
        /// Defaults to true. Omit closed windows and rows of hidden containers.
        open_only: Option<bool>,
    } -> NativeUiTree, "display readiness and windows by hierarchical path";

    /// Reads the displayed tooltip and its source strings without evaluating providers.
    remote_anywhere Tooltip "tooltip" {} -> NativeTooltipSnapshot, "display readiness, visibility, hit element and tooltip text";
}

/// Read-only state of one named child control inside a native EU4 window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct NativeControlState {
    pub name: String,
    /// `"edit_box"`, `"text_box"`, `"button"`, `"icon"`, or `"missing"`.
    pub kind: String,
    pub visible: bool,
    pub dead: bool,
    /// Button disabled flag (`Some(bool)` for `"button"`, `None` otherwise).
    pub disabled: Option<bool>,
    /// Edit-box keyboard focus flag (`Some(bool)` for `"edit_box"`, `None` otherwise).
    pub focused: Option<bool>,
}

/// Read-only snapshot of a native EU4 window (or subwindow) and requested controls.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct NativeWindowState {
    pub found: bool,
    pub open: bool,
    pub dead: bool,
    pub controls: Vec<NativeControlState>,
}

/// Local position in GUI units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct GuiPoint {
    pub x: i32,
    pub y: i32,
}

/// Screen bounds in client pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct NativeElementSnapshot {
    pub name: String,
    /// button, checkbox, text_box, icon or edit_box.
    pub kind: String,
    pub visible: bool,
    /// Buttons and checkboxes.
    pub disabled: Option<bool>,
    /// Edit boxes only.
    pub focused: Option<bool>,
    /// Text boxes only.
    pub truncated: Option<bool>,
    /// One-based sprite frame or progress bar value (0 through 100).
    pub frame: Option<i32>,
    /// Bound index, such as a shield's country index.
    pub index: Option<i32>,
    /// Quantized element opacity in permille (`0..=1000`), when backed by a scene node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha_permille: Option<u16>,
    /// Losslessly encoded game text or button caption.
    pub text: Option<String>,
    pub position: GuiPoint,
    /// Visible bounds after clipping, when known and on screen.
    pub screen_rect: Option<ScreenRect>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct NativeContainerSnapshot {
    pub name: String,
    /// list_box, smooth_list_box, grid_box or overlapping_box.
    pub kind: String,
    pub visible: bool,
    pub row_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct NativeWindowEntry {
    /// Hierarchical path, such as hre_window/electors_grid[0].
    pub path: String,
    /// Window definition or instance name.
    pub name: String,
    /// root, subwindow, list_row, smooth_list_row, grid_row or overlapping_row.
    pub relation: String,
    pub open: bool,
    pub slide_state: i32,
    /// Pre-order scene traversal rank (`0` = backmost, higher = drawn in front),
    /// when attached to the active GUI scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw_rank: Option<u32>,
    pub position: GuiPoint,
    pub controls: Vec<NativeElementSnapshot>,
    pub containers: Vec<NativeContainerSnapshot>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, crate::shape::Shaped)]
pub struct UnboundControlViolation {
    pub window_name: String,
    pub control_name: String,
    pub kind: String,
    pub left: bool,
    pub right: bool,
    pub callback_rva: Option<u32>,
    pub reason: UnboundControlReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, crate::shape::Shaped)]
#[serde(rename_all = "snake_case")]
pub enum UnboundControlReason {
    EmptySignalNotDecorative,
    NativeCallbackStubbed,
    UnmigratedNativeCallback,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct NativeUiTree {
    /// All open managed windows, independent of the requested tree filter.
    pub unbound_controls: Vec<UnboundControlViolation>,
    /// Closed windows that still contributed prepared nodes to the active scene draw list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub closed_window_draws: Vec<String>,
    /// Whether the displayed GUI has caught up with inputs, hover results and publications.
    pub settled: bool,
    /// Active in-game mouse cursor index (`CMouse + 0xf0`), when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_index: Option<i32>,
    /// Client viewport dimensions in pixels, when available from the active GUI scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_size: Option<GuiPoint>,
    pub windows: Vec<NativeWindowEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct NativeTooltipSnapshot {
    pub settled: bool,
    pub visible: bool,
    pub hit_element: Option<String>,
    pub displayed: String,
    pub main: String,
    pub delayed: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::{Shape, Shaped};

    #[test]
    fn flat_snapshots_have_finite_shapes_and_round_trip() {
        assert!(matches!(NativeUiTree::shape(), Shape::Object { .. }));
        assert!(matches!(NativeTooltipSnapshot::shape(), Shape::Object { .. }));
        let tree = NativeUiTree {
            unbound_controls: vec![],
            closed_window_draws: vec![],
            settled: true,
            cursor_index: Some(0),
            client_size: Some(GuiPoint { x: 1920, y: 1080 }),
            windows: vec![NativeWindowEntry {
                path: "panel/list[0]".into(),
                name: "item".into(),
                relation: "list_row".into(),
                open: true,
                slide_state: 0,
                draw_rank: Some(3),
                position: GuiPoint { x: 4, y: -3 },
                controls: vec![],
                containers: vec![],
            }],
        };
        let tooltip = NativeTooltipSnapshot {
            settled: false,
            visible: true,
            hit_element: Some("item".into()),
            displayed: "§YTitle§!".into(),
            main: "§YTitle§!".into(),
            delayed: "More".into(),
        };
        assert_eq!(serde_json::from_value::<NativeUiTree>(serde_json::to_value(&tree).unwrap()).unwrap(), tree);
        assert_eq!(serde_json::from_value::<NativeTooltipSnapshot>(serde_json::to_value(&tooltip).unwrap()).unwrap(), tooltip);
    }
}
