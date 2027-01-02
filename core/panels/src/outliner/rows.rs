//! Native row ownership and scroll restoration for the outliner.
use super::super::widgets::FrameTarget;
use super::*;
#[cfg(test)]
use crate::host::PanelBus as _;
use OutlinerCategory::*;

impl Identity {
    pub(super) fn template(self) -> &'static [u8] {
        let Self::Item(key) = self else { return b"outliner_header_entry" };
        match key.category {
            Provinces | Colonies => b"outliner_province_entry",
            Sieges | EnemySieges => b"outliner_siege_entry",
            Combats | NavalCombat => b"outliner_combat_entry",
            ArmyRecruitments => b"outliner_buildarmy_entry",
            NavyRecruitments => b"outliner_buildnavy_entry",
            ColonistsEnroute => b"outliner_buildcolony_entry",
            MerchantConstructions => b"outliner_merchant_entry",
            Armies | Navies => b"outliner_unit_entry",
            DisabledAlerts => b"outliner_disabled_alert_entry",
            _ => b"outliner_standard_entry",
        }
    }
}

fn create(pass: &WidgetPass, list: usize, manager: usize, identity: Identity) -> Result<Entry> {
    let m = pass.m;
    let header = matches!(identity, Identity::Header(_));
    let template = identity.template();
    let row = lists::create(pass, manager, template)?;
    let root = row.root.addr();
    let entry = row.entry.addr();
    if let Err(error) = functions::LIST_ADD.call(m, [list, entry, 0]) {
        lists::destroy(m, entry);
        return Err(error);
    }
    let button = if header { 0 } else { pass.button(root, c"outliner_standard")?.map_or(0, |b| b.0) };
    Ok(Entry {
        native: entry,
        root,
        position: 0,
        identity,
        button,
        text: None,
        value: None,
        unit_initialized: false,
        frame: None,
        lifetime: panel_bus().next_binding_lifetime(),
        action: None,
    })
}

/// Vanilla unit-row constructors (`0x12b1580` for armies, `0x12b3bb0` for
/// navies) write the bare numeric strength/ship count before calling their
/// respective update methods (`0x12b30c0`, `0x12b5870`), which skip rewriting
/// `info_text` until a status flag is active or the row's cached numbers or
/// flags change in place on a subsequent update.
fn initial_unit_display(category: OutlinerCategory, info: &[u8]) -> Option<&[u8]> {
    match category {
        Armies => {
            let base = info.strip_suffix(b"\xa3building_to_unit ").unwrap_or(info);
            let bare = base.strip_suffix(b" ")?;
            (!bare.contains(&0xa7) && !bare.contains(&0xa3)).then_some(bare)
        }
        Navies => {
            let bare = info.strip_suffix(b"\xa7! ")?;
            (!bare.is_empty() && bare.iter().all(u8::is_ascii_digit)).then_some(bare)
        }
        _ => None,
    }
}

impl Entry {
    pub(super) fn update(&mut self, pass: &WidgetPass, want: &Desired<'_>) -> Result<()> {
        let m = pass.m;
        self.position = want.position;
        let action = want.row.map(|r| r.left);
        if self.identity != want.identity {
            self.unit_initialized = false;
        }
        if self.identity != want.identity || self.action != action {
            self.lifetime = panel_bus().next_binding_lifetime();
            self.action = action;
            self.identity = want.identity;
        }
        pass.update_text(
            self.text.as_ref() == Some(want.title),
            want.title.as_bytes(),
            || pass.row_label(self.root, c"entry_text"),
            || self.text = Some(want.title.clone()),
        )?;
        if let Some(row) = want.row {
            let province = matches!(row.key.category, Provinces | Colonies);
            let shown = if !self.unit_initialized {
                initial_unit_display(row.key.category, row.info.as_bytes()).unwrap_or(row.info.as_bytes())
            } else {
                row.info.as_bytes()
            };
            pass.update_text(
                self.unit_initialized && self.value.as_ref() == Some(&row.info),
                shown,
                || pass.row_label(self.root, if province { c"occupied" } else { c"info_text" }),
                || {
                    self.value = Some(row.info.clone());
                    self.unit_initialized = true;
                },
            )?;
            if self.frame != Some(row.frame) {
                let icon = match row.key.category {
                    Armies | Navies | MerchantConstructions | ColonistsEnroute => Some(c"action"),
                    ArmyRecruitments | NavyRecruitments => Some(c"unit_type"),
                    Provinces | Colonies => Some(c"siege"),
                    Sieges | EnemySieges | Combats | NavalCombat | DisabledAlerts => None,
                    _ => Some(c"action"),
                };
                if let Some(name) = icon {
                    if let Some(icon) = pass.icon(self.root, name)? {
                        // Frame zero is a visible empty merchant action. An idle
                        // unit instead hides the first frame across list layouts.
                        let show = row.frame != 0 || row.key.category == MerchantConstructions;
                        pass.frame(FrameTarget::Icon(icon), if show { row.frame.into() } else { 1 })?;
                        pass.row_scripted(self.root, icon.0, show)?;
                    }
                }
                self.frame = Some(row.frame);
            }
            if self.button != 0 {
                let enabled = u8::from(row.right.is_some());
                if m.u8(self.button + RIGHT_CLICK)? != enabled {
                    m.write(self.button + RIGHT_CLICK, &[enabled])?;
                }
            }
        }
        Ok(())
    }
}

// While detached, the list owns no entries. Re-add by identity and run
// the deleting destructor on the same secondary interface as 0x152df00
// for every row that disappeared, even if creating a later row fails.
struct Detached<'a> {
    m: &'a Memory,
    rows: HashMap<Identity, Entry>,
}
impl Drop for Detached<'_> {
    fn drop(&mut self) {
        for row in self.rows.values() {
            lists::destroy(self.m, row.native);
        }
    }
}

fn resize(pass: &WidgetPass, owner: usize, list: usize, total: i32) -> Result<()> {
    let m = pass.m;
    pass.check()?;
    let limit = m.i32(owner + MAX_HEIGHT)?;
    let height = total.min(limit);
    let mut size = [0i32; 2];
    CONTENT_SIZE.call(m, [list, size.as_mut_ptr() as usize])?;
    pass.check()?;
    RESIZE.call(m, [list, size[0] as u32 as usize | ((height as u32 as usize) << 32)])?;
    pass.check()?;
    let footer = m.ptr(owner + FOOTER)?;
    if footer != 0 {
        let element = list + GuiListBox::ELEMENT;
        let mut pos = [0i32; 2];
        pass.call(element, LIST_POSITION, &[element, pos.as_mut_ptr() as usize])?;
        // Relink overlaps the footer only when the list reaches its limit.
        let y = pos[1].wrapping_add(height).wrapping_sub(if total < limit { 0 } else { 6 });
        MOVE_FOOTER.call(m, [footer, crate::reconciler::packed(GuiPos::new(0, y))])?;
        pass.set(footer, REFRESH_FOOTER, &[footer])?;
    }
    Ok(())
}

pub(super) fn apply(m: &Memory, owner: usize, list: usize, manager: usize, root: PublicationRoot, wanted: Vec<Desired<'_>>) -> Result<()> {
    reconcile(m, owner, list, root, wanted, |pass, id| create(pass, list, manager, id))
}

fn reconcile(
    m: &Memory,
    owner: usize,
    list: usize,
    root: PublicationRoot,
    wanted: Vec<Desired<'_>>,
    mut insert: impl FnMut(&WidgetPass, Identity) -> Result<Entry>,
) -> Result<()> {
    let mut display = DISPLAY.take();
    let same = list == display.list && OWNED.load(Ordering::Acquire) == list && display.root.is_some_and(|old| old.same_context(&root));
    let rebuild = !same
        || display.entries.len() != wanted.len()
        || display.entries.iter().zip(&wanted).any(|(entry, w)| entry.identity.template() != w.identity.template());
    let generation = super::super::actions::generation();
    let current = || super::super::actions::generation() == generation;
    let valid = || OWNED.load(Ordering::Acquire) == list && current();
    let pass = WidgetPass::new(m, &valid);
    if rebuild {
        let position = lists::scroll_position(m, list)?;
        let mut detached = Detached { m, rows: HashMap::new() };
        if same {
            // Our detach must bypass EMPTY's normal teardown behavior.
            OWNED.store(0, Ordering::Release);
            let result = DETACH.call(m, [list]);
            OWNED.store(list, Ordering::Release);
            result?;
            HELD.take();
            detached.rows = display.entries.drain(..).map(|row| (row.identity, row)).collect();
        } else if !retire(m, list)? {
            lists::detach_native(&WidgetPass::new(m, &current), list)?;
        }
        OWNED.store(list, Ordering::Release);
        display = Display { list, root: Some(root), entries: Vec::with_capacity(wanted.len()) };
        let mut total = 0i32;
        for want in &wanted {
            pass.check()?;
            let entry = if let Some(old) = detached.rows.get(&want.identity) {
                functions::LIST_ADD.call(m, [list, old.native, 0])?;
                detached.rows.remove(&want.identity).unwrap()
            } else {
                insert(&pass, want.identity)?
            };
            let interface = entry.native + ENTRY_INTERFACE;
            display.entries.push(entry);
            let mut size = [0i32; 2];
            pass.call(interface, ENTRY_SIZE, &[interface, size.as_mut_ptr() as usize])?;
            total = total.wrapping_add(size[1]);
        }
        resize(&pass, owner, list, total)?;
        lists::restore_scroll(&pass, list, position)?;
        pass.set(list, GuiListBox::LAYOUT, &[list])?;
    }
    for (entry, want) in display.entries.iter_mut().zip(wanted) {
        entry.update(&pass, &want)?;
    }
    pass.check()?;
    if rebuild || pass.changed.get() {
        crate::host().bump_gui_reuse_epoch();
    }
    DISPLAY.set(display);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::{self, SessionId, Viewer};
    use eu4_harmony_core_native::{
        objects::campaign::Tag,
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn insertion_reuses_rows_and_removal_destroys_once_and_restores_clamped_scroll() {
        extern "C" fn noop() {}
        extern "C" fn hide(interface: usize) {
            unsafe { *((interface + 8) as *mut u32) += 1 };
        }
        extern "C" fn detach(list: usize) {
            // Record how many windows were already hidden when their nodes went away.
            unsafe {
                let head = (list + GuiListBox::ROWS) as *mut usize;
                let mut node = head.read();
                while node != 0 {
                    let interface = (node as *const usize).read();
                    if interface != 0 && ((interface + 8) as *const u32).read() == 1 {
                        *((list + 0x20) as *mut u32) += 1;
                    }
                    node = ((node + list::NEXT) as *const usize).read();
                }
                head.write(0);
            }
        }
        extern "C" fn measure(_: usize, out: *mut [i32; 2]) -> *mut [i32; 2] {
            unsafe { out.write([140, 18]) };
            out
        }
        extern "C" fn position(_: usize, out: *mut [i32; 2]) -> *mut [i32; 2] {
            unsafe { out.write([5, 12]) };
            out
        }
        extern "C" fn record(object: usize, packed: u64) {
            unsafe { ((object + 0x10) as *mut u64).write(packed) };
        }
        extern "C" fn refresh(footer: usize) {
            unsafe { *((footer + 8) as *mut u32) += 1 };
        }
        extern "C" fn destroy(interface: usize, _: usize) {
            unsafe {
                *((interface + 8) as *mut u32) += 1;
            }
        }
        extern "C" fn clamp(slider: usize, value: f32, _: usize, _: u8) {
            unsafe {
                *((slider + VALUE) as *mut f32) = value.min(2.0);
            }
        }
        let _guard = panels::test_publication_lock();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        image
            .function(DETACH.rva(), detach as *const ())
            .function(functions::LIST_ADD.rva(), noop as *const ())
            .function(CONTENT_SIZE.rva(), measure as *const ())
            .function(RESIZE.rva(), record as *const ())
            .function(MOVE_FOOTER.rva(), record as *const ());
        let m = image.memory();
        let root = panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let scroll = Object::new(SLIDER + VALUE + 8).points_to(SLIDER, Object::new(64).u64(0x38, clamp as *const () as u64));
        let native = || Object::new(16).points_to(0, Object::new(0x68).u64(HIDE_ENTRY, hide as *const () as u64));
        let list = Object::new(SCROLLBAR + 8)
            .u64(SCROLLBAR, scroll.at() as u64)
            .points_to(0, Object::new(0x300).u64(GuiListBox::LAYOUT, noop as *const () as u64))
            .points_to(GuiListBox::ELEMENT, Object::new(0xa0).u64(LIST_POSITION, position as *const () as u64))
            .list(GuiListBox::ROWS, vec![(native(), false), (native(), false)]);
        let footer = Object::new(24).points_to(0, Object::new(0x110).u64(REFRESH_FOOTER, refresh as *const () as u64));
        let owner = Object::new(LIST + 8).i32(MAX_HEIGHT, 36).u64(FOOTER, footer.at() as u64);
        let rows = [(); 2].map(|_| {
            Object::new(80).points_to(ENTRY_INTERFACE, Object::new(0x30).u64(0, destroy as *const () as u64).u64(ENTRY_SIZE, measure as *const () as u64))
        });
        let title = GameText::empty();
        let mut new = rows.iter();
        let mut show = |ids: &[usize]| {
            let wanted = ids.iter().map(|&i| Desired { identity: Identity::Header(CATEGORIES[i]), position: 0, title: &title, row: None }).collect();
            reconcile(m, owner.at(), list.at(), root, wanted, |_, identity| {
                Ok(Entry {
                    native: new.next().unwrap().at(),
                    root: 0,
                    identity,
                    position: 0,
                    button: 0,
                    text: None,
                    value: None,
                    unit_initialized: false,
                    frame: None,
                    lifetime: panel_bus().next_binding_lifetime(),
                    action: None,
                })
            })
            .unwrap();
            DISPLAY.with_borrow(|d| d.entries.iter().map(|e| e.native).collect::<Vec<_>>())
        };
        let check_layout = |height: i32, y: i32, refreshes| {
            assert_eq!(m.i32(list.at() + 0x10), Ok(140));
            assert_eq!(m.i32(list.at() + 0x14), Ok(height));
            assert_eq!(m.i32(footer.at() + 0x10), Ok(0));
            assert_eq!(m.i32(footer.at() + 0x14), Ok(y));
            assert_eq!(m.u32(footer.at() + 8), Ok(refreshes));
        };
        assert!(show(&[]).is_empty());
        assert_eq!(m.u32(list.at() + 0x20), Ok(2));
        check_layout(0, 12, 1);
        assert_eq!(show(&[0]), [rows[0].at()]);
        check_layout(18, 30, 2);
        assert_eq!(show(&[1, 0]), [rows[1].at(), rows[0].at()]);
        check_layout(36, 42, 3);
        assert_eq!(show(&[0, 1]), [rows[1].at(), rows[0].at()]);
        check_layout(36, 42, 3);
        owner.set(MAX_HEIGHT, &15i32.to_ne_bytes());
        scroll.set(SLIDER + VALUE, &5f32.to_ne_bytes());
        assert_eq!(show(&[1]), [rows[0].at()]);
        check_layout(15, 21, 4);
        assert_eq!(m.u32(scroll.at() + SLIDER + VALUE), Ok(2f32.to_bits()));
        show(&[]);
        check_layout(0, 12, 5);
        for row in rows {
            assert_eq!(m.u32(row.at() + 0x40), Ok(1));
        }
        OWNED.store(0, Ordering::Release);
        reset();
    }

    #[test]
    fn initial_unit_display_matches_constructor_until_status_icons_appear() {
        assert_eq!(initial_unit_display(Armies, b"15,000 "), Some(&b"15,000"[..]));
        assert_eq!(initial_unit_display(Armies, b"15,000 \xa3building_to_unit "), Some(&b"15,000"[..]));
        assert_eq!(initial_unit_display(Armies, b"15,000 \xa3general_16 "), None);
        assert_eq!(initial_unit_display(Armies, b"\xa7R15,000 \xa7!\xa3attrition "), None);
        assert_eq!(initial_unit_display(Navies, b"19\xa7! "), Some(&b"19"[..]));
        assert_eq!(initial_unit_display(Navies, b"19\xa7! \xa3flagship_16 "), None);
        assert_eq!(initial_unit_display(Navies, b"19\xa7! \xa3building_to_unit "), None);
        assert_eq!(initial_unit_display(Navies, b"\xa7R19\xa7! \xa3attrition "), None);
    }
}
