use super::*;
use crate::{
    development::icons,
    widgets::{self, FrameTarget},
};
use eu4_harmony_core_domain::{input::GuiPos, Tip};
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::classes, GuiElement},
};

const PROGRESS: usize = 0xa8;
const SPRITE_NAME: usize = 0x2b8;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf26f47, "48 8b b8 b0 02 00 00", "crown land interaction sprite setter").uses(&[widgets::SPRITE]),
        Point::keep(0xf26f69, "c7 44 24 20 47 46 58 5f", "crown land sprite prefix"),
        Point::keep(0x13b4a17, "ff 90 a8 00 00 00", "government power percentage").uses(&[PROGRESS]),
        Point::keep(0xf360d0, "ff 90 70 02 00 00", "Disable absolutism icon").uses(&[GuiElement::DISABLE_INPUT]),
        Point::keep(0xf36133, "ff 90 68 02 00 00", "Enable absolutism icon").uses(&[GuiElement::ENABLE_INPUT]),
        Point::keep(0xed2193, "49 8b 45 00 49 8b cd ff 90 00 03 00 00", "Extend regency clears script hide without immediate show")
            .uses(&[crate::scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT]),
        Point::keep(0xed228f, "ff 90 00 03 00 00 33 d2", "Abdicate clears script hide without immediate show")
            .uses(&[crate::scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT]),
        Point::method(classes::ICON, SPRITE_NAME, 0x15862e0, "Read the States General side sprite"),
        Point::keep(0xf3e2aa, "41 ff 90 98 00 00 00", "Read States General endpoint positions").uses(&[GuiElement::PLACED]),
        Point::keep(0xf3e31e, "41 ff 90 88 02 00 00", "Place the States General indicator").uses(&[GuiElement::PLACE]),
        Point::keep(0xf3e364, "ff 90 60 02 00 00", "Place the States General balance").uses(&[widgets::LABEL_POS]),
    ]
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Visibility {
    #[default]
    Keep,
    Element(bool),
    Scripted(bool),
    RowScripted(bool),
    SlideDeferred(bool),
}
impl Visibility {
    fn apply<I>(self, s: &mut Scope<I>, at: usize) -> Result<()> {
        match self {
            Self::Keep => Ok(()),
            Self::Element(show) => {
                if s.in_row {
                    s.w.row_scripted(s.root, at, show)
                } else {
                    s.w.visible(at, show)
                }
            }
            Self::Scripted(show) => s.w.scripted(at, show),
            Self::RowScripted(show) => s.w.row_scripted(s.root, at, show),
            Self::SlideDeferred(show) => {
                // 0xed17a0 reveals children only when +0x100 is clear.
                // 0xed1ad0 clears that flag without forcing a second SHOW.
                let key = (s.session, s.root);
                s.targets.slides.insert(key);
                if !s.targets.previous.contains(&key) {
                    s.w.visible(at, true)?;
                }
                if show {
                    s.w.call(at, crate::scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT, &[at])?;
                    Ok(())
                } else {
                    s.w.scripted(at, false)
                }
            }
        }
    }
    fn hidden(self) -> bool {
        match self {
            Self::Keep => false,
            Self::Element(v) | Self::Scripted(v) | Self::RowScripted(v) | Self::SlideDeferred(v) => !v,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub enum HiddenEnablement {
    #[default]
    Preserve,
    ForceDisabled,
    Sync(bool),
}

#[derive(Default)]
pub enum TipSpec<'a> {
    #[default]
    Empty,
    Text(&'a GameText),
    Tip(&'a Tip),
    Pair(&'a GameText, &'a GameText),
    Content(HoverContent),
}
impl<'a> From<&'a GameText> for TipSpec<'a> {
    fn from(t: &'a GameText) -> Self {
        Self::Text(t)
    }
}
impl<'a> From<&'a Tip> for TipSpec<'a> {
    fn from(t: &'a Tip) -> Self {
        Self::Tip(t)
    }
}
impl<'a> From<(&'a GameText, &'a GameText)> for TipSpec<'a> {
    fn from((a, b): (&'a GameText, &'a GameText)) -> Self {
        Self::Pair(a, b)
    }
}
impl From<HoverContent> for TipSpec<'_> {
    fn from(t: HoverContent) -> Self {
        Self::Content(t)
    }
}
impl<'a, T: Into<TipSpec<'a>>> From<Option<T>> for TipSpec<'a> {
    fn from(t: Option<T>) -> Self {
        t.map(Into::into).unwrap_or_default()
    }
}

pub enum Click<I> {
    Action {
        enabled: bool,
        intent: I,
    },
    Decorative {
        enabled: bool,
    },
    /// Bind the sender without overriding native enablement.
    Bound(I),
    Inactive,
}
pub trait PanelAction<I> {
    fn click(&self) -> Click<I>;
    fn tip(&self) -> TipSpec<'_>;
}
pub enum Lookup {
    Button,
    ButtonOrShield,
    ButtonOrCheckbox,
    Checkable(bool),
    Checkbox(bool),
}

pub struct ButtonNode<'a, I> {
    name: &'a CStr,
    click: Click<I>,
    tip: TipSpec<'a>,
    pub lookup: Lookup,
    pub visibility: Visibility,
    pub hidden: HiddenEnablement,
    pub frame: Option<i32>,
    pub sprite: Option<&'a [u8]>,
    pub shield: Option<(Tag, bool)>,
    pub require_visible: bool,
    /// A sibling draws the face of this active control.
    pub covered: bool,
    pub caption: Option<&'a GameText>,
    /// Only the face follows visibility. A sibling can still use the receiver.
    pub keep_receiver: bool,
    pub provinces: Option<&'a [ProvinceId]>,
}

impl<'a, I> ButtonNode<'a, I> {
    pub fn new(name: &'a CStr, click: Click<I>, tip: impl Into<TipSpec<'a>>) -> Self {
        Self {
            name,
            click,
            tip: tip.into(),
            lookup: Lookup::Button,
            visibility: Visibility::Keep,
            hidden: HiddenEnablement::Preserve,
            frame: None,
            sprite: None,
            shield: None,
            require_visible: false,
            covered: false,
            caption: None,
            keep_receiver: false,
            provinces: None,
        }
    }
    pub fn local(name: &'a CStr, intent: impl Into<I>, tip: impl Into<TipSpec<'a>>) -> Self {
        Self::new(name, Click::Action { enabled: true, intent: intent.into() }, tip)
    }
    pub fn action(name: &'a CStr, action: Option<&'a impl PanelAction<I>>) -> Self {
        match action {
            Some(a) => Self::new(name, a.click(), a.tip()),
            None => Self::new(name, Click::Inactive, TipSpec::Empty),
        }
        .show(Visibility::Element(action.is_some()))
    }
    pub fn show(mut self, v: Visibility) -> Self {
        self.visibility = v;
        self
    }
    pub fn hidden(mut self, h: HiddenEnablement) -> Self {
        self.hidden = h;
        self
    }
    /// Consume native signals even when the displayed action is unavailable.
    pub fn or_disabled(mut self, intent: I) -> Self {
        if matches!(self.click, Click::Decorative { enabled: false }) {
            self.click = Click::Action { enabled: false, intent };
        }
        self
    }
    /// Some rows publish availability separately from their command.
    pub fn with_enablement(mut self, enabled: bool, fallback: I) -> Self {
        let intent = match self.click {
            Click::Action { intent, .. } | Click::Bound(intent) => intent,
            _ => fallback,
        };
        self.click = Click::Action { enabled, intent };
        self
    }
    pub fn keep_receiver(mut self) -> Self {
        self.keep_receiver = true;
        self
    }
    pub fn sprite(mut self, value: &'a [u8]) -> Self {
        self.sprite = Some(value);
        self
    }
    pub fn frame(mut self, value: i32) -> Self {
        self.frame = Some(value);
        self
    }
    pub fn caption(mut self, text: &'a GameText) -> Self {
        self.caption = Some(text);
        self
    }
    pub fn tip(mut self, tip: impl Into<TipSpec<'a>>) -> Self {
        self.tip = tip.into();
        self
    }
    pub fn provinces(mut self, targets: &'a [ProvinceId]) -> Self {
        self.provinces = Some(targets);
        self
    }
    /// A regular button whose receiver is independent of flag availability.
    pub(crate) fn country_button(mut self, tag: Tag) -> Self {
        self.shield = Some((tag, true));
        self.keep_receiver()
    }
    pub fn shield(mut self, tag: Option<Tag>, detach: bool) -> Self {
        self.lookup = Lookup::ButtonOrShield;
        self.shield = tag.map(|t| (t, detach));
        if tag.is_none() {
            self.visibility = Visibility::Element(false);
        }
        self
    }
}

pub struct CheckboxNode<'a, I>(pub ButtonNode<'a, I>);
impl<'a, I> CheckboxNode<'a, I> {
    pub fn new(name: &'a CStr, checked: bool, click: Click<I>, tip: impl Into<TipSpec<'a>>) -> Self {
        Self::from_button(ButtonNode::new(name, click, tip), checked)
    }
    pub fn from_button(mut node: ButtonNode<'a, I>, checked: bool) -> Self {
        node.lookup = Lookup::Checkable(checked);
        Self(node)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum IconRole {
    Link,
    Button,
}

pub struct IconNode<'a> {
    name: &'a CStr,
    tip: TipSpec<'a>,
    pub visibility: Visibility,
    pub frame: Option<i32>,
    pub texture: Option<&'a [u8]>,
    pub sprite: Option<&'a [u8]>,
    pub percent: Option<i32>,
    pub shield: Option<Tag>,
    pub input: Option<bool>,
    pub position: Option<GuiPos>,
    pub provinces: Option<&'a [ProvinceId]>,
}
impl<'a> IconNode<'a> {
    pub fn new(name: &'a CStr, tip: impl Into<TipSpec<'a>>) -> Self {
        Self {
            name,
            tip: tip.into(),
            visibility: Visibility::Keep,
            frame: None,
            texture: None,
            sprite: None,
            percent: None,
            shield: None,
            input: None,
            position: None,
            provinces: None,
        }
    }
    pub fn show(mut self, v: Visibility) -> Self {
        self.visibility = v;
        self
    }
    pub fn frame(mut self, value: Option<i32>) -> Self {
        self.frame = value;
        self
    }
    pub fn sprite(mut self, value: &'a [u8]) -> Self {
        self.sprite = Some(value);
        self
    }
    pub fn texture(mut self, value: Option<&'a [u8]>) -> Self {
        self.texture = value;
        self
    }
    pub fn progress(mut self, value: Option<i32>) -> Self {
        self.percent = value;
        self
    }
    pub fn shield(mut self, tag: Tag) -> Self {
        self.shield = Some(tag);
        self
    }
    pub fn provinces(mut self, targets: &'a [ProvinceId]) -> Self {
        self.provinces = Some(targets);
        self
    }
}

pub struct LabelNode<'a> {
    name: &'a CStr,
    tip: TipSpec<'a>,
    pub visibility: Visibility,
    pub text: Option<&'a [u8]>,
    pub cache: Option<u64>,
    pub row: bool,
    pub position: Option<GuiPos>,
}
impl<'a> LabelNode<'a> {
    pub fn new(name: &'a CStr, text: Option<&'a [u8]>, tip: impl Into<TipSpec<'a>>) -> Self {
        Self { name, text, tip: tip.into(), visibility: Visibility::Keep, cache: None, row: false, position: None }
    }
    pub fn show(mut self, v: Visibility) -> Self {
        self.visibility = v;
        self
    }
    pub fn row(mut self) -> Self {
        self.row = true;
        self
    }
    pub fn cached(mut self, key: u64) -> Self {
        self.cache = Some(key);
        self
    }
}

fn sprite(w: &WidgetPass, at: usize, key: &[u8]) -> Result<()> {
    if !key.is_empty() {
        icons::sprite(w, at, key)?;
    }
    Ok(())
}

impl<I> Scope<'_, '_, I> {
    pub fn action(&mut self, name: &CStr, action: Option<&impl PanelAction<I>>) -> Result<()> {
        self.button(ButtonNode::action(name, action)).map(drop)
    }
    pub fn local<'t>(&mut self, name: &CStr, intent: impl Into<I>, tip: impl Into<TipSpec<'t>>) -> Result<()> {
        self.button(ButtonNode::local(name, intent, tip.into())).map(drop)
    }
    pub fn checkbox(&mut self, node: CheckboxNode<I>) -> Result<bool> {
        self.button(node.0)
    }
    /// Returns whether the effective layout contains this control, even
    /// when its country flag is not yet available.
    pub fn button(&mut self, node: ButtonNode<I>) -> Result<bool> {
        self.paint_button(node, |_, _| Ok(()))
    }
    pub(crate) fn paint_button(&mut self, mut node: ButtonNode<I>, custom: impl FnOnce(&WidgetPass, widgets::Button) -> Result<()>) -> Result<bool> {
        let w = self.w;
        let button = match node.lookup {
            Lookup::Button => w.button(self.root, node.name)?,
            Lookup::ButtonOrShield => w.button_or_shield(self.root, node.name)?,
            Lookup::ButtonOrCheckbox => w.button_or_checkbox(self.root, node.name)?,
            Lookup::Checkable(checked) => w.checkable(self.root, node.name, checked)?,
            Lookup::Checkbox(checked) => {
                // Apply the final sprite once. A checked treaty can use frame five.
                let frame = node.frame.take().unwrap_or(1 + i32::from(checked));
                w.checkbox_frame(self.root, node.name.to_bytes(), checked, frame)?
            }
        };
        let Some(b) = button else { return Ok(false) };
        self.button_at(b, node, custom)?;
        Ok(true)
    }
    /// Use an already resolved sender, for example a toggle enumerated from the window trie.
    pub(crate) fn button_at(&mut self, b: widgets::Button, node: ButtonNode<I>, custom: impl FnOnce(&WidgetPass, widgets::Button) -> Result<()>) -> Result<()> {
        let w = self.w;
        if let Some(key) = node.sprite {
            sprite(w, b.0, key)?;
        }
        if let Some(text) = node.caption {
            let font = w.call(b.0, 0x298, &[b.0])?;
            game_string::with_string(w.m, text.as_bytes(), |caption| w.set(b.0, 0x290, &[b.0, caption, font]))?;
        }
        // A hidden receiver may still consume native signals. Apply its
        // disabled state before HIDE, which can dispatch one synchronously.
        if node.keep_receiver && node.visibility.hidden() && matches!(node.hidden, HiddenEnablement::ForceDisabled) {
            w.enabled(b, false)?;
        }
        if let Some((tag, detach)) = node.shield.filter(|_| !node.visibility.hidden()) {
            let shown = if self.in_row || matches!(node.visibility, Visibility::RowScripted(true)) {
                w.row_country_shield(self.idler.addr(), self.root, b, tag, detach)?
            } else {
                w.country_shield(self.idler.addr(), b, tag, detach)?
            };
            if !shown && !node.keep_receiver {
                if self.in_row {
                    w.row_scripted(self.root, b.0, false)?;
                } else {
                    w.visible(b.0, false)?;
                }
                return Ok(());
            }
        } else {
            node.visibility.apply(self, b.0)?;
        }
        custom(w, b)?;
        if node.visibility.hidden() && !node.keep_receiver {
            match node.hidden {
                HiddenEnablement::Preserve => (),
                HiddenEnablement::ForceDisabled => w.enabled(b, false)?,
                HiddenEnablement::Sync(value) => w.enabled(b, value)?,
            }
        } else {
            let defer = node.require_visible || matches!(node.visibility, Visibility::SlideDeferred(true));
            let live = !defer || w.m.u8(b.0 + GuiElement::VISIBLE)? != 0;
            match node.click {
                Click::Action { enabled, intent } => {
                    if live {
                        self.targets.wanted.insert(DisplayedObjectId::from_addr(b.0), intent);
                    }
                    w.enabled(b, enabled)?;
                }
                Click::Decorative { enabled } => w.enabled(b, enabled)?,
                Click::Bound(intent) => {
                    if live {
                        self.targets.wanted.insert(DisplayedObjectId::from_addr(b.0), intent);
                    }
                }
                Click::Inactive => (),
            }
            if live {
                self.tip(b.0, node.tip);
                if !node.visibility.hidden() {
                    self.provinces(b.0, node.provinces);
                }
            }
        }
        if let Some(frame) = node.frame {
            w.button_frame(b, frame)?;
        }
        if node.covered {
            if self.in_row {
                w.row_scripted(self.root, b.0, false)?;
            } else {
                w.scripted(b.0, false)?;
            }
        }
        Ok(())
    }

    pub fn label(&mut self, name: &CStr, text: &GameText) -> Result<()> {
        self.label_tip(name, text, TipSpec::Empty)
    }
    pub fn label_tip<'t>(&mut self, name: &CStr, text: &GameText, tip: impl Into<TipSpec<'t>>) -> Result<()> {
        self.field(LabelNode::new(name, Some(text.as_bytes()), tip.into())).map(drop)
    }
    pub fn optional_label<'t>(&mut self, name: &CStr, text: Option<&GameText>, tip: impl Into<TipSpec<'t>>) -> Result<bool> {
        self.field(LabelNode::new(name, text.map(GameText::as_bytes), text.map(|_| tip.into())).show(Visibility::Element(text.is_some())))
    }
    pub fn field(&mut self, node: LabelNode) -> Result<bool> {
        let w = self.w;
        let label = if node.row { w.row_label(self.root, node.name)? } else { w.label(self.root, node.name)? };
        let Some(label) = label else { return Ok(false) };
        self.field_at(label, node)?;
        Ok(true)
    }
    pub(crate) fn field_at(&mut self, label: widgets::Label, node: LabelNode) -> Result<()> {
        let w = self.w;
        node.visibility.apply(self, label.0)?;
        if let Some(bytes) = node.text {
            let next = node.cache.map(|value| CachedText { incarnation: self.incarnation, source: self.text_source, value });
            if next.is_none() || self.targets.text.get(&label.0).copied() != next {
                w.text(label, bytes)?;
                if let Some(entry) = next {
                    self.targets.text.insert(label.0, entry);
                } else {
                    self.targets.text.remove(&label.0);
                }
            }
        }
        self.tip(label.0, node.tip);
        if let Some(pos) = node.position {
            w.set(label.0, widgets::LABEL_POS, &[label.0, pos.xy().as_ptr() as usize])?;
        }
        Ok(())
    }
    pub fn icon<'t>(&mut self, name: &CStr, frame: Option<i32>, tip: impl Into<TipSpec<'t>>) -> Result<()> {
        self.image(IconNode::new(name, frame.map(|_| tip.into())).frame(frame).show(Visibility::Element(frame.is_some()))).map(drop)
    }
    pub fn image(&mut self, node: IconNode) -> Result<bool> {
        self.paint(node, |_, _| Ok(()))
    }
    pub(crate) fn paint(&mut self, node: IconNode, custom: impl FnOnce(&WidgetPass, widgets::Icon) -> Result<()>) -> Result<bool> {
        let w = self.w;
        let Some(icon) = w.icon(self.root, node.name)? else { return Ok(false) };
        self.image_at(icon, node, custom)?;
        Ok(true)
    }
    pub(crate) fn image_at(&mut self, icon: widgets::Icon, node: IconNode, custom: impl FnOnce(&WidgetPass, widgets::Icon) -> Result<()>) -> Result<()> {
        let w = self.w;
        if let Some(path) = node.texture {
            icons::texture(w, icon.0, path)?;
        }
        custom(w, icon)?;
        if let Some(tag) = node.shield.filter(|_| !node.visibility.hidden()) {
            let shown = if self.in_row || matches!(node.visibility, Visibility::RowScripted(true)) {
                w.row_icon_shield(self.idler.addr(), self.root, icon, tag)?
            } else {
                w.icon_shield(self.idler.addr(), icon, tag)?
            };
            if !shown {
                if self.in_row {
                    w.row_scripted(self.root, icon.0, false)?;
                } else {
                    w.visible(icon.0, false)?;
                }
                return Ok(());
            }
        } else {
            node.visibility.apply(self, icon.0)?;
        }
        if let Some(key) = node.sprite.filter(|k| !k.is_empty()) {
            sprite(w, icon.0, key)?;
        }
        if let Some(frame) = node.frame {
            w.frame(FrameTarget::Icon(icon), frame)?;
        }
        if let Some(percent) = node.percent {
            w.set(icon.0, PROGRESS, &[icon.0, percent as usize])?;
        }
        self.tip(icon.0, node.tip);
        if !node.visibility.hidden() {
            self.provinces(icon.0, node.provinces);
        }
        if let Some(input) = node.input {
            w.set(icon.0, if input { GuiElement::ENABLE_INPUT } else { GuiElement::DISABLE_INPUT }, &[icon.0])?;
        }
        if let Some(pos) = node.position {
            w.set(icon.0, GuiElement::PLACE, &[icon.0, packed(pos)])?;
        }
        Ok(())
    }
    /// Some layouts use an icon as a button. Its native signal is separate
    /// from the shortcut dispatcher. Button-like icons also track enablement.
    pub(crate) fn clickable_icon(
        &mut self,
        node: IconNode,
        clicks: &'static widgets::IconClicks,
        intent: Option<I>,
        role: IconRole,
        paint: impl FnOnce(&WidgetPass, widgets::Icon) -> Result<()>,
    ) -> Result<()> {
        use eu4_harmony_core_native::objects::GuiButton;
        let mut sender = None;
        self.paint(node, |_, icon| {
            sender = Some(icon);
            Ok(())
        })?;
        if let Some(icon) = sender {
            paint(self.w, icon)?;
            let enabled = intent.is_some();
            if role == IconRole::Button {
                clicks.subscribe(self.w, icon)?;
            }
            self.w.set(icon.0, GuiButton::SET_LEFT_CLICK, &[icon.0, usize::from(enabled)])?;
            if role == IconRole::Button {
                self.w.enabled(widgets::Button(icon.0), enabled)?;
            }
            if let Some(intent) = intent {
                if role == IconRole::Link {
                    clicks.subscribe(self.w, icon)?;
                }
                self.targets.wanted.insert(DisplayedObjectId::from_addr(icon.0), intent);
            }
        }
        Ok(())
    }
    pub fn endpoint<'t>(&mut self, name: &CStr, key: &[u8], tip: impl Into<TipSpec<'t>>) -> Result<Option<GuiPos>> {
        let w = self.w;
        let Some(icon) = w.icon(self.root, name)? else { return Ok(None) };
        let current = w.call(icon.0, SPRITE_NAME, &[icon.0])?;
        if current == 0 || game_string::read(w.m, current)? != key {
            sprite(w, icon.0, key)?;
        }
        self.tip(icon.0, tip.into());
        let mut pos = [0i32; 2];
        w.call(icon.0, GuiElement::PLACED, &[icon.0, pos.as_mut_ptr() as usize])?;
        Ok(Some(GuiPos::from_raw(pos)))
    }
}
pub(crate) fn packed(pos: GuiPos) -> usize {
    let [x, y] = pos.xy();
    x as u32 as usize | ((y as u32 as usize) << 32)
}
