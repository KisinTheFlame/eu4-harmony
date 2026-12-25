//! The native redraw computes the coast mask, fog, terrain and unit markers.
//! On the simulation thread it uses private scratch space and stops before
//! touching graphics. The GUI thread owns texture creation and sprite binding.
pub(super) mod camera;
use super::textures::{Extent, Renderer, Texture, TEXEL_BYTES, UPDATE_TEXTURE};
use super::{
    map_dirty::PanelMode,
    panels::{self, builders, widgets::WidgetPass},
    publication::{PublicationLease, PublicationRoot},
    Application, APP, SETTINGS,
};
use crate::d3d9::uploads::Ticket;
pub(super) use camera::follow_camera;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{
    application::{MINIMAP_ACQUIRE, MINIMAP_AFTER_ACQUIRE, SCRATCH_BYTES},
    gui::{diplomacy_page, functions::FIND_SPRITE},
    GuiWindow, InGameIdler, ValVec,
};
use eu4_harmony_core_native::points::{GameFunction, Point};
use std::cell::Cell;
use std::sync::{Arc, Mutex, MutexGuard};

const BITMAP: usize = 0x258;
const COAST_MASK: usize = 0x220;

#[repr(C, align(8))]
struct SimMinimapStub([u8; 0x288]);

// Only simulation enters the native fill with this storage. Teardown
// runs after the executor has quiesced and before it can dispatch again.
static mut STUB: SimMinimapStub = SimMinimapStub([0; 0x288]);
pub(super) fn sim_stub_addr() -> usize {
    (&raw mut STUB) as usize
}

pub(super) fn redraw_on_sim(m: &Memory, flag: u32) -> Result<()> {
    debug_assert!(super::on_sim());
    const DRAW: GameFunction<2> = GameFunction::at(eu4_harmony_core_native::objects::map_rva::MINIMAP_REDRAW);
    DRAW.call(m, [sim_stub_addr(), flag as usize])?;
    Ok(())
}

pub(super) fn release_sim_stub(m: &Memory) -> Result<()> {
    let addr = sim_stub_addr();
    let bitmap = m.ptr(addr + BITMAP)?;
    if bitmap != 0 {
        m.call(m.vslot(bitmap, 0)?, &[bitmap, 1])?;
        m.write(addr + BITMAP, &0usize.to_le_bytes())?;
    }
    if m.ptr(addr + COAST_MASK)? != 0 {
        super::vegetation::instances::FREE_FLAGS.call(m, [addr + COAST_MASK])?;
    }
    unsafe {
        STUB.0 = [0; 0x288];
    }
    Ok(())
}

pub(super) const WIDGET: usize = 0x778;
const TEXTURE: usize = 0x260;
const MINIMAP_SCENE: usize = 0x1e8;
const SCENE_RENDERER: usize = 0x88;
const SPRITE_NAME: usize = 0x268;
const SAVED_WIDGET: usize = 0x190;
const BITMAP_DATA: usize = 0x28;
const TEXTURE_LOOKUP: usize = 0x10b7e3a;
const RETURN: usize = 0x10b7ecd;
const CREATE: GameFunction<8> = GameFunction::at(0x16c10c0);
const SET_TEXTURE: GameFunction<4> = GameFunction::at(0x156be90);
const SCRATCH: usize = 0x70;
const SIXTH_ARGUMENT: usize = 0x28;
const UPDATE: usize = 0x10b7e65;
const BIND: usize = 0x10b7ea0;
const CLEAR_SHORTCUTS: GameFunction<1> = GameFunction::at(0x12498f0);
const SELECT_SHORTCUT: GameFunction<2> = GameFunction::at(0x1249820);
const SHORTCUTS: usize = 0x290;
const TUTORIAL_SHORTCUTS: usize = 0x2a8;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(CLEAR_SHORTCUTS, "48 89 5c 24 08 57 48 83 ec 20", "Clear minimap shortcut frames"),
        Point::keep(SELECT_SHORTCUT, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 20", "Highlight the named minimap shortcut"),
        Point::keep(0x822326, "b9 a8 02 00 00 ba 90 02 00 00", "Tutorial and ordinary shortcut lists").uses(&[TUTORIAL_SHORTCUTS, SHORTCUTS]),
        Point::keep(0x822370, "4b 8d 0c 40 49 8b 54 ca 08 49 8b 04 ca", "Map modes assigned to a shortcut").uses(&[8]),
        Point::keep(0x130a55b, "48 8b 4f 38 0f b6 5f 40", "Peace window and its open flag").uses(&[0x38, 0x40]),
        Point::keep(
            0x11c4d5e,
            "48 8b 4a 58 48 8b 81 38 01 00 00 48 85 c0 74 30 80 b8 f5 00 00 00 00 74 27 81 b9 50 01 00 00 65 01 00 00",
            "Diplomatic construction tool map selection",
        )
        .uses(&[0x138, GuiWindow::OPEN, 0x150]),
        Point::keep(0x11c4db3, "48 8b 4e 20 48 8b 14 c2 83 ba d8 00 00 00 01 74 10 83 79 2c 3b 74 19", "Construction tool map selection").uses(&[0xd8]),
        Point::keep(
            0x10b6b6a,
            "48 8b 8b 58 02 00 00 48 85 c9 74 0a 48 8b 01 ba 01 00 00 00 ff 10 48 8d 8b 68 02 00 00 e8 d4 ea fd fe 48 8d 8b 20 02 00 00",
            "Release the minimap bitmap and coast mask",
        )
        .uses(&[BITMAP, SPRITE_NAME, COAST_MASK]),
        Point::keep(
            0x833b63,
            "48 8b 87 e0 10 00 00 48 85 c0 74 13 48 8b 88 78 07 00 00 48 85 c9 74 07 33 d2 e8 ce 30 88 00",
            "the daily refresh redraws the current minimap",
        )
        .uses(&[InGameIdler::MINIMAP, WIDGET]),
        Point::keep(0x10b6eff, "44 8b 68 08 44 89 6c 24 40 44 8b 40 0c 44 89 44 24 48", "minimap bitmap width and height"),
        Point::mid_hook(0x10b6f9e, "48 8b 58 28 48 89 5d 90", "choose private minimap pixels before acquiring application scratch space", &CHOOSE_SCRATCH)
            .uses(&[BITMAP_DATA]),
        Point::mid_hook_after_call(0x10b7e33, "48 8b bd 90 01 00 00", "finish the minimap before looking up graphics resources", &PIXELS).uses(&[SAVED_WIDGET]),
        Point::keep(
            TEXTURE_LOOKUP,
            "4c 8b 87 60 02 00 00 48 8b 87 e8 01 00 00 48 8b 88 88 00 00 00 8b 5c 24 48 48 8b 54 24 70 44 8b cb 4d 85 c0 74 18",
            "minimap widget, texture, renderer, height and final pixels",
        )
        .uses(&[TEXTURE, SCRATCH, MINIMAP_SCENE, SCENE_RENDERER]),
        Point::keep(RETURN, "4c 8d 9c 24 50 02 00 00 49 8b 5b 48", "restore the minimap frame after releasing all marker storage"),
        Point::mid_hook(0x10b7e60, "4c 89 44 24 28", "destination of the existing minimap texture update", &TRANSFER).uses(&[SIXTH_ARGUMENT]),
        Point::keep(UPDATE, "c7 44 24 20 04 00 00 00 45 8b c5 ff 15 02 95 f1 00 eb 28", "update the full minimap and continue at sprite binding")
            .uses(&[TEXEL_BYTES, UPDATE_TEXTURE]),
        Point::keep(0x10b7e84, "c6 44 24 30 00 c7 44 24 20 0b 00 00 00 45 8b c5 e8 27 92 60 00", "create the minimap texture with initial pixels"),
        Point::keep(CREATE, "48 89 5c 24 08 57 48 83 ec 70 0f b6 84 24 b0 00 00 00", "create a texture with one level"),
        Point::keep(SET_TEXTURE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "bind the minimap texture to its sprite"),
        Point::keep(0x10b7eb8, "44 8b cb 45 8b c5 48 8b 97 60 02 00 00 48 8b c8 e8 c3 3f 4b 00", "bind the minimap at its bitmap dimensions"),
        Point::mid_hook_after_call(0x10b7e99, "48 89 87 60 02 00 00", "remember the initial minimap image", &CREATED).uses(&[TEXTURE]),
        Point::keep(BIND, "48 8d 97 68 02 00 00", "look up the minimap sprite before binding its texture").uses(&[SPRITE_NAME]),
        Point::replace_hook(0x10b6b30, "48 89 5c 24 08 57 48 83 ec 20", "retire the minimap when its widget is destroyed", &DESTROY),
    ];
    points.extend(camera::points());
    points
}

// These panels used to select a temporary map in their native opening
// callbacks. The GUI now owns their navigation, including the feedback tab
// underneath its rival picker. Never run a simulation map refresh here.
fn temporary_mode(m: &Memory, idler: usize, base: u32, valid: &dyn Fn() -> bool) -> Result<Option<u32>> {
    use eu4_harmony_core_world::domain::builders::Tab;

    let peace = m.ptr(idler + 0x12a8)?;
    if peace != 0 && m.u8(peace + 0x40)? != 0 {
        return Ok(Some(0x27));
    }
    if let builders::MapBuilder::Open(_) = builders::map_rows(m, idler, None)? {
        let builder = m.ptr(idler + 0x1100)?;
        let index = m.u32(builder + 0x38)? as usize;
        let Some(tab) = Tab::ALL.get(index) else { return Ok(None) };
        let tools = m.ptr(builder + 8)?;
        if *tab == Tab::States || tools == 0 {
            return Ok(None);
        }
        let tool = m.ptr(tools + index * 8)?;
        if tool == 0 {
            return Ok(None);
        }
        if *tab == Tab::Diplomacy {
            let dialog = m.ptr(tool + 0x138)?;
            if dialog == 0 || m.u8(dialog + GuiWindow::OPEN)? == 0 || m.i32(tool + 0x150)? == 0x165 {
                return Ok(Some(1));
            }
        } else if m.i32(tool + 0xd8)? == 1 {
            return Ok(Some(0x49));
        }
        return Ok((base != 0x3b).then_some(0x30));
    }
    if let Some(page) = panels::mechanics::open_country_page(m, idler, 4)? {
        if m.i32(page + diplomacy_page::TAB)? == 2 {
            return Ok(Some(0x33));
        }
    }
    if let Some(page) = panels::mechanics::open_country_page(m, idler, 1)? {
        let root = m.ptr(page + panels::ROOT)?;
        let child = WidgetPass::new(m, valid).subwindow(root, b"institutions_window")?;
        if child != 0 && m.u8(child + GuiWindow::OPEN)? != 0 {
            return Ok(Some(0x1d));
        }
    }
    Ok(None)
}

// The first shortcut containing the mode wins, even when it is not the
// first mode in that shortcut's cycle. Names are one-based.
fn shortcut(m: &Memory, groups: usize, mode: u32) -> Result<Option<usize>> {
    // The native LEA multiplies the group index by three, then scales by pointer size.
    let stride = size_of::<[usize; 3]>();
    for (index, at) in eu4_harmony_core_native::containers::entries(m, groups, stride, 256)?.into_iter().enumerate() {
        let modes = ValVec::<u32>::from_addr(at).ok_or("missing map shortcut group")?;
        if modes.read(m, 256)?.contains(&mode) {
            return Ok(Some(index + 1));
        }
    }
    Ok(None)
}

#[derive(Clone, Copy)]
struct TemporaryShortcut {
    root: PublicationRoot,
    panel: usize,
    base: PanelMode,
    mode: u32,
    overridden: bool,
}

thread_local! {
    static TEMPORARY: Cell<Option<TemporaryShortcut>> = const { Cell::new(None) };
}

pub(in crate::drawing) fn effective_mode(m: &Memory, idler: usize, root: PublicationRoot, base: i32, valid: &dyn Fn() -> bool) -> Result<i32> {
    if base == 0x25 {
        return Ok(base);
    }
    let Some(mode) = temporary_mode(m, idler, base as u32, valid)? else { return Ok(base) };
    let panel = m.ptr(idler + InGameIdler::MINIMAP)?;
    let previous = TEMPORARY.get().filter(|p| p.root.same_context(&root) && p.panel == panel);
    Ok(if overridden(previous, mode, base as u32) { base } else { mode as i32 })
}

// A real map switch while the same panel stays open takes precedence.
fn overridden(previous: Option<TemporaryShortcut>, mode: u32, base: u32) -> bool {
    previous.is_some_and(|p| p.mode == mode && (p.overridden || p.base.mode != base))
}

pub(super) fn project_shortcuts(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    if !super::on_main() || !panels::uses_ordered_inputs() || !valid() || lease.is_revoked() || lease.layers.is_none() {
        return Ok(());
    }
    // A nested acquire pins the same publication. This also checks the
    // idler and device generation before touching either GUI controller.
    let Ok(layers) = super::snapshot::WorldSnapshot::published_layers(idler) else { return Ok(()) };
    let base = layers.mode;
    base.adopt(m, idler)?;
    if !valid() || lease.is_revoked() {
        return Ok(());
    }
    let panel = m.ptr(idler + InGameIdler::MINIMAP)?;
    let root = lease.root();
    let previous = TEMPORARY.get().filter(|p| p.root.same_context(&root) && p.panel == panel);
    if panel == 0 {
        TEMPORARY.set(None);
        return Ok(());
    }
    let mode = if base.mode == 0x25 { None } else { temporary_mode(m, idler, base.mode, valid)? };
    let next = mode.map(|mode| TemporaryShortcut { root, panel, base, mode, overridden: overridden(previous, mode, base.mode) });
    let target = match next {
        Some(p) if !p.overridden && !previous.is_some_and(|old| old.mode == p.mode && old.base == base) => p.mode,
        None if previous.is_some_and(|p| !p.overridden && p.base == base) => base.mode,
        _ => {
            TEMPORARY.set(next);
            return Ok(());
        }
    };
    let settings = m.ptr(m.at(SETTINGS))?;
    if settings != 0 && valid() && !lease.is_revoked() && m.ptr(idler + InGameIdler::MINIMAP)? == panel {
        let groups = settings + if lease.alerts.as_ref().is_some_and(|a| a.tutorial) { TUTORIAL_SHORTCUTS } else { SHORTCUTS };
        if let Some(index) = shortcut(m, groups, target)? {
            let name = format!("custom_mapmode_{index}");
            eu4_harmony_core_native::game_string::with_string(m, name.as_bytes(), |s| SELECT_SHORTCUT.call(m, [panel, s]))?;
        } else {
            CLEAR_SHORTCUTS.call(m, [panel])?;
        }
        TEMPORARY.set(next);
        super::staged::bump_gui_reuse_epoch();
    }
    Ok(())
}

pub(super) fn current_widget(m: &Memory, idler: usize) -> Option<usize> {
    if idler == 0 {
        return None;
    }
    let panel = m.ptr(idler + InGameIdler::MINIMAP).ok().filter(|&p| p != 0)?;
    m.ptr(panel + WIDGET).ok().filter(|&p| p != 0)
}

fn is_current(m: &Memory, idler: usize, widget: usize) -> bool {
    current_widget(m, idler) == Some(widget)
}

struct Image {
    size: Extent,
    pixels: Vec<u8>,
}

impl Image {
    fn copy(m: &Memory, size: Extent, source: usize) -> Result<Self> {
        let len = size.byte_len()?;
        if len > SCRATCH_BYTES {
            return Err("minimap exceeds application scratch space".into());
        }
        let pixels = m.bytes(source, len)?;
        #[cfg(feature = "dev")]
        {
            if pixels != m.bytes(source, len)? {
                return Err("minimap pixels changed during capture".into());
            }
            log!("drawing: minimap image matches the native fill, {}x{}, {len} bytes", size.width, size.height);
        }
        Ok(Self { size, pixels })
    }
}

// A missing minimap is valid during interface construction. No native
// widget, scratch pointer, renderer or texture is published with the image.
#[derive(Default)]
pub(super) struct Snapshot {
    image: Option<Arc<Image>>,
    lifetime: Option<Arc<()>>,
}

// Several publications may coexist for the same widget. Its lifetime,
// rather than the newest image, determines which may still be submitted.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProducedTarget {
    CurrentPanel,
    Widget(usize),
}

struct Produced {
    target: ProducedTarget,
    lifetime: Arc<()>,
    image: Arc<Image>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Surface {
    texture: Texture,
    device_texture: usize,
}

impl Surface {
    fn read(m: &Memory, widget: usize) -> Result<Self> {
        let texture = Texture::read(m, widget + TEXTURE)?;
        Ok(Self { texture, device_texture: texture.device(m)? })
    }
}

#[derive(Clone, Copy)]
struct Target {
    renderer: Renderer,
    surface: Surface,
}

impl Target {
    fn bind(m: &Memory, widget: usize, image: &Image) -> Result<(Self, Ticket)> {
        if !super::on_main() {
            return Err("minimap submitted outside the GUI thread".into());
        }
        let idler = m.ptr(m.ptr(m.at(APP))? + Application::CURRENT_IDLER)?;
        if !is_current(m, idler, widget) {
            return Err("minimap no longer belongs to the current panel".into());
        }
        let scene = m.ptr(widget + MINIMAP_SCENE)?;
        let renderer = Renderer(m.ptr(scene + SCENE_RENDERER)?);
        let slot = widget + TEXTURE;
        let width = image.size.width as usize;
        let height = image.size.height as usize;
        let mut wrapper = m.ptr(slot)?;
        let create = wrapper == 0;
        if create {
            wrapper = CREATE.call(m, [renderer.0, image.pixels.as_ptr() as usize, width, height, 11, 0, 0, c"minimap".as_ptr() as usize])?;
            if wrapper == 0 {
                return Err("minimap texture creation failed".into());
            }
            m.write(slot, &wrapper.to_le_bytes())?;
        }
        let target = Self { renderer, surface: Surface::read(m, widget)? };
        let ticket = if create { Ticket::default() } else { target.upload(m, image)? };
        let sprite = FIND_SPRITE.call(m, [scene, widget + SPRITE_NAME])?;
        if sprite != 0 {
            SET_TEXTURE.call(m, [sprite, wrapper, width, height])?;
        }
        Ok((target, ticket))
    }

    fn upload(self, m: &Memory, image: &Image) -> Result<Ticket> {
        if !super::on_main() || self.surface.texture.device(m)? != self.surface.device_texture {
            return Err("minimap destination unavailable".into());
        }
        let ticket = self.renderer.upload(m, self.surface.texture, image.size, &image.pixels)?;
        #[cfg(feature = "dev")]
        log!("drawing: minimap submitted, {}x{}", image.size.width, image.size.height);
        Ok(ticket)
    }
}

enum Transfer {
    Resident(Option<Surface>),
    BeforeDraw(Target),
    Published(Target),
    Queued(Target, Ticket),
    Retry(Target),
}

impl Transfer {
    fn ordered_surface(&self) -> Option<Surface> {
        match self {
            Self::Resident(surface) => *surface,
            Self::Queued(target, _) => Some(target.surface),
            _ => None,
        }
    }
}

struct Current {
    // Only the GUI thread resolves the live texture from this identity.
    widget: usize,
    image: Arc<Image>,
    transfer: Transfer,
}

#[derive(Default)]
struct State {
    current: Option<Current>,
    staged: Option<Current>,
    changed: bool,
    produced: Option<Produced>,
}

impl State {
    fn promote(&mut self) {
        if let Some(next) = self.staged.take() {
            self.current = Some(next);
            self.changed = true;
        }
    }

    fn reset(&mut self) {
        *self = Self { changed: true, ..Self::default() };
    }
}

#[derive(Default)]
struct Store(Mutex<State>);

impl Store {
    fn lock(&self) -> MutexGuard<'_, State> {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = state.current.as_mut() {
            if let Transfer::Queued(target, ref ticket) = c.transfer {
                if let Some(success) = ticket.result() {
                    c.transfer = if success { Transfer::Resident(Some(target.surface)) } else { Transfer::Retry(target) };
                }
            }
        }
        state
    }

    fn replace(&self, widget: usize, image: Image, transfer: Transfer) {
        let next = Current { widget, image: Arc::new(image), transfer };
        let mut state = self.lock();
        state.produced = None;
        // A command-only turn can redraw the minimap before dispatching
        // the next day. Keep the previous frame and its resident pixels
        // together until a world frame actually publishes the new image.
        if let Transfer::BeforeDraw(target) = next.transfer {
            if !state.changed
                && state
                    .current
                    .as_ref()
                    .is_some_and(|old| old.widget == widget && old.image.size == next.image.size && old.transfer.ordered_surface() == Some(target.surface))
            {
                state.staged = Some(next);
                return;
            }
        }
        *state = State { current: Some(next), staged: None, changed: true, produced: None };
    }

    fn retire(&self, widget: usize) {
        let mut state = self.lock();
        if state.produced.as_ref().is_some_and(|p| p.target == ProducedTarget::Widget(widget)) {
            state.produced = None;
        }
        if state.current.as_ref().is_some_and(|c| c.widget == widget) {
            state.current = None;
            state.staged = None;
            state.changed = true;
        }
    }

    fn produce(&self, target: ProducedTarget, image: Image) {
        let mut state = self.lock();
        let lifetime = state.produced.as_ref().filter(|p| p.target == target).map(|p| p.lifetime.clone()).unwrap_or_default();
        state.produced = Some(Produced { target, lifetime, image: Arc::new(image) });
    }

    fn capture(&self) -> Snapshot {
        let mut state = self.lock();
        if let Some(p) = &state.produced {
            return Snapshot { image: Some(p.image.clone()), lifetime: Some(p.lifetime.clone()) };
        }
        state.promote();
        state.changed = false;
        let image = state.current.as_mut().map(|c| {
            if let Transfer::BeforeDraw(target) = c.transfer {
                c.transfer = Transfer::Published(target);
            }
            c.image.clone()
        });
        Snapshot { image, lifetime: None }
    }

    fn submit_produced(
        &self,
        current: Option<usize>,
        lifetime: &Arc<()>,
        image: &Arc<Image>,
        bind: impl FnOnce(usize, &Image) -> Result<(Target, Ticket)>,
    ) -> Result<()> {
        let live = |p: &&Produced| Arc::ptr_eq(&p.lifetime, lifetime);
        let widget = {
            let state = self.lock();
            let widget = match state.produced.as_ref().filter(live).ok_or("retired minimap")?.target {
                ProducedTarget::Widget(widget) => widget,
                ProducedTarget::CurrentPanel => {
                    let Some(widget) = current else { return Ok(()) };
                    widget
                }
            };
            if state.current.as_ref().is_some_and(|c| c.widget == widget && Arc::ptr_eq(&c.image, image) && c.transfer.ordered_surface().is_some()) {
                return Ok(());
            }
            widget
        };
        let (target, ticket) = bind(widget, image)?;
        let mut state = self.lock();
        state.produced.as_ref().filter(live).ok_or("minimap retired during upload")?;
        state.current = Some(Current { widget, image: image.clone(), transfer: Transfer::Queued(target, ticket) });
        state.staged = None;
        state.changed = false;
        Ok(())
    }

    fn submit(&self, frame: &Snapshot, upload: impl FnOnce(Target, &Image) -> Result<Ticket>) -> Result<()> {
        let Some(image) = &frame.image else {
            return if self.lock().current.is_none() { Ok(()) } else { Err("minimap appeared after publication".into()) };
        };
        let matches = |c: &&Current| Arc::ptr_eq(&c.image, image);
        let target = match self.lock().current.as_ref().filter(matches).ok_or("minimap superseded")?.transfer {
            Transfer::Resident(_) | Transfer::Queued(..) => return Ok(()),
            Transfer::BeforeDraw(t) | Transfer::Published(t) | Transfer::Retry(t) => t,
        };
        let result = upload(target, image);
        let mut state = self.lock();
        let current = state.current.as_mut().filter(|c| Arc::ptr_eq(&c.image, image)).ok_or("minimap retired during upload")?;
        current.transfer = Transfer::Queued(target, result.inspect_err(|_| current.transfer = Transfer::Retry(target))?);
        Ok(())
    }

    fn retrying(&self) -> bool {
        self.lock().current.as_ref().is_some_and(|c| matches!(c.transfer, Transfer::Retry(_)))
    }

    fn waiting(&self, unpublished_only: bool) -> Option<Snapshot> {
        let mut state = self.lock();
        state.promote();
        let current = state.current.as_ref()?;
        match current.transfer {
            Transfer::Resident(_) | Transfer::Queued(..) => None,
            Transfer::Published(_) | Transfer::Retry(_) if unpublished_only => None,
            _ => Some(Snapshot { image: Some(current.image.clone()), lifetime: None }),
        }
    }
}

static STORE: Store = Store(Mutex::new(State { current: None, staged: None, changed: false, produced: None }));

pub(super) fn capture() -> Snapshot {
    STORE.capture()
}

impl Snapshot {
    pub(super) fn submit(&self, m: &Memory) -> Result<()> {
        if let (Some(image), Some(lifetime)) = (&self.image, &self.lifetime) {
            if !super::on_main() {
                return Err("minimap submitted outside the GUI thread".into());
            }
            let idler = m.ptr(m.ptr(m.at(APP))? + Application::CURRENT_IDLER)?;
            return STORE.submit_produced(current_widget(m, idler), lifetime, image, |widget, image| Target::bind(m, widget, image));
        }
        STORE.submit(self, |target, image| target.upload(m, image))
    }
}

pub(super) fn superseded() -> bool {
    STORE.lock().changed
}

// A new minimap often precedes frame preparation. Only a failed submission
// needs to force the next draw down the inline recovery path.
pub(super) fn retrying() -> bool {
    STORE.retrying()
}

fn flush(m: &Memory, unpublished_only: bool) {
    if let Some(frame) = STORE.waiting(unpublished_only) {
        if let Err(e) = frame.submit(m) {
            log_once!("drawing: inline minimap update failed: {e}");
        }
    }
}

pub(super) fn flush_inline(m: &Memory) {
    flush(m, false);
}

// Without an active prepared frame no L1 reader can use the old image.
pub(super) fn flush_unpublished(m: &Memory) {
    flush(m, true);
}

pub(super) fn drain(m: &Memory) {
    before_draw();
    // A transition may leave this widget alive. Its scratch pixels cannot
    // be recovered after redraw, so keep the last image until destruction.
    flush_inline(m);
}

pub(super) fn reset() {
    before_draw();
    TEMPORARY.set(None);
    STORE.lock().reset();
}

struct Scratch {
    pixels: Vec<u8>,
    size: Extent,
}

impl Scratch {
    fn begin(size: Extent) -> Result<usize> {
        if let Some(outer) = PRIVATE_SCRATCH.take() {
            PRIVATE_SCRATCH.set(Some(outer));
            return Err("nested minimap redraw".into());
        }
        let len = size.byte_len()?;
        if len > SCRATCH_BYTES {
            return Err("minimap exceeds simulation scratch space".into());
        }
        // Preserve the native allocation bound, touching only the bitmap.
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(SCRATCH_BYTES).map_err(|e| e.to_string())?;
        pixels.resize(len, 0);
        let addr = pixels.as_mut_ptr() as usize;
        PRIVATE_SCRATCH.set(Some(Self { pixels, size }));
        Ok(addr)
    }

    fn finish(self) -> Image {
        Image { size: self.size, pixels: self.pixels.to_vec() }
    }
}

thread_local! {
    static PRIVATE_SCRATCH: Cell<Option<Scratch>> = const { Cell::new(None) };
    static PREPARING: Cell<bool> = const { Cell::new(false) };
}

// Bypass both halves of the optional application scratch guard. The
// shared path still runs its own acquire and release, even on nested draws.
mid_hook! {
    CHOOSE_SCRATCH(ctx) -> Shared = MINIMAP_ACQUIRE, Private = MINIMAP_AFTER_ACQUIRE, Skip = RETURN => {
        unsafe {
            ctx.rbx = *((ctx.rax + BITMAP_DATA) as *const usize);
            *(ctx.frame_addr(-0x70) as *mut usize) = ctx.rbx;
        }
        if !(super::producing_layers() || (super::on_sim() && super::panels::uses_ordered_inputs())) {
            return Exit::Shared;
        }
        match Scratch::begin(Extent { width: ctx.r13d(), height: ctx.r8d() }) {
            Ok(addr) => {
                ctx.r15 = addr;
                Exit::Private
            }
            Err(e) => {
                log_once!("drawing: cannot allocate minimap pixels: {e}");
                Exit::Skip
            }
        }
    }
}

mid_hook! {
    PIXELS(ctx) -> Native = TEXTURE_LOOKUP, Done = RETURN => {
        ctx.rdi = unsafe { *(ctx.frame_addr(SAVED_WIDGET as isize) as *const usize) };
        if let Some(scratch) = PRIVATE_SCRATCH.take() {
            let target = if ctx.rdi == sim_stub_addr() { ProducedTarget::CurrentPanel } else { ProducedTarget::Widget(ctx.rdi) };
            STORE.produce(target, scratch.finish());
            Exit::Done
        } else {
            Exit::Native
        }
    }
}

pub(super) fn prepare<R>(run: impl FnOnce() -> R) -> R {
    struct Guard(bool);
    impl Drop for Guard {
        fn drop(&mut self) {
            // A nested draw or transition also closes the outer scope.
            PREPARING.set(self.0 && PREPARING.get());
        }
    }
    let _guard = Guard(PREPARING.replace(true));
    run()
}

pub(super) fn before_draw() {
    PREPARING.set(false);
}

fn transfer(m: &Memory, widget: usize, renderer: Renderer, wrapper: usize) -> Result<Transfer> {
    let surface = Surface::read(m, widget)?;
    if !PREPARING.get() || !super::on_main() {
        return Ok(Transfer::Resident(Some(surface)));
    }
    let idler = m.ptr(m.ptr(m.at(APP))? + Application::CURRENT_IDLER)?;
    if !is_current(m, idler, widget) || m.ptr(widget + TEXTURE)? != wrapper {
        return Ok(Transfer::Resident(None));
    }
    Ok(Transfer::BeforeDraw(Target { renderer, surface }))
}

mid_hook! {
    TRANSFER(ctx) -> Native = UPDATE, Bind = BIND => {
        let m = eu4_harmony_core_native::hooked_memory();
        let size = Extent { width: ctx.r13d(), height: ctx.r9d() };
        let widget = ctx.rdi;
        match Image::copy(&m, size, ctx.rdx) {
            Ok(image) => {
                let action = transfer(&m, widget, Renderer(ctx.rcx), ctx.r8).unwrap_or(Transfer::Resident(None));
                let deferred = matches!(action, Transfer::BeforeDraw(_));
                STORE.replace(widget, image, action);
                if deferred {
                    return Exit::Bind;
                }
            }
            Err(e) => {
                STORE.retire(widget);
                log!("drawing: using native minimap transfer: {e}");
            }
        }
        unsafe { *(ctx.stack_addr(SIXTH_ARGUMENT as isize) as *mut usize) = ctx.r8 };
        Exit::Native
    }
}

mid_hook! {
    CREATED(ctx) -> Bind = BIND => {
        unsafe { *((ctx.rdi + TEXTURE) as *mut usize) = ctx.rax };
        let size = Extent { width: ctx.r13d(), height: ctx.ebx() };
        let m = eu4_harmony_core_native::hooked_memory();
        let source = m.ptr(ctx.stack_addr(SCRATCH as isize));
        match source.and_then(|pixels| Image::copy(&m, size, pixels)) {
            Ok(image) if ctx.rax != 0 => STORE.replace(ctx.rdi, image, Transfer::Resident(Surface::read(&m, ctx.rdi).ok())),
            _ => STORE.retire(ctx.rdi),
        }
        Exit::Bind
    }
}

replace_hook! {
    DESTROY(ctx) => {
        STORE.retire(ctx.rcx);
        Replace::Original
    }
}

#[cfg(test)]
pub(in crate::drawing) mod tests {
    use super::*;

    #[test]
    fn minimap_temporary_modes_follow_live_gui_controllers() {
        use eu4_harmony_core_native::test_image::Object;
        let m = Memory { base: 0 };
        let peace = Object::new(0x48).u8(0x40, 1);
        let root = Object::new(0x400).u8(GuiWindow::OPEN, 1);
        let tool = Object::new(0x100);
        let builder = Object::new(0x40).points_to(0x30, root).points_to(8, Object::new(8).u64(0, tool.at() as u64));
        let idler = Object::new(0x12b0).u64(0x12a8, peace.at() as u64).points_to(0x1100, builder);
        let mode = |base| temporary_mode(&m, idler.at(), base, &|| true).unwrap();
        let context = crate::drawing::scene::test_root();
        let effective = |base| effective_mode(&m, idler.at(), context, base, &|| true).unwrap();
        assert_eq!(mode(1), Some(0x27));
        assert_eq!(effective(1), 0x27);
        assert_eq!(effective(0x25), 0x25);
        peace.set(0x40, &[0]);
        assert_eq!(mode(1), Some(0x30));
        assert_eq!(mode(0x3b), None);
        assert_eq!(effective(0x3b), 0x3b);
        tool.set(0xd8, &1i32.to_le_bytes());
        assert_eq!(mode(1), Some(0x49));
        let mut base = PanelMode::default();
        base.mode = 1;
        TEMPORARY.set(Some(TemporaryShortcut { root: context, panel: 0, base, mode: 0x49, overridden: false }));
        assert_eq!(effective(1), 0x49);
        assert_eq!(effective(17), 17);
        TEMPORARY.set(None);
    }

    #[test]
    fn minimap_shortcuts_use_the_first_matching_cycle_and_clear_missing_modes() {
        let m = Memory { base: 0 };
        let events = [0x33u32, 0x1d];
        let map = [1u32, 0x1d];
        let group = |values: &[u32]| {
            let start = values.as_ptr() as usize;
            let end = start + size_of_val(values);
            [start, end, end]
        };
        let cycles = [group(&events), group(&map)];
        let groups = [cycles.as_ptr() as usize, cycles.as_ptr() as usize + size_of_val(&cycles)];
        let list = groups.as_ptr() as usize;
        assert_eq!(shortcut(&m, list, 0x1d).unwrap(), Some(1));
        assert_eq!(shortcut(&m, list, 1).unwrap(), Some(2));
        assert_eq!(shortcut(&m, list, 0x30).unwrap(), None);
    }

    fn image(value: u8) -> Image {
        Image { size: Extent { width: 1, height: 1 }, pixels: vec![value, 23, 71, 255] }
    }

    fn target() -> Target {
        static DEVICE: usize = 0x1234;
        let slot = std::ptr::addr_of!(DEVICE) as usize;
        let texture = Texture::read(&Memory { base: 0 }, std::ptr::addr_of!(slot) as usize).unwrap();
        Target { renderer: Renderer(19), surface: Surface { texture, device_texture: DEVICE } }
    }

    #[test]
    fn simulation_pixels_bind_to_the_current_panel_even_after_replacement() {
        let store = Store::default();
        store.produce(ProducedTarget::CurrentPanel, image(9));
        let frame = store.capture();
        let lifetime = frame.lifetime.as_ref().unwrap();
        let pixels = frame.image.as_ref().unwrap();
        store.submit_produced(None, lifetime, pixels, |_, _| panic!("no panel")).unwrap();
        for id in [3, 4] {
            store
                .submit_produced(Some(id), lifetime, pixels, |widget, contents| {
                    assert_eq!(widget, id);
                    assert_eq!(contents.pixels[0], 9);
                    Ok((target(), Ticket::default()))
                })
                .unwrap();
            store.retire(id);
        }
    }

    #[test]
    fn private_pixels_are_submitted_on_the_gui_thread_even_when_the_next_image_is_ready() {
        let store = Store::default();
        let size = Extent { width: 1, height: 1 };
        let gui = std::thread::current().id();
        let frame = std::thread::scope(|threads| {
            threads
                .spawn(|| {
                    assert_ne!(gui, std::thread::current().id());
                    let address = Scratch::begin(size).unwrap();
                    assert!(Scratch::begin(size).is_err());
                    Memory { base: 0 }.write(address, &[8, 6, 7, 255]).unwrap();
                    let scratch = PRIVATE_SCRATCH.take().unwrap();
                    assert!(scratch.pixels.capacity() >= SCRATCH_BYTES);
                    store.produce(ProducedTarget::Widget(3), scratch.finish());
                    let frame = store.capture();
                    store.produce(ProducedTarget::Widget(3), image(9));
                    assert!(store.lock().current.is_none());
                    frame
                })
                .join()
                .unwrap()
        });
        let lifetime = frame.lifetime.as_ref().unwrap();
        let pixels = frame.image.as_ref().unwrap();
        assert_eq!(pixels.pixels.capacity(), 4);
        let (ticket, report) = Ticket::deferred();
        store
            .submit_produced(None, lifetime, pixels, |widget, image| {
                assert_eq!(gui, std::thread::current().id());
                assert_eq!(widget, 3);
                assert_eq!(image.pixels, [8, 6, 7, 255]);
                Ok((target(), ticket))
            })
            .unwrap();
        store.submit_produced(None, lifetime, pixels, |_, _| panic!("duplicate upload")).unwrap();
        report(false);
        assert!(store.retrying());
        store.submit_produced(None, lifetime, pixels, |_, _| Ok((target(), Ticket::default()))).unwrap();
        assert!(!store.retrying());
        let next = store.capture();
        store
            .submit_produced(None, next.lifetime.as_ref().unwrap(), next.image.as_ref().unwrap(), |_, image| {
                assert_eq!(image.pixels[0], 9);
                Ok((target(), Ticket::default()))
            })
            .unwrap();
        store.retire(3);
        store.produce(ProducedTarget::Widget(3), image(10));
        assert!(store.submit_produced(None, lifetime, pixels, |_, _| panic!("reused widget address")).is_err());
    }

    pub(in crate::drawing) fn check_skipped_frame() {
        use crate::drawing::{colors, snapshot, textures::COLORS};
        let target = target();
        STORE.replace(3, image(7), Transfer::BeforeDraw(target));
        let frame = capture();
        assert!(snapshot::ready_for_native_pass());
        snapshot::finish_skipped(|| panic!("a minimap alone can wait"));

        COLORS.stage(colors::Image::default(), target.surface.texture, target.renderer);
        snapshot::finish_skipped(|| {
            COLORS.reset();
            assert!(STORE.submit(&frame, |_, _| Err("device unavailable".into())).is_err());
        });
        assert!(retrying());
        assert!(!snapshot::ready_for_native_pass());
        let mut copied = Vec::new();
        snapshot::finish_skipped(|| {
            STORE
                .submit(&frame, |_, image| {
                    copied.push(image.pixels[0]);
                    Ok(Ticket::default())
                })
                .unwrap();
        });
        assert_eq!(copied, [7]);
        assert!(snapshot::ready_for_native_pass());
        snapshot::finish_skipped(|| panic!("already resident"));
    }

    #[test]
    fn cold_and_synchronous_images_outlive_the_entire_scratch_buffer() {
        let store = Store::default();
        let empty = store.capture();
        store.submit(&empty, |_, _| panic!("missing widget")).unwrap();
        let mut pixels = [1u8, 2, 3, 255, 50, 60, 70, 255, 23, 42, 65, 255, 88, 99, 111, 255];
        let expected = pixels;
        let size = Extent { width: 2, height: 2 };
        let first = Image::copy(&Memory { base: 0 }, size, pixels.as_ptr() as usize).unwrap();
        store.replace(5, first, Transfer::Resident(Some(target().surface)));
        pixels.fill(0);
        assert!(store.submit(&empty, |_, _| panic!("different generation")).is_err());
        let frame = store.capture();
        assert!(!store.lock().changed);
        assert_eq!(frame.image.as_ref().unwrap().size, size);
        assert_eq!(frame.image.as_ref().unwrap().pixels, expected);
        store.submit(&frame, |_, _| panic!("initial texture was created synchronously")).unwrap();
        let idle = store.capture();
        assert!(Arc::ptr_eq(frame.image.as_ref().unwrap(), idle.image.as_ref().unwrap()));
        store.replace(5, image(99), Transfer::Resident(Some(target().surface)));
        assert!(store.lock().changed);
        assert!(store.submit(&frame, |_, _| panic!("stale frame")).is_err());
        assert_eq!(frame.image.as_ref().unwrap().pixels, expected);
        store.submit(&store.capture(), |_, _| panic!("duplicate paused refresh")).unwrap();
    }

    #[test]
    fn a_turn_without_publication_keeps_l1_on_the_resident_image_until_the_next_world_frame() {
        let store = Store::default();
        store.replace(3, image(1), Transfer::Resident(Some(target().surface)));
        let old = store.capture();
        store.replace(3, image(2), Transfer::BeforeDraw(target()));
        let first = Arc::downgrade(&store.lock().staged.as_ref().unwrap().image);
        store.replace(3, image(3), Transfer::BeforeDraw(target()));
        assert!(first.upgrade().is_none());
        assert!(!store.lock().changed);
        store.submit(&old, |_, _| panic!("L1 updated a resident image")).unwrap();
        assert_eq!(old.image.as_ref().unwrap().pixels[0], 1);
        let next = store.capture();
        assert!(store.lock().staged.is_none());
        assert!(store.submit(&old, |_, _| panic!("stale L1")).is_err());
        assert!(store.waiting(true).is_none());
        store
            .submit(&next, |_, i| {
                assert_eq!(i.pixels[0], 3);
                Ok(Ticket::default())
            })
            .unwrap();
        store.submit(&next, |_, _| panic!("duplicate upload")).unwrap();
    }

    #[test]
    fn replacing_the_surface_or_reusing_a_destroyed_widget_always_retires_the_old_frame() {
        let store = Store::default();
        for destroy in [false, true] {
            let mut destination = target();
            store.replace(3, image(1), Transfer::Resident(Some(destination.surface)));
            let old = store.capture();
            store.replace(3, image(2), Transfer::BeforeDraw(destination));
            if destroy {
                store.retire(3);
            } else {
                destination.surface.device_texture += 8;
            }
            store.replace(3, image(3), Transfer::BeforeDraw(destination));
            assert!(store.lock().changed);
            assert!(store.lock().staged.is_none());
            assert!(store.submit(&old, |_, _| panic!("retired device")).is_err());
            assert_eq!(store.waiting(true).unwrap().image.unwrap().pixels[0], 3);
        }
    }

    #[test]
    fn drain_promotes_the_last_staged_image_and_reset_forgets_it_even_after_failure() {
        let store = Store::default();
        store.replace(3, image(1), Transfer::Resident(Some(target().surface)));
        let old = store.capture();
        store.replace(3, image(2), Transfer::BeforeDraw(target()));
        let drain = store.waiting(false).unwrap();
        assert_eq!(drain.image.as_ref().unwrap().pixels[0], 2);
        assert!(store.submit(&drain, |_, _| Err("device unavailable".into())).is_err());
        assert!(store.retrying());
        assert!(store.submit(&old, |_, _| panic!("stale frame")).is_err());
        let retry = store.waiting(false).unwrap();
        assert!(Arc::ptr_eq(retry.image.as_ref().unwrap(), drain.image.as_ref().unwrap()));
        store.lock().reset();
        assert!(store.submit(&retry, |_, _| panic!("resource reset")).is_err());
        assert!(!store.retrying());
        assert!(store.waiting(false).is_none());
    }

    #[test]
    fn retired_minimap_cannot_report_failure_for_a_replacement() {
        let store = Store::default();
        store.replace(3, image(1), Transfer::BeforeDraw(target()));
        let first = store.capture();
        let (ticket, report) = Ticket::deferred();
        store.submit(&first, |_, _| Ok(ticket)).unwrap();
        store.submit(&first, |_, _| panic!("duplicate upload")).unwrap();
        store.replace(3, image(2), Transfer::BeforeDraw(target()));
        let second = store.capture();
        report(false);
        assert!(!store.retrying());
        let (ticket, report) = Ticket::deferred();
        store.submit(&second, |_, _| Ok(ticket)).unwrap();
        report(false);
        assert!(store.retrying());
        store
            .submit(&second, |_, image| {
                assert_eq!(image.pixels[0], 2);
                Ok(Ticket::default())
            })
            .unwrap();
        assert!(!store.retrying());
    }

    #[test]
    fn latest_full_redraw_wins_and_repeated_draws_do_not_upload_again() {
        let store = Store::default();
        store.replace(3, image(1), Transfer::BeforeDraw(target()));
        store.replace(3, image(2), Transfer::BeforeDraw(target()));
        assert!(!store.retrying());
        let frame = store.capture();
        assert!(store.waiting(true).is_none());
        assert!(store.waiting(false).is_some());
        let mut calls = 0;
        store
            .submit(&frame, |t, i| {
                calls += 1;
                assert_eq!(t.renderer.0, 19);
                assert_eq!(i.pixels, [2, 23, 71, 255]);
                Ok(Ticket::default())
            })
            .unwrap();
        assert_eq!(calls, 1);
        assert!(store.waiting(false).is_none());
        store.submit(&frame, |_, _| panic!("duplicate L1 upload")).unwrap();
    }

    #[test]
    fn skipped_draws_and_failed_uploads_keep_the_complete_image_for_inline_recovery() {
        let store = Store::default();
        store.replace(3, image(7), Transfer::BeforeDraw(target()));
        let skipped = store.waiting(true).unwrap();
        assert!(store.submit(&skipped, |_, _| Err("device unavailable".into())).is_err());
        assert!(store.retrying());
        assert!(store.waiting(true).is_none());
        let retry = store.waiting(false).unwrap();
        assert!(Arc::ptr_eq(skipped.image.as_ref().unwrap(), retry.image.as_ref().unwrap()));
        store
            .submit(&retry, |_, i| {
                assert_eq!(i.pixels, [7, 23, 71, 255]);
                Ok(Ticket::default())
            })
            .unwrap();
        assert!(!store.retrying());
        assert!(store.waiting(false).is_none());
    }

    #[test]
    fn destruction_and_replacement_during_upload_do_not_acknowledge_the_next_widget() {
        let store = Store::default();
        store.replace(3, image(7), Transfer::BeforeDraw(target()));
        let old = store.capture();
        assert!(store
            .submit(&old, |_, _| {
                store.retire(3);
                store.replace(4, image(7), Transfer::BeforeDraw(target()));
                Ok(Ticket::default())
            })
            .is_err());
        store.retire(3);
        assert!(store.waiting(true).is_some());
        assert!(store.submit(&old, |_, _| panic!("stale texture")).is_err());
        let next = store.capture();
        store.retire(4);
        assert!(store.submit(&next, |_, _| panic!("destroyed texture")).is_err());
        assert!(store.waiting(false).is_none());
    }

    #[test]
    fn replays_require_the_widget_still_owned_by_the_current_panel() {
        let m = Memory { base: 0 };
        let mut idler = vec![0u8; InGameIdler::MINIMAP + 8];
        let mut panel = vec![0u8; WIDGET + 8];
        let at = idler.as_ptr() as usize;
        assert!(!is_current(&m, at, 7));
        idler[InGameIdler::MINIMAP..].copy_from_slice(&(panel.as_ptr() as usize).to_le_bytes());
        panel[WIDGET..].copy_from_slice(&7usize.to_le_bytes());
        assert!(is_current(&m, at, 7));
        panel[WIDGET..].copy_from_slice(&8usize.to_le_bytes());
        assert!(!is_current(&m, at, 7));
        assert!(!is_current(&m, at, 0));
    }

    #[test]
    fn the_draw_site_closes_preparation_even_inside_a_nested_frame() {
        assert!(!PREPARING.get());
        prepare(|| {
            assert!(PREPARING.get());
            prepare(|| assert!(PREPARING.get()));
            assert!(PREPARING.get());
            prepare(before_draw);
            assert!(!PREPARING.get());
        });
        assert!(!PREPARING.get());
    }

    #[test]
    fn invalid_extents_cannot_read_beyond_application_scratch() {
        let m = Memory { base: 0 };
        let source = [0u8; 4];
        for (width, height) in [(0, 1), (1, 0), (u32::MAX, 2), (8192, 8192)] {
            assert!(Image::copy(&m, Extent { width, height }, source.as_ptr() as usize).is_err());
            assert!(Scratch::begin(Extent { width, height }).is_err());
        }
    }
}
