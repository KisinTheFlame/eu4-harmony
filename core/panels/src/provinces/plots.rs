//! The general buildings window owns the attached windows. Keep their identities
//! only while its native subwindow table still agrees with the projection.
use super::*;
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_domain::provinces::{Plot, PlotKind};
use eu4_harmony_core_native::objects::{
    gui::{classes, positions, window_gui},
    GuiManager,
};

struct Layout {
    start: GuiPos,
    step: GuiPos,
    columns: usize,
}

#[derive(Debug, PartialEq, Eq)]
struct Placement {
    name: Vec<u8>,
    position: GuiPos,
    open: bool,
}

impl Layout {
    fn read(w: &WidgetPass, manager: GuiManager) -> Result<Self> {
        let db = manager.definitions_addr();
        let position = |key: &[u8], fallback: GuiPos| -> Result<GuiPos> {
            let definition = game_string::with_string(w.m, key, |s| w.call(db, positions::FIND, &[db, s]))?;
            if definition == 0 {
                return Ok(fallback);
            }
            let value = w.m.u64(definition + positions::VALUE)?;
            Ok(GuiPos::new(value as i32, (value >> 32) as i32))
        };
        let columns = position(b"building_max_per_row", GuiPos::new(4, 0))?.xy()[0];
        Ok(Self {
            start: position(b"building_start", GuiPos::new(41, 47))?,
            step: position(b"building_offset", GuiPos::new(64, 64))?,
            columns: if columns > 0 { columns as usize } else { 4 },
        })
    }

    fn place(&self, index: usize, kind: &PlotKind, key: &[u8]) -> Placement {
        let column = index % self.columns;
        let row = index / self.columns;
        let name = match kind {
            PlotKind::Empty => format!("empty{column}_{index}").into_bytes(),
            PlotKind::Locked { .. } => format!("locked{column}").into_bytes(),
            _ => key.to_vec(),
        };
        let [x, y] = self.start.xy();
        let [dx, dy] = self.step.xy();
        Placement {
            name,
            position: GuiPos::new(x.saturating_add(dx.saturating_mul(column as i32)), y.saturating_add(dy.saturating_mul(row as i32))),
            open: matches!(kind, PlotKind::Empty | PlotKind::Locked { .. }),
        }
    }
}

#[derive(Default)]
pub(super) struct PlotWindows {
    general: usize,
    windows: Vec<usize>,
    layout: Vec<Placement>,
}

fn clear(w: &WidgetPass, general: usize) -> Result<()> {
    for method in [GuiWindow::KILL_SUBWINDOWS, GuiWindow::DETACH_SUBWINDOWS, GuiWindow::CLEAR_ATTACHMENTS] {
        w.set(general, method, &[general])?;
    }
    Ok(())
}

impl PlotWindows {
    pub(super) fn retire(&mut self, w: &WidgetPass, root: usize) -> Result<()> {
        if self.general != 0 {
            let buildings = w.subwindow(root, b"buildings_window")?;
            if buildings != 0
                && w.m.ptr(buildings)? == w.m.at(classes::WINDOW)
                && w.subwindow(buildings, b"general_buildings_window")? == self.general
                && self.attached(w)?
            {
                clear(w, self.general)?;
            }
            *self = Self::default();
        }
        Ok(())
    }

    fn attached(&self, w: &WidgetPass) -> Result<bool> {
        w.check()?;
        let Some(general) = GuiWindow::from_addr(self.general) else { return Ok(false) };
        if !general.is_class(w.m, classes::WINDOW)? || general.dead(w.m)? {
            return Ok(false);
        }
        let children = general.subwindows().read(w.m, 4096)?;
        if children.len() != self.windows.len() {
            return Ok(false);
        }
        for (entry, &expected) in children.into_iter().zip(&self.windows) {
            let Some(window) = entry.window(w.m)? else { return Ok(false) };
            if window.addr() != expected || window.dead(w.m)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn update(&mut self, w: &WidgetPass, manager: GuiManager, general: usize, plots: &[Plot]) -> Result<&[usize]> {
        if plots.len() > 4096 {
            return Err("too many building plots".into());
        }
        let layout = Layout::read(w, manager)?;
        let placements = plots.iter().enumerate().map(|(i, plot)| layout.place(i, &plot.kind, plot.key.as_bytes())).collect::<Vec<_>>();
        if self.general == general
            && self.layout == placements
            && self.windows.len() == plots.len()
            && self.attached(w)?
            && self.windows.iter().zip(&placements).all(|(&at, p)| w.m.u8(at + GuiWindow::OPEN) == Ok(u8::from(p.open)))
        {
            return Ok(&self.windows);
        }
        clear(w, general)?;
        self.general = general;
        self.windows.clear();
        self.layout = placements;
        for placement in &self.layout {
            let manager = manager.addr();
            let sub = game_string::with_string(w.m, &placement.name, |key| {
                game_string::with_string(w.m, b"building_progress_entry", |name| {
                    w.check()?;
                    let sub = w.m.call(w.m.vslot(manager, GuiManager::CREATE_WINDOW)?, &[manager, name])?;
                    if sub == 0 {
                        return Err("missing building plot template".into());
                    }
                    // Until attachment succeeds, no containing window will
                    // retire this allocation on our behalf.
                    let attach = w.check().and_then(|()| {
                        if w.m.ptr(sub)? != w.m.at(classes::WINDOW) {
                            return Err("unexpected building plot template".into());
                        }
                        w.m.call(w.m.vslot(general, GuiWindow::ADD_SUBWINDOW)?, &[general, key, sub])
                    });
                    if let Err(error) = attach {
                        w.m.call(w.m.vslot(sub, GuiWindow::KILL)?, &[sub])?;
                        return Err(error);
                    }
                    self.windows.push(sub);
                    w.check()?;
                    Ok(sub)
                })
            })?;
            let [x, y] = placement.position.xy();
            let packed = x as u32 as usize | ((y as u32 as usize) << 32);
            w.set(sub, GuiWindow::SET_POSITION, &[sub, packed])?;
            let gui = sub + GuiWindow::GUI;
            game_string::with_string(w.m, b"province_view", |s| w.set(gui, window_gui::SET_TOOLTIP_GROUP, &[gui, s]))?;
            // Attachment inherits scene visibility. Only vacant plots also
            // open the window, which would otherwise show all its controls.
            if placement.open {
                w.set(gui, window_gui::SHOW, &[gui])?;
            }
        }
        Ok(&self.windows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn released_or_replaced_plots_do_not_belong_to_the_old_host() {
        use eu4_harmony_core_native::{
            objects::SubwindowEntry,
            test_image::{Image, Object},
        };
        let image = Image::new();
        let m = image.memory();
        let w = WidgetPass::new(m, &|| true);
        let child = Object::new(GuiWindow::DEAD + 1);
        let mut entry = [0; SubwindowEntry::SIZE / size_of::<u64>()];
        entry[SubwindowEntry::WINDOW / size_of::<u64>()] = child.at() as u64;
        let parent = Object::new(GuiWindow::SUBWINDOWS_END + 8).u64(0, m.at(classes::WINDOW) as u64).vector(GuiWindow::SUBWINDOWS, &entry);
        let mut plots = PlotWindows { general: parent.at(), windows: vec![child.at()], layout: vec![] };
        assert!(plots.attached(&w).unwrap());
        child.set(GuiWindow::DEAD, &[1]);
        assert!(!plots.attached(&w).unwrap());
        child.set(GuiWindow::DEAD, &[0]);
        plots.windows[0] = parent.at();
        assert!(!plots.attached(&w).unwrap());
    }

    #[test]
    fn plot_names_count_occupied_cells_and_wrap_only_the_column() {
        let layout = Layout { start: GuiPos::new(41, 47), step: GuiPos::new(64, 64), columns: 4 };
        let built = layout.place(0, &PlotKind::Built { upgrade: None, destroy: None }, b"marketplace");
        assert_eq!(built.name, b"marketplace");
        assert!(!built.open);
        assert!(!layout.place(0, &PlotKind::Constructing { percent: 42, cancel: None }, b"marketplace").open);
        let empty = layout.place(1, &PlotKind::Empty, b"");
        assert_eq!(empty.name, b"empty1_1");
        assert_eq!(empty.position.xy(), [105, 47]);
        assert!(empty.open);
        let locked = PlotKind::Locked { required: 20, available: false };
        assert_eq!(layout.place(3, &locked, b"").name, b"locked3");
        let next = layout.place(4, &locked, b"");
        assert_eq!(next.name, b"locked0");
        assert_eq!(next.position.xy(), [41, 111]);
        assert!(next.open);
        let changed = Layout { columns: 3, ..layout };
        assert_eq!(changed.place(4, &PlotKind::Empty, b"").name, b"empty1_4");
    }
}
