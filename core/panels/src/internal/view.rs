//! Shared conventions of the five country pages.
use super::*;
use eu4_harmony_core_native::objects::{gui::VTABLE_COLOR, GuiElement};

impl From<Local> for Action {
    fn from(local: Local) -> Self {
        Self::Local(local)
    }
}
impl<'a> From<&'a Choice> for TipSpec<'a> {
    fn from(choice: &'a Choice) -> Self {
        (&choice.title, &choice.detail).into()
    }
}
pub(super) fn click(intent: Option<Action>) -> Click<Action> {
    match intent {
        Some(intent) => Click::Action { enabled: true, intent },
        None => Click::Decorative { enabled: false },
    }
}
fn choice_click(item: &Choice, after: Option<AfterConfirm>) -> Click<Action> {
    click(item.command.clone().map(|cmd| match &item.confirm {
        Some(prompt) => Action::Confirm(cmd, prompt.clone(), after),
        None => Action::Post(cmd),
    }))
}
impl PanelAction<Action> for Choice {
    fn click(&self) -> Click<Action> {
        choice_click(self, None)
    }
    fn tip(&self) -> TipSpec<'_> {
        self.into()
    }
}
pub(super) fn choice<'a>(name: &'a CStr, item: &'a Choice) -> ButtonNode<'a, Action> {
    ButtonNode::new(name, item.click(), item)
}
pub(super) fn choice_closing<'a>(name: &'a CStr, item: &'a Choice, after: AfterConfirm) -> ButtonNode<'a, Action> {
    ButtonNode::new(name, choice_click(item, Some(after)), item)
}

impl View<'_, '_> {
    pub(super) fn command(&mut self, name: &CStr, item: &Choice) -> Result<()> {
        self.button(choice(name, item)).map(drop)
    }
    pub(super) fn icon_tip<'t>(&mut self, name: &CStr, tip: impl Into<TipSpec<'t>>) -> Result<()> {
        self.image(IconNode::new(name, tip.into())).map(drop)
    }
    pub(super) fn text_tip<'t>(&mut self, name: &CStr, tip: impl Into<TipSpec<'t>>) -> Result<()> {
        self.field(LabelNode::new(name, None, tip.into())).map(drop)
    }
    pub(super) fn framed<'t>(&mut self, name: &CStr, frame: i32, tip: impl Into<TipSpec<'t>>) -> Result<()> {
        self.image(IconNode::new(name, tip.into()).frame(Some(frame))).map(drop)
    }
    pub(super) fn country_button(&mut self, node: ButtonNode<Action>, country: Option<Tag>) -> Result<()> {
        let idler = self.idler();
        self.paint_button(node, |w, button| {
            if let Some(tag) = country {
                w.country_shield(idler.addr(), button, tag, true)?;
                let index = if tag.normal() { i32::from(tag.index()) } else { 0 };
                w.set(button.0, GuiElement::INDEX, &[button.0, index as usize])?;
            }
            Ok(())
        })
        .map(drop)
    }
    pub(super) fn entries(&mut self, name: &[u8], template: &[u8], items: &[Entry], mut draw: impl FnMut(&mut View, &Entry) -> Result<()>) -> Result<()> {
        self.list(name, template, items.iter().map(|item| item.id as usize), |row, i| draw(row, &items[i]))
    }
}

const BANNER_TINT: usize = 0xf0;
const SITE_KIND: usize = 0x232a1c0;
const SITE_RGBA: usize = 0x232a1c8;
const SITE_WHITE: usize = 0x232a1d8;
const LOST_RED: usize = 0x233e920;
const LOST_GREEN: usize = 0x233e91c;
const LOST_BLUE: usize = 0x233e918;
const WHITE_THRESHOLD: usize = 0x1dc15f8;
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
    tint(w, icon, m.u32(m.at(SITE_KIND))?, rgba, flag)
}

pub(super) fn tint(w: &WidgetPass, icon: usize, kind: u32, rgba: [u32; 4], flag: u8) -> Result<()> {
    let color = BannerColor { vtable: w.m.at(VTABLE_COLOR), kind, reserved: 0, rgba, flag };
    w.set(icon, BANNER_TINT, &[icon, &raw const color as usize])
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1062cfa, "4c 8b 89 f0 00 00 00", "Apply the decision banner color").uses(&[BANNER_TINT]),
        Point::keep(0x1062de8, "48 8d 15 b1 5e be 00", "Decision banner color class").uses(&[VTABLE_COLOR]),
        Point::keep(0xfea250, "0f 45 05 69 ff 33 01", "Holy site color type").uses(&[SITE_KIND]),
        Point::keep(0xfea26c, "48 8d 0d 55 ff 33 01", "Held holy site channels").uses(&[SITE_RGBA]),
        Point::keep(0xfea285, "0f b6 05 4c ff 33 01", "Held holy site white flag").uses(&[SITE_WHITE]),
        Point::keep(0xfebeea, "f3 0f 10 1d 26 2a 35 01 f3 0f 10 15 22 2a 35 01 f3 0f 10 0d 1e 2a 35 01", "Lost holy site color")
            .uses(&[LOST_RED, LOST_GREEN, LOST_BLUE]),
        Point::keep(0x1512d80, "f3 0f 10 05 70 e8 8a 00", "White color threshold").uses(&[WHITE_THRESHOLD]),
    ]
}
