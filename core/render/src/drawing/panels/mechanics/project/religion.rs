use super::*;
use eu4_harmony_core_native::objects::gui::VTABLE_COLOR;
use eu4_harmony_core_world::domain::ProvinceId;
use panels::development::icons;

const SELECTION: &[u8] = b"blessing_selection";
const SET_SITE_COLOR: usize = 0xf0;
const SITE_KIND: usize = 0x2329f18;
const SITE_RGBA: usize = 0x2329f20;
const SITE_WHITE: usize = 0x2329f30;

// The country religion tab uses the same three channels and threshold.
// Follow the checked MOVSS loads in this window's lazy initializer so
// neither window depends on the other having initialized its colors.
struct FloatLoad {
    site: usize,
    bytes: [u8; 8],
    source: [usize; 1],
}

impl FloatLoad {
    const fn new(site: usize, bytes: [u8; 8]) -> Self {
        let [_, _, _, _, a, b, c, d] = bytes;
        let source = (site + bytes.len()).wrapping_add_signed(i32::from_le_bytes([a, b, c, d]) as isize);
        Self { site, bytes, source: [source] }
    }
    fn value(&self, m: &Memory) -> Result<u32> {
        m.u32(m.at(self.source[0]))
    }
}
static LOST_SITE: [FloatLoad; 4] = [
    FloatLoad::new(0xe1652c, [0xf3, 0x0f, 0x10, 0x05, 0xec, 0x83, 0x52, 0x01]),
    FloatLoad::new(0xe1653c, [0xf3, 0x0f, 0x10, 0x15, 0xd8, 0x83, 0x52, 0x01]),
    FloatLoad::new(0xe1654c, [0xf3, 0x0f, 0x10, 0x1d, 0xc4, 0x83, 0x52, 0x01]),
    FloatLoad::new(0xe1655c, [0xf3, 0x0f, 0x10, 0x0d, 0x94, 0xb0, 0xfa, 0x00]),
];

pub(in super::super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0xe163b2, "4c 8b 81 f0 00 00 00", "Tint the holy site religion icon").uses(&[SET_SITE_COLOR]),
        Point::keep(0xe163c2, "0f 45 0d 4f 3b 51 01", "Controlled holy site color type").uses(&[SITE_KIND]),
        Point::keep(0xe163cc, "48 8d 05 cd 28 e3 00", "Holy site color class").uses(&[VTABLE_COLOR]),
        Point::keep(0xe163d7, "48 8d 05 42 3b 51 01", "Controlled holy site color").uses(&[SITE_RGBA]),
        Point::keep(0xe163f7, "0f b6 05 32 3b 51 01", "Controlled holy site white flag").uses(&[SITE_WHITE]),
    ];
    points.extend(LOST_SITE.iter().map(|load| Point::keep_bytes(load.site, &load.bytes, "Lost holy site color").uses(&load.source)));
    points
}

#[repr(C)]
struct SiteColor {
    vtable: usize,
    kind: u32,
    reserved: u32,
    rgba: [u32; 4],
    white: u8,
}

fn site_color(w: &WidgetPass, icon: usize, held: bool) -> Result<()> {
    let m = w.m;
    let mut color = SiteColor { vtable: m.at(VTABLE_COLOR), kind: m.u32(m.at(SITE_KIND))?, reserved: 0, rgba: [0; 4], white: m.u8(m.at(SITE_WHITE))? };
    if held {
        for (i, channel) in color.rgba.iter_mut().enumerate() {
            *channel = m.u32(m.at(SITE_RGBA) + i * size_of::<u32>())?;
        }
    } else {
        let [red, green, blue, threshold] = &LOST_SITE;
        color.rgba = [red.value(m)?, green.value(m)?, blue.value(m)?, 1f32.to_bits()];
        let threshold = f32::from_bits(threshold.value(m)?);
        color.white = u8::from(color.rgba[..3].iter().all(|&v| f32::from_bits(v) > threshold));
    }
    w.set(icon, SET_SITE_COLOR, &[icon, &raw const color as usize])
}

impl Pass<'_> {
    pub(super) fn religion(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        if p.window == Window::ReligiousReforms {
            for (label, value, amount, kind) in
                [(c"doom_label", c"doom_value", &p.value, Field::Doom), (c"authority_label", c"authority_value", &p.secondary, Field::Authority)]
            {
                for name in [label, value] {
                    if let Some(control) = self.w.label(root, name)? {
                        self.w.scripted(control.0, !amount.is_empty())?;
                        if !amount.is_empty() {
                            if name == value {
                                self.w.text(control, amount.as_bytes())?;
                            }
                            self.tips.tip(control.0, field(&p.tips, kind));
                        }
                    }
                }
            }
            if let Some(button) = self.w.button(root, c"reform_religion")? {
                self.w.scripted(button.0, p.actions.iter().any(|(action, _)| *action == Action::ReformReligion))?;
            }
            return self.overlap(h, root, p, Group::ReligiousReforms, c"reforms", b"religiousreformitem");
        }

        let empty = GameText::empty();
        self.label(root, c"header_label", &p.title, &empty)?;
        self.label(root, c"blessings_label", &p.secondary, &empty)?;
        self.label(root, c"holy_site_num", &p.value, &empty)?;
        self.list(h, root, p, Group::HolySites, b"holy_site_listbox", b"holy_site_entry")?;
        self.overlap(h, root, p, Group::Blessings, c"blessings", b"blessingitem")?;
        let child = self.w.subwindow(root, SELECTION)?;
        if child != 0 {
            if !p.rows.iter().any(|r| r.group == Group::Blessings && !r.branch.is_empty()) {
                self.w.window(child, false)?;
            }
            if self.w.m.u8(child + GuiWindow::OPEN)? != 0 {
                self.local(child, c"cancel_button", Local::Child { parent: root, name: SELECTION, show: false })?;
                self.label(child, c"label", &p.description, &empty)?;
                self.list(h, child, p, Group::AvailableBlessings, b"blessing_listbox", b"blessing_entry")?;
            }
        }
        Ok(())
    }

    pub(super) fn religion_row(&mut self, root: usize, row: &Row) -> Result<()> {
        match row.group {
            Group::HolySites => self.holy_site(root, row)?,
            Group::Blessings => {
                self.w.window(root, true)?;
                let open = !row.branch.is_empty();
                if let Some(button) = self.w.button(root, c"blessing_button")? {
                    self.w.visible(button.0, open)?;
                    if open {
                        sprite(self.w, button.0, &row.branch)?;
                        self.tips.tip(button.0, &row.choice);
                        let owner = self.w.m.ptr(self.idler + BLESSINGS.slot)?;
                        if owner != 0 {
                            let parent = self.w.m.ptr(owner + BLESSINGS.root)?;
                            if parent != 0 {
                                self.local(root, c"blessing_button", Local::Child { parent, name: SELECTION, show: true })?;
                            }
                        }
                    }
                }
                if let Some(icon) = self.w.icon(root, c"blessing_icon")? {
                    if row.selected {
                        icons::aspect_texture(self.w, icon.0, row.sprite.as_bytes())?;
                    } else {
                        sprite(self.w, icon.0, &row.sprite)?;
                    }
                    self.w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(!row.selected || row.progress != 0)])?;
                    self.w.visible(icon.0, !row.sprite.is_empty())?;
                    self.tips.tip(icon.0, &row.choice);
                }
                if let Some(icon) = self.w.icon(root, c"blessing_icon_slot")? {
                    self.tips.tip(icon.0, &row.choice);
                }
            }
            Group::AvailableBlessings => {
                self.label(root, c"title", &row.name, &row.choice)?;
                self.label(root, c"mod_desc", &row.detail, &row.choice)?;
                if let Some(icon) = self.w.icon(root, c"blessing_icon")? {
                    icons::aspect_texture(self.w, icon.0, row.sprite.as_bytes())?;
                    self.tips.tip(icon.0, &row.choice);
                }
                self.choice(root, c"select_button", &row.choice)?;
            }
            Group::ReligiousReforms => {
                // Locked reforms keep the button enabled but hidden. Their
                // visible icon still provides the requirements on hover.
                let available = row.choice.command.is_some();
                if let Some(icon) = self.w.icon(root, c"idea_icon")? {
                    icons::aspect_texture(self.w, icon.0, row.sprite.as_bytes())?;
                    icons::tint(self.w, icon.0, row.selected)?;
                    self.w.scripted(icon.0, !available)?;
                    self.tips.tip(icon.0, &row.choice);
                }
                if let Some(icon) = self.w.icon(root, c"idea_icon_can_unlock")? {
                    self.w.scripted(icon.0, available)?;
                }
                if let Some(button) = self.w.button(root, c"idea_button")? {
                    icons::aspect_texture(self.w, button.0, row.sprite.as_bytes())?;
                    self.w.scripted(button.0, available)?;
                    if available {
                        self.choice(root, c"idea_button", &row.choice)?;
                    }
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn holy_site(&mut self, root: usize, row: &Row) -> Result<()> {
        let title = field(&row.tips, Field::SiteDescription);
        let control = field(&row.tips, Field::SiteControl);
        let faith = field(&row.tips, Field::SiteReligion);
        self.label(root, c"title", &row.name, title)?;
        self.label(root, c"control", &row.value, control)?;
        self.label(root, c"religion", &row.detail, faith)?;
        if let Some(button) = self.w.button_or_shield(root, c"countryshield")? {
            if let Some(tag) = row.country {
                if self.w.row_country_shield(self.idler, root, button, tag, true)? {
                    // This is decoration. The native site row leaves the shield
                    // detached and assigns no country index or tooltip.
                    self.w.set(button.0, GuiElement::INDEX, &[button.0, 0])?;
                }
            } else {
                self.w.visible(button.0, false)?;
            }
        }
        for (name, frame, tip) in [
            (c"cross_icon", row.site.faith_icon, title),
            (c"control_matches_icon", if row.site.controlled { 1 } else { 2 }, control),
            (c"religion_matches_icon", if row.site.converted { 1 } else { 2 }, faith),
        ] {
            if let Some(icon) = self.w.icon(root, name)? {
                if name == c"cross_icon" {
                    site_color(self.w, icon.0, row.site.controlled && row.site.converted)?;
                }
                self.w.frame(FrameTarget::Icon(icon), frame)?;
                self.tips.tip(icon.0, tip);
            }
        }
        if let Some(icon) = self.w.icon(root, c"site_icon")? {
            sprite(self.w, icon.0, &row.sprite)?;
            self.tips.tip(icon.0, title);
        }
        if let Some(button) = self.w.button(root, c"goto_button")? {
            self.w.enabled(button, row.site.discovered)?;
            if row.site.discovered {
                self.tips.tip(button.0, title);
                if let Some(id) = ProvinceId::new(row.key as u32) {
                    self.local(root, c"goto_button", Local::Center(id))?;
                }
            } else {
                self.tips.tip(button.0, &row.choice);
            }
        }
        Ok(())
    }
}
