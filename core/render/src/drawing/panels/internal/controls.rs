use super::*;
use crate::input::GuiPos;
use eu4_harmony_core_native::objects::gui::{overlapping, positions, GuiElement};
use eu4_harmony_core_native::{
    game_string,
    objects::gui::{functions::FIND_SPRITE, GuiTextBox, VTABLE_COLOR},
};
use eu4_harmony_core_world::domain::internal::{expansion::Core, Decisions, Gauge, GaugeKind, Military, Religion, Stability};
use eu4_harmony_core_world::domain::CheckedCall;
use std::cmp::Ordering;

const BANNER_TINT: usize = 0xf0;
const SITE_KIND: usize = 0x232a1c0;
const SITE_RGBA: usize = 0x232a1c8;
const SITE_WHITE: usize = 0x232a1d8;
const LOST_RED: usize = 0x233e920;
const LOST_GREEN: usize = 0x233e91c;
const LOST_BLUE: usize = 0x233e918;
const WHITE_THRESHOLD: usize = 0x1dc15f8;
const POLICY_COLUMNS: usize = 5;
const FAITH_ICON_ANCHOR: usize = 0x18c;
const FAITH_ICON_SHIFT: i32 = 62;

fn faith_icon_position(anchor: GuiPos, secondary: bool, school: bool, sub_modifiers: bool) -> GuiPos {
    let [x, y] = anchor.xy();
    if secondary || school || sub_modifiers {
        anchor
    } else {
        GuiPos::new(x.wrapping_add(FAITH_ICON_SHIFT), y)
    }
}

#[repr(C)]
struct BannerColor {
    vtable: usize,
    kind: u32,
    reserved: u32,
    rgba: [u32; 4],
    flag: u8,
}

pub(super) fn site_color(w: &WidgetPass, icon: usize, held: bool) -> Result<()> {
    let m = w.m;
    let mut rgba = [0; 4];
    let flag = if held {
        for (index, channel) in rgba.iter_mut().enumerate() {
            *channel = m.u32(m.at(SITE_RGBA) + index * size_of::<u32>())?;
        }
        m.u8(m.at(SITE_WHITE))?
    } else {
        for (channel, source) in rgba.iter_mut().zip([LOST_RED, LOST_GREEN, LOST_BLUE]) {
            *channel = m.u32(m.at(source))?;
        }
        rgba[3] = 1f32.to_bits();
        let threshold = f32::from_bits(m.u32(m.at(WHITE_THRESHOLD))?);
        u8::from(rgba.iter().all(|&v| f32::from_bits(v) > threshold))
    };
    let color = BannerColor { vtable: m.at(VTABLE_COLOR), kind: m.u32(m.at(SITE_KIND))?, reserved: 0, rgba, flag };
    w.set(icon, BANNER_TINT, &[icon, &raw const color as usize])
}

impl RowKey for &eu4_harmony_core_world::domain::internal::UnitRow {
    fn key(&self) -> u64 {
        self.id
    }
}

impl RowKey for eu4_harmony_core_world::domain::internal::SubModifier {
    fn key(&self) -> u64 {
        // A row without artwork must retain the template's own image.
        self.slot * 2 + u64::from(self.sprite.is_empty() && self.texture.is_empty())
    }
}

const PLACE_GAUGE: eu4_harmony_core_native::points::GameFunction<7> = eu4_harmony_core_native::points::GameFunction::at(0x1488bc0);
const PIETY_OFFSET: i32 = 26;
const AUTHORITY_OFFSET: i32 = 6;
const SHIFTED: usize = 0xaf8;
const SET_TEXT_POSITION: usize = 0x168;
const MOVE_SCROLLBAR: eu4_harmony_core_native::points::GameFunction<2> = eu4_harmony_core_native::points::GameFunction::at(0x15545c0);
use eu4_harmony_core_native::objects::gui::GuiTextRenderer;

/// Moving a text renderer also moves the scrollbar to its new right edge.
pub(in crate::drawing::panels) fn move_label(w: &WidgetPass, label: panels::widgets::Label, target: crate::input::GuiPos) -> Result<()> {
    let m = w.m;
    let renderer = m.ptr(label.0 + GuiTextBox::RENDERER)?;
    if renderer != 0 {
        let xy = target.xy();
        w.set(renderer, SET_TEXT_POSITION, &[renderer, xy.as_ptr() as usize])?;
        let bar = m.ptr(label.0 + GuiTextBox::SCROLLBAR)?;
        if bar != 0 {
            let pos = renderer + GuiTextRenderer::POS;
            let right = m.i32(pos)?.saturating_add(m.i32(renderer + GuiTextRenderer::WIDTH)?);
            let packed = right as u32 as usize | ((m.i32(pos + 4)? as u32 as usize) << 32);
            MOVE_SCROLLBAR.call(m, [bar, packed])?;
            w.check()?;
        }
    }
    Ok(())
}

const UNIT_PICKER: usize = 0x660;
const DOCTRINES: usize = 0x668;
const STABILITY_MARKER: usize = 0x520;
const STABILITY_LABEL: usize = 0x528;
static MOVE_MARKER: CheckedCall<2> = CheckedCall::direct(0xf88b93, "e8 78 d1 5f 00", "Move the stability threshold icon");
pub(super) fn points() -> Vec<Point> {
    vec![
        MOVE_MARKER.point(),
        Point::keep(
            0xf85acd,
            "49 89 85 28 05 00 00 8b 45 6f 41 89 85 20 05 00 00 8b 45 73 41 89 85 24 05 00 00",
            "Original stability label and marker positions",
        )
        .uses(&[STABILITY_LABEL, STABILITY_MARKER, STABILITY_MARKER + 4]),
        Point::keep(0xfe7ff3, "48 8b 86 8c 01 00 00 48 89 84 24 80 00 00 00 83 c0 3e", "Center the current religion icon from its original position")
            .uses(&[FAITH_ICON_ANCHOR, FAITH_ICON_SHIFT as usize]),
        Point::keep(0xfe8037, "48 ff a0 88 02 00 00", "Place the current religion icon").uses(&[GuiElement::PLACE]),
        Point::keep(PLACE_GAUGE, "48 89 5c 24 08 55 56 57 41 56 41 57 48 8b ec", "Place a faith marker and its label between live icon anchors"),
        Point::keep(0xfea414, "c7 45 a0 00 00 00 00 c7 45 a4 06 00 00 00", "Patriarch authority marker offset").uses(&[AUTHORITY_OFFSET as usize]),
        Point::keep(0xfea690, "c7 85 9c 04 00 00 1a 00 00 00", "Piety marker offset").uses(&[PIETY_OFFSET as usize]),
        Point::keep(0xfbc2ff, "45 38 a6 f8 0a 00 00", "Professionalism layout already applied").uses(&[SHIFTED]),
        Point::keep(0xfbc31e, "ff 90 58 01 00 00", "Professionalism window size").uses(&[GuiWindow::GET_SIZE]),
        Point::keep(0xfbc420, "48 8b 88 18 01 00 00 8b 91 20 02 00 00 44 8b 81 24 02 00 00", "Military title position")
            .uses(&[GuiTextBox::RENDERER, GuiTextRenderer::POS]),
        Point::keep(0xfbc441, "48 8b 82 68 01 00 00", "Move military title").uses(&[SET_TEXT_POSITION]),
        Point::keep(0xfbc44e, "48 8b 8b a0 01 00 00", "Military title scrollbar").uses(&[GuiTextBox::SCROLLBAR]),
        Point::keep(0xfbc46e, "8b 80 38 02 00 00", "Right edge of military title").uses(&[GuiTextRenderer::WIDTH]),
        Point::keep(MOVE_SCROLLBAR, "48 83 ec 28 66 0f 6e c2 0f 5b c0 48 c1 ea 20", "Set scrollbar position"),
        Point::keep(0xfbc484, "e8 37 81 59 00", "Move the military title scrollbar"),
        Point::keep(0xfb2f2b, "48 8b b9 90 02 00 00", "Set the land unit button caption"),
        Point::keep(0x1062cfa, "4c 8b 89 f0 00 00 00", "Apply the decision banner color").uses(&[BANNER_TINT]),
        Point::keep(0x1062ba8, "ff 90 c8 00 00 00 48 85 c0 74 2a 48 8d 88 c8 00 00 00 48 8b 41 08", "Find the decision info icon and its click signal")
            .uses(&[GuiWindow::FIND_ICON, eu4_harmony_core_native::objects::GuiButton::SIGNAL, eu4_harmony_core_native::objects::GuiSignal::LISTENERS]),
        Point::keep(0x1062bda, "ff 50 08", "Subscribe to clicks on the decision info icon").uses(&[eu4_harmony_core_native::objects::GuiSignal::SUBSCRIBE]),
        Point::keep(0x1062de8, "48 8d 15 b1 5e be 00", "Decision banner color class").uses(&[VTABLE_COLOR]),
        Point::keep(0xfea250, "0f 45 05 69 ff 33 01", "Holy site color type").uses(&[SITE_KIND]),
        Point::keep(0xfea26c, "48 8d 0d 55 ff 33 01", "Held holy site channels").uses(&[SITE_RGBA]),
        Point::keep(0xfea285, "0f b6 05 4c ff 33 01", "Held holy site white flag").uses(&[SITE_WHITE]),
        Point::keep(0xfebeea, "f3 0f 10 1d 26 2a 35 01 f3 0f 10 15 22 2a 35 01 f3 0f 10 0d 1e 2a 35 01", "Lost holy site color")
            .uses(&[LOST_RED, LOST_GREEN, LOST_BLUE]),
        Point::keep(0x1512d80, "f3 0f 10 05 70 e8 8a 00", "White color threshold").uses(&[WHITE_THRESHOLD]),
        // The compiler divides by the column count using the high half
        // of a signed multiply and one additional right shift.
        Point::keep(0xfcd607, "b8 67 66 66 66 f7 e9 d1 fa 44 8b ea 41 c1 ed 1f 41 ff c5", "Five policy modifiers per row")
            .uses(const { &[(1usize << 33).div_ceil(POLICY_COLUMNS)] }),
        Point::keep(0xfb2f4d, "ff 92 98 02 00 00", "Preserve the land unit button font"),
        Point::keep(0xfba625, "48 8b 89 60 06 00 00", "Military unit selection window").uses(&[UNIT_PICKER]),
        Point::keep(0xfaf650, "48 8b 8b 68 06 00 00 48 8b 01", "Military doctrine chooser back button").uses(&[DOCTRINES]),
    ]
}

pub(super) fn close_pickers(m: &Memory, page: usize, host: HostWindowId) {
    let valid = || {
        panels::on_gui_thread()
            && m.ptr(page) == Ok(m.at(classes::DOMESTIC_VIEW))
            && m.ptr(page + panels::ROOT) == Ok(host.addr())
            && m.u8(host.addr() + GuiWindow::DEAD) == Ok(0)
    };
    let widgets = WidgetPass::new(m, &valid);
    for offset in [UNIT_PICKER, DOCTRINES] {
        if !valid() {
            break;
        }
        let Ok(picker) = m.ptr(page + offset) else { continue };
        if picker != 0 && m.u8(picker + GuiWindow::DEAD) == Ok(0) {
            let _ = widgets.window(picker, false);
        }
    }
}
fn defender_action(defender: &eu4_harmony_core_world::domain::internal::faith::Defender) -> Option<Action> {
    if let Some(claim) = &defender.confirmation {
        Some(Action::Confirm(claim.order.clone(), claim.prompt.clone()))
    } else {
        defender.capital.map(Action::Center)
    }
}

fn stability_frame(step: i32) -> i32 {
    (step.max(0) * 100 + 1) / 3
}

fn stability_position(anchor: GuiPos, movement: GuiPos, step: i32) -> GuiPos {
    let [x, y] = anchor.xy();
    let [dx, dy] = movement.xy();
    GuiPos::new(x.saturating_add(dx.saturating_mul(step)), y.saturating_add(dy))
}

fn position_stability(w: &WidgetPass, root: usize, page: usize, step: i32) -> Result<()> {
    let m = w.m;
    let db = GuiManager::current(m)?.ok_or("missing GUI manager")?.definitions_addr();
    let definition = game_string::with_string(m, b"stability_progress_threshold_move", |s| w.call(db, positions::FIND, &[db, s]))?;
    if definition == 0 {
        return Ok(());
    }
    let position = |address| -> Result<GuiPos> {
        let xy = m.u64(address)?;
        Ok(GuiPos::new(xy as i32, (xy >> 32) as i32))
    };
    let movement = position(definition + positions::VALUE)?;
    // The page constructor saves both positions after resolving the active layout.
    if let Some(icon) = w.icon(root, c"stability_progress_threshold")? {
        let [x, y] = stability_position(position(page + STABILITY_MARKER)?, movement, step).xy();
        MOVE_MARKER.target().call(m, [icon.0, x as u32 as usize | ((y as u32 as usize) << 32)])?;
        w.check()?;
    }
    if let Some(label) = w.label(root, c"stability_value")? {
        move_label(w, label, stability_position(position(page + STABILITY_LABEL)?, movement, step))?;
    }
    Ok(())
}

fn conversion_time(progress: Option<i32>, months: i32) -> (u8, i32) {
    match progress {
        Some(p) => (0, -p),
        None if months > 0 => (1, months),
        None => (2, 99_999_999),
    }
}
// Reserve descending identities for vacant slots so new policies get new receivers.
fn policy_slots(active: impl Iterator<Item = u64>, maximum: usize) -> Vec<u64> {
    let mut ids = active.collect::<Vec<_>>();
    ids.extend((ids.len()..maximum).map(|slot| u64::MAX - slot as u64));
    ids
}

impl RowKey for &Core {
    fn key(&self) -> u64 {
        u64::from(self.id.get())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum CoreColumn {
    #[default]
    Province,
    Development,
    Culture,
    Impact,
    Cost,
    Status,
}

impl CoreColumn {
    fn compare(self, a: &Core, b: &Core) -> Ordering {
        match self {
            Self::Province => a.name.main.cmp(&b.name.main),
            Self::Development => b.development_value.cmp(&a.development_value),
            Self::Culture => a.culture.main.cmp(&b.culture.main),
            Self::Impact => b.impact_share.cmp(&a.impact_share),
            Self::Cost => a.points.cmp(&b.points),
            Self::Status => {
                // Eligible before blocked, running before idle within each group.
                let rank = |row: &Core| (row.build.command.is_none(), row.completion.is_none());
                rank(a).cmp(&rank(b)).then_with(|| match (a.completion, b.completion) {
                    (Some(left), Some(right)) => right.cmp(&left),
                    _ => a.name.main.cmp(&b.name.main),
                })
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct CoreOrder {
    column: CoreColumn,
    reversed: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct CoreSort {
    current: CoreOrder,
    ties: [Option<CoreOrder>; 5],
    reverse_owned: bool,
}

impl CoreSort {
    fn reset_ties(&mut self) {
        self.ties = [None; 5];
        self.reverse_owned = self.current.column == CoreColumn::Status && self.current.reversed;
    }

    pub(super) fn select(&mut self, column: CoreColumn) {
        let reversed = self.current.reversed ^ (self.current.column == column);
        // Native merge takes the right row on equal keys, reversing their prior
        // order. Reversed status alone negates the whole predicate, including ties.
        let flip = column != CoreColumn::Status || !reversed;
        let previous = std::iter::once(self.current).chain(self.ties.into_iter().flatten());
        let mut keep = previous.filter(|key| key.column != column);
        self.ties = std::array::from_fn(|_| keep.next().map(|key| CoreOrder { reversed: key.reversed ^ flip, ..key }));
        self.reverse_owned ^= flip;
        self.current = CoreOrder { column, reversed };
    }

    fn compare(&self, a: &Core, b: &Core) -> Ordering {
        for key in std::iter::once(self.current).chain(self.ties.into_iter().flatten()) {
            let order = key.column.compare(a, b);
            if !order.is_eq() {
                return if key.reversed { order.reverse() } else { order };
            }
        }
        let initial = b.owned_index.cmp(&a.owned_index);
        if self.reverse_owned {
            initial.reverse()
        } else {
            initial
        }
    }
}

impl RowKey for &eu4_harmony_core_world::domain::internal::leaders::Row {
    fn key(&self) -> u64 {
        self.id
    }
}

impl Pass<'_> {
    pub(super) fn caption(&self, b: Button, value: &GameText) -> Result<()> {
        let font = self.widgets.call(b.0, 0x298, &[b.0])?;
        eu4_harmony_core_native::game_string::with_string(self.widgets.m, value.as_bytes(), |caption| self.widgets.set(b.0, 0x290, &[b.0, caption, font]))
    }
    pub(super) fn sprite(&self, icon: usize, sprite: &[u8]) -> Result<()> {
        eu4_harmony_core_native::game_string::with_string(self.widgets.m, sprite, |name| self.widgets.set(icon, 0x2b0, &[icon, name]))
    }
    // An overlapping box takes the whole 0x50-byte entry, whereas a
    // standard list uses its embedded interface.
    pub(super) fn group(&mut self, window: usize, name: &CStr, ids: Vec<u64>, template: impl Fn(u64) -> &'static [u8]) -> Result<Vec<usize>> {
        let w = &self.widgets;
        let group = w.overlapping_box(window, name)?;
        if group == 0 {
            return Ok(Vec::new());
        }
        if !self.state.groups.get(&group).is_some_and(|view| view.ids == ids) {
            let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?;
            self.state.groups.remove(&group);
            w.set(group, overlapping::CLEAR, &[group])?;
            let mut roots = Vec::with_capacity(ids.len());
            for &id in &ids {
                let row = lists::create(w, manager.addr(), template(id))?;
                w.set(group, overlapping::ADD, &[group, row.entry.addr(), 1])?;
                roots.push(row.root.addr());
            }
            self.state.groups.insert(group, Group { ids, roots });
        }
        if w.m.u8(group + GuiElement::VISIBLE)? != 0 {
            w.visible(group, true)?;
        } else {
            w.set(group, overlapping::FORMAT, &[group])?;
        }
        Ok(self.state.groups[&group].roots.clone())
    }
    fn country_shield(&mut self, button: Button, tag: Tag) -> Result<bool> {
        let current = self.widgets.country_shield(self.idler, button, tag, true)?;
        let index = if tag.normal() { i32::from(tag.index()) } else { 0 };
        self.widgets.set(button.0, GuiElement::INDEX, &[button.0, index as usize])?;
        Ok(current)
    }
    pub(super) fn diplomacy_shield(&mut self, button: Button, tag: Tag) -> Result<bool> {
        let current = self.country_shield(button, tag)?;
        self.widgets.enabled(button, true)?;
        if tag.normal() {
            self.bind(button, Action::Diplomacy(tag));
        }
        Ok(current)
    }
    fn frame(&self, root: usize, name: &CStr, frame: i32) -> Result<()> {
        if let Some(icon) = self.widgets.icon(root, name)? {
            self.widgets.frame(FrameTarget::Icon(icon), frame)?
        }
        Ok(())
    }
    fn labels(&mut self, root: usize, fields: &[(&CStr, &GameText)]) -> Result<()> {
        for &(name, text) in fields {
            self.label(root, name, text)?
        }
        Ok(())
    }
    fn decision_list(&mut self, window: usize, d: &Decisions) -> Result<()> {
        let w = &self.widgets;
        let addr = w.listbox(window, b"decisions_listbox")?;
        let Some(list) = GuiListBox::from_addr(addr) else { return Ok(()) };
        let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?;
        let scene = manager.scene(w.m)?.ok_or("missing GUI scene")?.addr();
        let view = self.state.lists.entry(addr).or_insert_with(|| ManagedList::new(list));
        let keys: Vec<_> = d.decisions.iter().map(|r| r.id * 2 + u64::from(r.major)).collect();
        let roots: Vec<_> = view
            .update_with_template(
                w,
                manager,
                &keys,
                |i| if d.decisions[i].major { b"countrydecisionsview_major_decision_entry" } else { b"countrydecisionsview_decision_entry" },
                |i, root| {
                    let item = &d.decisions[i];
                    if let Some(banner) = w.icon(root, c"decisions_banner")? {
                        let color =
                            BannerColor { vtable: w.m.at(VTABLE_COLOR), kind: item.banner.kind, reserved: 0, rgba: item.banner.rgba, flag: item.banner.flag };
                        w.set(banner.0, BANNER_TINT, &[banner.0, (&raw const color) as usize])?;
                    }
                    if let Some(icon) = w.icon(root, c"decision_icon")? {
                        let exists = game_string::with_string(w.m, item.sprite.as_bytes(), |key| FIND_SPRITE.call(w.m, [scene, key]))? != 0;
                        if exists {
                            panels::development::icons::sprite(w, icon.0, item.sprite.as_bytes())?;
                        } else {
                            w.scripted(icon.0, false)?;
                        }
                    }
                    Ok(())
                },
            )?
            .iter()
            .map(|row| row.root.addr())
            .collect();
        for (row, item) in roots.into_iter().zip(&d.decisions) {
            self.label(row, c"title", &item.title)?;
            self.label_tip(row, c"title", &item.description)?;
            if let Some(icon) = self.widgets.icon(row, c"info_icon")? {
                self.tips.tip(icon.0, &item.info);
                self.widgets.set(icon.0, eu4_harmony_core_native::objects::GuiButton::SET_LEFT_CLICK, &[icon.0, usize::from(!item.targets.is_empty())])?;
                if !item.targets.is_empty() {
                    rites::listen_to_slot(&self.widgets, icon.0)?;
                    self.bind(Button(icon.0), Action::Cycle(item.targets.as_ref().into()));
                }
            }
            self.command(row, c"decision_checkbox", &item.notice)?;
            if let Some(button) = self.widgets.button(row, c"decision_checkbox")? {
                self.widgets.button_frame(button, 1 + i32::from(!item.muted))?;
            }
            self.command(row, c"select_button", &item.select)?;
        }
        Ok(())
    }

    fn policy_list(&mut self, popup: usize, name: &[u8], entries: &[Entry]) -> Result<()> {
        let w = &self.widgets;
        let addr = w.listbox(popup, name)?;
        let Some(list) = GuiListBox::from_addr(addr) else { return Ok(()) };
        let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?;
        let view = self.state.lists.entry(addr).or_insert_with(|| ManagedList::new(list));
        let keys: Vec<_> = entries.iter().map(|row| row.id).collect();
        let roots: Vec<_> = view
            .update_with_template(
                w,
                manager,
                &keys,
                |_| b"countrydecisionsview_pickpolicy",
                |i, root| {
                    if let Some(icon) = w.icon(root, c"policy_icon")? {
                        panels::development::icons::texture(w, icon.0, entries[i].values[2].as_bytes())?;
                    }
                    Ok(())
                },
            )?
            .iter()
            .map(|row| row.root.addr())
            .collect();
        for (row, item) in roots.into_iter().zip(entries) {
            self.labels(row, &[(c"title", &item.values[0]), (c"effect", &item.values[1])])?;
            if let Some(label) = self.widgets.label(row, c"title")? {
                self.tips.tip(label.0, &item.choice);
            }
            if let Some(icon) = self.widgets.icon(row, c"policy_icon")? {
                self.tips.tip(icon.0, &item.choice);
            }
            if let Some(label) = self.widgets.label(row, c"effect")? {
                let m = self.widgets.m;
                let renderer = GuiTextBox::from_addr(label.0).ok_or("missing policy effect label")?.renderer(m)?;
                if renderer.map(|r| r.truncated(m)).transpose()?.unwrap_or(false) {
                    self.tips.pair(label.0, &item.values[1], &GameText::empty());
                } else {
                    self.tips.tip(label.0, &item.choice);
                }
            }
            self.command(row, c"select", &item.choice)?;
        }
        Ok(())
    }

    fn policy_modifiers(&mut self, window: usize, modifiers: &[Entry]) -> Result<()> {
        let w = &self.widgets;
        let addr = w.listbox(window, b"modifiers_description_list")?;
        let Some(list) = GuiListBox::from_addr(addr) else { return Ok(()) };
        let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?;
        let count = if modifiers.is_empty() { 0 } else { modifiers.len() / POLICY_COLUMNS + 1 };
        // Retire the inner horizontal lists before their owning rows disappear.
        for mut inner in self.state.policy_rows.split_off(&count).into_values() {
            inner.retire(w.m)?;
        }
        let outer = self.state.lists.entry(addr).or_insert_with(|| ManagedList::new(list));
        let keys: Vec<_> = (0..count as u64).collect();
        let rows: Vec<_> = outer.update(w, manager, b"countrydecisionsview_policymodifier_row", &keys)?.iter().map(|row| row.root.addr()).collect();
        for (index, row) in rows.into_iter().enumerate() {
            let Some(inner) = GuiListBox::from_addr(self.widgets.listbox(row, b"list")?) else { continue };
            let first = index * POLICY_COLUMNS;
            let items = &modifiers[first..modifiers.len().min(first + POLICY_COLUMNS)];
            let keys: Vec<_> = items.iter().map(|item| item.id).collect();
            let w = &self.widgets;
            let view = self.state.policy_rows.entry(index).or_insert_with(|| ManagedList::new(inner));
            let roots: Vec<_> = view
                .update_with_template(
                    w,
                    manager,
                    &keys,
                    |_| b"countrydecisionsview_policymodifier",
                    |i, root| {
                        if let Some(icon) = w.icon(root, c"modifier_icon")? {
                            panels::development::icons::texture(w, icon.0, items[i].values[1].as_bytes())?;
                        }
                        Ok(())
                    },
                )?
                .iter()
                .map(|row| row.root.addr())
                .collect();
            for (root, item) in roots.into_iter().zip(items) {
                self.label(root, c"modifier_value", &item.values[0])?;
                if let Some(icon) = self.widgets.icon(root, c"modifier_icon")? {
                    self.tips.tip(icon.0, &item.choice);
                }
                if let Some(label) = self.widgets.label(root, c"modifier_value")? {
                    self.tips.tip(label.0, &item.choice);
                }
            }
        }
        Ok(())
    }

    pub(super) fn decisions(&mut self, root: usize, d: &Decisions) -> Result<()> {
        let picker_open = self.state.selection.popup == Some(Local::Policies);
        self.state.country_tabs(&self.widgets, self.idler, picker_open)?;
        if let Some(bg) = self.widgets.icon(root, c"domesticpanel_bg")? {
            self.widgets.scripted(bg.0, !picker_open)?;
        }
        let window = self.window(root, b"decisions_window", !picker_open)?;
        if window != 0 {
            self.decision_list(window, d)?;
        }
        let policies = self.window(root, b"policies_window", true)?;
        if policies != 0 {
            self.policy_modifiers(policies, &d.modifiers)?;
        }
        let popup = self.window(root, b"new_policy_window", picker_open)?;
        if popup != 0 {
            if let Some(label) = self.widgets.label(popup, c"no_policy_explanation")? {
                let any = d.policies.iter().any(|c| !c.available.is_empty());
                if !any {
                    self.widgets.text(label, d.no_policy.as_bytes())?;
                }
                self.widgets.scripted(label.0, !any)?;
            }
            self.local(popup, c"back", Local::Back)?
        }
        let groups = [c"adminstrative_policies", c"diplomacy_policies", c"military_policies"];
        let lists: [&[u8]; 3] = [b"adm_list", b"dip_list", b"mil_list"];
        for (i, c) in d.policies.iter().enumerate() {
            let cost = [c"adm_cost", c"dip_cost", c"mil_cost"][i];
            let capacity = [c"adm_capacity", c"dip_capacity", c"mil_capacity"][i];
            self.label(policies, capacity, &c.capacity)?;
            self.label_tip(policies, capacity, &c.capacity_tip)?;
            self.icon_tip(policies, [c"adm_capacity_icon", c"dip_capacity_icon", c"mil_capacity_icon"][i], &c.capacity_tip)?;
            self.label(policies, cost, &c.cost)?;
            self.label_tip(policies, cost, &c.cost_tip)?;
            self.icon_tip(policies, [c"adm_cost_icon", c"dip_cost_icon", c"mil_cost_icon"][i], &c.cost_tip)?;
            let keys = policy_slots(c.active.iter().map(|r| r.id), c.maximum);
            let rows = self.group(policies, groups[i], keys, |id| {
                if id > u64::MAX / 2 {
                    b"countrydecisionsview_possiblepolicy"
                } else {
                    b"countrydecisionsview_activepolicy"
                }
            })?;
            for (j, row) in rows.into_iter().enumerate() {
                if let Some(active) = c.active.get(j) {
                    for (name, sprite) in [c"button1", c"button2"].into_iter().zip(&active.values) {
                        if let Some(button) = self.widgets.button(row, name)? {
                            self.sprite(button.0, sprite.as_bytes())?;
                        }
                        self.command(row, name, &active.choice)?;
                    }
                } else {
                    if let Some(b) = self.widgets.button(row, c"button")? {
                        self.sprite(b.0, if j < c.free { b"GFX_policy_icon_frame_free" } else { b"GFX_policy_icon_frame_empty" })?;
                        self.tips.tip(b.0, if j < c.free { &d.vacant_free } else { &d.vacant });
                    }
                    self.local(row, c"button", Local::Policies)?
                }
            }
            if popup != 0 {
                let count = [c"adm_count", c"dip_count", c"mil_count"][i];
                self.label(popup, count, &c.count)?;
                self.label_tip(popup, count, &c.count_tip)?;
                self.icon_tip(popup, cost, &c.cost_tip)?;
                self.policy_list(popup, lists[i], &c.available)?;
            }
        }
        Ok(())
    }
    fn gauge(&mut self, window: usize, g: &Gauge) -> Result<()> {
        if window == 0 {
            return Ok(());
        }
        let (low, high, marker, label, title, dy) = match g.kind {
            GaugeKind::Piety => (c"low_piety", c"high_piety", c"current_piety", c"current_piety_value", c"current_piety_text", PIETY_OFFSET),
            GaugeKind::Karma => (c"low_karma", c"high_karma", c"current_karma", c"current_karma_value", c"current_karma_text", 0),
            GaugeKind::Authority => (
                c"low_patriarch_authority",
                c"high_patriarch_authority",
                c"current_patriarch_authority",
                c"current_patriarch_authority_value",
                c"current_patriarch_authority_text",
                AUTHORITY_OFFSET,
            ),
            GaugeKind::Harmony => (c"low_harmony", c"high_harmony", c"current_harmony", c"current_harmony_value", c"harmony_label", 0),
        };
        self.icon_tip(window, low, &g.low)?;
        self.icon_tip(window, high, &g.high)?;
        self.icon_tip(window, marker, &g.current)?;
        self.label_tip(window, label, &g.current)?;
        self.label_tip(window, title, &g.current)?;
        let w = &self.widgets;
        if let (Some(left), Some(right), Some(pointer), Some(value)) =
            (w.icon(window, low)?, w.icon(window, high)?, w.icon(window, marker)?, w.label(window, label)?)
        {
            let offset = [0, dy];
            game_string::with_string(w.m, g.value.as_bytes(), |caption| {
                w.check()?;
                PLACE_GAUGE.call(w.m, [caption, &raw const g.position as usize, left.0, right.0, pointer.0, value.0, offset.as_ptr() as usize])?;
                w.changed.set(true);
                w.check()
            })?;
        } else {
            self.label(window, label, &g.value)?;
        }
        if g.kind == GaugeKind::Karma {
            self.label(window, c"karma_effects", &g.effects)?;
            self.label_tip(window, c"karma_effects", &g.current)?;
        }
        if g.kind == GaugeKind::Harmony {
            self.label(window, c"harmony_value", &g.value)?;
            self.label_tip(window, c"harmony_value", &g.current)?;
            self.label(window, c"yearly_harmony", &g.harmony.yearly)?;
            self.label_tip(window, c"yearly_harmony", &g.current)?;
            self.frame(window, c"harmony_progress", g.position / 10)?;
            self.icon_tip(window, c"harmony_progress", &g.current)?;
            self.frame(window, c"harmonization_progress", g.harmony.progress)?;
            self.frame(window, c"harmonizing_with_icon", g.harmony.frame)?;
            self.list(window, b"harmonized_listbox", b"harmonized_listbox_item", &g.harmony.rows, |pass, row, item| {
                pass.frame(row, c"icon", item.frame)?;
                if let Some(icon) = pass.widgets.icon(row, c"icon")? {
                    pass.tips.tip(icon.0, &item.choice);
                }
                Ok(())
            })?;
        }
        Ok(())
    }
    pub(super) fn religion(&mut self, root: usize, r: &Religion) -> Result<()> {
        self.labels(
            root,
            &[
                (c"current_religion_name", &r.faith),
                (c"religiousunity_value", &r.unity),
                (c"missionary_strength_value", &r.strength),
                (c"val_tolerance_own", &r.tolerance[0]),
                (c"val_tolerance_heretic", &r.tolerance[1]),
                (c"val_tolerance_heathen", &r.tolerance[2]),
            ],
        )?;
        let h = &r.header;
        self.label_tip(root, c"current_religion_name", &h.current)?;
        self.icon_tip(root, c"religious_unity_icon_with_frame", &h.unity_icon)?;
        self.label_tip(root, c"religiousunity_value", &h.unity_value)?;
        self.icon_tip(root, c"missionary_strength_icon", &h.strength)?;
        self.label_tip(root, c"missionary_strength_value", &h.strength)?;
        self.label_tip(root, c"label_tolerance", &h.tolerance)?;
        for (i, (icon, value)) in [
            (c"icon_tolerance_own", c"val_tolerance_own"),
            (c"icon_tolerance_heretic", c"val_tolerance_heretic"),
            (c"icon_tolerance_heathen", c"val_tolerance_heathen"),
        ]
        .into_iter()
        .enumerate()
        {
            self.frame(root, icon, h.frames[i])?;
            self.icon_tip(root, icon, &h.icons[i])?;
            self.label_tip(root, value, &h.values[i])?;
        }
        for name in [c"secondary_religion_icon", c"secondary_religion_banner"] {
            if let Some(icon) = self.widgets.icon(root, name)? {
                self.widgets.scripted(icon.0, h.secondary.is_some())?;
            }
        }
        if let Some(label) = self.widgets.label(root, c"secondary_religion_name")? {
            self.widgets.scripted(label.0, h.secondary.is_some())?;
        }
        if let Some(other) = &h.secondary {
            self.label(root, c"secondary_religion_name", &other.name)?;
            self.frame(root, c"secondary_religion_icon", other.frame)?;
            self.label_tip(root, c"secondary_religion_name", &other.tip)?;
            self.icon_tip(root, c"secondary_religion_icon", &other.tip)?;
        }
        self.list(root, b"religion_modifiers_listbox", b"religion_modifier_item", &h.modifiers, |pass, row, item| {
            if let Some(label) = pass.widgets.label(row, c"modifier_bonus")? {
                pass.widgets.text(label, item.values[0].as_bytes())?;
                pass.tips.tip(label.0, &item.choice);
            }
            if let Some(icon) = pass.widgets.icon(row, c"modifier_icon")? {
                let texture = item.values[1].as_bytes();
                if !texture.is_empty() {
                    panels::development::icons::texture(&pass.widgets, icon.0, texture)?;
                }
            }
            Ok(())
        })?;
        self.list(root, b"religion_sub_modifiers_listbox", b"religion_sub_modifier_item", &h.sub_modifiers, |pass, row, item| {
            if let Some(icon) = pass.widgets.icon(row, c"modifier_icon")? {
                if !item.sprite.is_empty() {
                    pass.sprite(icon.0, item.sprite.as_bytes())?;
                } else if !item.texture.is_empty() {
                    panels::development::icons::texture(&pass.widgets, icon.0, item.texture.as_bytes())?;
                }
                pass.tips.tip(icon.0, &item.tip);
            }
            pass.label_tip(row, c"modifier_bonus", &item.tip)
        })?;
        let pickers = self.faith_controls(root, r)?;
        self.label(root, c"conversion", &h.conversion[usize::from(pickers.harmonize_open)])?;
        if let Some(icon) = self.widgets.icon(root, c"current_religion_icon")? {
            let w = &self.widgets;
            w.frame(FrameTarget::Icon(icon), r.icon)?;
            let school = w.subwindow(root, b"religious_school_window")?;
            let open = school != 0 && w.m.u8(school + GuiWindow::OPEN)? != 0;
            // PLACE writes the live position at a different offset. Always
            // start from the effective GUI anchor, including on a redraw.
            let raw = w.m.u64(icon.0 + FAITH_ICON_ANCHOR)?;
            let anchor = GuiPos::new(raw as i32, (raw >> 32) as i32);
            let [x, y] = faith_icon_position(anchor, h.secondary.is_some(), open, !h.sub_modifiers.is_empty()).xy();
            w.set(icon.0, GuiElement::PLACE, &[icon.0, x as u32 as usize | ((y as u32 as usize) << 32)])?;
            self.tips.tip(icon.0, &h.current);
        }
        let defender = &r.defender;
        for name in
            [c"defender_of_the_faith_button", c"defender_of_the_faith_shield", c"defender_of_the_faith_emperor_button", c"defender_of_the_faith_emperor_shield"]
        {
            if let Some(b) = self.widgets.button(root, name)? {
                self.widgets.scripted(b.0, false)?;
            }
        }
        if let Some(icon) = self.widgets.icon(root, c"defender_of_the_faith_tier")? {
            self.widgets.scripted(icon.0, defender.tier.is_some())?;
            if let Some(tier) = &defender.tier {
                self.widgets.frame(FrameTarget::Icon(icon), tier.frame)?;
                self.tips.tip(icon.0, &tier.description);
            }
        }
        let (button, shield) = if defender.tier.is_some() {
            (c"defender_of_the_faith_emperor_button", c"defender_of_the_faith_emperor_shield")
        } else {
            (c"defender_of_the_faith_button", c"defender_of_the_faith_shield")
        };
        if let Some(b) = self.widgets.button(root, if defender.holder.is_some() { shield } else { button })? {
            self.widgets.scripted(b.0, true)?;
            if let Some(tag) = defender.holder {
                self.country_shield(b, tag)?;
            }
            self.tips.tip(b.0, &defender.claim);
            let intent = defender_action(defender);
            self.widgets.enabled(b, intent.is_some())?;
            if let Some(intent) = intent {
                self.bind(b, intent);
            }
        }
        let catholic = self.window(root, b"catholic_specific_window", r.influence.is_some() && !pickers.exclusive_open)?;
        if let Some(value) = r.influence.as_ref().filter(|_| catholic != 0) {
            self.label(catholic, c"papal_influence_value", value)?;
            self.icon_tip(catholic, c"papal_influence_icon", &h.influence)?;
            self.label_tip(catholic, c"papal_influence_value", &h.influence)?;
            self.label(catholic, c"reform_desire_value", &h.desire_label)?;
            self.icon_tip(catholic, c"reform_desire_icon", &h.desire)?;
            self.label_tip(catholic, c"reform_desire_value", &h.desire)?;
            if let Some(button) = self.widgets.button(catholic, c"papacy_icon")? {
                self.widgets.button_frame(button, 1)?;
                self.widgets.enabled(button, true)?;
                self.bind(button, Action::Papacy);
                self.tips.tip(button.0, &h.open_papacy);
            }
            let rows = self.group(catholic, c"active_cardinals", h.cardinals.iter().map(|c| c.id).collect(), |_| b"countryreligionview_cardinalitem")?;
            for (row, card) in rows.into_iter().zip(&h.cardinals) {
                self.icon_tip(row, c"cardinal", &card.tip)?;
            }
            if let Some(label) = self.widgets.label(catholic, c"no_active_cardinals")? {
                self.widgets.scripted(label.0, h.no_cardinals.is_some())?;
                if let Some(tip) = &h.no_cardinals {
                    self.tips.tip(label.0, tip);
                }
            }
            self.label(catholic, c"reform_resistance_value", &h.resistance_label)?;
            self.label_tip(catholic, c"reform_resistance_value", &h.resistance)?;
            self.icon_tip(catholic, c"reform_resistance_icon", &h.resistance)?;
            if let Some(button) = self.widgets.button(catholic, c"papacy_controller")? {
                if let Some(tag) = h.controller {
                    self.widgets.scripted(button.0, true)?;
                    self.country_shield(button, tag)?;
                    self.widgets.enabled(button, r.controller_capital.is_some())?;
                    if let Some(id) = r.controller_capital {
                        self.bind(button, Action::Center(id));
                    }
                    self.tips.tip(button.0, &h.controller_tip);
                } else {
                    self.widgets.scripted(button.0, false)?;
                }
            }
        }
        let muslim = self.window(root, b"muslim_specific_window", r.piety.is_some() && !pickers.exclusive_open)?;
        let buddhist =
            self.window(root, b"buddhist_specific_window", r.gauge.as_ref().is_some_and(|g| g.kind == GaugeKind::Karma) && !pickers.exclusive_open)?;
        if let Some(g) = &r.gauge {
            let window = match g.kind {
                GaugeKind::Piety => muslim,
                GaugeKind::Karma => buddhist,
                GaugeKind::Authority => self.widgets.subwindow(root, b"orthodox_specific_window")?,
                GaugeKind::Harmony => self.widgets.subwindow(root, b"confucianism_specific_window")?,
            };
            if window != 0 && self.widgets.m.u8(window + GuiWindow::OPEN)? != 0 {
                self.gauge(window, g)?;
            }
        }
        if muslim != 0 {
            if let Some([high, low]) = &r.piety {
                self.command(muslim, c"high_piety_action", high)?;
                self.command(muslim, c"low_piety_action", low)?;
            }
        }
        let show = !pickers.any_open;
        if self.state.bottom_open != show {
            if let Some(top) = self.widgets.icon(root, c"religionpanel_bg_top")? {
                self.widgets.scripted(top.0, pickers.any_open)?;
            }
            self.state.bottom_open = show;
        }
        for name in [c"religionpanel_bg_bottom", c"automatic_missionariy_BG"] {
            if let Some(icon) = self.widgets.icon(root, name)? {
                self.widgets.visible(icon.0, show)?;
            }
        }
        if let Some(label) = self.widgets.label(root, c"automatic_missionary_title")? {
            self.widgets.visible(label.0, show)?;
        }
        if let Some(button) = self.widgets.button(root, c"assign_automatic_missionary")? {
            self.widgets.visible(button.0, show)?;
        }
        let show_subjects = show && h.subject_conversion;
        if let Some(label) = self.widgets.label(root, c"show_subjects_title")? {
            self.widgets.scripted(label.0, show_subjects)?;
        }
        if let Some(button) = self.widgets.checkable(root, c"show_subjects", self.state.selection.subjects)? {
            self.widgets.scripted(button.0, show_subjects)?;
            if show_subjects {
                self.widgets.enabled(button, true)?;
                self.bind(button, Action::Local(Local::Subjects));
            }
        }
        for name in [c"missionary_icon_list", c"automated_missionaries"] {
            let group = self.widgets.overlapping_box(root, name)?;
            if group != 0 {
                self.widgets.visible(group, show)?;
            }
        }
        let empty = r.provinces.is_empty();
        if let Some(label) = self.widgets.label(root, c"full_unity")? {
            self.widgets.visible(label.0, show && empty)?;
        }
        if let Some(icon) = self.widgets.icon(root, c"full_unity_bg")? {
            self.widgets.visible(icon.0, show && empty)?;
        }
        for name in [c"sort_name", c"sort_religion", c"sort_time", c"sort_mission", c"sort_unity"] {
            if let Some(button) = self.widgets.button(root, name)? {
                self.widgets.visible(button.0, show && !empty)?;
            }
        }
        let list = self.widgets.listbox(root, b"province_listbox")?;
        if list != 0 {
            self.widgets.visible(list + GuiListBox::ELEMENT, show && !empty)?;
        }
        if !show {
            return Ok(());
        }
        let automatic = &r.automatic;
        self.label(root, c"automatic_missionary_title", &automatic.title)?;
        self.label_tip(root, c"automatic_missionary_title", &automatic.tip)?;
        self.command(root, c"assign_automatic_missionary", &automatic.assign)?;
        let group = if self.widgets.overlapping_box(root, c"missionary_icon_list")? != 0 { c"missionary_icon_list" } else { c"automated_missionaries" };
        for row in self.group(root, group, (0..u64::from(automatic.count)).collect(), |_| b"automated_missionary_button_entry")? {
            self.command(row, c"missionary_icon", &automatic.remove)?;
        }
        for ((name, action), tip) in
            [(c"sort_name", Local::SortName), (c"sort_religion", Local::SortReligion), (c"sort_time", Local::SortTime), (c"sort_unity", Local::SortUnity)]
                .into_iter()
                .zip(&h.sort)
        {
            if let Some(button) = self.widgets.button(root, name)? {
                self.tips.tip(button.0, tip);
                self.widgets.enabled(button, true)?;
                self.bind(button, Action::Local(action));
            }
        }
        self.local(root, c"sort_mission", Local::SortMission)?;
        if empty {
            return Ok(());
        }
        let mut rows: Vec<_> = r.provinces.iter().collect();
        match self.state.selection.sort {
            Some(Local::SortName) => rows.sort_by(|a, b| a.name.cmp(&b.name)),
            Some(Local::SortReligion) => rows.sort_by(|a, b| a.religion.main.cmp(&b.religion.main)),
            Some(Local::SortMission) => rows.sort_by_key(|row| std::cmp::Reverse(row.upkeep)),
            Some(Local::SortTime) => rows.sort_by_key(|row| conversion_time(row.progress, row.months)),
            Some(Local::SortUnity) => rows.sort_by_key(|row| row.unity_change),
            _ => (),
        }
        if self.state.selection.reversed {
            rows.reverse()
        }
        self.list(root, b"province_listbox", b"countryreligionview_provincelistitem", &rows, |pass, row, conversion| {
            if let Some(id) = u32::try_from(conversion.id).ok().and_then(ProvinceId::new) {
                pass.missionary_destination(row, id)?;
            }
            for name in [c"missionary_progress", c"missionary_progress_frame"] {
                if let Some(icon) = pass.widgets.icon(row, name)? {
                    pass.widgets.scripted(icon.0, conversion.progress.is_some())?;
                    pass.tips.tip(icon.0, &conversion.progress_tip);
                }
            }
            if let Some(progress) = conversion.progress {
                pass.frame(row, c"missionary_progress", progress / 1000)?
            }
            pass.labels(
                row,
                &[
                    (c"name", &conversion.name),
                    (c"religion", &conversion.religion.main),
                    (c"unity", &conversion.unity),
                    (c"send_missionary_text", &conversion.caption),
                ],
            )?;
            pass.frame(row, c"province_religion", conversion.frame)?;
            pass.icon_tip(row, c"province_religion", &conversion.religion)?;
            pass.label_tip(row, c"religion", &conversion.religion)?;
            pass.label_tip(row, c"unity", &conversion.unity_tip)?;
            if let Some(label) = pass.widgets.label(row, c"time")? {
                pass.widgets.scripted(label.0, conversion.progress.is_none())?;
                pass.widgets.text(label, conversion.time.as_bytes())?;
                pass.tips.tip(label.0, &conversion.time_tip);
            }
            if let Some(label) = pass.widgets.label(row, c"send_missionary_text")? {
                pass.tips.tip(label.0, &conversion.send);
            }
            pass.command(row, c"send_missionary", &conversion.send)
        })
    }
    pub(super) fn stability(&mut self, root: usize, page: usize, s: &Stability) -> Result<()> {
        self.labels(
            root,
            &[
                (c"stability_value", &s.stability),
                (c"warex_progress_value", &s.exhaustion),
                (c"warex_development_value", &s.stats.monthly_label),
                (c"states_text", &s.stats.states_label),
                (c"territories_text", &s.stats.territories_label),
                (c"govcap_progress_value", &s.capacity),
                (c"overex_progress_value", &s.overextension),
                (c"administrative_efficiency_value", &s.efficiency),
                (c"colonial_range_value", &s.range),
                (c"colonial_growth_value", &s.growth),
                (c"base_unrest_value", &s.unrest),
            ],
        )?;
        let stats = &s.stats;
        self.icon_tip(root, c"stability_icon", &stats.stability_icon)?;
        self.label_tip(root, c"disasters", &stats.disasters)?;
        self.label_tip(root, c"states_text", &stats.states)?;
        self.label_tip(root, c"territories_text", &stats.territories)?;
        for (icon, value, tip) in [
            (c"warex_progress", c"warex_progress_value", &stats.exhaustion),
            (c"warex_development_icon", c"warex_development_value", &stats.monthly),
            (c"colonial_range_icon", c"colonial_range_value", &stats.range),
            (c"colonial_growth_icon", c"colonial_growth_value", &stats.growth),
            (c"administrative_efficiency_icon", c"administrative_efficiency_value", &stats.efficiency),
            (c"governing_capacity_icon", c"govcap_progress_value", &stats.capacity),
            (c"overex_icon", c"overex_progress_value", &stats.overextension),
            (c"base_unrest_icon", c"base_unrest_value", &stats.unrest),
        ] {
            self.icon_tip(root, icon, tip)?;
            self.label_tip(root, value, tip)?;
        }
        self.icon_tip(root, c"warex_icon", &stats.exhaustion)?;
        self.icon_tip(root, c"break_country_progress", &stats.collapse)?;
        self.frame(root, c"break_country_progress", stats.collapse_frame)?;
        self.icon_tip(root, c"govcap_progress", &stats.capacity)?;
        self.icon_tip(root, c"overex_progress", &stats.overextension)?;
        self.icon_tip(root, c"national_unrest_icon", &stats.unrest)?;
        self.label_tip(root, c"overex", &stats.overextension)?;
        for name in [c"stability", c"stability_value"] {
            self.label_tip(root, name, &stats.stability)?;
        }
        for name in [c"stability_negative_progress", c"stability_positive_progress"] {
            self.icon_tip(root, name, &stats.stability)?;
        }
        self.frame(root, c"govcap_progress", s.capacity_frame)?;
        self.frame(root, c"warex_progress", stats.war_frame)?;
        self.frame(root, c"warex_development_icon", stats.monthly_frame)?;
        let disasters = self.group(root, c"disasters_box", s.disasters.iter().map(|d| d.id).collect(), |_| b"disaster_item")?;
        for (row, disaster) in disasters.into_iter().zip(&s.disasters) {
            if let Some(icon) = self.widgets.icon(row, c"icon")? {
                self.sprite(icon.0, disaster.sprite.as_bytes())?;
                self.widgets.frame(FrameTarget::Icon(icon), if disaster.frame >= 0 { 1 } else { -disaster.frame })?;
                self.tips.tip(icon.0, &disaster.icon);
            }
            for name in [c"progress", c"progress_frame"] {
                if let Some(icon) = self.widgets.icon(row, name)? {
                    self.widgets.scripted(icon.0, disaster.frame >= 0)?;
                    self.tips.tip(icon.0, &disaster.progress);
                }
            }
            self.frame(row, c"progress", disaster.frame.max(0))?;
        }
        self.frame(root, c"stability_positive_progress", stability_frame(s.step))?;
        self.frame(root, c"stability_negative_progress", 100 - stability_frame(-s.step))?;
        position_stability(&self.widgets, root, page, s.step)?;
        self.command(root, c"stability_boost", &s.boost)?;
        self.command(root, c"reduce_warex", &s.reduce)?;
        for (name, choice) in [c"native_policy_coexist", c"native_policy_trade", c"native_policy_hostile"].into_iter().zip(&s.native) {
            self.command(root, name, choice)?;
        }
        if let Some(button) = self.widgets.button(root, c"overex_manage")? {
            self.tips.tip(button.0, &s.manage);
            self.widgets.enabled(button, !s.provinces.is_empty())?;
            if !s.provinces.is_empty() {
                self.bind(button, Action::Local(Local::Overextension));
            }
        }
        if s.provinces.is_empty() && self.state.selection.popup == Some(Local::Overextension) {
            self.state.selection.popup = None;
        }
        let popup = self.window(root, b"manage_overext_window", self.state.selection.popup == Some(Local::Overextension))?;
        self.label(root, c"sub_title", if popup == 0 { &stats.rebel_title } else { &s.manage.main })?;
        if popup != 0 {
            self.local(popup, c"back", Local::Back)?;
            for (name, column) in [
                (c"sort_overext_province", CoreColumn::Province),
                (c"sort_overext_tax", CoreColumn::Development),
                (c"sort_overext_culture", CoreColumn::Culture),
                (c"sort_overext_overext", CoreColumn::Impact),
                (c"sort_overext_cost", CoreColumn::Cost),
                (c"sort_cores", CoreColumn::Status),
            ] {
                self.local(popup, name, Local::SortCores(column))?;
            }
            let orders = s
                .provinces
                .iter()
                .filter(|p| p.included)
                .map(|p| p.build.command.clone().ok_or("missing included core order"))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let mut rows: Vec<_> = s.provinces.iter().collect();
            rows.sort_unstable_by(|a, b| self.state.selection.core_sort.compare(a, b));
            self.list(popup, b"list", b"countrystabilityview_overext_item", &rows, |pass, row, item| {
                if let Some(button) = pass.widgets.button(row, c"goto")? {
                    pass.widgets.enabled(button, true)?;
                    pass.bind(button, Action::Center(item.id));
                }
                for (name, text, tip) in [
                    (c"name", &item.name.main, &item.name),
                    (c"culture", &item.culture.main, &item.culture),
                    (c"tax", &item.development, &item.development_tip),
                    (c"cost", &item.cost, &item.cost_tip),
                    (c"overext", &item.impact, &item.impact_tip),
                ] {
                    pass.label(row, name, text)?;
                    pass.label_tip(row, name, tip)?;
                }
                let running = item.completion.is_some();
                for name in [c"province_coreprogress_frame", c"province_coreprogress_bar"] {
                    if let Some(icon) = pass.widgets.icon(row, name)? {
                        pass.widgets.scripted(icon.0, running)?;
                        pass.tips.tip(icon.0, &item.progress_tip);
                    }
                }
                if let Some(completion) = item.completion {
                    pass.frame(row, c"province_coreprogress_bar", completion / 10)?;
                }
                if let Some(label) = pass.widgets.label(row, c"build_text")? {
                    pass.widgets.scripted(label.0, !running)?;
                    pass.tips.tip(label.0, &item.build);
                }
                for (name, visible, choice) in [(c"build", !running, &item.build), (c"province_coreprogress_cancel", running, &item.cancel)] {
                    if let Some(button) = pass.widgets.button(row, name)? {
                        pass.widgets.scripted(button.0, visible)?;
                        if visible {
                            pass.command(row, name, choice)?;
                        }
                    }
                }
                Ok(())
            })?;
            if let Some(button) = self.widgets.button(popup, c"core_all")? {
                self.tips.tip(button.0, &stats.core_all);
                self.widgets.enabled(button, !orders.is_empty())?;
                if !orders.is_empty() {
                    self.bind(button, Action::CoreAll(orders.into()));
                }
            }
        } else {
            // Reopening rebuilds the native list in owned order before the first sort.
            self.state.selection.core_sort.reset_ties();
        }
        if let Some(label) = self.widgets.label(root, c"show_subject_revolts_label")? {
            self.widgets.scripted(label.0, popup == 0)?;
        }
        if let Some(b) = self.widgets.button(root, c"show_subject_revolts")? {
            self.widgets.scripted(b.0, popup == 0)?;
            if popup == 0 {
                self.widgets.enabled(b, true)?;
                self.bind(b, Action::Local(Local::SubjectRevolts));
                self.widgets.button_frame(b, 1 + i32::from(self.state.selection.subject_revolts))?;
                self.tips.tip(b.0, &s.show_subjects);
            }
        }
        self.list(root, b"revolters_listbox", b"countrystabilityview_nonactiverevolterlistitem", &s.rebels, |pass, row, item| {
            let d = &item.details;
            pass.labels(
                row,
                &[
                    (c"name", &item.name),
                    (c"uprising_progress", &item.progress),
                    (c"provinces", &d.count),
                    (c"progress_target_name", &d.goal),
                    (c"army_num", &d.army),
                ],
            )?;
            for (name, tip) in [
                (c"name", &d.name),
                (c"uprising_progress", &d.uprising),
                (c"progress_target_name", &d.demands),
                (c"provinces", &d.provinces),
                (c"army_num", &d.size),
                (c"handlethem_txt", &d.handle),
            ] {
                pass.label_tip(row, name, tip)?;
            }
            pass.icon_tip(row, c"icon_provs", &d.provinces)?;
            pass.icon_tip(row, c"army_type", &d.size)?;
            pass.icon_tip(row, c"uprising_progress_icon", &d.uprising)?;
            pass.rebel_shield(row, d)?;
            let subject = d.owner != pass.viewer;
            if let Some(button) = pass.widgets.button(row, c"handlethem")? {
                pass.widgets.scripted(button.0, !subject)?;
                pass.tips.tip(button.0, &d.handle);
            }
            if let Some(icon) = pass.widgets.icon(row, c"subject_revolter_icon")? {
                pass.widgets.scripted(icon.0, subject)?;
                pass.tips.tip(icon.0, &d.subject);
            }
            if let Some(button) = pass.widgets.button(row, c"subject_revolter_shield")? {
                pass.widgets.scripted(button.0, subject)?;
                if subject {
                    pass.diplomacy_shield(button, d.owner)?;
                }
                pass.tips.tip(button.0, &d.subject);
            }
            if !subject {
                pass.local(row, c"handlethem", Local::Rebel(item.id))?;
            }
            Ok(())
        })?;
        self.rebel_dialog(root, &s.rebels)
    }
    fn military_layout(&mut self, root: usize, page: usize, drilling: bool) -> Result<usize> {
        let w = &self.widgets;
        let m = w.m;
        let prof = w.subwindow(root, b"army_professionalism")?;
        w.window(prof, drilling)?;
        let background = w.icon(root, c"CoCbackground")?;
        if let Some(icon) = w.icon(root, c"background")? {
            w.scripted(icon.0, !drilling)?;
        }
        if let Some(icon) = background {
            w.scripted(icon.0, drilling)?;
        }
        if prof == 0 || (m.u8(page + SHIFTED)? != 0) == drilling {
            return Ok(if drilling { prof } else { 0 });
        }
        let mut size = [0i32; 2];
        w.call(prof, GuiWindow::GET_SIZE, &[prof, size.as_mut_ptr() as usize])?;
        let dy = if drilling { size[1] } else { -size[1] };
        let packed = |x: i32, y: i32| x as u32 as usize | ((y as u32 as usize) << 32);
        let shift = |at: usize, element: usize, slot: usize, delta: i32| -> Result<()> {
            let mut pos = [0i32; 2];
            w.call(element, GuiElement::PLACED, &[element, pos.as_mut_ptr() as usize])?;
            let [x, y] = crate::input::GuiPos::from_raw(pos).xy();
            w.set(at, slot, &[at, packed(x, y.saturating_add(delta))])
        };
        shift(root, root + GuiWindow::GUI, GuiWindow::SET_POSITION, dy)?;
        if let Some(icon) = background {
            shift(icon.0, icon.0, GuiElement::PLACE, -dy)?;
        }
        if let Some(b) = w.button(root, c"close_button")? {
            shift(b.0, b.0, GuiElement::PLACE, -dy)?;
        }
        if let Some(title) = w.label(root, c"window_title")? {
            let renderer = m.ptr(title.0 + GuiTextBox::RENDERER)?;
            if renderer != 0 {
                let pos = renderer + GuiTextRenderer::POS;
                let target = crate::input::GuiPos::new(m.i32(pos)?, m.i32(pos + 4)?.saturating_sub(dy));
                move_label(w, title, target)?;
            }
        }
        let doctrine = m.ptr(page + DOCTRINES)?;
        if doctrine != 0 {
            shift(doctrine, doctrine + GuiWindow::GUI, GuiWindow::SET_POSITION, dy)?;
        }
        m.write(page + SHIFTED, &[u8::from(drilling)])?;
        Ok(if drilling { prof } else { 0 })
    }
    pub(super) fn military(&mut self, root: usize, page: usize, s: &Military) -> Result<()> {
        self.labels(
            root,
            &[
                (c"army_tradition_value", &s.army_tradition),
                (c"navy_tradition_value", &s.navy_tradition),
                (c"discipline_value", &s.discipline),
                (c"land_morale_value", &s.land_morale),
                (c"naval_morale_value", &s.naval_morale),
                (c"land_support_limit_value", &s.army_limit),
                (c"naval_support_limit_value", &s.navy_limit),
                (c"defensiveness_value", &s.defense),
                (c"siegeability_value", &s.siege),
                (c"combat_width_value", &s.width),
                (c"military_tactics_value", &s.tactics),
                (c"naval_engagement_value", &s.stats.engagement_value),
                (c"ship_durability_value", &s.stats.durability_value),
                (c"cavalry_ratio_label", &s.stats.cavalry_value),
            ],
        )?;
        let stats = &s.stats;
        for (icon, value, tip) in [
            (c"army_tradition_icon", c"army_tradition_value", &stats.army_tradition),
            (c"navy_tradition_icon", c"navy_tradition_value", &stats.navy_tradition),
            (c"land_morale_icon", c"land_morale_value", &stats.land_morale),
            (c"naval_morale_icon", c"naval_morale_value", &stats.naval_morale),
            (c"land_support_limit_icon", c"land_support_limit_value", &stats.army_limit),
            (c"naval_support_limit_icon", c"naval_support_limit_value", &stats.navy_limit),
            (c"discipline_icon", c"discipline_value", &stats.discipline),
            (c"defensiveness_icon", c"defensiveness_value", &stats.defense),
            (c"siegeability_icon", c"siegeability_value", &stats.siege),
            (c"combat_width_icon", c"combat_width_value", &stats.width),
            (c"icon_military_tactics", c"military_tactics_value", &stats.tactics),
            (c"naval_engagement_icon", c"naval_engagement_value", &stats.engagement),
            (c"ship_durability_icon", c"ship_durability_value", &stats.durability),
            (c"cavalry_ratio_icon", c"cavalry_ratio_label", &stats.cavalry),
        ] {
            self.icon_tip(root, icon, tip)?;
            self.label_tip(root, value, tip)?;
        }
        for (name, tip) in [
            (c"discipline_label", &stats.discipline),
            (c"defensiveness_label", &stats.defense),
            (c"siegeability_label", &stats.siege),
            (c"combat_width_label", &stats.width),
            (c"military_tactics_label", &stats.tactics),
            (c"ship_durability_label", &stats.durability),
            (c"cavalry_ratio_value", &stats.cavalry),
        ] {
            self.label_tip(root, name, tip)?;
        }
        let overview = &s.overview;
        self.label(root, c"unit_types_label", &overview.technology.value)?;
        self.label_tip(root, c"unit_types_label", &overview.technology.tip)?;
        for (name, tip) in [
            (c"icon_cost", &overview.regiment_cost),
            (c"icon_cost_naval", &overview.ship_cost),
            (c"icon_power", &overview.power),
            (c"icon_power_naval", &overview.power),
            (c"icon_amount", &overview.amount),
            (c"icon_amount_naval", &overview.amount),
            (c"icon_fire_mod", &overview.fire),
            (c"icon_shock_mod", &overview.shock),
            (c"icon_cannons", &overview.cannons),
            (c"icon_hullsize", &overview.hull),
        ] {
            self.icon_tip(root, name, tip)?;
        }
        for ((icon, banner, names), row) in [
            (
                c"unit_type_infantry",
                c"military_overview_banner_1",
                [c"infantry_cost", c"infantry_power", c"infantry_fire", c"infantry_shock", c"infantry_count"],
            ),
            (c"unit_type_cavalry", c"military_overview_banner_2", [c"cavalry_cost", c"cavalry_power", c"cavalry_fire", c"cavalry_shock", c"cavalry_count"]),
            (
                c"unit_type_artillery",
                c"military_overview_banner_3",
                [c"artillery_cost", c"artillery_power", c"artillery_fire", c"artillery_shock", c"artillery_count"],
            ),
            (c"unit_type_bigship", c"military_overview_banner_4", [c"ship1_cost", c"ship1_power", c"ship1_fire", c"ship1_shock", c"ship1_count"]),
            (c"unit_type_smallship", c"military_overview_banner_5", [c"ship2_cost", c"ship2_power", c"ship2_fire", c"ship2_shock", c"ship2_count"]),
            (c"unit_type_galley", c"military_overview_banner_6", [c"ship3_cost", c"ship3_power", c"ship3_fire", c"ship3_shock", c"ship3_count"]),
            (c"unit_type_transport", c"military_overview_banner_7", [c"ship4_cost", c"ship4_power", c"ship4_fire", c"ship4_shock", c"ship4_count"]),
        ]
        .into_iter()
        .zip(&overview.rows)
        {
            self.icon_tip(root, icon, &row.kind.tip)?;
            self.icon_tip(root, banner, &row.kind.tip)?;
            for (name, column) in names.into_iter().zip([&row.cost, &row.power, &row.fire, &row.shock, &row.count]) {
                self.label(root, name, &column.value)?;
                self.label_tip(root, name, &column.tip)?;
            }
        }
        for (name, row) in [c"ship1_type_label", c"ship2_type_label", c"ship3_type_label", c"ship4_type_label"].into_iter().zip(&overview.rows[3..]) {
            self.label(root, name, &row.kind.value)?;
            self.label_tip(root, name, &row.kind.tip)?;
        }
        for (i, (name, picker)) in [c"infantry_type_button", c"cavalry_type_button", c"artillery_type_button"].into_iter().zip(&s.available).enumerate() {
            if let Some(b) = self.widgets.button(root, name)? {
                self.caption(b, &picker.caption)?;
                self.tips.tip(b.0, &picker.tooltip);
                self.widgets.enabled(b, picker.active)?;
                if picker.active {
                    self.bind(b, Action::Local(Local::Units(i)));
                }
            }
        }
        let show_leaders = !matches!(self.state.selection.popup, Some(Local::Units(_)));
        let [ruler, heir, consort] = &s.royal;
        let show_consort = consort.command.is_some() && ruler.command.is_none();
        for (index, (name, choice, available)) in [
            (c"button_recruit_general", &s.recruit[0], true),
            (c"button_recruit_admiral", &s.recruit[1], true),
            (c"button_recruit_conquistador", &s.recruit[2], true),
            (c"button_recruit_explorer", &s.recruit[3], true),
            (c"button_makerulergeneral", ruler, !show_consort),
            (c"button_makeheirgeneral", heir, true),
            (c"button_makeconsortgeneral", consort, show_consort),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(button) = self.widgets.button(root, name)? {
                self.widgets.scripted(button.0, show_leaders && available)?;
                self.widgets.enabled(button, choice.command.is_some())?;
                self.tips.tip(button.0, choice);
                if show_leaders && available && choice.command.is_some() {
                    self.bind(button, Action::Recruit(panels::map_prompts::leader::Request::new(index, None).ok_or("unknown leader button")?));
                }
            }
        }
        self.state.military_page = Some(page);
        let unit_window = self.widgets.m.ptr(page + UNIT_PICKER)?;
        if unit_window != 0 {
            self.widgets.window(unit_window, matches!(self.state.selection.popup, Some(Local::Units(_))))?;
            if let Some(Local::Units(i)) = self.state.selection.popup {
                self.widgets.set(unit_window, GuiWindow::RAISE_NODE, &[unit_window])?;
                let picker = &s.available[i];
                for (name, tip) in [c"icon_fire", c"icon_shock", c"icon_morale", c"icon_tech"].into_iter().zip(&s.unit_headers) {
                    self.icon_tip(unit_window, name, tip)?;
                }
                self.label(unit_window, c"description", &picker.description)?;
                self.local(unit_window, c"back_button", Local::Back)?;
                self.local(unit_window, c"show_outdated_checkbox", Local::Outdated)?;
                let outdated = self.state.selection.outdated;
                if let Some(b) = self.widgets.button(unit_window, c"show_outdated_checkbox")? {
                    self.widgets.button_frame(b, 1 + i32::from(outdated))?
                }
                let rows: Vec<_> = picker.visible_rows(outdated).collect();
                self.list(unit_window, b"domesticpanel_unit_select_list", b"domesticpanel_unit_selection_entry", &rows, |pass, row, item| {
                    if let Some(label) = pass.widgets.label(row, c"name")? {
                        pass.widgets.text(label, item.name.as_bytes())?;
                        pass.tips.tip(label.0, &item.selection);
                    }
                    pass.label(row, c"level_required", &item.required)?;
                    pass.label_tip(row, c"level_required", &item.level_tip)?;
                    let names = [c"fire_offensive", c"fire_defensive", c"shock_offensive", c"shock_defensive", c"morale_offensive", c"morale_defensive"];
                    for (name, pip) in names.into_iter().zip(&item.pips) {
                        if let Some(icon) = pass.widgets.icon(row, name)? {
                            pass.widgets.frame(FrameTarget::Icon(icon), pip.frame)?;
                            pass.tips.tip(icon.0, &pip.tooltip);
                        }
                    }
                    pass.command(row, c"unit_selection_button", &item.selection)
                })?;
            }
        }
        self.command(root, c"mothball_all", &s.forts.mothball)?;
        self.command(root, c"activate_all", &s.forts.activate)?;
        self.label(root, c"mothball_label", &s.forts.label)?;
        self.label_tip(root, c"mothball_label", &s.forts.active)?;
        self.icon_tip(root, c"mothball_icon", &s.forts.active)?;
        let maintenance = c"automatic_full_maintenance_checkbox";
        self.command(root, maintenance, &s.forts.toggle)?;
        if let Some(button) = self.widgets.button(root, maintenance)? {
            self.widgets.button_frame(button, 1 + i32::from(s.forts.automatic))?;
        }
        self.command(root, c"slacken_button", &s.slacken)?;
        if let Some(b) = self.widgets.button(root, c"slacken_button")? {
            self.widgets.button_frame(b, 1 + i32::from(s.slackening))?
        }
        let prof = self.military_layout(root, page, s.has_drilling)?;
        if prof != 0 {
            if let Some(icon) = self.widgets.icon(prof, c"army_professionalism_progress")? {
                self.widgets.frame(FrameTarget::Icon(icon), s.professionalism_frame)?;
                self.tips.tip(icon.0, &stats.progress);
            }
            self.icon_tip(prof, c"army_professionalism_progress_frame", &stats.progress)?;
            self.icon_tip(prof, c"army_professionalism_icon", &stats.professionalism)?;
        }
        let window = self.widgets.subwindow(root, b"leaderlist_window")?;
        for (name, pool) in [c"army_label", c"navy_label"].into_iter().zip(&s.upkeep) {
            if let Some(label) = self.widgets.label(window, name)? {
                self.widgets.text(label, pool.title.as_bytes())?;
                self.tips.tip(label.0, &pool.tip);
            }
        }
        for (index, name) in [c"icon_leader_fire", c"icon_leader_shock", c"icon_leader_maneuver", c"icon_leader_siege"].into_iter().enumerate() {
            self.local(window, name, Local::SortLeader(index))?;
            if let Some(button) = self.widgets.button(window, name)? {
                self.tips.tip(button.0, &s.leader_headers[index]);
            }
        }
        // The game prepends each leader and favors the right half on ties.
        // A stable descending sort of the country's original order does both.
        let mut leaders: Vec<_> = s.leaders.iter().collect();
        leaders.sort_by_key(|item| std::cmp::Reverse(item.pips[self.state.selection.leader_sort]));
        self.list(window, b"leaderlist", b"leader_list_entry", &leaders, |pass, row, item| {
            pass.label(row, c"leader_name", &item.name)?;
            pass.label(row, c"leader_assignment", &item.assignment)?;
            for name in [c"leader_name", c"leader_assignment"] {
                pass.label_tip(row, name, &item.overview)?;
            }
            if let Some(banner) = pass.widgets.button(row, c"leader_banner2")? {
                pass.bind(banner, Action::LeaderLocation(item.location));
                pass.tips.tip(banner.0, &item.overview);
            }
            if let Some(kind) = pass.widgets.button(row, c"leader_types")? {
                pass.bind(kind, Action::LeaderLocation(item.location));
                pass.widgets.button_frame(kind, item.frame)?;
                pass.tips.tip(kind.0, &item.kind);
            }
            if let Some(icon) = pass.widgets.icon(row, c"leader_personality")? {
                pass.widgets.scripted(icon.0, item.personality.is_some())?;
                if let Some(personality) = &item.personality {
                    crate::drawing::panels::development::icons::texture(&pass.widgets, icon.0, personality.texture.as_bytes())?;
                    pass.tips.tip(icon.0, &personality.tip);
                }
            }
            pass.frame(row, c"leader_gender", if item.female { 1 } else { 2 })?;
            pass.icon_tip(row, c"leader_gender", &item.overview)?;
            for (name, value) in [c"leader_fire", c"leader_shock", c"leader_maneuever", c"leader_siege"].into_iter().zip(item.pips) {
                pass.frame(row, name, value + 1)?;
                pass.icon_tip(row, name, &item.overview)?;
            }
            pass.command(row, c"leader_dismiss", &item.dismiss)?;
            pass.command(row, c"leader_detach", &item.detach)
        })?;
        let popup = self.widgets.m.ptr(page + DOCTRINES)?;
        if let Some(button) = self.widgets.button(root, c"naval_doctrine_button")? {
            self.widgets.scripted(button.0, s.doctrines.frame.is_some())?;
            if let Some(frame) = s.doctrines.frame {
                self.widgets.button_frame(button, frame)?;
                self.widgets.enabled(button, popup != 0 && s.doctrines.enabled)?;
                self.tips.tip(button.0, &s.doctrines.tip);
                if popup != 0 && s.doctrines.enabled {
                    self.bind(button, Action::Local(Local::Doctrine));
                }
            }
        }
        if popup != 0 {
            let show = s.doctrines.enabled && self.state.selection.popup == Some(Local::Doctrine);
            self.widgets.window(popup, show)?;
            if show {
                self.widgets.set(popup, GuiWindow::RAISE_NODE, &[popup])?;
                self.local(popup, c"back_button", Local::Back)?;
                self.list(
                    popup,
                    b"domesticpanel_naval_doctrine_select_list",
                    b"domesticpanel_naval_doctrine_selection_entry",
                    &s.doctrines.rows,
                    |pass, row, item| {
                        if let Some(button) = pass.widgets.button(row, c"naval_doctrine_selection_button")? {
                            pass.widgets.button_frame(button, item.frame)?;
                        }
                        pass.command(row, c"naval_doctrine_selection_button", &item.choice)
                    },
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{conversion_time, policy_slots, stability_frame, stability_position, Command, Core, CoreColumn, CoreSort, GameText, RowKey};

    #[test]
    fn a_claim_takes_precedence_over_the_incumbents_capital() {
        use super::{defender_action, Action, ConfirmPrompt, ProvinceId, Tag};
        use eu4_harmony_core_world::domain::internal::faith::{Claim, Defender};
        let id = ProvinceId::new(183).unwrap();
        let holder = Some(Tag(1));
        let order = Command::ClaimDefender { religion: 3, holder };
        let prompt = ConfirmPrompt { title: GameText::empty(), body: GameText::empty() };
        let mut defender = Defender {
            holder,
            capital: Some(id),
            tier: None,
            claim: Default::default(),
            confirmation: Some(Box::new(Claim { order: order.clone(), prompt: prompt.clone() })),
        };
        assert!(defender_action(&defender) == Some(Action::Confirm(order.clone(), prompt)));
        assert_ne!(order, Command::ClaimDefender { religion: 3, holder: Some(Tag(2)) });
        defender.confirmation = None;
        assert!(defender_action(&defender) == Some(Action::Center(id)));
        defender.capital = None;
        assert!(defender_action(&defender).is_none());
    }

    #[test]
    fn religion_icon_uses_the_gui_anchor_unless_it_has_the_header_to_itself() {
        use super::{faith_icon_position, GuiPos};
        let anchor = GuiPos::new(-11, 91);
        for flags in 0..8 {
            let position = faith_icon_position(anchor, flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
            assert_eq!(position, if flags == 0 { GuiPos::new(51, 91) } else { anchor });
        }
    }

    #[test]
    fn stability_positions_start_at_the_original_anchor_and_shift_only_x_per_step() {
        use super::GuiPos;
        let marker = GuiPos::new(7, 11);
        let label = GuiPos::new(-3, 20);
        let movement = GuiPos::new(17, -2);
        assert_eq!(stability_position(marker, movement, -3), GuiPos::new(-44, 9));
        assert_eq!(stability_position(label, movement, 2), GuiPos::new(31, 18));
        assert_eq!(stability_position(marker, movement, 0), GuiPos::new(7, 9));
    }

    fn core(id: u32, name: &[u8]) -> Core {
        Core {
            id: eu4_harmony_core_world::domain::ProvinceId::new(id).unwrap(),
            owned_index: id as usize,
            name: GameText::from_bytes(name).unwrap().into(),
            culture: Default::default(),
            development: Default::default(),
            development_tip: Default::default(),
            impact: Default::default(),
            impact_tip: Default::default(),
            cost: Default::default(),
            cost_tip: Default::default(),
            build: Default::default(),
            cancel: Default::default(),
            completion: None,
            progress_tip: Default::default(),
            included: false,
            points: 0,
            development_value: 0,
            impact_share: 0,
        }
    }

    #[test]
    fn core_sort_keeps_direction_across_columns_and_reverses_ties_only_on_click() {
        let mut a = core(1, b"A");
        let mut b = core(2, b"B");
        a.culture = b.name.clone();
        b.culture = a.name.clone();
        a.development_value = 9999;
        b.development_value = 10000;
        a.impact_share = -1000;
        b.impact_share = 0;
        let mut sort = CoreSort::default();
        assert!(sort.compare(&a, &b).is_lt());
        sort.select(CoreColumn::Cost);
        assert!(sort.compare(&a, &b).is_gt());
        assert!(sort.compare(&b, &a).is_lt());
        sort.select(CoreColumn::Development);
        assert!(sort.compare(&a, &b).is_gt());
        sort.select(CoreColumn::Development);
        assert!(sort.compare(&a, &b).is_lt());
        sort.select(CoreColumn::Impact);
        assert!(sort.compare(&a, &b).is_lt());
        sort.select(CoreColumn::Culture);
        assert!(sort.compare(&a, &b).is_lt());
        a.points = 10;
        b.points = 9;
        sort.select(CoreColumn::Cost);
        assert!(sort.compare(&a, &b).is_lt());
    }

    #[test]
    fn core_status_compares_eligibility_and_unrounded_progress() {
        let mut eligible = core(1, b"D");
        eligible.build.command = Some(Command::Written(GameText::empty()));
        let mut earlier = core(2, b"B");
        earlier.completion = Some(501);
        let mut later = core(3, b"C");
        later.completion = Some(504);
        let blocked = core(4, b"A");
        let mut rows = [&earlier, &blocked, &later, &eligible];
        let mut sort = CoreSort::default();
        sort.select(CoreColumn::Status);
        rows.sort_unstable_by(|a, b| sort.compare(a, b));
        assert_eq!(rows.map(|row| row.key()), [1, 3, 2, 4]);
        sort.select(CoreColumn::Status);
        rows.sort_unstable_by(|a, b| sort.compare(a, b));
        assert_eq!(rows.map(|row| row.key()), [4, 2, 3, 1]);
    }

    #[test]
    fn stability_bars_round_thirds_and_meet_at_zero() {
        let steps = [-3, -2, -1, 0, 1, 2, 3];
        assert_eq!(steps.map(stability_frame), [0, 0, 0, 0, 33, 67, 100]);
        assert_eq!(steps.map(|step| 100 - stability_frame(-step)), [0, 33, 67, 100, 100, 100, 100]);
    }

    #[test]
    fn conversion_order_keeps_blocked_provinces_in_country_order() {
        let mut items = [(None, 0), (Some(75), 4), (None, -1), (None, 13), (None, -2), (Some(90), 5)];
        items.sort_by_key(|&(p, months)| conversion_time(p, months));
        assert_eq!(items.map(|(_, months)| months), [5, 4, 13, 0, -1, -2]);
    }

    #[test]
    fn policy_slots_preserve_active_policies_above_a_reduced_limit() {
        assert_eq!(policy_slots([3, 4].into_iter(), 1), [3, 4]);
        assert!(policy_slots(std::iter::empty(), 0).is_empty());
        let initial = policy_slots([3].into_iter(), 3);
        let added = policy_slots([3, 4].into_iter(), 3);
        assert_eq!(initial.len(), 3);
        assert_ne!(initial[1], added[1]);
        assert_ne!(initial[1], initial[2]);
        assert_eq!(initial[2], added[2]);
    }
}
