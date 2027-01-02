use super::{pages::field, *};
use crate::lists;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::{
    containers,
    objects::{gui::classes, GuiElement, GuiListBox},
};
use std::collections::BTreeSet;

const BUTTONS: [&CStr; 2] = [c"privilege_button", c"privilege_frame_button"];
const SLIDER_LISTENER_CLASS: usize = 0x1d38610;
const LISTENER_DISPATCH_SLOT: usize = 0x08;
const ENTRY_SIZE_SLOT: usize = 0x28;
const SLIDER_SUBSCRIBE_SLOT: usize = 0x08;
const SLIDER_UNSUBSCRIBE_SLOT: usize = 0x10;
const SLIDER_VALUE_SLOT: usize = 0x20;
const SLIDER_RANGE_SLOT: usize = 0x28;
const SLIDER_SET_VALUE_SLOT: usize = 0x38;
const SLIDER_LOWER_EXTENT_SLOT: usize = 0x60;
const SLIDER_UPPER_EXTENT_SLOT: usize = 0x68;
const SLIDER_LISTENERS: usize = 0x08;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf2bd18, "48 8b 99 c0 01 00 00", "privilege list viewport width").uses(&[GuiListBox::WIDTH]),
        Point::keep(0xf2a294, "48 8d 0d 75 e3 e0 00 49 89 4e 18 4d 89 76 20", "privilege scrollbar listener class").uses(&[SLIDER_LISTENER_CLASS]),
        Point::method(SLIDER_LISTENER_CLASS, LISTENER_DISPATCH_SLOT, 0x836430, "privilege scrollbar listener dispatch"),
    ]
}

#[repr(C)]
struct SliderListener([usize; 7]);

impl SliderListener {
    fn new(m: &Memory, context: usize, callback: extern "C" fn(usize)) -> Self {
        Self([m.at(SLIDER_LISTENER_CLASS), context, callback as *const () as usize, 0, 0, 0, 0])
    }

    fn addr(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }
}

struct PrivilegeScrollbarLink {
    memory_base: usize,
    scrollbar: usize,
    list: usize,
    list_scrollbar: usize,
    configured: Option<(usize, usize)>,
    from_scrollbar: SliderListener,
    from_list: SliderListener,
}

impl PrivilegeScrollbarLink {
    fn unsubscribe(&self, m: &Memory, row_root: usize) {
        if m.ptr(row_root) != Ok(m.at(classes::WINDOW)) || m.u8(row_root + GuiWindow::DEAD) != Ok(0) {
            return;
        }
        for (bar, listener) in [(self.scrollbar, self.from_scrollbar.addr()), (self.list_scrollbar, self.from_list.addr())] {
            if bar != 0 && m.ptr(bar) == Ok(m.at(classes::SCROLLBAR)) && m.u8(bar + GuiElement::DEAD) == Ok(0) {
                let slider = bar + lists::SLIDER;
                if let Some(unsub) = m.vslot(slider, SLIDER_UNSUBSCRIBE_SLOT).ok().filter(|&f| f != 0) {
                    let _ = m.call(unsub, &[slider, listener]);
                }
            }
        }
    }
}

#[derive(Default)]
pub(super) struct PrivilegeScrollbars(BTreeMap<usize, Box<PrivilegeScrollbarLink>>);

impl PrivilegeScrollbars {
    pub(super) fn retire(&mut self, m: &Memory, live: bool) {
        let links = std::mem::take(&mut self.0);
        if live && panels::on_gui_thread() {
            for (row_root, link) in links {
                link.unsubscribe(m, row_root);
            }
        }
    }

    pub(super) fn retain_active(&mut self, m: &Memory, active_rows: &BTreeSet<usize>) {
        let stale: Vec<usize> = self.0.keys().copied().filter(|k| !active_rows.contains(k)).collect();
        for row_root in stale {
            if let Some(link) = self.0.remove(&row_root) {
                if panels::on_gui_thread() {
                    link.unsubscribe(m, row_root);
                }
            }
        }
    }

    fn bind(&mut self, w: &WidgetPass, row_root: usize, scrollbar: usize, list: usize) -> Result<&mut PrivilegeScrollbarLink> {
        let m = w.m;
        let list_bar = if list != 0 { m.ptr(list + lists::SCROLLBAR)? } else { 0 };
        let list_scrollbar = if list_bar != 0 && m.ptr(list_bar)? == m.at(classes::SCROLLBAR) { list_bar } else { 0 };
        let needs_rebuild = self.0.get(&row_root).is_none_or(|link| link.scrollbar != scrollbar || link.list != list || link.list_scrollbar != list_scrollbar);
        if needs_rebuild {
            if let Some(old) = self.0.remove(&row_root) {
                old.unsubscribe(m, row_root);
            }
            let link = Box::new(PrivilegeScrollbarLink {
                memory_base: m.base,
                scrollbar,
                list,
                list_scrollbar,
                configured: None,
                from_scrollbar: SliderListener::new(m, row_root, on_privilege_scrollbar_changed),
                from_list: SliderListener::new(m, row_root, on_privilege_list_scrolled),
            });
            self.0.insert(row_root, link);
        }
        let link = self.0.get_mut(&row_root).unwrap();
        for (bar, listener) in [(link.scrollbar, link.from_scrollbar.addr()), (link.list_scrollbar, link.from_list.addr())] {
            if bar == 0 {
                continue;
            }
            let slider = bar + lists::SLIDER;
            if w.m.vslot(slider, SLIDER_SUBSCRIBE_SLOT)? != 0 && !containers::items(m, slider + SLIDER_LISTENERS, 64)?.contains(&listener) {
                w.call(slider, SLIDER_SUBSCRIBE_SLOT, &[slider, listener])?;
            }
        }
        Ok(link)
    }
}

fn read_slider_f32(m: &Memory, slider: usize) -> Result<f32> {
    let method = m.vslot(slider, SLIDER_VALUE_SLOT)?;
    if method == 0 {
        return Err("missing scrollbar value getter".into());
    }
    let get: unsafe extern "C" fn(usize) -> f32 = unsafe { std::mem::transmute(method) };
    Ok(unsafe { get(slider) })
}

fn write_slider_f32(m: &Memory, slider: usize, value: f32, notify: bool) -> Result<()> {
    let method = m.vslot(slider, SLIDER_SET_VALUE_SLOT)?;
    if method == 0 {
        return Err("missing scrollbar value setter".into());
    }
    let set: unsafe extern "C" fn(usize, f32, usize, u8) = unsafe { std::mem::transmute(method) };
    unsafe { set(slider, value, 0, u8::from(notify)) };
    Ok(())
}

fn sync_list_from_scrollbar(m: &Memory, row_root: usize, scrollbar: usize, list: usize) -> Result<()> {
    if m.ptr(row_root)? != m.at(classes::WINDOW)
        || m.u8(row_root + GuiWindow::DEAD)? != 0
        || m.ptr(scrollbar)? != m.at(classes::SCROLLBAR)
        || m.ptr(list)? != m.at(classes::LIST_BOX)
    {
        return Ok(());
    }
    let val = read_slider_f32(m, scrollbar + lists::SLIDER)?;
    let list_bar = m.ptr(list + lists::SCROLLBAR)?;
    if list_bar != 0 && m.ptr(list_bar)? == m.at(classes::SCROLLBAR) && val > -1.0 {
        write_slider_f32(m, list_bar + lists::SLIDER, val, true)?;
        crate::host().bump_gui_reuse_epoch();
    }
    Ok(())
}

fn sync_scrollbar_from_list(m: &Memory, row_root: usize, scrollbar: usize, list: usize) -> Result<()> {
    if m.ptr(row_root)? != m.at(classes::WINDOW)
        || m.u8(row_root + GuiWindow::DEAD)? != 0
        || m.ptr(scrollbar)? != m.at(classes::SCROLLBAR)
        || m.ptr(list)? != m.at(classes::LIST_BOX)
    {
        return Ok(());
    }
    let list_bar = m.ptr(list + lists::SCROLLBAR)?;
    let val = if list_bar != 0 && m.ptr(list_bar)? == m.at(classes::SCROLLBAR) { read_slider_f32(m, list_bar + lists::SLIDER)? } else { -1.0 };
    write_slider_f32(m, scrollbar + lists::SLIDER, val, false)?;
    crate::host().bump_gui_reuse_epoch();
    Ok(())
}

#[called_by_game]
extern "C" fn on_privilege_scrollbar_changed(row_root: usize) {
    if !panels::on_gui_thread() {
        return;
    }
    let targets = super::DISPLAYS.with_borrow(|pages| {
        let link = pages.get(&13)?.scrollbars.0.get(&row_root)?;
        Some((Memory { base: link.memory_base }, link.scrollbar, link.list))
    });
    if let Some((m, scrollbar, list)) = targets {
        let _ = sync_list_from_scrollbar(&m, row_root, scrollbar, list);
    }
}

#[called_by_game]
extern "C" fn on_privilege_list_scrolled(row_root: usize) {
    if !panels::on_gui_thread() {
        return;
    }
    let targets = super::DISPLAYS.with_borrow(|pages| {
        let link = pages.get(&13)?.scrollbars.0.get(&row_root)?;
        Some((Memory { base: link.memory_base }, link.scrollbar, link.list))
    });
    if let Some((m, scrollbar, list)) = targets {
        let _ = sync_scrollbar_from_list(&m, row_root, scrollbar, list);
    }
}

fn privilege_list_capacity(w: &WidgetPass, list: usize) -> Result<usize> {
    if list == 0 {
        return Ok(0);
    }
    let list_width = w.m.i32(list + GuiListBox::WIDTH)?;
    if list_width <= 0 {
        return Ok(0);
    }
    let first_node = w.m.ptr(list + GuiListBox::ROWS)?;
    if first_node == 0 {
        return Ok(0);
    }
    let iface = w.m.ptr(first_node)?;
    if iface == 0 || w.m.vslot(iface, ENTRY_SIZE_SLOT)? == 0 {
        return Ok(0);
    }
    let mut scratch = [0i32; 2];
    let out = w.call(iface, ENTRY_SIZE_SLOT, &[iface, scratch.as_mut_ptr() as usize])?;
    let entry_width = if out != 0 { w.m.i32(out)? } else { scratch[0] };
    Ok(if entry_width > 0 { (list_width / entry_width) as usize } else { 0 })
}

impl View<'_, '_> {
    pub(super) fn granted(&mut self, estate: &data::Estate, manage: &GameText, scrollbars: &mut PrivilegeScrollbars) -> Result<()> {
        let granted: Vec<_> = estate.privileges.iter().filter(|p| p.granted).collect();
        let total_rows = granted.len() + 1;
        let keys = granted.iter().map(|p| p.id).chain([usize::MAX]);
        self.list(b"privileges_list", b"estate_privilege_item", keys, |row, i| {
            for name in BUTTONS {
                let image = name == BUTTONS[0];
                if let Some(p) = granted.get(i) {
                    let mut button = ButtonNode::action(name, Some(&p.action));
                    if image {
                        button = button.sprite(p.sprite.as_bytes());
                    }
                    if !p.granted_tip.is_empty() {
                        button = button.tip(&p.granted_tip);
                    }
                    row.button(button)?;
                } else {
                    // The frame supplies the plus sign. Keep both receivers.
                    let mut button = ButtonNode::local(name, Local::Toggle(Menu::Privileges(estate.id)), manage);
                    button.covered = image;
                    row.button(button)?;
                }
            }
            Ok(())
        })?;
        self.sync_privileges_scrollbar(scrollbars, total_rows)
    }

    fn sync_privileges_scrollbar(&mut self, scrollbars: &mut PrivilegeScrollbars, total_rows: usize) -> Result<()> {
        let root = self.window().addr();
        let w = self.widgets();
        let scrollbar = w.scrollbar(root, b"privileges_scrollbar")?;
        if scrollbar == 0 {
            return Ok(());
        }
        let raw_list = w.listbox(root, b"privileges_list")?;
        let list = if raw_list != 0 && w.m.ptr(raw_list)? == w.m.at(classes::LIST_BOX) { raw_list } else { 0 };
        let capacity = privilege_list_capacity(w, list)?;
        let link = scrollbars.bind(w, root, scrollbar, list)?;
        if list != 0 && capacity > 0 && total_rows > capacity {
            w.visible(scrollbar, true)?;
            if link.configured != Some((total_rows, capacity)) {
                let slider = scrollbar + lists::SLIDER;
                let max_val = ((total_rows - capacity) * 1000) as i32;
                let range: [i32; 4] = [0, max_val, 1000, max_val / 1000 + 1];
                w.set(slider, SLIDER_RANGE_SLOT, &[slider, range.as_ptr() as usize])?;
                let lower = 0i32;
                w.set(slider, SLIDER_LOWER_EXTENT_SLOT, &[slider, std::ptr::from_ref(&lower) as usize])?;
                let upper = (total_rows * 1000) as i32;
                w.set(slider, SLIDER_UPPER_EXTENT_SLOT, &[slider, std::ptr::from_ref(&upper) as usize])?;
                link.configured = Some((total_rows, capacity));
            }
            let list_bar = link.list_scrollbar;
            if list_bar != 0 && w.m.vslot(list_bar + lists::SLIDER, SLIDER_VALUE_SLOT)? != 0 && w.m.vslot(scrollbar + lists::SLIDER, SLIDER_VALUE_SLOT)? != 0 {
                let target = read_slider_f32(w.m, list_bar + lists::SLIDER)?;
                let current = read_slider_f32(w.m, scrollbar + lists::SLIDER)?;
                if (target - current).abs() > 0.5 {
                    write_slider_f32(w.m, scrollbar + lists::SLIDER, target, false)?;
                    w.changed.set(true);
                }
            }
        } else {
            link.configured = None;
            w.visible(scrollbar, false)?;
        }
        Ok(())
    }
    fn impact(&mut self, key: &str, impact: &data::Impact, write_static_text: bool) -> Result<()> {
        let Some(mut entry) = self.subwindow(format!("{key}_entry").as_bytes(), None)? else { return Ok(()) };
        let tip = &impact.tooltip;
        entry.window_tip(tip);
        entry.field(LabelNode::new(&field(key)?, write_static_text.then_some(impact.value.as_bytes()), tip))?;
        entry.image(IconNode::new(&field(&format!("{key}_entry_background"))?, tip))?;
        let texture = (!impact.texture.is_empty()).then_some(impact.texture.as_bytes());
        entry.image(IconNode::new(&field(&format!("{key}_icon"))?, tip).texture(texture))?;
        Ok(())
    }
    pub(super) fn picker(
        &mut self,
        idler: usize,
        c: &data::Estates,
        menu: Subpanel<Menu>,
        picker_populated: &mut Option<(HostWindowId, usize, Vec<usize>)>,
    ) -> Result<()> {
        let picker = self.memory().ptr(idler + PICKER)?;
        if picker == 0 {
            *picker_populated = None;
            return Ok(());
        }
        let window = GuiWindow::from_addr(self.memory().ptr(picker + PICKER_ROOT)?);
        let selected = c.estates.iter().find(|e| menu.is_open(Menu::Privileges(e.id)));
        let Some((mut window, estate)) = self.external_popup(window, selected.is_some())?.zip(selected) else {
            *picker_populated = None;
            return Ok(());
        };
        let picker_host = HostWindowId::from_addr(window.window().addr());
        window.label(c"header_label", &c.picker_title)?;
        window.label(c"label", &estate.picker_subtitle)?;
        window.local(c"close_button", Local::Close, TipSpec::Empty)?;
        let available: Vec<_> = estate.privileges.iter().filter_map(|p| Some((p, p.picker.as_ref()?))).collect();
        let current_ids: Vec<usize> = available.iter().map(|(p, _)| p.id).collect();
        let write_static_text =
            !picker_populated.as_ref().is_some_and(|(host, est_id, ids)| *host == picker_host && *est_id == estate.id && *ids == current_ids);
        window.list(b"privileges_listbox", b"estate_privilege_entry", current_ids.iter().copied(), |row, i| {
            let (p, item) = available[i];
            row.window_tip(&item.description);
            row.image(IconNode::new(c"title_banner", &item.description))?;
            for (key, value, delayed) in [
                (c"title", &item.title, &GameText::empty()),
                (c"cooldown", &item.cooldown, &GameText::empty()),
                (c"modifiers", &item.modifiers, &item.modifiers),
                (c"effects", &item.effects, &item.effects),
            ] {
                row.field(LabelNode::new(key, write_static_text.then_some(value.as_bytes()), (&item.description, delayed)))?;
            }
            for name in BUTTONS {
                let mut button = ButtonNode::action(name, Some(&item.action)).show(Visibility::Keep);
                if name == BUTTONS[0] {
                    button = button.sprite(p.sprite.as_bytes());
                }
                row.button(button)?;
            }
            for (key, impact) in ["loyalty", "influence", "landshare", "max_absolutism"].into_iter().zip(&item.impacts) {
                row.impact(key, impact, write_static_text)?;
            }
            Ok(())
        })?;
        *picker_populated = Some((picker_host, estate.id, current_ids));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn privileges_scrollbar_hides_within_capacity_and_configures_range_and_sync_on_overflow() {
        extern "C" fn show_bar(bar: usize) {
            Memory { base: 0 }.write(bar + GuiElement::VISIBLE, &[1]).unwrap();
        }
        extern "C" fn hide_bar(bar: usize) {
            Memory { base: 0 }.write(bar + GuiElement::VISIBLE, &[0]).unwrap();
        }
        extern "C" fn find_scrollbar(win: usize, _key: usize) -> usize {
            Memory { base: 0 }.ptr(win + 8).unwrap()
        }
        extern "C" fn find_listbox(win: usize, _key: usize) -> usize {
            Memory { base: 0 }.ptr(win + 16).unwrap()
        }
        extern "C" fn entry_size(_iface: usize, out: *mut [i32; 2]) -> *mut [i32; 2] {
            unsafe { out.write([52, 52]) };
            out
        }
        extern "C" fn subscribe(slider: usize, listener: usize) {
            let m = Memory { base: 0 };
            let node = slider + 0x80;
            m.write(node, &listener.to_le_bytes()).unwrap();
            m.write(node + 0x10, &0usize.to_le_bytes()).unwrap();
            m.write(slider + SLIDER_LISTENERS, &node.to_le_bytes()).unwrap();
            m.write(slider + SLIDER_LISTENERS + 0x18, &1i32.to_le_bytes()).unwrap();
        }
        extern "C" fn unsubscribe(slider: usize, _listener: usize) {
            let m = Memory { base: 0 };
            m.write(slider + SLIDER_LISTENERS, &0usize.to_le_bytes()).unwrap();
            m.write(slider + SLIDER_LISTENERS + 0x18, &0i32.to_le_bytes()).unwrap();
        }
        extern "C" fn get_val(slider: usize) -> f32 {
            f32::from_bits(Memory { base: 0 }.u32(slider + lists::VALUE).unwrap())
        }
        extern "C" fn set_val(slider: usize, val: f32, _: usize, notify: u8) {
            let m = Memory { base: 0 };
            m.write(slider + lists::VALUE, &val.to_bits().to_le_bytes()).unwrap();
            if notify != 0 {
                let node = m.ptr(slider + SLIDER_LISTENERS).unwrap();
                if node != 0 {
                    let listener = m.ptr(node).unwrap();
                    let cb = m.ptr(listener + 0x10).unwrap();
                    let ctx = m.ptr(listener + 0x08).unwrap();
                    let f: extern "C" fn(usize) = unsafe { std::mem::transmute(cb) };
                    f(ctx);
                }
            }
        }
        extern "C" fn set_range(slider: usize, range: *const [i32; 4]) {
            let r = unsafe { *range };
            let m = Memory { base: 0 };
            for (i, v) in r.into_iter().enumerate() {
                m.write(slider + 0x40 + i * 4, &v.to_le_bytes()).unwrap();
            }
        }
        extern "C" fn set_lower(slider: usize, v: *const i32) {
            Memory { base: 0 }.write(slider + 0x50, &unsafe { *v }.to_le_bytes()).unwrap();
        }
        extern "C" fn set_upper(slider: usize, v: *const i32) {
            Memory { base: 0 }.write(slider + 0x54, &unsafe { *v }.to_le_bytes()).unwrap();
        }

        let _guard = panels::test_publication_lock();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .u64(classes::SCROLLBAR + GuiElement::SHOW, show_bar as *const () as u64)
            .u64(classes::SCROLLBAR + GuiElement::HIDE, hide_bar as *const () as u64)
            .u64(classes::WINDOW + GuiWindow::FIND_SCROLLBAR, find_scrollbar as *const () as u64)
            .u64(classes::WINDOW + GuiWindow::FIND_LIST_BOX, find_listbox as *const () as u64)
            .u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, 0x1000);
        let slider_vtbl = Object::new(0x70)
            .u64(SLIDER_SUBSCRIBE_SLOT, subscribe as *const () as u64)
            .u64(SLIDER_UNSUBSCRIBE_SLOT, unsubscribe as *const () as u64)
            .u64(SLIDER_VALUE_SLOT, get_val as *const () as u64)
            .u64(SLIDER_RANGE_SLOT, set_range as *const () as u64)
            .u64(SLIDER_SET_VALUE_SLOT, set_val as *const () as u64)
            .u64(SLIDER_LOWER_EXTENT_SLOT, set_lower as *const () as u64)
            .u64(SLIDER_UPPER_EXTENT_SLOT, set_upper as *const () as u64);
        let make_bar = |visible: u8| {
            let bar = Object::new(0x600).u64(0, m.at(classes::SCROLLBAR) as u64).u8(GuiElement::VISIBLE, visible);
            bar.set(lists::SLIDER, &slider_vtbl.at().to_le_bytes());
            bar
        };
        // Simulate `CWindow::Show` leaving `privileges_scrollbar` visible (`+0xc5 == 1`).
        let bar = make_bar(1);
        let list_bar = make_bar(0);
        let entry_vtbl = Object::new(0x40).u64(ENTRY_SIZE_SLOT, entry_size as *const () as u64);
        let entry_iface = Object::new(0x20).u64(0, entry_vtbl.at() as u64);
        let first_node = Object::new(0x20).u64(0, entry_iface.at() as u64);
        // `312 / 52 = 6` visible privilege slots.
        let list = Object::new(0x220)
            .u64(0, m.at(classes::LIST_BOX) as u64)
            .i32(GuiListBox::WIDTH, 312)
            .u64(GuiListBox::ROWS, first_node.at() as u64)
            .u64(lists::SCROLLBAR, list_bar.at() as u64);
        let row_win = Object::new(0xa80).u64(0, m.at(classes::WINDOW) as u64).u64(8, bar.at() as u64).u64(16, list.at() as u64);

        let root_ctx = panels::panel_bus().install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap().root();
        let _ = panels::panel_bus().publish_initial(panels::publication::Revision::new(1), |_| Ok(())).unwrap();
        let _gui_guard = panels::GuiPassGuard::enter(m, None);
        let mut display = super::super::Display::default();
        display.attach(m, HostWindowId::from_addr(row_win.at()), root_ctx);
        let pass = WidgetPass::new(m, &|| true);

        // 4 items <= capacity 6 -> `privileges_scrollbar` must hide immediately.
        {
            let mut view = display.canvas.begin_pass(&pass, IdlerId::from_addr(1)).unwrap();
            view.sync_privileges_scrollbar(&mut display.scrollbars, 4).unwrap();
        }
        assert_eq!(m.u8(bar.at() + GuiElement::VISIBLE), Ok(0));

        // 8 items > capacity 6 -> `privileges_scrollbar` shows with range `[0, 2000, 1000, 3]` and upper extent `8000`.
        {
            let mut view = display.canvas.begin_pass(&pass, IdlerId::from_addr(1)).unwrap();
            view.sync_privileges_scrollbar(&mut display.scrollbars, 8).unwrap();
        }
        assert_eq!(m.u8(bar.at() + GuiElement::VISIBLE), Ok(1));
        let bar_slider = bar.at() + lists::SLIDER;
        assert_eq!(m.i32(bar_slider + 0x40), Ok(0));
        assert_eq!(m.i32(bar_slider + 0x44), Ok(2000));
        assert_eq!(m.i32(bar_slider + 0x48), Ok(1000));
        assert_eq!(m.i32(bar_slider + 0x4c), Ok(3));
        assert_eq!(m.i32(bar_slider + 0x54), Ok(8000));

        // Moving `privileges_scrollbar` propagates to `privileges_list`'s internal scrollbar.
        super::super::DISPLAYS.with_borrow_mut(|pages| pages.insert(13, display));
        set_val(bar_slider, 1000.0, 0, 1);
        assert_eq!(get_val(list_bar.at() + lists::SLIDER), 1000.0);

        // Revoking privileges back down to 6 hides `privileges_scrollbar` again.
        let mut display = super::super::DISPLAYS.with_borrow_mut(|pages| pages.remove(&13)).unwrap();
        {
            let mut view = display.canvas.begin_pass(&pass, IdlerId::from_addr(1)).unwrap();
            view.sync_privileges_scrollbar(&mut display.scrollbars, 6).unwrap();
        }
        assert_eq!(m.u8(bar.at() + GuiElement::VISIBLE), Ok(0));
        display.retire(m, true);
    }

    #[test]
    fn granted_privileges_stay_disabled_in_picker_even_when_revocation_is_enabled() {
        let revoke_cmd = data::Command::Written(GameText::from_bytes("revoke_privilege={}").unwrap());
        let grant_cmd = data::Command::Written(GameText::from_bytes("grant_privilege={}").unwrap());
        let slot_revoke = data::Action::new(true, GameText::from_bytes("Revoke").unwrap(), revoke_cmd.clone())
            .confirmed(GameText::from_bytes("Confirm Revoke").unwrap(), GameText::from_bytes("Body").unwrap());
        let picker_grant_disabled = data::Action::new(false, GameText::from_bytes("Already granted").unwrap(), grant_cmd.clone());
        let privilege = data::Privilege {
            id: 7,
            name: GameText::from_bytes("Land Rights").unwrap(),
            sprite: GameText::from_bytes("GFX_privilege").unwrap(),
            action: slot_revoke,
            granted_tip: data::Tip::default(),
            granted: true,
            picker: Some(Box::new(data::PickerRow {
                title: GameText::from_bytes("Land Rights").unwrap(),
                description: GameText::from_bytes("Desc").unwrap(),
                modifiers: GameText::empty(),
                effects: GameText::empty(),
                cooldown: GameText::empty(),
                action: picker_grant_disabled,
                impacts: std::array::from_fn(|_| data::Impact { value: GameText::empty(), tooltip: GameText::empty(), texture: GameText::empty() }),
            })),
        };
        assert!(matches!(privilege.action.click(), Click::Action { enabled: true, intent: Intent::Prompt(c, _) } if c == revoke_cmd));
        let picker_row = privilege.picker.as_ref().unwrap();
        assert!(matches!(picker_row.action.click(), Click::Action { enabled: false, intent: Intent::Order(c) } if c == grant_cmd));
    }
}
