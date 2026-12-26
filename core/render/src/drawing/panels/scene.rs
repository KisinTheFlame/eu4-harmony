//! Country window layout, caption preparation and GUI traversal.
pub(super) mod bindings;
mod children;
pub(super) use children::show_open_page_elements;
#[cfg(test)]
pub(super) use children::VISIT;
mod walk;

use super::{Roots, Selection, TABS};
use crate::drawing::actions::CurrentBinding;
use crate::input::GuiPos;
pub(in crate::drawing) use bindings::current_page_action;
pub(super) use bindings::live_entry;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{memory::Memory, objects::GuiWindow, points::Point};
const ICON_HIDDEN: usize = eu4_harmony_core_native::objects::gui::GuiElement::ICON_HIDDEN;
const DRAW_LIST: usize = eu4_harmony_core_native::objects::gui::GuiScene::DRAW_LIST;
const PARENT: usize = eu4_harmony_core_native::objects::gui::GuiScene::PARENT;
const TREE: usize = eu4_harmony_core_native::objects::gui::GuiScene::ROOT;
const OWNER: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::OWNER;
const NODE: usize = eu4_harmony_core_native::objects::gui::GuiWindow::NODE;
use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};

pub(super) const FRONT: usize = 0x1410;
const BACK: usize = 0x168;
const BUTTON: usize = 0x290;
const CHILD: usize = 0x100;
const NEXT: usize = 0xf8;
pub(super) const SHOW: usize = 0x52c;
pub(super) const HIDE: usize = 0x534;
const DURATION: usize = 0x554;
const CURVE: usize = 0x568;
const OWN_NODE: usize = 0x18;
const BUTTON_HIDDEN: usize = 0x100;
const LOCAL_X: usize = 0x9c;
const LOCAL_Y: usize = 0xa0;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0x820c94, "48 8b 8b 10 14 00 00 48 85 c9 74 06 48 8b 01 ff 50 60", "last window brought forward on page selection").uses(&[FRONT]),
        Point::keep(0x1571d87, "48 8b 89 68 01 00 00", "background sprite shown with the page").uses(&[BACK]),
        Point::keep(0x15aeda6, "48 8b 89 90 02 00 00", "button frame sprite").uses(&[BUTTON]),
        Point::keep(0x15465b7, "48 8b 99 10 01 00 00", "window's scene parent").uses(&[PARENT]),
        Point::keep(0x1544bf1, "49 89 8e 2c 05 00 00 48 8b 85 30 03 00 00 48 8b 08 49 89 8e 34 05 00 00", "page show and hide positions").uses(&[SHOW, HIDE]),
        Point::keep(0x1544c1c, "f3 41 0f 11 86 54 05 00 00", "page slide duration in seconds").uses(&[DURATION]),
        Point::keep(0x1546bb3, "8b 81 68 05 00 00", "page slide curve").uses(&[CURVE]),
        Point::keep(0x1547dd6, "83 7b e8 00 74 0d", "window GUI minus 0x18 controls its own drawing node"),
        Point::keep(0x15aeb36, "80 b9 00 01 00 00 00", "button show prohibition").uses(&[BUTTON_HIDDEN]),
    ];

    points.extend(walk::points());
    points.extend(children::points());
    points
}

#[derive(Clone, Copy)]
struct Window {
    root: usize,
    node: usize,
    background: usize,
    sprite: usize,
    origin: Origin,
    show: GuiPos,
    hide: GuiPos,
    duration: f32,
    curve: u32,
    own: bool,
}

#[derive(Clone, Copy, Default)]
struct Origin {
    x: f32,
    y: f32,
}

fn position(m: &Memory, address: usize) -> Result<GuiPos> {
    let pair = m.u64(address)?;
    Ok(GuiPos::new(pair as i32, (pair >> 32) as i32))
}

impl Window {
    fn absent() -> Self {
        Self {
            root: 0,
            node: 0,
            background: 0,
            sprite: 0,
            origin: Origin::default(),
            show: GuiPos::new(0, 0),
            hide: GuiPos::new(0, 0),
            duration: 0.,
            curve: 0,
            own: false,
        }
    }

    fn capture(m: &Memory, root: usize) -> Result<Self> {
        let node = m.ptr(root + NODE)?;
        if node == 0 || m.ptr(node + OWNER)? != root + GuiWindow::GUI {
            return Err("invalid country page container".into());
        }
        let background = m.ptr(root + GuiWindow::BACKGROUND)?;
        // A local translation is the current GUI position relative to
        // this container's center. Keep its origin even if the native
        // slide subsequently moves. The walk needn't borrow a controller.
        let [x, y] = position(m, root + GuiWindow::POSITION)?.xy();
        let origin = Origin { x: f32::from_bits(m.u32(node + LOCAL_X)?) - x as f32, y: f32::from_bits(m.u32(node + LOCAL_Y)?) + y as f32 };
        Ok(Self {
            origin,
            root,
            node,
            background,
            sprite: if background != 0 { m.ptr(background + BACK)? } else { 0 },
            show: position(m, root + SHOW)?,
            hide: position(m, root + HIDE)?,
            duration: f32::from_bits(m.u32(root + DURATION)?),
            curve: m.u32(root + CURVE)?,
            own: m.i32(root + OWN_NODE)? != 0,
        })
    }

    fn slide(self, elapsed: f32, closing: bool) -> GuiPos {
        let (from, to) = if closing { (self.show, self.hide) } else { (self.hide, self.show) };
        if !(self.duration > 0.0 && elapsed < self.duration) {
            return to;
        }
        let t = elapsed / self.duration;
        let smooth = |x: f32| x * x * (3. - 2. * x);
        let fraction = match self.curve {
            0 => t.powi(4),
            1 => ((1. - f64::from(4. * t + 1.).powi(-2)) / (1. - 5f64.powi(-2))) as f32,
            2 => smooth(smooth(t)),
            3 => t,
            _ => 0.,
        };
        GuiPos::from_raw(std::array::from_fn(|i| {
            let start = from.xy()[i];
            start.wrapping_add((to.xy()[i].wrapping_sub(start) as f32 * fraction) as i32)
        }))
    }
}

struct Layout {
    generation: u64,
    common: Window,
    pages: Vec<Window>,
    top: usize,
    front: usize,
    tabs: [usize; TABS.len()],
    children: children::Children,
    tree: usize,
}

#[derive(Clone, Copy, Default)]
struct Gate {
    shown: bool,
    descend: bool,
}

pub(super) struct Scene {
    layout: Arc<Layout>,
    choice: Arc<Mutex<Option<Choice>>>,
}

pub(super) fn capture(m: &Memory, roots: &Roots, ready: &[bool; TABS.len()]) -> Result<Scene> {
    let common = Window::capture(m, roots.common)?;
    let front = m.ptr(roots.idler + FRONT)?;
    let mut layout = Layout {
        generation: GENERATION.load(Ordering::Acquire),
        common,
        pages: roots.pages.iter().map(|&root| if root == 0 { Ok(Window::absent()) } else { Window::capture(m, root) }).collect::<Result<_>>()?,
        top: if roots.topbar == 0 { 0 } else { m.ptr(roots.topbar + NODE)? },
        front: if front == 0 { 0 } else { m.ptr(front + NODE)? },
        tabs: [0; TABS.len()],
        children: children::Children::default(),
        tree: m.ptr(common.node + PARENT)?,
    };
    for (sprite, &button) in layout.tabs.iter_mut().zip(&roots.tabs) {
        if button != 0 {
            *sprite = m.ptr(button + BUTTON)?;
        }
    }

    layout.children.navigation(m, common.root)?;
    for (index, page) in layout.pages.iter().enumerate() {
        if ready[index] {
            layout.children.page(m, page.root)?;
        }
    }

    Ok(Scene { layout: Arc::new(layout), choice: Arc::default() })
}

#[derive(Clone, Copy)]
struct Choice {
    page: usize,
    closing: bool,
    // Native page switches are immediate. Only opening or closing the
    // country window starts a slide.
    started: Option<Instant>,
}

impl Scene {
    // All captures of one binding share the selection and the slide clock.
    pub(super) fn inherit(&mut self, prior: &Self) {
        self.choice = prior.choice.clone();
    }

    pub(super) fn native_visibility(&self) {
        *self.choice.lock().unwrap() = None;
        ACTIVE.take();
    }

    pub(super) fn current(&self) -> bool {
        self.layout.current()
    }

    pub(super) fn has_projection(&self) -> bool {
        self.choice.lock().unwrap().is_some()
    }

    pub(super) fn selection(&self, original: Selection) -> Selection {
        self.choice.lock().unwrap().map_or(original, |choice| Selection { last: choice.page, open: !choice.closing })
    }

    pub(super) fn entry(&self, page: usize, owner: usize) -> Option<CurrentBinding> {
        bindings::entry(self.layout.pages.get(page)?.root, owner)
    }
    pub(super) fn unchanged(&self, m: &Memory, roots: &Roots) -> bool {
        let selected = self.choice.lock().unwrap().map_or(roots.selected, |c| (!c.closing).then_some(c.page));
        bindings::unchanged(m, roots, selected)
    }

    pub(super) fn prepare_captions(&self, m: &Memory, page: usize, common: usize) -> Result<()> {
        if !self.layout.current() {
            return Err("retired country scene".into());
        }
        self.layout.children.prepare_captions(m, page, common)?;
        if !self.layout.current() {
            return Err("retired during country navigation".into());
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn show(&self, m: &Memory, old: Option<usize>, target: Option<usize>) -> Result<()> {
        if let Some(page) = target {
            self.prepare_captions(m, self.layout.pages[page].root, self.layout.common.root)?;
        }
        let mut choice = self.choice.lock().unwrap();
        let page = target.or(old).ok_or("no country page to close")?;
        let started = (target.is_none() || old.is_none()).then(Instant::now);
        let next = Choice { page, closing: target.is_none(), started };
        *choice = Some(next);
        ACTIVE.replace(Some(Projection::new(self.layout.clone(), next)));
        Ok(())
    }
}

struct Projection {
    layout: Arc<Layout>,
    choice: Choice,
    elapsed: f32,
    order: walk::Order,
}

impl Projection {
    fn new(layout: Arc<Layout>, choice: Choice) -> Self {
        let elapsed = choice.started.map_or(f32::INFINITY, |t| t.elapsed().as_secs_f32());
        let order = walk::Order::new([layout.pages[choice.page].node, layout.top, layout.common.node, layout.front]);
        Self { layout, choice, elapsed, order }
    }
    fn showing(&self, window: Window) -> bool {
        !self.choice.closing || self.elapsed < window.duration
    }
}

static GENERATION: AtomicU64 = AtomicU64::new(1);
impl Layout {
    fn current(&self) -> bool {
        self.generation == GENERATION.load(Ordering::Acquire)
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<Projection>> = const { RefCell::new(None) };
}

pub(super) fn invalidate() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

fn with_projection<T>(f: impl FnOnce(Option<&mut Projection>) -> T) -> T {
    ACTIVE.with_borrow_mut(|active| f(active.as_mut().filter(|p| p.layout.current())))
}

pub(super) struct Guard(Option<Projection>, std::marker::PhantomData<*const ()>);
impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE.replace(self.0.take());
    }
}

pub(super) fn enter(scene: &Scene) -> Guard {
    let next = scene.choice.lock().unwrap().map(|choice| Projection::new(scene.layout.clone(), choice));
    Guard(ACTIVE.replace(next), std::marker::PhantomData)
}

pub fn projected() -> bool {
    with_projection(|p| p.is_some())
}

pub(in crate::drawing) fn tab_frame(node: usize) -> Option<i32> {
    with_projection(|active| {
        let p = active?;
        let index = p.layout.tabs.iter().position(|&sprite| sprite == node)?;
        Some(if index == p.choice.page { 2 } else { 1 })
    })
}

pub fn visible(owner: usize) -> Option<bool> {
    with_projection(|active| {
        let p = active?;
        let parent = p.layout.children.parent(owner);
        let owns = |w: Window| w.root != 0 && (owner == w.root + GuiWindow::GUI || owner != 0 && w.background == owner || parent == Some(w.root));
        if owns(p.layout.common) {
            return Some(p.showing(p.layout.common));
        }
        let page = p.layout.pages.iter().position(|&w| owns(w))?;
        Some(page == p.choice.page && p.showing(p.layout.pages[page]))
    })
}
