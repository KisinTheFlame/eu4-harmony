use super::*;
use eu4_harmony_core_domain::ProvinceId;
use eu4_harmony_core_native::objects::gui::VTABLE_COLOR;
use panels::development::icons;

const SELECTION: &[u8] = b"blessing_selection";
const SET_SITE_COLOR: usize = 0xf0;
const SET_ALPHA: usize = 0x2d8;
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
        Point::keep(0xe178ea, "48 8b ce 41 ff 96 d8 02 00 00", "Set blessing slot icon opacity").uses(&[SET_ALPHA]),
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

impl Mechanic<'_, '_> {
    pub(super) fn religion(&mut self, p: &Page) -> Result<()> {
        if p.window == Window::ReligiousReforms {
            for (label, value, amount, kind) in
                [(c"doom_label", c"doom_value", &p.value, Field::Doom), (c"authority_label", c"authority_value", &p.secondary, Field::Authority)]
            {
                let show = !amount.is_empty();
                let tip = show.then(|| field(&p.tips, kind));
                self.field(LabelNode::new(label, None, tip).show(Visibility::Scripted(show)))?;
                self.field(LabelNode::new(value, show.then_some(amount.as_bytes()), tip).show(Visibility::Scripted(show)))?;
            }
            let show = p.actions.iter().any(|(action, _)| *action == Action::ReformReligion);
            self.button(ButtonNode::new(c"reform_religion", Click::Inactive, TipSpec::Empty).show(Visibility::Scripted(show)))?;
            return self.entries(p, Group::ReligiousReforms, ListSpec::overlap(c"reforms"), b"religiousreformitem");
        }

        self.label(c"header_label", &p.title)?;
        self.label(c"blessings_label", &p.secondary)?;
        self.label(c"holy_site_num", &p.value)?;
        self.entries(p, Group::HolySites, ListSpec::list(b"holy_site_listbox"), b"holy_site_entry")?;
        self.entries(p, Group::Blessings, ListSpec::overlap(c"blessings"), b"blessingitem")?;
        let parent = self.host_id();
        let available = p.rows.iter().any(|r| r.group == Group::Blessings && !r.branch.is_empty());
        if let Some(mut child) = self.subwindow(SELECTION, (!available).then_some(false))? {
            if child.memory().u8(child.window().addr() + GuiWindow::OPEN)? != 0 {
                child.local(c"cancel_button", Local::Child { parent, name: SELECTION, next: Subpanel::Closed }, TipSpec::Empty)?;
                child.label(c"label", &p.description)?;
                child.entries(p, Group::AvailableBlessings, ListSpec::list(b"blessing_listbox"), b"blessing_entry")?;
            }
        }
        Ok(())
    }

    pub(super) fn religion_row(&mut self, parent: HostWindowId, row: &Row) -> Result<()> {
        match row.group {
            Group::HolySites => self.holy_site(row)?,
            Group::Blessings => {
                let w = self.widgets();
                w.window(self.window().addr(), true)?;
                let open = !row.branch.is_empty();
                let picker = HostWindowId::from_addr(w.subwindow(parent.addr(), SELECTION)?);
                let local = Local::Child { parent, name: SELECTION, next: Subpanel::Open(picker) };
                self.button(ButtonNode::local(c"blessing_button", local, &row.choice).show(Visibility::Element(open)).sprite(row.branch.as_bytes()))?;
                let mut node = IconNode::new(c"blessing_icon", &row.choice).show(Visibility::Element(!row.sprite.is_empty()));
                if !row.selected {
                    node = node.sprite(row.sprite.as_bytes());
                }
                self.paint(node, |w, icon| {
                    if row.selected {
                        icons::aspect_texture(w, icon.0, row.sprite.as_bytes())?;
                    }
                    w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(!row.selected || row.progress != 0)])
                })?;
                if let Some(icon) = (!row.sprite.is_empty()).then(|| w.icon(self.window().addr(), c"blessing_icon")).transpose()?.flatten() {
                    // `0xe17450` + `0xe17e90`: selected blessings restore alpha `1.0`, while unselected
                    // `_blessing_select_glow` slots reset their start timestamp every frame unless the
                    // sprite literally matches `"GFX_copts_blessing_select_glow"`, yielding `sin(0) = 0.0`.
                    let alpha = if row.selected || row.sprite.as_bytes() == b"GFX_copts_blessing_select_glow" { 1.0_f32 } else { 0.0_f32 };
                    w.check()?;
                    let slot = w.m.vslot(icon.0, SET_ALPHA).unwrap_or(0);
                    if slot != 0 {
                        let set_alpha: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(slot) };
                        unsafe { set_alpha(icon.0, alpha) };
                    }
                }
                self.image(IconNode::new(c"blessing_icon_slot", &row.choice))?;
            }
            Group::AvailableBlessings => {
                self.label_tip(c"title", &row.name, &row.name)?;
                self.label_tip(c"mod_desc", &row.detail, &row.name)?;
                self.paint(IconNode::new(c"blessing_icon", &row.name), |w, icon| icons::aspect_texture(w, icon.0, row.sprite.as_bytes()))?;
                self.button(ButtonNode::new(c"select_button", click(select(self.actor(), &row.choice, parent, None)), &row.choice))?;
            }
            Group::ReligiousReforms => {
                // Locked reforms keep the button hidden. The visible icon
                // still provides the requirements on hover.
                let available = row.applicable;
                self.paint(IconNode::new(c"idea_icon", &row.choice).show(Visibility::Scripted(!available)), |w, icon| {
                    icons::aspect_texture(w, icon.0, row.sprite.as_bytes())?;
                    icons::tint(w, icon.0, row.selected)
                })?;
                self.image(IconNode::new(c"idea_icon_can_unlock", TipSpec::Empty).show(Visibility::Scripted(available)))?;
                self.paint_button(choice(c"idea_button", self.actor(), &row.choice).show(Visibility::Scripted(available)), |w, button| {
                    icons::aspect_texture(w, button.0, row.sprite.as_bytes())
                })?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn holy_site(&mut self, row: &Row) -> Result<()> {
        let title = field(&row.tips, Field::SiteDescription);
        let control = field(&row.tips, Field::SiteControl);
        let faith = field(&row.tips, Field::SiteReligion);
        self.label_tip(c"title", &row.name, title)?;
        self.label_tip(c"control", &row.value, control)?;
        self.label_tip(c"religion", &row.detail, faith)?;
        // The native site row detaches the shield and clears its country index.
        let mut node = ButtonNode::new(c"countryshield", Click::Inactive, TipSpec::Empty).shield(row.country, true);
        if row.country.is_some() {
            node = node.show(Visibility::RowScripted(true));
        }
        self.paint_button(node, |w, button| {
            if row.country.is_some() {
                w.set(button.0, GuiElement::INDEX, &[button.0, 0])?;
            }
            Ok(())
        })?;
        for (name, frame, tip) in [
            (c"cross_icon", row.site.faith_icon, title),
            (c"control_matches_icon", if row.site.controlled { 1 } else { 2 }, control),
            (c"religion_matches_icon", if row.site.converted { 1 } else { 2 }, faith),
        ] {
            self.paint(IconNode::new(name, tip).frame(Some(frame)), |w, icon| {
                if name == c"cross_icon" {
                    site_color(w, icon.0, row.site.controlled && row.site.converted)?;
                }
                Ok(())
            })?;
        }
        self.image(IconNode::new(c"site_icon", title).sprite(row.sprite.as_bytes()))?;
        let goto = if row.site.discovered {
            let intent = ProvinceId::new(row.key as u32)
                .map_or(Click::Decorative { enabled: true }, |id| Click::Action { enabled: true, intent: Intent::Local(Local::Center(id)) });
            ButtonNode::new(c"goto_button", intent, title)
        } else {
            ButtonNode::new(c"goto_button", Click::Decorative { enabled: false }, &row.choice)
        };
        self.button(goto)?;
        Ok(())
    }
}
