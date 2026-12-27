use super::*;
use eu4_harmony_core_native::{
    containers, game_heap, game_string,
    objects::{
        gui::{positions, sprite_nodes, GuiScene},
        GuiButton,
    },
    points::GameFunction,
};
use eu4_harmony_core_world::domain::mechanics::celestial_empire::tributary;
use panels::{scripted, widgets::Button};

const SHIELDS: usize = 0x3a8;
const SHIELD_STEP: usize = 0x428;
const SHIELD_ROW_LIMIT: usize = 0x1fc2364;
const SHIELD_CLASS: usize = 0x1d28af8;
const CREATE_BUTTON: usize = 0x40;
const CAPACITY: usize = 0x10;
const LIST_NODE: usize = 0x188;
const LIST_WIDTH: usize = 0x1c0;
const TRANSLATION: usize = 0x9c;
const RESIZE: GameFunction<3> = GameFunction::at(0xe2aa90);
const DROP_SHIELD: GameFunction<1> = GameFunction::at(0xe29950);

pub(in super::super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xe271f1, "4c 8d b9 a8 03 00 00", "Celestial shield array").uses(&[SHIELDS]),
        Point::keep(0xe27255, "41 8b 77 10", "Shield array capacity").uses(&[CAPACITY]),
        Point::keep(0xe2729a, "49 8b 47 08", "Shield array storage").uses(&[containers::ARRAY_DATA]),
        Point::keep(0xe272a5, "41 89 47 14", "Shield array length").uses(&[containers::ARRAY_COUNT]),
        Point::keep(0xe27463, "49 8b 8a 28 04 00 00", "Tributary shield spacing definition").uses(&[SHIELD_STEP]),
        Point::keep(0xe27471, "48 8b 81 e0 00 00 00", "Tributary shield spacing").uses(&[positions::VALUE]),
        Point::keep(0xe27338, "4c 63 35 25 b0 19 01", "Tributary shield row limit").uses(&[SHIELD_ROW_LIMIT]),
        Point::keep(0xe26eea, "4c 8d 2d 07 1c f0 00", "Tributary shield entry class").uses(&[SHIELD_CLASS]),
        Point::keep(0xe271fb, "48 8b 70 40", "Create a standalone shield").uses(&[CREATE_BUTTON]),
        Point::keep(0xe27011, "48 8b 82 88 01 00 00", "Tributary list scene node").uses(&[LIST_NODE]),
        Point::method(GuiListBox::ELEMENT_CLASS, GuiElement::PLACED, sprite_nodes::DIRECT_SIZE, "Tributary list placement"),
        Point::keep(0xe27486, "66 0f 6e b9 c0 01 00 00", "Tributary list width").uses(&[LIST_WIDTH]),
        Point::keep(0xe2703f, "f3 0f 2c 82 9c 00 00 00", "Parent scene horizontal translation").uses(&[TRANSLATION]),
        Point::keep(0xe27030, "f3 0f 10 82 a0 00 00 00", "Parent scene vertical translation").uses(&[TRANSLATION + size_of::<f32>()]),
        Point::keep(0xe295ad, "4c 8b 82 68 01 00 00", "Decree left-click eligibility").uses(&[GuiButton::SET_LEFT_CLICK]),
        Point::keep(RESIZE, "48 89 5c 24 10 44 89 44 24 18 55 56 57 41 54 41", "Resize empty tributary array"),
        Point::keep(DROP_SHIELD, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 48 8d 05", "Detach and destroy one tributary shield"),
    ]
}

// The list supplies geometry only. Native teardown frees the detached
// buttons through the celestial controller's array, including on GUI reload.
pub(in super::super) fn clear_shields(w: &WidgetPass, owner: usize) -> Result<()> {
    w.check()?;
    let array = owner + SHIELDS;
    let data = w.m.ptr(array + containers::ARRAY_DATA)?;
    let count = containers::bounded(w.m.i32(array + containers::ARRAY_COUNT)?, 4096)?;
    for i in (0..count).rev() {
        w.m.write(array + containers::ARRAY_COUNT, &(i as i32).to_le_bytes())?;
        DROP_SHIELD.call(w.m, [data + i * tributary::SIZE])?;
        w.check()?;
    }
    Ok(())
}

fn prepare_array(w: &WidgetPass, owner: usize, n: usize) -> Result<usize> {
    let m = w.m;
    let array = owner + SHIELDS;
    let cap = containers::bounded(m.i32(array + CAPACITY)?, containers::MOST)?;
    let len = containers::bounded(m.i32(array + containers::ARRAY_COUNT)?, cap)?;
    if len != n {
        clear_shields(w, owner)?;
        if cap < n {
            let size = n * tributary::SIZE;
            let data = game_heap::new(m, size)?;
            if data == 0 {
                return Err("Cannot allocate tributary shields".into());
            }
            // Relocation of live entries would run the native constructor,
            // which resolves the current world. Only resize an empty array.
            RESIZE.call(m, [array, data, n])?;
            w.check()?;
        }
    }
    m.ptr(array + containers::ARRAY_DATA)
}

fn create_shield(w: &WidgetPass, manager: usize, owner: usize, entry: usize, count: usize) -> Result<usize> {
    let button = game_string::with_string(w.m, b"tributary_shield", |name| w.call(manager, CREATE_BUTTON, &[manager, name]))?;
    if button == 0 {
        return Err("Missing tributary shield definition".into());
    }
    // Keep the native lifetime, but no world-reading tooltip provider.
    w.m.write(entry, &w.m.at(SHIELD_CLASS).to_le_bytes())?;
    w.m.write(entry + tributary::BUTTON, &button.to_le_bytes())?;
    w.m.write(owner + SHIELDS + containers::ARRAY_COUNT, &(count as i32).to_le_bytes())?;
    let emitter = button + scripted::BUTTON_SIGNAL_EMITTER;
    for offset in [scripted::SHIELD_OPEN_COUNTRY_RECEIVER, scripted::SHIELD_RIGHT_CLICK_RECEIVER] {
        w.set(emitter, scripted::SIGNAL_SUBSCRIBE_SLOT, &[emitter, manager + offset])?;
    }
    w.set(button, GuiButton::SET_RIGHT_CLICK, &[button, 1])?;
    Ok(button)
}

fn list_origin(w: &WidgetPass, list: usize) -> Result<GuiPos> {
    let [mut x, mut y] = placed(w, list + GuiListBox::ELEMENT)?.xy();
    let mut node = w.m.ptr(list + LIST_NODE)?;
    for _ in 0..128 {
        if node == 0 {
            break;
        }
        node = w.m.ptr(node + GuiScene::PARENT)?;
        if node == 0 {
            break;
        }
        let translation = w.m.u64(node + TRANSLATION)?;
        x += f32::from_bits(translation as u32) as i32;
        y -= f32::from_bits((translation >> 32) as u32) as i32;
    }
    Ok(GuiPos::new(x, y))
}

fn shield_positions(origin: GuiPos, step: GuiPos, width: i32, rows: usize, count: usize) -> Vec<GuiPos> {
    let [x, y] = origin.xy();
    let [dx, dy] = step.xy();
    let columns = (width / dx.max(1)).max(1) as usize;
    let row = |i: usize| if i / columns < rows { i / columns } else { (i - rows * columns) % rows };
    let mut lengths = vec![0; rows];
    for i in 0..count {
        lengths[row(i)] += 1;
    }
    let mut next = vec![0; rows];
    (0..count)
        .map(|i| {
            let r = row(i);
            let span = lengths[r] as f32 * dx as f32;
            let spacing = if span > width as f32 { dx as f32 * (width as f32 / span) } else { dx as f32 };
            let offset = (spacing * next[r] as f32) as i32;
            next[r] += 1;
            GuiPos::new(x + offset, y + dy * r as i32)
        })
        .collect()
}

impl Pass<'_> {
    fn tributaries(&mut self, root: usize, page: &Page) -> Result<()> {
        let w = self.w;
        let m = w.m;
        w.check()?;
        let owner = m.ptr(self.idler + CHINA.slot)?;
        let manager = m.ptr(self.idler + scripted::IDLER_SHIELD_HELPER)?;
        let list = w.listbox(root, b"tributary_shield_box")?;
        if owner == 0 || manager == 0 || list == 0 || m.ptr(list)? != m.at(classes::LIST_BOX) {
            return Ok(());
        }
        let rows: Vec<_> = page.rows.iter().filter(|r| r.group == Group::Tributaries).collect();
        let data = prepare_array(w, owner, rows.len())?;
        if rows.is_empty() {
            return Ok(());
        }
        let step = m.ptr(owner + SHIELD_STEP)?;
        let step = if step == 0 {
            GuiPos::new(26, 42)
        } else {
            let offset = m.u64(step + positions::VALUE)?;
            GuiPos::new(offset as i32, (offset >> 32) as i32)
        };
        let limit = containers::bounded(m.i32(m.at(SHIELD_ROW_LIMIT))?, 4096)?.max(1);
        let positions = shield_positions(list_origin(w, list)?, step, m.i32(list + LIST_WIDTH)?, limit, rows.len());
        let create = m.i32(owner + SHIELDS + containers::ARRAY_COUNT)? == 0;
        for (i, (row, pos)) in rows.into_iter().zip(positions).enumerate() {
            let entry = data + i * tributary::SIZE;
            let tag = row.country.ok_or("Missing tributary country")?;
            m.write(entry + tributary::TAG, &tag.0.to_le_bytes())?;
            let button = if create { create_shield(w, manager, owner, entry, i + 1)? } else { m.ptr(entry + tributary::BUTTON)? };
            if w.country_shield(self.idler, Button(button), tag, false)? {
                w.set(button, GuiElement::PLACE, &[button, packed(pos)])?;
                self.tips.tip(button, field(&row.tips, Field::Name));
            } else {
                w.visible(button, false)?;
            }
        }
        Ok(())
    }

    pub(super) fn celestial(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        let empty = GameText::empty();
        let tip = |name| field(&p.tips, name);
        self.label(root, c"emperor_label", &p.title, &empty)?;
        self.icon(root, c"benefits_icon", true, tip(Field::Benefits))?;
        self.icon(root, c"diplomatic_actions_icon", true, tip(Field::DiplomaticActions))?;
        self.label(root, c"tributary_label", &p.description, &empty)?;
        self.tributaries(root, p)?;
        self.label(root, c"meritocracy_value", &p.secondary, tip(Field::Meritocracy))?;
        if let Some(label) = self.w.label(root, c"influence_label")? {
            self.tips.tip(label.0, tip(Field::Influence));
        }
        self.list(h, root, p, Group::Reforms, b"decisions_listbox", b"celestial_decision_entry")?;
        self.list(h, root, p, Group::Decrees, b"decree_listbox", b"celestial_decree_entry")?;

        Ok(())
    }
    pub(super) fn celestial_row(&mut self, root: usize, row: &Row) -> Result<()> {
        let help = &row.choice;
        let tip = |name| field(&row.tips, name);
        match row.group {
            Group::Decrees => {
                // The seal blocks left clicks without graying the button.
                if let Some(b) = self.w.button(root, c"select_button")? {
                    self.tips.tip(b.0, help);
                    self.w.set(b.0, GuiButton::SET_LEFT_CLICK, &[b.0, usize::from(row.choice.command.is_some())])?;
                    if row.choice.command.is_some() {
                        self.w.set(b.0, GuiElement::ENABLE_INPUT, &[b.0])?;
                        self.bind_choice(b.0, &row.choice, None);
                    }
                }
                for (name, show) in [(c"decree_button_seal", !row.selected && row.choice.command.is_none()), (c"decree_button_check", row.selected)] {
                    if let Some(icon) = self.w.icon(root, name)? {
                        self.w.scripted(icon.0, show)?;
                    }
                }
            }
            Group::Reforms => {
                self.label(root, c"title", &row.name, help)?;
                self.choice(root, c"select_button", &row.choice)?;
                if let Some(icon) = self.w.icon(root, c"enacted_decision")? {
                    self.w.scripted(icon.0, row.selected)?;
                    if row.selected {
                        self.tips.tip(icon.0, tip(Field::Enacted));
                    }
                }
                if let Some(icon) = self.w.icon(root, c"mutualy_exclusive_reforms")? {
                    self.w.scripted(icon.0, row.mutually_exclusive)?;
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reprojected_court_keeps_live_shields_and_close_drops_them_once() {
        use eu4_harmony_core_native::{
            points::register_checked,
            test_image::{Image, Object},
        };
        extern "C" fn drop_record(entry: *mut u64) {
            unsafe { *entry += 1 };
        }
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(DROP_SHIELD.rva(), drop_record as *const ());
        let m = image.memory();
        let records = Object::new(tributary::SIZE * 2);
        let owner = Object::new(SHIELDS + 24)
            .u64(SHIELDS + containers::ARRAY_DATA, records.at() as u64)
            .i32(SHIELDS + CAPACITY, 2)
            .i32(SHIELDS + containers::ARRAY_COUNT, 2);
        let w = WidgetPass::new(m, &|| true);
        assert_eq!(prepare_array(&w, owner.at(), 2).unwrap(), records.at());
        assert_eq!(m.u64(records.at()).unwrap(), 0);
        clear_shields(&w, owner.at()).unwrap();
        clear_shields(&w, owner.at()).unwrap();
        assert_eq!(m.i32(owner.at() + SHIELDS + containers::ARRAY_COUNT).unwrap(), 0);
        assert_eq!(m.u64(records.at()).unwrap(), 1);
        assert_eq!(m.u64(records.at() + tributary::SIZE).unwrap(), 1);
    }

    #[test]
    fn tributaries_use_the_list_anchor_then_distribute_overflow_across_rows() {
        let positions = shield_positions(GuiPos::new(423, 136), GuiPos::new(26, 42), 210, 4, 16);
        assert_eq!(positions[0], GuiPos::new(423, 136));
        assert_eq!(positions[7], GuiPos::new(605, 136));
        assert_eq!(positions[8], GuiPos::new(423, 178));
        assert_eq!(positions[15], GuiPos::new(605, 178));

        let crowded = shield_positions(GuiPos::new(0, 0), GuiPos::new(30, 40), 60, 2, 6);
        assert_eq!(crowded[4], GuiPos::new(40, 0));
        assert_eq!(crowded[5], GuiPos::new(40, 40));
    }
}
