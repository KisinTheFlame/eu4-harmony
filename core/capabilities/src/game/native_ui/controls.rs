//! Read prepared nodes directly. Asking an image for its size through its
//! virtual methods can load a texture and change the scene being inspected.
use super::{classes, element_name, encode_game_text};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        gui::{checkbox, functions, sprite_nodes},
        GuiButton, GuiEditBox, GuiElement, GuiManager, GuiTextBox, GuiTextRenderer, InlineArray, TextTexture,
    },
};
use eu4_harmony_remote::native_ui::{GuiPoint, NativeElementSnapshot, ScreenRect};

#[derive(Clone, Copy)]
struct Size {
    w: i32,
    h: i32,
}

impl Size {
    fn positive(self) -> bool {
        self.w > 0 && self.h > 0
    }

    fn zero(self) -> bool {
        self.w == 0 && self.h == 0
    }

    fn read(m: &Memory, addr: usize) -> Result<Self> {
        Ok(Self { w: m.i32(addr)?, h: m.i32(addr + 4)? })
    }
}

#[derive(Clone, Copy)]
struct Scale {
    x: f32,
    y: f32,
}

impl Scale {
    fn valid(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.x > 0.0 && self.y > 0.0
    }
}

#[derive(Clone, Copy)]
pub(super) struct Screen {
    cursor: Scale,
    clip: Scale,
    size: Size,
}

impl Screen {
    pub(super) fn read(m: &Memory, manager: Option<GuiManager>) -> Result<Option<Self>> {
        let Some(manager) = manager else { return Ok(None) };
        let Some(scene) = manager.scene(m)? else { return Ok(None) };
        let cursor = Scale { x: scene.cursor_scale_x(m)?, y: scene.cursor_scale_y(m)? };
        if !cursor.valid() {
            return Ok(None);
        }
        let clip = Scale { x: scene.clip_scale_x(m)?, y: scene.clip_scale_y(m)? };
        let [w, h] = scene.size().read_array(m)?;
        Ok(Some(Self { cursor, clip, size: Size { w, h } }))
    }

    pub(super) fn client_size(self) -> Option<GuiPoint> {
        self.size
            .positive()
            .then(|| GuiPoint { x: (self.size.w as f32 / self.cursor.x).round() as i32, y: (self.size.h as f32 / self.cursor.y).round() as i32 })
    }

    fn rect(self, x: f32, y: f32, size: Size, clip: Option<[i16; 4]>) -> Option<ScreenRect> {
        if !size.positive() || !x.is_finite() || !y.is_finite() {
            return None;
        }
        let mut left = x.max(0.0);
        let mut top = y.max(0.0);
        let mut right = x + size.w as f32;
        let mut bottom = y + size.h as f32;
        if self.size.positive() {
            right = right.min(self.size.w as f32);
            bottom = bottom.min(self.size.h as f32);
        }
        if let Some([l, t, r, b]) = clip {
            if !self.clip.valid() {
                return None;
            }
            left = left.max(f32::from(l) / self.clip.x);
            top = top.max(f32::from(t) / self.clip.y);
            right = right.min(f32::from(r) / self.clip.x);
            bottom = bottom.min(f32::from(b) / self.clip.y);
        }
        if right <= left || bottom <= top {
            return None;
        }
        // Round both edges outward so fractional pixel bounds are preserved.
        let x = (left / self.cursor.x).floor() as i32;
        let y = (top / self.cursor.y).floor() as i32;
        let w = (right / self.cursor.x).ceil() as i32 - x;
        let h = (bottom / self.cursor.y).ceil() as i32 - y;
        Some(ScreenRect { x, y, w, h }).filter(|r| r.w > 0 && r.h > 0)
    }
}

fn position(m: &Memory, at: usize) -> Result<GuiPoint> {
    Ok(GuiPoint { x: m.i32(at)?, y: m.i32(at + 4)? })
}

fn text_position(m: &Memory, renderer: GuiTextRenderer) -> Result<GuiPoint> {
    let [x, y] = eu4_harmony_core_interface::text_local_position(m, renderer)?.xy();
    Ok(GuiPoint { x, y })
}

fn text_rect(m: &Memory, screen: Screen, r: GuiTextRenderer, local: GuiPoint, override_size: Option<Size>) -> Result<Option<ScreenRect>> {
    let tx = r.world_tx(m)?;
    let ty = r.world_ty(m)?;
    if !tx.is_finite() || !ty.is_finite() {
        return Ok(None);
    }
    let size = match override_size.filter(|s| s.positive()) {
        Some(size) => size,
        None => Size { w: r.width(m)?, h: r.height(m)? },
    };
    let x = (tx as i32).wrapping_add(local.x);
    let y = local.y.wrapping_sub(ty as i32);
    let clip = if r.clip_enabled(m)? { Some(r.clip_rect().read_array(m)?) } else { None };
    Ok(screen.rect(x as f32, y as f32, size, clip))
}

fn edit_rect(m: &Memory, screen: Screen, edit: GuiEditBox, pos: GuiPoint) -> Result<Option<ScreenRect>> {
    let size = Size { w: edit.text_size_x(m)?, h: edit.text_size_y(m)? };
    if let Some(r) = GuiTextRenderer::from_addr(edit.text_node(m)?) {
        if r.is_class(m, classes::TEXT_RENDERER)? {
            return text_rect(m, screen, r, text_position(m, r)?, Some(size));
        }
    }
    Ok(screen.rect(pos.x as f32, pos.y as f32, size, None))
}

fn raw_sprite_size(m: &Memory, sprite: usize) -> Result<Option<(Size, bool)>> {
    if sprite == 0 {
        return Ok(None);
    }
    let class = m.ptr(sprite)?;
    let reader = if class != 0 { m.ptr(class + 0x78).unwrap_or(0) } else { 0 };
    if reader == m.at(sprite_nodes::READ_SPRITE_SIZE) || class == m.at(classes::IMAGE_TYPE) {
        Ok(Some((Size::read(m, sprite + 0xa8)?, false)))
    } else if reader == m.at(sprite_nodes::READ_SHIELD_SIZE) || class == m.at(classes::SHIELD_TYPE) {
        Ok(Some((Size::read(m, sprite + 0x31c)?, true)))
    } else {
        Ok(None)
    }
}

fn image_bounds(m: &Memory, node: usize) -> Result<Option<(Size, Size)>> {
    let sprite = m.ptr(node + 0x1b8)?;
    if sprite == 0 {
        return Ok(None);
    }
    let (raw, is_shield) = raw_sprite_size(m, sprite)?.unwrap_or((Size { w: 0, h: 0 }, false));
    if !raw.positive() {
        let fallback = Size::read(m, node + 0x17c)?;
        return Ok(Some((fallback, fallback)));
    }
    let scale = f32::from_bits(m.u32(node + 0x144)?);
    if !scale.is_finite() || scale <= 0.0 {
        return Ok(None);
    }
    let fraction = 1.0 / m.u32(sprite + 0x90)?.max(1) as f32;
    let vertical = m.u8(sprite + 0x149)? != 0;
    // Native dimensions narrow to signed words both before and after scaling.
    let dimension = |raw: i32, factor: f32| {
        let frame = (raw as f32 * factor) as i32 as i16;
        i32::from((f32::from(frame) * scale) as i32 as i16)
    };
    let origin = Size { w: dimension(raw.w, if vertical { 1.0 } else { fraction }), h: dimension(raw.h, if vertical { fraction } else { 1.0 }) };
    // `maskedShieldType` (`0x1233500` / `0x1233560`) uses `noOfFrames` for its
    // client-state symbol overlay (`textureFile3`), while hit bounds span the
    // full shield overlay dimensions at `+0x31c..+0x320`.
    let hit = if is_shield { Size { w: dimension(raw.w, 1.0), h: dimension(raw.h, 1.0) } } else { origin };
    Ok(Some((origin, hit)))
}

fn icon_size(m: &Memory, node: usize) -> Result<Option<Size>> {
    let sprite = m.ptr(node + 0x1b0)?;
    let Some((raw, is_shield)) = raw_sprite_size(m, sprite)? else { return Ok(None) };
    if !raw.positive() {
        return Ok(None);
    }
    let scale = f32::from_bits(m.u32(node + 0x144)?);
    if !scale.is_finite() || scale <= 0.0 {
        return Ok(None);
    }
    let frames = if is_shield { 1.0 } else { m.u32(sprite + 0x90)?.max(1) as f32 };
    Ok(Some(Size { w: ((raw.w as f32 * scale) / frames) as i32, h: (raw.h as f32 * scale) as i32 }))
}

fn caption_size(m: &Memory, node: usize) -> Result<Option<Size>> {
    let style = m.ptr(node + 0x1b0)?;
    if style == 0 {
        return Ok(None);
    }
    let frames = m.u32(style + 0x8c)?;
    if frames == 0 {
        return Ok(None);
    }
    Ok(Some(Size { w: (m.u32(node + 0x280)? / frames) as i32, h: m.u32(node + 0x284)? as i32 }))
}

#[derive(Default)]
struct Sprite {
    frame: Option<i32>,
    rect: Option<ScreenRect>,
}

fn read_sprite_node(m: &Memory, node: usize, screen: Option<Screen>) -> Result<Sprite> {
    if node == 0 {
        return Ok(Sprite::default());
    }
    let class = m.ptr(node)?;
    let pos_fn = if class != 0 { m.ptr(class + 0x178).unwrap_or(0) } else { 0 };
    let size_fn = if class != 0 { m.ptr(class + 0x180).unwrap_or(0) } else { 0 };
    let is_progress = class == m.at(classes::PROGRESS_BAR_NODE) || size_fn == m.at(sprite_nodes::PROGRESS_SIZE);
    let is_image = class == m.at(classes::IMAGE) || class == m.at(classes::SHIELD_NODE) || size_fn == m.at(sprite_nodes::IMAGE_SIZE);
    let is_caption = class == m.at(TextTexture::CLASS) || size_fn == m.at(sprite_nodes::CAPTION_SIZE);
    let is_origin = pos_fn == m.at(sprite_nodes::ORIGIN)
        || is_image
        || is_progress
        || is_caption
        || size_fn == m.at(sprite_nodes::ICON_SIZE)
        || size_fn == m.at(sprite_nodes::TILED_SIZE)
        || size_fn == m.at(sprite_nodes::STRETCHED_SIZE)
        || size_fn == m.at(sprite_nodes::CORNERED_SIZE)
        || size_fn == m.at(sprite_nodes::DIRECT_SIZE);
    if !is_origin {
        return Ok(Sprite::default());
    }
    let frame = if is_progress { i32::from(m.u16(node + 0x1a8)?) } else { m.i32(node + 0x64)? };
    let mut sprite = Sprite { frame: Some(frame), rect: None };
    let Some(screen) = screen else { return Ok(sprite) };
    let (mut origin_size, mut hit_size) = if is_image {
        let Some(bounds) = image_bounds(m, node)? else { return Ok(sprite) };
        bounds
    } else {
        let size = if is_progress {
            let def = m.ptr(node + 0x1b0)?;
            if def == 0 {
                return Ok(sprite);
            }
            Size::read(m, def + 0x10c)?
        } else if is_caption {
            caption_size(m, node)?.unwrap_or(Size { w: 0, h: 0 })
        } else if size_fn == m.at(sprite_nodes::ICON_SIZE) {
            icon_size(m, node)?.unwrap_or(Size { w: 0, h: 0 })
        } else if size_fn == m.at(sprite_nodes::TILED_SIZE) {
            Size::read(m, node + 0x1d8)?
        } else if size_fn == m.at(sprite_nodes::STRETCHED_SIZE) {
            Size::read(m, node + 0x1b4)?
        } else if size_fn == m.at(sprite_nodes::CORNERED_SIZE) {
            Size::read(m, node + 0x1a8)?
        } else if size_fn == m.at(sprite_nodes::DIRECT_SIZE) {
            Size::read(m, node + 0x1b0)?
        } else {
            return Ok(sprite);
        };
        (size, size)
    };
    // Match `0x15ba2f0` (`0x15ba313..0x15ba31d`): when virtual slot `+0x180`
    // returns `(0, 0)`, fall back to the node's cached dimensions at `+0x17c`.
    if origin_size.zero() {
        let fallback = Size::read(m, node + 0x17c)?;
        origin_size = fallback;
        if hit_size.zero() {
            hit_size = fallback;
        }
    }
    if !hit_size.positive() {
        return Ok(sprite);
    }
    // Sprites share the scene transform and scissor fields with text nodes.
    let tx = f32::from_bits(m.u32(node + GuiTextRenderer::WORLD_TX)?);
    let ty = f32::from_bits(m.u32(node + GuiTextRenderer::WORLD_TY)?);
    if !tx.is_finite() || !ty.is_finite() {
        return Ok(sprite);
    }
    let x = tx + f32::from(m.u16(node + 0x150)?) * 0.5;
    let y = -((ty - f32::from(m.u16(node + 0x152)?) * 0.5) + origin_size.h as f32);
    let clip = if m.u8(node + GuiTextRenderer::CLIP_ENABLED)? != 0 {
        Some(InlineArray::<i16, 4>::from_addr(node + GuiTextRenderer::CLIP_RECT).ok_or("missing scissor rectangle")?.read_array(m)?)
    } else {
        None
    };
    sprite.rect = screen.rect(x, y, hit_size, clip);
    Ok(sprite)
}

fn caption(m: &Memory, button: GuiButton) -> Result<Option<String>> {
    for offset in [0x188, 0x290] {
        if let Some(texture) = TextTexture::from_addr(m.ptr(button.addr() + offset)?) {
            if texture.is_class(m, TextTexture::CLASS)? {
                let bytes = texture.label().read(m)?;
                if !bytes.is_empty() {
                    return Ok(Some(encode_game_text(&bytes)));
                }
            }
        }
    }
    Ok(None)
}

fn button_family(m: &Memory, class: usize) -> Result<bool> {
    Ok(class == m.at(classes::BUTTON) || class == m.at(classes::BACKGROUND) || (class != 0 && m.ptr(class + 0x198)? == m.at(functions::BUTTON_SHORTCUT)))
}

fn button_disabled(m: &Memory, button: GuiButton, background: bool) -> Result<bool> {
    let transparent = if background { m.u8(button.addr() + GuiButton::BACKGROUND_TRANSPARENT)? != 0 } else { button.transparent(m)? };
    Ok(button.state(m)? == GuiButton::STATE_DISABLED || transparent)
}

// The audit also sees controls outside the requested snapshot. It never
// needs to read their captions, sprite nodes or screen geometry.
pub(super) fn enabled_clickable(m: &Memory, addr: usize) -> Result<Option<&'static str>> {
    let class = m.ptr(addr)?;
    let toggle = class == m.at(classes::TOGGLE);
    if !toggle && !button_family(m, class)? {
        return Ok(None);
    }
    let elem = GuiElement::from_addr(addr).ok_or("missing GUI element")?;
    if elem.dead(m)? || !elem.visible(m)? {
        return Ok(None);
    }
    if toggle {
        return Ok((m.u8(addr + checkbox::HIDDEN)? == 0 && m.u8(addr + checkbox::ENABLED)? != 0).then_some("checkbox"));
    }
    let button = GuiButton::from_addr(addr).ok_or("missing button")?;
    Ok((!button_disabled(m, button, class == m.at(classes::BACKGROUND))?).then_some("button"))
}

pub(super) fn snapshot(m: &Memory, screen: Option<Screen>, addr: usize) -> Result<Option<NativeElementSnapshot>> {
    let class = m.ptr(addr)?;
    let kind = if class == m.at(classes::TOGGLE) {
        "checkbox"
    } else if class == m.at(classes::TEXT_BOX) {
        "text_box"
    } else if button_family(m, class)? {
        "button"
    } else if class == m.at(classes::ICON) || class == m.at(classes::BASE_ICON) {
        "icon"
    } else if class == m.at(classes::EDIT_BOX) {
        "edit_box"
    } else {
        return Ok(None);
    };
    let elem = GuiElement::from_addr(addr).ok_or("missing GUI element")?;
    if elem.dead(m)? {
        return Ok(None);
    }
    let visible = elem.visible(m)? && (kind != "checkbox" || m.u8(addr + checkbox::HIDDEN)? == 0) && (kind != "icon" || !elem.icon_hidden(m)?);
    let screen = screen.filter(|_| visible);
    let mut control = NativeElementSnapshot {
        name: element_name(m, elem)?.unwrap_or_default(),
        kind: kind.into(),
        visible,
        disabled: None,
        focused: None,
        truncated: None,
        frame: None,
        index: None,
        text: None,
        position: GuiPoint::default(),
        screen_rect: None,
    };
    match kind {
        "checkbox" => {
            control.disabled = Some(m.u8(addr + checkbox::ENABLED)? == 0);
            control.frame = Some(m.i32(addr + checkbox::FRAME)?);
            if screen.is_some() {
                control.screen_rect = read_sprite_node(m, m.ptr(addr + checkbox::SPRITE)?, screen)?.rect;
            }
        }
        "text_box" => {
            let tb = GuiTextBox::from_addr(addr).ok_or("missing text box")?;
            control.text = Some(encode_game_text(&tb.text().read(m)?));
            let renderer = tb.renderer(m)?;
            control.truncated = Some(renderer.map_or(Ok(false), |r| r.truncated(m))?);
            if let Some(r) = renderer {
                control.position = text_position(m, r)?;
                if let Some(screen) = screen {
                    control.screen_rect = text_rect(m, screen, r, control.position, None)?;
                }
            }
        }
        "button" => {
            let button = GuiButton::from_addr(addr).ok_or("missing button")?;
            let background = class == m.at(classes::BACKGROUND);
            // A window background button (`0x15afb70`) allocates `0x1f8` bytes:
            // its explicit frame is at `+0x1e4` (`0x1572280`), transparency at
            // `+0x1e8`, and sprite node at `+0x168`, with no `+0x270..+0x290` tail.
            control.disabled = Some(button_disabled(m, button, background)?);
            control.frame = Some(if background { m.i32(addr + GuiButton::BACKGROUND_FRAME)? } else { button.frame(m)? });
            control.index = Some(button.index(m)?);
            control.text = if background { None } else { caption(m, button)? };
            control.position = position(m, addr + 0x178)?;
            if let Some(screen) = screen {
                let primary = m.ptr(addr + if background { 0x168 } else { 0x290 })?;
                control.screen_rect = read_sprite_node(m, primary, Some(screen))?.rect;
                if !background && control.screen_rect.is_none() {
                    control.screen_rect = read_sprite_node(m, m.ptr(addr + 0x188)?, Some(screen))?.rect;
                }
            }
        }
        "icon" => {
            let sprite = read_sprite_node(m, m.ptr(addr + 0x168)?, screen)?;
            control.frame = sprite.frame;
            control.index = Some(m.i32(addr + GuiButton::INDEX)?);
            control.position = position(m, addr + 0x198)?;
            control.screen_rect = sprite.rect;
        }
        "edit_box" => {
            let edit = GuiEditBox::from_addr(addr).ok_or("missing edit box")?;
            control.focused = Some(edit.focused(m)?);
            control.text = Some(encode_game_text(&edit.editor().text().read(m)?));
            control.position = position(m, addr + 0x250)?;
            if let Some(screen) = screen {
                control.screen_rect = edit_rect(m, screen, edit, control.position)?;
            }
        }
        _ => unreachable!(),
    }
    Ok(Some(control))
}
