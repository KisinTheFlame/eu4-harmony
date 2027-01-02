//! Collect ownership before applying visibility filters. Registered widgets
//! include subwindows and rows, even under a closed parent.
use super::{
    active_idler, args, classes,
    controls::{self, Screen},
    element_name, encode_game_text, functions, scanner, settled, ActiveIdler, GResult, NativeUiTree, MAX_SUBWINDOWS, MAX_WINDOWS,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::{
        gui::{globals, grid, overlapping, MouseInput},
        GuiElement, GuiListBox, GuiListEntry, GuiManager, GuiScene, GuiWindow, NativeString, StructVec, ValVec,
    },
};
use eu4_harmony_remote::native_ui::{GuiPoint, NativeContainerSnapshot, NativeElementSnapshot, NativeWindowEntry};
use std::collections::{BTreeMap, BTreeSet};

const MAX_DEPTH: usize = 12;
const MAX_SCENE_DEPTH: usize = 64;
const MAX_REGISTERED: usize = 65536;
const MAX_SCENE_NODES: usize = 262144;
const MAX_CHILDREN: usize = 4096;
const MAX_LINKS: usize = 1024;
const OVERLAPPING: usize = 0x738;
const OVERLAPPING_NAMES: usize = 0x750;

fn pointers(m: &Memory, at: usize, limit: usize) -> Result<Vec<usize>> {
    ValVec::<usize>::from_addr(at).ok_or("missing GUI vector")?.read(m, limit)
}

fn is_window_class(m: &Memory, win: GuiWindow) -> Result<bool> {
    Ok(win.is_class(m, classes::WINDOW)? || win.is_class(m, classes::DERIVED_WINDOW)?)
}

fn live_window(m: &Memory, addr: usize) -> Result<Option<GuiWindow>> {
    let Some(win) = GuiWindow::from_addr(addr) else { return Ok(None) };
    Ok((is_window_class(m, win)? && !win.dead(m)?).then_some(win))
}

struct Trie {
    head: usize,
    index: usize,
    class: usize,
}

const TOGGLES: Trie = Trie { head: GuiWindow::TOGGLE_NAMES, index: GuiWindow::TOGGLE_INDEX, class: classes::TOGGLE };
const SCROLLBARS: Trie = Trie { head: GuiWindow::SCROLLBAR_NAMES, index: GuiWindow::SCROLLBAR_INDEX, class: classes::SCROLLBAR };
const EDITS: Trie = Trie { head: 0x9a0, index: 0x7d8, class: classes::EDIT_BOX };
const LISTS: Trie = Trie { head: 0x9d0, index: 0x858, class: classes::LIST_BOX };
const GRIDS: Trie = Trie { head: 0x9e8, index: 0x898, class: classes::GRID_BOX };
const SMOOTH: Trie = Trie { head: 0xa00, index: 0x8d8, class: classes::SMOOTH_LIST_BOX };

impl Trie {
    // The linked keys preserve definition order. Lookup uses the native string
    // in the node itself and never invokes a window's fallback constructors.
    fn visit(&self, m: &Memory, win: GuiWindow, mut visit: impl FnMut(NativeString, usize) -> Result<()>) -> Result<()> {
        let index = win.addr() + self.index;
        if m.ptr(index)? == m.at(classes::WINDOW_TRIE) {
            for node in containers::chain(m, m.ptr(win.addr() + self.head)?, 0x28, MAX_LINKS)? {
                let addr = functions::TRIE_FIND.call(m, [index, node])?;
                if addr != 0 && m.ptr(addr)? == m.at(self.class) {
                    visit(NativeString::from_addr(node).ok_or("missing trie key")?, addr)?;
                }
            }
        }
        Ok(())
    }
}

struct Container {
    snapshot: NativeContainerSnapshot,
    relation: &'static str,
    rows: Vec<GuiWindow>,
}

impl Container {
    fn new(name: String, kind: &str, relation: &'static str, visible: bool, rows: Vec<GuiWindow>) -> Self {
        Self { snapshot: NativeContainerSnapshot { name, kind: kind.into(), visible, row_count: rows.len() }, relation, rows }
    }
}

fn overlapping_rows(m: &Memory, addr: usize) -> Result<Vec<GuiWindow>> {
    let signal = addr + overlapping::ENTRIES;
    let first = m.call(m.vslot(signal, overlapping::CONTENTS)?, &[signal])?;
    let mut rows = Vec::new();
    if first != 0 {
        for node in containers::chain(m, m.ptr(first)?, overlapping::NEXT, MAX_LINKS)? {
            let entry = m.ptr(node)?;
            if entry == 0 {
                continue;
            }
            // Only one of the two entry layouts holds a window at this
            // offset. The other can hold a non-pointer value.
            let primary = m.ptr(entry + 0x40).and_then(|addr| live_window(m, addr));
            if let Ok(Some(win)) = primary {
                rows.push(win);
            } else if let Some(win) = live_window(m, m.ptr(entry + 0x10)?)? {
                rows.push(win);
            }
        }
    }
    Ok(rows)
}

fn containers_of(m: &Memory, win: GuiWindow) -> Result<Vec<Container>> {
    let mut out = Vec::new();
    for (trie, kind, relation, offset) in [
        (LISTS, "list_box", "list_row", GuiListEntry::ENTRY_WINDOW),
        // A smooth row item points 0x38 bytes into the entry with its window at 0x60.
        (SMOOTH, "smooth_list_box", "smooth_list_row", 0x60 - 0x38),
    ] {
        trie.visit(m, win, |key, addr| {
            let visible = GuiElement::from_addr(addr + GuiListBox::ELEMENT).ok_or("missing list element")?.visible(m)?;
            let mut rows = Vec::new();
            for item in containers::items(m, addr + GuiListBox::ROWS, MAX_CHILDREN)? {
                if let Some(row) = live_window(m, m.ptr(item + offset)?)? {
                    rows.push(row);
                }
            }
            out.push(Container::new(encode_game_text(&key.read(m)?), kind, relation, visible, rows));
            Ok(())
        })?;
    }
    GRIDS.visit(m, win, |key, addr| {
        let visible = GuiElement::from_addr(addr).ok_or("missing grid")?.visible(m)?;
        let mut rows = Vec::new();
        for entry in pointers(m, addr + grid::ENTRIES, MAX_CHILDREN)? {
            if entry != 0 {
                if let Some(row) = live_window(m, m.ptr(entry + grid::ROOT)?)? {
                    rows.push(row);
                }
            }
        }
        out.push(Container::new(encode_game_text(&key.read(m)?), "grid_box", "grid_row", visible, rows));
        Ok(())
    })?;
    for (i, addr) in pointers(m, win.addr() + OVERLAPPING, MAX_CHILDREN)?.into_iter().enumerate() {
        let Some(elem) = GuiElement::from_addr(addr) else { continue };
        if !elem.is_class(m, classes::OVERLAPPING_BOX)? {
            continue;
        }
        let name = match element_name(m, elem)?.filter(|s| !s.is_empty()) {
            Some(name) => name,
            None => {
                let names = StructVec::<NativeString>::from_addr(win.addr() + OVERLAPPING_NAMES).ok_or("missing overlapping names")?;
                let key = names.get(m, i, MAX_CHILDREN)?.ok_or("missing overlapping box name")?;
                encode_game_text(&key.read(m)?)
            }
        };
        out.push(Container::new(name, "overlapping_box", "overlapping_row", elem.visible(m)?, overlapping_rows(m, addr)?));
    }
    Ok(out)
}

fn control_addresses(m: &Memory, win: GuiWindow) -> Result<Vec<usize>> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut add = |addr| -> Result<()> {
        if addr != 0 && seen.insert(addr) {
            out.push(addr);
        }
        Ok(())
    };
    for offset in [0x5b8, 0x5e8, 0x618, 0x648, 0x678, 0x6a8, 0x708, OVERLAPPING, 0x768] {
        for addr in pointers(m, win.addr() + offset, MAX_CHILDREN)? {
            add(addr)?;
        }
    }
    EDITS.visit(m, win, |_, addr| add(addr))?;
    TOGGLES.visit(m, win, |_, addr| add(addr))?;
    SCROLLBARS.visit(m, win, |_, addr| add(addr))?;
    if win.is_class(m, classes::DERIVED_WINDOW)? {
        let head = m.ptr(win.addr() + GuiWindow::DERIVED_BUTTONS)?;
        if head != 0 {
            let mut cur = m.ptr(head)?;
            let mut steps = 0usize;
            while cur != 0 && cur != head {
                if steps >= MAX_LINKS {
                    return Err("derived dialog button list cycle or length limit exceeded".into());
                }
                add(m.ptr(cur + GuiWindow::DERIVED_BUTTON_ELEMENT)?)?;
                cur = m.ptr(cur)?;
                steps += 1;
            }
        }
    }
    if let Some(bg) = win.background(m)? {
        add(bg.addr())?;
    }
    Ok(out)
}

fn controls_of(m: &Memory, screen: Option<Screen>, win: GuiWindow) -> Result<Vec<NativeElementSnapshot>> {
    control_addresses(m, win)?.into_iter().filter_map(|addr| controls::snapshot(m, screen, addr).transpose()).collect()
}

struct Window {
    name: String,
    subwindows: Vec<(String, GuiWindow)>,
    containers: Vec<Container>,
}

impl Window {
    fn read(m: &Memory, win: GuiWindow) -> Result<Self> {
        let gui = GuiElement::from_addr(win.gui_addr()).ok_or("missing window interface")?;
        let name = element_name(m, gui)?.unwrap_or_default();
        let mut subwindows = Vec::new();
        for entry in win.subwindows().read(m, MAX_SUBWINDOWS)? {
            if let Some(sub) = entry.window(m)? {
                if is_window_class(m, sub)? && !sub.dead(m)? {
                    subwindows.push((encode_game_text(&entry.name().read(m)?), sub));
                }
            }
        }
        Ok(Self { name, subwindows, containers: containers_of(m, win)? })
    }

    fn children(&self) -> impl Iterator<Item = GuiWindow> + '_ {
        self.subwindows.iter().map(|(_, w)| *w).chain(self.containers.iter().flat_map(|c| c.rows.iter().copied()))
    }
}

struct Walk<'a> {
    m: &'a Memory,
    screen: Option<Screen>,
    scene_ranks: &'a BTreeMap<usize, u32>,
    open_only: bool,
    pending: BTreeMap<usize, Window>,
    visited: BTreeSet<usize>,
    windows: Vec<NativeWindowEntry>,
}

impl Walk<'_> {
    fn visit(&mut self, win: GuiWindow, path: String, relation: &'static str, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH || !self.visited.insert(win.addr()) {
            return Ok(());
        }
        let window = match self.pending.remove(&win.addr()) {
            Some(window) => window,
            None => Window::read(self.m, win)?,
        };
        let [x, y] = win.position().read_array(self.m)?;
        let draw_rank = win.node(self.m).ok().filter(|&n| n != 0).and_then(|node| self.scene_ranks.get(&node).copied());
        self.windows.push(NativeWindowEntry {
            path: path.clone(),
            name: window.name,
            relation: relation.into(),
            open: win.open(self.m)?,
            slide_state: win.slide_state(self.m)?,
            draw_rank,
            position: GuiPoint { x, y },
            controls: controls_of(self.m, self.screen, win)?,
            containers: window.containers.iter().map(|c| c.snapshot.clone()).collect(),
        });
        for (key, sub) in window.subwindows {
            if !self.open_only || sub.open(self.m)? {
                self.visit(sub, format!("{path}/{key}"), "subwindow", depth + 1)?;
            }
        }
        for container in window.containers {
            if !self.open_only || container.snapshot.visible {
                for (i, row) in container.rows.into_iter().enumerate() {
                    self.visit(row, format!("{path}/{}[{i}]", container.snapshot.name), container.relation, depth + 1)?;
                }
            }
        }
        Ok(())
    }
}

/// Pre-order traversal over both scene roots matching `0x14dd7a0`'s back-to-front
/// painting order, recording dense ranks for every live window container node.
fn scene_window_ranks(m: &Memory, scene: Option<GuiScene>, window_nodes: &BTreeSet<usize>) -> Result<BTreeMap<usize, u32>> {
    let mut ranks = BTreeMap::new();
    let Some(scene) = scene else { return Ok(ranks) };
    if window_nodes.is_empty() {
        return Ok(ranks);
    }
    let mut seen = BTreeSet::new();
    let mut frames = Vec::new();
    for root in [scene.root_addr(), scene.addr() + GuiScene::SECOND_ROOT] {
        if !seen.insert(root) {
            continue;
        }
        if window_nodes.contains(&root) {
            let rank = ranks.len() as u32;
            ranks.entry(root).or_insert(rank);
        }
        let first = m.ptr(root + GuiScene::FIRST_CHILD)?;
        if first != 0 {
            frames.push((root, first, 1usize));
        }
        while let Some((parent, child, depth)) = frames.pop() {
            if seen.len() >= MAX_SCENE_NODES {
                break;
            }
            let sib = m.ptr(child + GuiScene::NEXT_SIBLING)?;
            if sib != 0 {
                frames.push((parent, sib, depth));
            }
            if !seen.insert(child) || m.ptr(child + GuiScene::PARENT)? != parent {
                continue;
            }
            if window_nodes.contains(&child) {
                let rank = ranks.len() as u32;
                ranks.entry(child).or_insert(rank);
            }
            if depth < MAX_SCENE_DEPTH {
                let grandchild = m.ptr(child + GuiScene::FIRST_CHILD)?;
                if grandchild != 0 {
                    frames.push((child, grandchild, depth + 1));
                }
            }
        }
    }
    Ok(ranks)
}

fn current_cursor_index(m: &Memory) -> Option<i32> {
    let input = m.ptr(m.at(globals::INPUT)).ok().filter(|&p| p != 0)?;
    let mouse = m.ptr(input + MouseInput::MOUSE_OBJECT).ok().filter(|&p| p != 0)?;
    m.i32(mouse + MouseInput::CURRENT_CURSOR).ok()
}

fn closed_window_draws(m: &Memory, scene: Option<GuiScene>, live: &[GuiWindow], pending: &BTreeMap<usize, Window>) -> Result<Vec<String>> {
    let Some(scene) = scene else { return Ok(Vec::new()) };
    let mut closed_nodes = BTreeMap::new();
    for &win in live {
        if !win.open(m)? && win.slide_state(m)? != GuiWindow::SLIDE_CLOSING {
            let node = win.node(m)?;
            if node != 0 {
                let name = pending.get(&win.addr()).map(|w| w.name.as_str()).filter(|s| !s.is_empty()).map_or_else(|| format!("0x{:x}", win.addr()), str::to_owned);
                closed_nodes.insert(node, name);
            }
        }
    }
    if closed_nodes.is_empty() {
        return Ok(Vec::new());
    }
    let root_a = scene.root_addr();
    let root_b = scene.addr() + GuiScene::SECOND_ROOT;
    let mut leaked = BTreeSet::new();
    for drawn in scene.draw_list().read(m, MAX_REGISTERED)? {
        let mut cur = drawn;
        for _ in 0..32 {
            if cur == 0 || cur == root_a || cur == root_b {
                break;
            }
            if let Some(name) = closed_nodes.get(&cur) {
                leaked.insert(name.clone());
                break;
            }
            cur = m.ptr(cur + GuiScene::PARENT).unwrap_or(0);
        }
    }
    Ok(leaked.into_iter().collect())
}

pub(super) fn inspect_tree(m: &Memory, args::Tree { window, open_only }: args::Tree) -> GResult<NativeUiTree> {
    let idler = active_idler(m)?;
    let open_only = open_only.unwrap_or(true);
    let manager = GuiManager::current(m)?;
    let scene = manager.map(|mgr| mgr.scene(m)).transpose()?.flatten();
    let scene_root = scene.map(GuiScene::root_addr);
    let mut audit = match idler {
        ActiveIdler::InGame(ig) => scanner::Audit::new(m, ig)?,
        ActiveIdler::MainMenu => scanner::Audit::default(),
    };
    let mut idler_roots = BTreeSet::new();
    let mut live = Vec::new();
    let mut seen = BTreeSet::new();
    let mut register = |addr| -> Result<()> {
        if seen.insert(addr) {
            if let Some(win) = live_window(m, addr)? {
                live.push(win);
            }
        }
        Ok(())
    };
    if let Some(mgr) = manager {
        for obj in pointers(m, mgr.addr() + GuiManager::REGISTERED_WIDGETS, MAX_REGISTERED)? {
            if obj != 0 {
                let class = m.ptr(obj)?;
                if class == m.at(classes::SCROLLBAR) && matches!(idler, ActiveIdler::InGame(_)) {
                    audit.scrollbar(m, obj)?;
                }
                if class == m.at(classes::WINDOW_GUI) || class == m.at(classes::DERIVED_WINDOW_GUI) {
                    if let Some(addr) = obj.checked_sub(GuiWindow::GUI) {
                        register(addr)?;
                    }
                }
            }
        }
    }
    if let ActiveIdler::InGame(ig) = idler {
        for win in ig.windows().read(m, MAX_WINDOWS)? {
            idler_roots.insert(win.addr());
            register(win.addr())?;
        }
        for dialog in ig.open_dialogs().read(m, MAX_WINDOWS)? {
            if let Some(win) = dialog.window(m)? {
                idler_roots.insert(win.addr());
                register(win.addr())?;
            }
        }
        audit.include(&idler_roots);
    }

    let mut pending = BTreeMap::new();
    let mut children = BTreeSet::new();
    let mut window_nodes = BTreeSet::new();
    for &win in &live {
        if let Ok(node) = win.node(m) {
            if node != 0 {
                window_nodes.insert(node);
            }
        }
        let data = Window::read(m, win)?;
        children.extend(data.children().map(|w| w.addr()));
        pending.insert(win.addr(), data);
    }
    let scene_ranks = scene_window_ranks(m, scene, &window_nodes)?;
    if let ActiveIdler::InGame(ig) = idler {
        // Audit before applying the remote client's filter. A hidden container
        // can retain open rows, so only descend through visible owners.
        let mut stack = audit.roots();
        let mut scanned = BTreeSet::new();
        while let Some(addr) = stack.pop() {
            if !scanned.insert(addr) {
                continue;
            }
            if scanned.len() > MAX_REGISTERED {
                return Err("too many managed GUI windows".to_string().into());
            }
            let Some(win) = live_window(m, addr)? else { continue };
            if !win.open(m)? || win.slide_state(m)? == GuiWindow::SLIDE_CLOSING {
                continue;
            }
            let data = match pending.entry(addr) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => e.insert(Window::read(m, win)?),
            };
            if scanner::system_menu(&data.name) {
                continue;
            }
            stack.extend(data.subwindows.iter().map(|(_, w)| w.addr()));
            stack.extend(data.containers.iter().filter(|c| c.snapshot.visible).flat_map(|c| c.rows.iter().map(|row| row.addr())));
            let addresses = control_addresses(m, win)?;
            for &at in &addresses {
                if m.ptr(at)? == m.at(classes::SCROLLBAR) {
                    audit.scrollbar(m, at)?
                }
            }
            for at in addresses {
                audit.check(m, ig, &data.name, at)?;
            }
        }
    }
    let is_settled = settled(m, idler);
    let closed_draws = if is_settled { closed_window_draws(m, scene, &live, &pending)? } else { Vec::new() };
    let cursor_index = current_cursor_index(m);
    let mut roots = Vec::new();
    let mut nested = Vec::new();
    for win in live {
        let data = &pending[&win.addr()];
        if window.as_ref().is_some_and(|name| name != &data.name) || (open_only && !win.open(m)?) {
            continue;
        }
        if !children.contains(&win.addr()) {
            // A retired row can remain registered and open after the list
            // detaches its container. Explicit inspection still finds it.
            if open_only && window.is_none() && !idler_roots.contains(&win.addr()) {
                let node = win.node(m)?;
                if node == 0 || (Some(node) != scene_root && m.ptr(node + GuiScene::PARENT)? == 0) {
                    continue;
                }
            }
            roots.push(win);
        } else if window.is_some() {
            nested.push(win);
        }
    }
    roots.sort_by_key(|win| win.node(m).ok().and_then(|node| scene_ranks.get(&node).copied()).unwrap_or(u32::MAX));
    let screen = Screen::read(m, manager)?;
    let client_size = screen.and_then(Screen::client_size);
    let mut walk = Walk { m, screen, scene_ranks: &scene_ranks, open_only, pending, visited: BTreeSet::new(), windows: Vec::new() };
    for win in if roots.is_empty() { nested } else { roots } {
        if let Some(data) = walk.pending.get(&win.addr()) {
            walk.visit(win, data.name.clone(), "root", 0)?;
        }
    }
    Ok(NativeUiTree {
        unbound_controls: audit.violations,
        closed_window_draws: closed_draws,
        settled: is_settled,
        cursor_index,
        client_size,
        windows: walk.windows,
    })
}
