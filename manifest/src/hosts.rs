//! The vanilla windows spliced elements may go in (ADR inject-ui-at-runtime),
//! one row each. A mod's fragment names its window by `into`: `core::splice`
//! finds the file to splice from the row, and `core::ui` binds the elements
//! through the row's [`Host`].
//!
//! Supporting another window takes, besides its row:
//!
//! - in `core::ui`, the hooks that find the window's root as the game
//!   builds it and drop it as the game rebuilds or destroys it (for the army
//!   panel: its update, rebuild and destructor), with the vtables that
//!   confirm each object is of the expected class before anything is read
//!   from it;
//! - a button area, if fragments may ask for `area = "buttons"`: room
//!   beside the window, where the framework's frame holds the buttons on
//!   the window's own grid, together with an anchor-based adaptation arm in
//!   [`adapt_button_area`] so UI scaling or overhaul mods (2K/4K, widened
//!   panels, renamed `.gui` files) keep the area clear of the host's
//!   background and aligned with its controls, with unit tests covering
//!   vanilla, scaled, widened, and missing-anchor definitions;
//! - the evidence for both in docs/research (how the game creates the
//!   window, where it keeps the root, when it tears it down), as
//!   ui-injection.md and notice-window.md have it for the army panel.

use crate::pdx;

/// A window the UI layer binds spliced elements in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Host {
    /// `single_unitpanel`, rebuilt by the game as armies are shown.
    ArmyPanel,
}

pub struct Window {
    pub host: Host,
    /// The window's name in its `.gui` file.
    pub name: &'static str,
    /// The file, as PhysFS names it.
    pub file: &'static str,
    pub buttons: Option<ButtonArea>,
}

/// Where `area = "buttons"` fragments go: slots in columns from (`x`, `y`),
/// `per_column` to a column, each `button` square, on a frame of the
/// framework's window background `padding` around them, which grows to the
/// right a column at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonArea {
    pub x: i32,
    pub y: i32,
    pub column_step: i32,
    pub row_step: i32,
    pub per_column: i32,
    pub button: i32,
    pub padding: i32,
}

impl ButtonArea {
    /// Position of the `index`-th slot.
    pub fn slot(&self, index: i32) -> (i32, i32) {
        (self.x + self.column_step * (index / self.per_column), self.y + self.row_step * (index % self.per_column))
    }

    /// The frame around `slots` slots, as tall as a full column: its top
    /// left corner and its size.
    pub fn frame(&self, slots: i32) -> ((i32, i32), (i32, i32)) {
        let columns = (slots + self.per_column - 1) / self.per_column;
        let size = |count: i32, step: i32| (count - 1) * step + self.button + 2 * self.padding;
        ((self.x - self.padding, self.y - self.padding), (size(columns, self.column_step), size(self.per_column, self.row_step)))
    }
}

pub const WINDOWS: &[Window] = &[Window {
    host: Host::ArmyPanel,
    name: "single_unitpanel",
    file: "interface/unitpanel_main.gui",
    // Beside the panel, a little right of its gold edge (x = 494), and as
    // high as its button columns: from the top of their first row (y = 69)
    // to the foot of their last (413 + 48).
    buttons: Some(ButtonArea { x: 515, y: 80, column_step: 46, row_step: 46, per_column: 8, button: 48, padding: 11 }),
}];

/// A host button area adapted to the actual `.gui` window loaded by the game,
/// together with the horizontal and vertical scale factors relative to vanilla.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdaptedButtonArea {
    pub area: ButtonArea,
    pub scale: (f32, f32),
}

pub fn window(name: &str) -> Option<&'static Window> {
    WINDOWS.iter().find(|w| w.name == name)
}

/// Adapts `fallback` to the actual `window` definition in `file` (for example
/// a 2K/4K UI scaling mod or widened army panel), returning vanilla geometry
/// unchanged when the file matches vanilla or lacks recognizable anchors.
pub fn adapt_button_area(host: Host, file: &str, tokens: &[pdx::Token], window: pdx::Block, fallback: ButtonArea) -> AdaptedButtonArea {
    match host {
        Host::ArmyPanel => adapt_army_panel(file, tokens, window, fallback),
    }
}

/// Known action buttons in `single_unitpanel`'s right-hand button columns.
const ARMY_PANEL_BUTTONS: &[&str] = &[
    "allow_attach",
    "goto_siege_button",
    "home_at_war",
    "detach_unit_button",
    "attach_unit_button",
    "reorganize_units_button",
    "consolidate_button",
    "enable_autotransport_button",
    "detach_marines_button",
    "detach_obsolete_ships",
    "upgrade_fleet_button",
    "toggle_foreign_armies_button",
    "enable_force_march_button",
    "attacknatives_button",
    "mothball_button",
    "raidslaves_button",
    "scorch_button",
    "burncolony_button",
    "enable_patrol_button",
    "evade_button",
    "enable_rebel_button",
    "enable_land_explore_button",
    "seizecolony_button",
    "select_mission_button",
    "mission_settings_button",
    "refill_garrison_button",
    "supply_depot_button",
    "army_drill_button",
    "enable_carpet_siege",
];

fn adapt_army_panel(file: &str, tokens: &[pdx::Token], window: pdx::Block, fallback: ButtonArea) -> AdaptedButtonArea {
    const VANILLA_COL_PITCH: f32 = 43.0;
    const VANILLA_ROW_SPAN: f32 = 344.0;
    const VANILLA_ROW_STEP: f32 = 44.0;
    const VANILLA_RIGHT_COL_TO_FRAME: f32 = 83.0;
    const VANILLA_ATTACH_TO_FRAME: f32 = 14.0;

    let pos_of = |kind: &str, name: &str| -> Option<(i32, i32)> {
        let block = pdx::find_named_child(file, tokens, window, Some(kind), name)?;
        let (x, y) = pdx::block_position(file, tokens, block)?;
        ((1..=3500).contains(&x) && (0..=3500).contains(&y)).then_some((x, y))
    };

    let allow_attach = pos_of("guiButtonType", "allow_attach");
    let goto_siege = pos_of("guiButtonType", "goto_siege_button");
    let detach_unit = pos_of("guiButtonType", "detach_unit_button");
    let reorganize = pos_of("guiButtonType", "reorganize_units_button");
    let army_drill = pos_of("guiButtonType", "army_drill_button");
    let carpet_siege = pos_of("guiButtonType", "enable_carpet_siege");
    let attach_window = pos_of("windowType", "attach_unit_window");

    let top_y = [allow_attach, goto_siege].into_iter().flatten().map(|(_, y)| y).min();
    let row2_y = [detach_unit, reorganize].into_iter().flatten().map(|(_, y)| y).min();
    let bottom_y = [army_drill, carpet_siege].into_iter().flatten().map(|(_, y)| y).max();

    let raw_scale_x = allow_attach
        .zip(goto_siege)
        .or_else(|| detach_unit.zip(reorganize))
        .and_then(|((lx, _), (rx, _))| (rx > lx).then_some(((rx - lx) as f32 / VANILLA_COL_PITCH).clamp(0.5, 4.0)));
    let raw_scale_y = top_y.and_then(|ty| {
        bottom_y
            .and_then(|by| (by > ty).then_some(((by - ty) as f32 / VANILLA_ROW_SPAN).clamp(0.5, 4.0)))
            .or_else(|| row2_y.and_then(|r2| (r2 > ty).then_some(((r2 - ty) as f32 / VANILLA_ROW_STEP).clamp(0.5, 4.0))))
    });
    let (scale_x, scale_y) = match (raw_scale_x, raw_scale_y) {
        (Some(x), Some(y)) => (x, y),
        (Some(x), None) => (x, x),
        (None, Some(y)) => (y, y),
        (None, None) => (1.0, 1.0),
    };

    let max_button_x = ARMY_PANEL_BUTTONS.iter().filter_map(|&name| pos_of("guiButtonType", name)).map(|(x, _)| x).max();
    let from_buttons = max_button_x.map(|rx| rx + (VANILLA_RIGHT_COL_TO_FRAME * scale_x).round() as i32);
    let from_attach = attach_window.map(|(ax, _)| ax + (VANILLA_ATTACH_TO_FRAME * scale_x).round() as i32);
    let Some(frame_x) = [from_buttons, from_attach].into_iter().flatten().max() else {
        return AdaptedButtonArea { area: fallback, scale: (1.0, 1.0) };
    };
    let frame_y = top_y.unwrap_or(fallback.y - fallback.padding);
    let padding = (fallback.padding as f32 * scale_x).round().max(4.0) as i32;
    let column_step = (fallback.column_step as f32 * scale_x).round().max(16.0) as i32;
    let row_step = (fallback.row_step as f32 * scale_y).round().max(16.0) as i32;
    let button = (fallback.button as f32 * 0.5 * (scale_x + scale_y)).round().max(16.0) as i32;

    AdaptedButtonArea {
        area: ButtonArea { x: frame_x + padding, y: frame_y + padding, column_step, row_step, per_column: fallback.per_column, button, padding },
        scale: (scale_x, scale_y),
    }
}

#[cfg(test)]
mod tests {
    use super::window;

    #[test]
    fn army_panel_slots_fill_a_column_and_then_the_next() {
        let area = window("single_unitpanel").unwrap().buttons.unwrap();
        assert_eq!(area.slot(0), (515, 80));
        assert_eq!(area.slot(7), (515, 80 + 7 * 46));
        assert_eq!(area.slot(8), (561, 80));
    }

    #[test]
    fn the_frame_grows_to_the_right_a_column_at_a_time() {
        let area = window("single_unitpanel").unwrap().buttons.unwrap();
        assert_eq!(area.frame(1), ((504, 69), (70, 461 - 69)));
        assert_eq!(area.frame(8), ((504, 69), (70, 461 - 69)));
        assert_eq!(area.frame(9), ((504, 69), (46 + 70, 461 - 69)));
    }

    #[test]
    fn army_panel_button_area_adapts_to_vanilla_2k_4k_and_wider_panels() {
        let fallback = window("single_unitpanel").unwrap().buttons.unwrap();
        let adapt = |body: &str| {
            let file = format!("guiTypes = {{ windowType = {{ name = \"single_unitpanel\" {body} }} }}");
            let tokens = super::pdx::tokenize(&file);
            let block = super::pdx::find_window(&file, &tokens, "single_unitpanel").unwrap();
            super::adapt_button_area(super::Host::ArmyPanel, &file, &tokens, block, fallback)
        };

        let vanilla = adapt(
            r#"
            guiButtonType = { name = "allow_attach" position = { x = 378 y = 69 } }
            guiButtonType = { name = "goto_siege_button" position = { x = 421 y = 69 } }
            guiButtonType = { name = "army_drill_button" position = { x = 378 y = 413 } }
            windowType = { name = "attach_unit_window" position = { x = 490 y = 50 } }
            "#,
        );
        assert_eq!(vanilla.area, fallback);

        let ui_2k = adapt(
            r#"
            guiButtonType = { name = "allow_attach" position = { x = 453 y = 83 } }
            guiButtonType = { name = "goto_siege_button" position = { x = 505 y = 83 } }
            guiButtonType = { name = "army_drill_button" position = { x = 453 y = 495 } }
            windowType = { name = "attach_unit_window" position = { x = 588 y = 60 } }
            "#,
        );
        assert_eq!(ui_2k.area.frame(1), ((605, 83), (84, 469)));
        assert_eq!(ui_2k.area.slot(0), (618, 96));

        let ui_4k = adapt(
            r#"
            guiButtonType = { name = "allow_attach" position = { x = 680 y = 124 } }
            guiButtonType = { name = "goto_siege_button" position = { x = 758 y = 124 } }
            guiButtonType = { name = "army_drill_button" position = { x = 680 y = 743 } }
            windowType = { name = "attach_unit_window" position = { x = 882 y = 90 } }
            "#,
        );
        assert_eq!(ui_4k.area.frame(1), ((909, 124), (127, 708)));
        assert_eq!(ui_4k.area.slot(0), (929, 144));

        // Wider panel without button scaling shifts right cleanly at 1.0x scale.
        let wider = adapt(
            r#"
            guiButtonType = { name = "allow_attach" position = { x = 478 y = 69 } }
            guiButtonType = { name = "goto_siege_button" position = { x = 521 y = 69 } }
            guiButtonType = { name = "army_drill_button" position = { x = 478 y = 413 } }
            windowType = { name = "attach_unit_window" position = { x = 590 y = 50 } }
            "#,
        );
        assert_eq!(wider.area.frame(1), ((604, 69), (70, 392)));
        assert_eq!(wider.area.slot(0), (615, 80));

        // Missing or offscreen anchors fall back cleanly to vanilla geometry.
        let empty = adapt(r#"guiButtonType = { name = "allow_attach" position = { x = -9999 y = 69 } }"#);
        assert_eq!(empty.area, fallback);
    }
}
