//! The first native pass and the input-only rebuild both recurse through
//! 0x14dd7a0. Keep all the original clip, hit-test and owner-list code.
use super::{with_projection, Gate, Projection, Window, CHILD, DRAW_LIST, LOCAL_X, LOCAL_Y, NEXT, TREE};
use eu4_harmony_core_native::points::Point;
use std::ops::Range;

const WORLD: usize = 0xac;
const TRANSFORM: usize = 0x14dd82d;
const APPEND: usize = 0x14dd8aa;
const SIBLING: usize = 0x14dd9fd;
const RESTORE: usize = 0x14dda1c;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x14dd7a9, "4c 8b dc 4d 89 43 18 49 89 53 10 55 53 56 41 55 49 8d 6b a9 48 81 ec a8 00 00 00", "GUI walk parent matrix, first sibling and frame"),
        Point::keep(0x14dd7c8, "49 8b c0 48 8b 7d 7f 49 8b f1 4d 89 63 d8 4c 8b e9 4d 89 73 d0 49 8b d8 4c 8b f0 4d 89 7b c8", "GUI walk graphics, node and destination"),
        Point::keep(0x14dd7f0, "48 8b 03 48 8b cb ff 50 70 48 83 bb 00 01 00 00 00 44 0f b6 e0 74 15 48 8b 13 48 8b cb ff 92 70 02 00 00 84 c0 74 05 41 b7 01 eb 03 45 32 ff", "GUI node and child traversal decisions").uses(&[CHILD]),
        Point::mid_hook(0x14dd81f, "45 84 e4 75 09 45 84 ff 0f 84 d0 01 00 00", "project prepared country windows in the GUI walk", &VISIT),
        Point::keep(TRANSFORM, "48 8b 45 67 0f 10 40 10 0f 10 48 20 0f 29 45 ef 0f 29 4d ff 0f 10 40 30 0f 10 10 0f 29 45 0f f3 0f 11 45 0f 0f 29 55 df f3 0f 58 83 9c 00 00 00 f3 0f 11 45 0f f3 0f 10 45 13 f3 0f 58 83 a0 00 00 00 c7 45 17 00 00 00 00 c7 45 1b 00 00 80 3f f3 0f 11 45 13 0f 11 93 ac 00 00 00", "compose GUI translations").uses(&[LOCAL_X, LOCAL_Y, WORLD]),
        Point::keep(0x14dd889, "0f 28 45 ef 0f 11 83 bc 00 00 00 0f 28 4d ff 0f 11 8b cc 00 00 00 0f 28 45 0f 0f 11 83 dc 00 00 00", "finish GUI matrix copy"),
        Point::keep(APPEND, "45 84 e4 0f 84 b6 00 00 00", "GUI append and clip branch"),
        Point::keep(SIBLING, "4c 8b b3 f8 00 00 00 49 8b de 48 89 5d cf 4d 85 f6 0f 85 dc fd ff ff", "next GUI sibling").uses(&[NEXT]),
        Point::mid_hook(0x14dda14, "4c 8b bc 24 90 00 00 00", "apply page order before GUI hit testing", &FINISH),
        Point::keep(RESTORE, "4c 8b b4 24 98 00 00 00", "restore GUI walk registers"),
    ]
}

// Root +0x60 appends the complete page, top bar, tabs and final overlay
// in that order. Record their contiguous spans even for transparent roots
// with no node of their own. The vector can grow while each span is open.
pub(super) struct Order {
    nodes: [usize; 4],
    ranges: [Range<usize>; 4],
    open: Option<usize>,
}

impl Order {
    pub(super) fn new(nodes: [usize; 4]) -> Self {
        Self { nodes, ranges: std::array::from_fn(|_| 0..0), open: None }
    }

    fn visit(&mut self, node: usize, index: usize) {
        self.end(index);
        self.open = self.nodes.iter().position(|&target| target == node);
        if let Some(i) = self.open {
            self.ranges[i].start = index;
        }
    }

    fn end(&mut self, index: usize) {
        if let Some(i) = self.open.take() {
            self.ranges[i].end = index;
        }
    }

    fn finish(&mut self, list: &mut [usize]) {
        let mut limit = list.len();
        self.end(limit);
        for i in (0..self.ranges.len()).rev() {
            let range = self.ranges[i].clone();
            if range.is_empty() || range.end > limit {
                continue;
            }
            list[range.start..limit].rotate_left(range.len());
            limit -= range.len();
            for remaining in &mut self.ranges[..i] {
                if remaining.start >= range.end {
                    remaining.start -= range.len();
                    remaining.end -= range.len();
                }
            }
        }
        self.ranges.fill(0..0);
    }
}

struct Visit {
    gate: Gate,
    moved: Option<Window>,
}

impl Projection {
    fn visit(&self, node: usize) -> Option<Visit> {
        let common = self.layout.common;
        let page = self.layout.pages[self.choice.page];
        for window in [common, page] {
            if node == window.node {
                let shown = self.showing(window);
                return Some(Visit { gate: Gate { shown: shown && window.own, descend: shown }, moved: shown.then_some(window) });
            }
            if node == window.sprite {
                return Some(Visit { gate: Gate { shown: self.showing(window), descend: false }, moved: None });
            }
        }
        if self.layout.pages.iter().any(|w| w.node == node) {
            return Some(Visit { gate: Gate::default(), moved: None });
        }
        self.layout.children.gate(node).map(|gate| Visit { gate, moved: None })
    }
}

// The source and destination are native walk locals. Move only the two
// outputs of the transform step, leaving the local position and all slide
// bookkeeping untouched. GUI y increases down, the scene's y increases up.
unsafe fn translate(window: Window, p: &Projection, parent: usize, output: usize) {
    let node = window.node;
    let target = window.slide(p.elapsed, p.choice.closing).xy();
    unsafe {
        let mut matrix = *(parent as *const [f32; 16]);
        matrix[12] += window.origin.x + target[0] as f32;
        matrix[13] += window.origin.y - target[1] as f32;
        matrix[14] = 0.;
        matrix[15] = 1.;
        *(output as *mut [f32; 16]) = matrix;
        *((node + WORLD) as *mut [f32; 16]) = matrix;
    }
}

unsafe fn count(list: usize) -> usize {
    let [start, end] = unsafe { *(list as *const [usize; 2]) };
    end.saturating_sub(start) / size_of::<usize>()
}

mid_hook! {
    VISIT(ctx) -> Native = TRANSFORM, Moved = APPEND, Skip = SIBLING => {
        let moved = with_projection(|active| {
            let Some(p) = active else { return false };
            if ctx.r13 + TREE != p.layout.tree || ctx.rdi != ctx.r13 + DRAW_LIST { return false; }
            // [rbp+0x6f] is the first sibling of this recursion level.
            unsafe {
                if *(ctx.frame_addr(0x6f) as *const usize) == *((p.layout.tree + CHILD) as *const usize) {
                    p.order.visit(ctx.rbx, count(ctx.rdi));
                }
                let Some(Visit { gate, moved }) = p.visit(ctx.rbx) else { return false };
                ctx.r12 = usize::from(gate.shown);
                ctx.r15 = usize::from(gate.descend && *((ctx.rbx + CHILD) as *const usize) != 0);
                if let Some(window) = moved {
                    translate(window, p, *(ctx.frame_addr(0x67) as *const usize), ctx.frame_addr(-0x21));
                    return true;
                }
            }
            false
        });
        if moved {
            Exit::Moved
        } else if (ctx.r12 | ctx.r15) as u8 != 0 {
            Exit::Native
        } else {
            Exit::Skip
        }
    }
}

mid_hook! {
    FINISH(ctx) -> Resume = RESTORE => {
        with_projection(|active| {
            let Some(p) = active else { return };
            if ctx.r13 + TREE != p.layout.tree || ctx.rdi != ctx.r13 + DRAW_LIST { return; }
            unsafe {
                if *(ctx.frame_addr(0x6f) as *const usize) == *((p.layout.tree + CHILD) as *const usize) {
                    let len = count(ctx.rdi);
                    if len != 0 {
                        // No calls into the game until the borrowed slice is gone.
                        let data = *(ctx.rdi as *const *mut usize);
                        p.order.finish(std::slice::from_raw_parts_mut(data, len));
                    }
                }
            }
        });
        ctx.r15 = unsafe { *(ctx.stack_addr(0x90) as *const usize) };
        Exit::Resume
    }
}

#[cfg(test)]
mod tests {
    use super::super::{bindings, enter, tab_frame, visible, Choice, Layout, Scene, CURVE, DURATION, HIDE, NODE, SHOW, TABS};
    use super::*;
    use eu4_harmony_core_native::{memory::Memory, objects::GuiWindow, test_image::Object};
    const OWNER: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::OWNER;
    use std::sync::{Arc, Mutex};

    #[test]
    fn sort_subtrees_before_hit_testing_even_when_a_container_is_transparent_or_empty() {
        let mut order = Order::new([10, 20, 30, 40]);
        for _ in 0..2 {
            let mut list = [0, 41, 31, 32, 9, 11, 12, 13, 8];
            for (node, index) in [(40, 1), (30, 2), (90, 4), (20, 5), (10, 5), (80, 8)] {
                order.visit(node, index);
            }
            order.finish(&mut list);
            assert_eq!(list, [0, 9, 8, 11, 12, 13, 31, 32, 41]);
        }
    }

    #[test]
    fn projecting_a_hidden_page_preserves_native_controls_and_clips() {
        let _lock = crate::drawing::panels::test_publication_lock();
        let m = Memory { base: 0 };
        let make = || {
            let node = Object::new(0x180).u32(LOCAL_X, (-50f32).to_bits()).u32(LOCAL_Y, 40f32.to_bits()).u64(0x128, 123).u8(0x130, 1);
            let root = Object::new(0xa80)
                .u64(NODE, node.at() as u64)
                .i32(GuiWindow::POSITION, -60)
                .i32(GuiWindow::POSITION + 4, 10)
                .i32(SHOW, 40)
                .i32(SHOW + 4, 30)
                .i32(HIDE, -60)
                .i32(HIDE + 4, 10)
                .u32(DURATION, 1f32.to_bits())
                .u32(CURVE, 3);
            node.set(OWNER, &(root.at() + GuiWindow::GUI).to_le_bytes());
            (root, node)
        };
        let (root, node) = make();
        let (common, _container) = make();
        let mut tabs = [0; TABS.len()];
        tabs[0] = 123;
        let window = Window::capture(&m, root.at()).unwrap();
        let layout = Arc::new(Layout {
            generation: super::super::GENERATION.load(std::sync::atomic::Ordering::Acquire),
            common: Window::capture(&m, common.at()).unwrap(),
            pages: vec![window],
            selected: None,
            top: 0,
            front: 0,
            tabs,
            children: Default::default(),
            tree: 0,
        });
        let scene = Scene { layout, choice: Mutex::new(None), bindings: bindings::Bindings::default() };
        let owner = root.at() + GuiWindow::GUI;
        {
            let _guard = enter(&scene);
            assert_eq!(visible(owner), None);
            scene.show(&m, Some(0)).unwrap();
            assert_eq!(visible(owner), Some(true));
            assert_eq!(tab_frame(123), Some(2));
            let mut p = Projection::new(scene.layout.clone(), Choice { page: 0, closing: false, started: None });
            let visit = p.visit(node.at()).unwrap();
            assert!(!visit.gate.shown && visit.gate.descend);
            p.elapsed = 0.5;
            let mut parent = [0f32; 16];
            parent[12] = 4.;
            parent[13] = 5.;
            let mut out = [0f32; 16];
            unsafe {
                translate(visit.moved.unwrap(), &p, parent.as_ptr() as usize, out.as_mut_ptr() as usize);
            }
            assert_eq!(out[12..], [4., 35., 0., 1.]);
            assert_eq!(m.u32(node.at() + WORLD + 48).unwrap(), 4f32.to_bits());
            assert_eq!(m.u64(node.at() + 0x128).unwrap(), 123);
            assert_eq!(m.u8(node.at() + 0x130).unwrap(), 1);
            assert_eq!(m.u8(root.at() + GuiWindow::OPEN).unwrap(), 0);
            assert_eq!(m.u8(node.at() + 0x178).unwrap(), 0);
            assert_eq!(m.i32(root.at() + GuiWindow::POSITION).unwrap(), -60);
            assert_eq!(m.u32(node.at() + LOCAL_X).unwrap(), (-50f32).to_bits());
        }
        assert_eq!(visible(owner), None);
        assert_eq!(tab_frame(123), None);
        let _guard = enter(&scene);
        assert_eq!(visible(owner), Some(true));
    }
}
