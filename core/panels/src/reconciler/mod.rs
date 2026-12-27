//! A host owns the native tree across publications. A scope borrows one
//! window for a pass. Only names and published values enter control specs.
mod containers;
mod nodes;
mod state;
#[cfg(test)]
mod tests;

use crate::{
    bindings::{self, BindingSet},
    publication::{HoverContent, SessionId, WorldIncarnation},
    tooltips::{self, TipSet},
    widgets::WidgetPass,
    DisplayedObjectId, GameText, HostWindowId, IdlerId, PublicationRoot, PublicationSeq, Tag,
};
#[cfg(test)]
pub(crate) use containers::chunked;
pub use containers::{ListSpec, RowSpec};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{GuiManager, GuiWindow},
    points::Point,
};
pub use nodes::*;
pub use state::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::CStr,
};

pub(super) fn points() -> Vec<Point> {
    let mut p = nodes::points();
    p.extend(containers::points());
    p
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedText {
    pub incarnation: WorldIncarnation,
    pub source: Option<(usize, usize)>,
    pub value: u64,
}

struct Targets<I> {
    wanted: BTreeMap<DisplayedObjectId, I>,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
    external: BTreeSet<usize>,
    slides: BTreeSet<(SessionId, usize)>,
    previous: BTreeSet<(SessionId, usize)>,
    text: BTreeMap<usize, CachedText>,
}

pub struct HostReconciler<I> {
    owner: Option<(HostWindowId, PublicationRoot)>,
    buttons: BindingSet<I>,
    tree: containers::Tree,
    targets: Targets<I>,
}

impl<I> Default for HostReconciler<I> {
    fn default() -> Self {
        Self {
            owner: None,
            buttons: BindingSet::default(),
            tree: Default::default(),
            targets: Targets {
                wanted: BTreeMap::new(),
                tips: BTreeMap::new(),
                external: BTreeSet::new(),
                slides: BTreeSet::new(),
                previous: BTreeSet::new(),
                text: BTreeMap::new(),
            },
        }
    }
}

impl<I: Clone + Eq> HostReconciler<I> {
    #[cfg(test)]
    pub(crate) fn pending_tip(&self, id: DisplayedObjectId) -> Option<&HoverContent> {
        self.targets.tips.get(&id)
    }
    pub fn owner(&self) -> Option<(HostWindowId, PublicationRoot)> {
        self.owner
    }

    /// Return the retired owner so the domain can release its demand.
    pub fn attach(&mut self, m: &Memory, host: HostWindowId, context: PublicationRoot) -> Option<HostWindowId> {
        let retired = self.owner.and_then(|(old, root)| {
            (old != host || !root.same_context(&context)).then(|| {
                // Changing the viewer (which also advances session on `tag`
                // switches) does not replay an open window's slide or
                // invalidate native text cached on the surviving page object
                // within the same world incarnation.
                let same_incarnation = old == host && root.incarnation == context.incarnation;
                let open = old == host && root.session == context.session && self.targets.slides.contains(&(root.session, old.addr()));
                let text = same_incarnation.then(|| std::mem::take(&mut self.targets.text));
                self.retire(m, old == host);
                if let Some(text) = text {
                    self.targets.text = text;
                }
                if open {
                    self.targets.slides.insert((context.session, host.addr()));
                }
                old
            })
        });
        self.owner = Some((host, context));
        retired
    }

    pub fn begin_pass<'a, 'm>(&'a mut self, w: &'a WidgetPass<'m>, idler: IdlerId) -> Result<Scope<'a, 'm, I>> {
        let (host, context) = self.owner.ok_or("missing panel owner")?;
        let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?;
        let targets = &mut self.targets;
        targets.previous = std::mem::take(&mut targets.slides);
        targets.wanted.clear();
        targets.tips.clear();
        Ok(Scope {
            w,
            idler,
            manager,
            session: context.session,
            incarnation: context.incarnation,
            text_source: None,
            root: host.addr(),
            tree: &mut self.tree,
            targets,
        })
    }

    pub(crate) fn commit_pass(
        &mut self,
        w: &WidgetPass,
        viewer: Tag,
        sequence: Option<PublicationSeq>,
        register: impl FnMut(bindings::Button, I) -> Result<bindings::Registration>,
    ) -> Result<()> {
        let (host, context) = self.owner.ok_or("missing panel owner")?;
        let result = (|| {
            w.refresh_scripted_host(host.addr(), viewer, viewer)?;
            for &window in &self.targets.external {
                if w.m.u8(window + GuiWindow::DEAD)? == 0 && w.m.u8(window + GuiWindow::OPEN)? != 0 {
                    w.refresh_scripted_host(window, viewer, viewer)?;
                }
            }
            self.buttons.sync(host, std::mem::take(&mut self.targets.wanted), register)?;
            let tips = std::mem::take(&mut self.targets.tips);
            let published = match sequence {
                Some(seq) => tooltips::publish_host(host, seq, tips),
                None => tooltips::publish_window_host(host, context, tips),
            };
            if !published {
                return Err("panel tooltip capacity exceeded".into());
            }
            Ok(())
        })();
        // A failed registration or publication must leave neither set live.
        if result.is_err() {
            self.discard();
        }
        result
    }
    pub fn discard(&mut self) {
        self.buttons.clear();
        self.targets.tips.clear();
        self.targets.wanted.clear();
        if let Some((host, _)) = self.owner {
            tooltips::retire_host(host);
        }
    }
    pub fn hide(&mut self, m: &Memory, live: bool) {
        self.discard();
        self.targets.slides.clear();
        self.targets.previous.clear();
        for window in std::mem::take(&mut self.targets.external) {
            if live && m.u8(window + GuiWindow::DEAD) == Ok(0) {
                let _ = WidgetPass::new(m, &crate::on_gui_thread).window(window, false);
            }
        }
    }
    pub fn retire(&mut self, m: &Memory, live: bool) {
        self.hide(m, live);
        self.targets.text.clear();
        self.owner = None;
        let tree = std::mem::take(&mut self.tree);
        if live {
            tree.retire(m);
        }
    }
}

pub struct Scope<'a, 'm, I> {
    w: &'a WidgetPass<'m>,
    idler: IdlerId,
    manager: GuiManager,
    session: SessionId,
    incarnation: WorldIncarnation,
    text_source: Option<(usize, usize)>,
    root: usize,
    tree: &'a mut containers::Tree,
    targets: &'a mut Targets<I>,
}
impl<'m, I> Scope<'_, 'm, I> {
    pub(crate) fn memory(&self) -> &'m Memory {
        self.w.m
    }
    pub(crate) fn template_width(&self, name: &[u8], field: usize) -> Result<i32> {
        let anchor = crate::development::rows::template(self.w, name)?;
        if anchor == 0 {
            Ok(0)
        } else {
            self.w.m.i32(anchor + field)
        }
    }
    fn child(&mut self, root: usize) -> Scope<'_, 'm, I> {
        Scope { root, tree: self.tree, targets: self.targets, ..*self }
    }
    pub fn subwindow(&mut self, name: &[u8], open: Option<bool>) -> Result<Option<Scope<'_, 'm, I>>> {
        let window = self.w.subwindow(self.root, name)?;
        if let Some(show) = open {
            self.w.window(window, show)?;
        }
        Ok((window != 0 && open != Some(false)).then(|| self.child(window)))
    }
    pub fn external_popup(&mut self, window: Option<GuiWindow>, open: bool) -> Result<Option<Scope<'_, 'm, I>>> {
        let Some(window) = window else { return Ok(None) };
        let at = window.addr();
        self.w.window(at, open)?;
        if !open {
            self.targets.external.remove(&at);
            return Ok(None);
        }
        self.targets.external.insert(at);
        self.w.set(at, GuiWindow::RAISE_NODE, &[at])?;
        Ok(Some(self.child(at)))
    }
    pub fn window_tip<'t>(&mut self, tip: impl Into<TipSpec<'t>>) {
        self.tip(self.root, tip.into());
    }
    fn tip(&mut self, at: usize, tip: TipSpec) {
        match tip {
            TipSpec::Empty => (),
            TipSpec::Text(t) => self.targets.tips.tip(at, t),
            TipSpec::Tip(t) => self.targets.tips.tip(at, t),
            TipSpec::Pair(a, b) => self.targets.tips.pair(at, a, b),
            TipSpec::Content(t) => self.targets.tips.tip(at, &t),
        }
    }
}
