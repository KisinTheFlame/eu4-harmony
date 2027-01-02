//! A host owns the native tree across publications. A scope borrows one
//! window for a pass. Only names and published values enter control specs.
mod containers;
mod nodes;
mod state;
#[cfg(test)]
mod tests;

use crate::{
    bindings::{self, BindingSet},
    publication::{HoverContent, ScriptedHostScope, SessionId, WorldIncarnation},
    tooltips::{self, TipSet},
    widgets::WidgetPass,
    DisplayedObjectId, GameText, HostWindowId, IdlerId, ProvinceId, PublicationRoot, PublicationSeq, Tag,
};
#[cfg(test)]
pub(crate) use containers::chunked;
pub use containers::{ListSpec, RowSpec};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{GuiElement, GuiListEntry, GuiManager, GuiWindow},
    points::Point,
};
pub use nodes::*;
pub use state::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::CStr,
    sync::Arc,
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
    hits: BTreeMap<DisplayedObjectId, DisplayedObjectId>,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
    highlights: BTreeMap<DisplayedObjectId, Arc<[ProvinceId]>>,
    external: BTreeSet<usize>,
    raised: BTreeMap<usize, bool>,
    previous_raised: BTreeMap<usize, bool>,
    slides: BTreeSet<(SessionId, usize)>,
    previous: BTreeSet<(SessionId, usize)>,
    text: BTreeMap<usize, CachedText>,
}

pub struct HostReconciler<I> {
    owner: Option<(HostWindowId, PublicationRoot)>,
    buttons: BindingSet<I>,
    tree: containers::Tree,
    scripted: Option<(ScriptedHostScope, Vec<HostWindowId>)>,
    targets: Targets<I>,
}

impl<I> Default for HostReconciler<I> {
    fn default() -> Self {
        Self {
            owner: None,
            buttons: BindingSet::default(),
            tree: Default::default(),
            scripted: None,
            targets: Targets {
                wanted: BTreeMap::new(),
                hits: BTreeMap::new(),
                tips: BTreeMap::new(),
                highlights: BTreeMap::new(),
                external: BTreeSet::new(),
                raised: BTreeMap::new(),
                previous_raised: BTreeMap::new(),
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
    #[cfg(test)]
    pub(crate) fn pending_actions(&self) -> &BTreeMap<DisplayedObjectId, I> {
        &self.targets.wanted
    }
    #[cfg(test)]
    pub(crate) fn pending_tips(&self) -> &BTreeMap<DisplayedObjectId, HoverContent> {
        &self.targets.tips
    }
    pub(crate) fn intent(&self, id: DisplayedObjectId) -> Option<&I> {
        self.buttons.intent(id)
    }
    pub(crate) fn has_intent(&self, intent: &I) -> bool {
        self.buttons.has_intent(intent)
    }
    /// Editing a draft can invalidate submission while leaving cancel available.
    pub(crate) fn retain_bindings(&mut self, keep: impl FnMut(&I) -> bool) {
        self.buttons.retain(keep);
    }
    pub(crate) fn trim_tips(&mut self) {
        self.targets.tips.retain(|_, tip| {
            tip.main = GameText::from_bytes(crate::trim_tooltip_whitespace(tip.main.as_bytes())).unwrap_or_default();
            tip.delayed = GameText::from_bytes(crate::trim_tooltip_whitespace(tip.delayed.as_bytes())).unwrap_or_default();
            !tip.is_empty()
        });
    }
    pub(crate) fn row_hit(&self, surface: DisplayedObjectId) -> Option<DisplayedObjectId> {
        self.targets.hits.get(&surface).copied()
    }
    pub fn owner(&self) -> Option<(HostWindowId, PublicationRoot)> {
        self.owner
    }

    /// Return the retired owner so the domain can release its demand.
    pub fn attach(&mut self, m: &Memory, host: HostWindowId, context: PublicationRoot) -> Option<HostWindowId> {
        let retired = self.owner.and_then(|(old, root)| {
            (old != host || !root.same_context(&context)).then(|| {
                // Changing the viewer (which also advances session on `tag`
                // switches) retires active bindings, hover text, and popups
                // while keeping the surviving window's container tree and
                // cached labels within the same world incarnation.
                let same_incarnation = old == host && root.incarnation == context.incarnation;
                let open = old == host && root.session == context.session && self.targets.slides.contains(&(root.session, old.addr()));
                if same_incarnation {
                    self.hide(m, true);
                } else {
                    self.retire(m, old == host);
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
        targets.previous_raised = std::mem::take(&mut targets.raised);
        targets.hits.clear();
        targets.wanted.clear();
        targets.tips.clear();
        targets.highlights.clear();
        Ok(Scope {
            w,
            idler,
            manager,
            actor: context.viewer.seen_as(),
            session: context.session,
            incarnation: context.incarnation,
            text_source: None,
            root: host.addr(),
            entry: None,
            in_row: false,
            buttons: &mut self.buttons,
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
        self.commit_target(w, viewer, viewer, sequence, register)
    }
    pub(crate) fn commit_target(
        &mut self,
        w: &WidgetPass,
        viewer: Tag,
        target: Tag,
        sequence: Option<PublicationSeq>,
        register: impl FnMut(bindings::Button, I) -> Result<bindings::Registration>,
    ) -> Result<()> {
        let (host, _) = self.owner.ok_or("missing panel owner")?;
        let refreshed = (|| {
            w.refresh_scripted_host(host.addr(), viewer, target)?;
            for &window in &self.targets.external {
                if w.m.u8(window + GuiWindow::DEAD)? == 0 && w.m.u8(window + GuiWindow::OPEN)? != 0 {
                    w.refresh_scripted_host(window, viewer, target)?;
                }
            }
            Ok(())
        })();
        if let Err(error) = refreshed {
            self.discard();
            return Err(error);
        }
        self.commit_controls(sequence, register)
    }
    pub(crate) fn scripted_windows(&self) -> Option<(ScriptedHostScope, &[HostWindowId])> {
        self.scripted.as_ref().map(|(scope, windows)| (*scope, windows.as_slice()))
    }

    /// Several independently opened windows may share one script evaluation scope.
    /// Keep their display order for hover fallback.
    pub(crate) fn commit_scoped(
        &mut self,
        w: &WidgetPass,
        lease: &crate::PublicationLease<'_>,
        scope: ScriptedHostScope,
        windows: Vec<HostWindowId>,
        register: impl FnMut(bindings::Button, I) -> Result<bindings::Registration>,
    ) -> Result<()> {
        use crate::scripted;
        w.check()?;
        let previous = self.scripted.replace((scope, windows));
        let (_, active) = self.scripted_windows().unwrap();
        if let Some((_, old)) = &previous {
            for &id in old {
                if !active.contains(&id) {
                    scripted::scripted_window_destroyed(id);
                }
            }
        }
        for &id in active {
            w.check()?;
            if !previous.as_ref().is_some_and(|(prior, old)| *prior == scope && old.contains(&id)) {
                scripted::prepare_host_scope(w.m, id, scope);
            }
            scripted::reproject_host(w.m, id, lease);
        }
        w.check()?;
        self.retain_visible_tips(w.m);
        self.commit_controls(Some(lease.sequence()), register)
    }

    fn retain_visible_tips(&mut self, m: &Memory) {
        // Stacked drawers can share a hit location. Script evaluation may
        // have hidden an element since its node supplied the tooltip.
        let visible = |id: &DisplayedObjectId| GuiElement::from_addr(id.addr()).is_some_and(|e| e.visible(m) == Ok(true) && e.dead(m) == Ok(false));
        self.targets.tips.retain(|id, tip| !tip.is_empty() && visible(id));
        self.targets.highlights.retain(|id, ids| !ids.is_empty() && visible(id));
    }

    /// Bind controls on a native window whose owner supplies its own hover text.
    pub(crate) fn commit_bindings(&mut self, register: impl FnMut(bindings::Button, I) -> Result<bindings::Registration>) -> Result<()> {
        let (host, _) = self.owner.ok_or("missing panel owner")?;
        self.buttons.sync(host, std::mem::take(&mut self.targets.wanted), register)
    }
    /// Publish controls and hover text without initiating a scripted window update.
    pub(crate) fn commit_controls(
        &mut self,
        sequence: Option<PublicationSeq>,
        register: impl FnMut(bindings::Button, I) -> Result<bindings::Registration>,
    ) -> Result<()> {
        let (host, context) = self.owner.ok_or("missing panel owner")?;
        let result = (|| {
            self.commit_bindings(register)?;
            let tips = std::mem::take(&mut self.targets.tips);
            let highlights = std::mem::take(&mut self.targets.highlights);
            let published = match sequence {
                Some(seq) => tooltips::publish_host_with_highlights(host, seq, tips, highlights),
                None => tooltips::publish_window_host_with_highlights(host, context, tips, highlights),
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
    /// Stop accepting presses while the displayed tooltip remains valid.
    pub(crate) fn clear_bindings(&mut self) {
        self.buttons.clear();
        self.targets.hits.clear();
    }
    pub fn discard(&mut self) {
        if let Some((_, windows)) = self.scripted.take() {
            for id in windows {
                crate::scripted::scripted_window_destroyed(id);
            }
        }
        self.clear_bindings();
        self.targets.tips.clear();
        self.targets.highlights.clear();
        self.targets.wanted.clear();
        if let Some((host, _)) = self.owner {
            tooltips::retire_host(host);
        }
    }
    pub fn hide(&mut self, m: &Memory, live: bool) {
        self.discard();
        self.targets.slides.clear();
        self.targets.previous.clear();
        self.targets.raised.clear();
        self.targets.previous_raised.clear();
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
    actor: Tag,
    session: SessionId,
    incarnation: WorldIncarnation,
    text_source: Option<(usize, usize)>,
    root: usize,
    entry: Option<GuiListEntry>,
    in_row: bool,
    buttons: &'a mut BindingSet<I>,
    tree: &'a mut containers::Tree,
    targets: &'a mut Targets<I>,
}
impl<'a, 'm, I> Scope<'a, 'm, I> {
    pub(crate) fn actor(&self) -> Tag {
        self.actor
    }
    pub(crate) fn widgets(&self) -> &'a WidgetPass<'m> {
        self.w
    }
    pub(crate) fn manager(&self) -> GuiManager {
        self.manager
    }
    pub(crate) fn idler(&self) -> IdlerId {
        self.idler
    }
    pub(crate) fn window(&self) -> GuiWindow {
        GuiWindow::from_addr(self.root).unwrap()
    }
    /// Standard list controls such as maintenance sliders refer to the
    /// preceding value entry, separately from its window.
    pub(crate) fn list_entry(&self) -> Result<GuiListEntry> {
        self.entry.ok_or_else(|| "expected a standard list entry".into())
    }
    /// Borrow an existing page-owned window without changing its visibility or stacking order.
    pub(crate) fn at_window(&mut self, window: GuiWindow) -> Scope<'_, 'm, I> {
        self.child(window.addr())
    }

    /// Passive labels and images share the row's press lifetime. Other controls
    /// (including buttons inside the row) retain their own bindings.
    pub(crate) fn row_action(&mut self, intent: I, labels: &[&CStr], icons: &[&CStr]) -> Result<()> {
        let owner = DisplayedObjectId::from_addr(self.root + GuiWindow::GUI);
        self.targets.wanted.insert(owner, intent);
        let hits = &mut self.targets.hits;
        hits.insert(owner, owner);
        for &name in labels {
            if let Some(label) = self.w.label(self.root, name)? {
                hits.insert(DisplayedObjectId::from_addr(label.0), owner);
            }
        }
        for &name in icons {
            if let Some(icon) = self.w.icon(self.root, name)? {
                hits.insert(DisplayedObjectId::from_addr(icon.0), owner);
            }
        }
        Ok(())
    }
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
        Scope { root, entry: None, buttons: self.buttons, tree: self.tree, targets: self.targets, ..*self }
    }
    fn open_and_raise_once(&mut self, at: usize, open: bool) -> Result<bool> {
        if at == 0 {
            return Ok(false);
        }
        if !open {
            self.targets.raised.remove(&at);
            self.w.window(at, false)?;
            return Ok(false);
        }
        let prior = self.targets.previous_raised.get(&at).copied();
        let open_before = self.w.m.u8(at + GuiWindow::OPEN)? != 0;
        self.w.window(at, true)?;
        let open_after = self.w.m.u8(at + GuiWindow::OPEN)? != 0;
        let already_open = match prior {
            Some(observed_open) => !observed_open || open_before,
            None => false,
        };
        self.targets.raised.insert(at, open_after);
        if !already_open {
            self.w.set(at, GuiWindow::RAISE_NODE, &[at])?;
        }
        Ok(true)
    }
    pub fn subwindow(&mut self, name: &[u8], open: Option<bool>) -> Result<Option<Scope<'_, 'm, I>>> {
        let window = self.w.subwindow(self.root, name)?;
        if let Some(show) = open {
            self.w.window(window, show)?;
        }
        Ok((window != 0 && open != Some(false)).then(|| self.child(window)))
    }
    pub fn raised_subwindow(&mut self, name: &[u8], open: bool) -> Result<Option<Scope<'_, 'm, I>>> {
        let window = self.w.subwindow(self.root, name)?;
        Ok(self.open_and_raise_once(window, open)?.then(|| self.child(window)))
    }
    pub fn popup_window(&mut self, window: Option<GuiWindow>, open: bool) -> Result<Option<Scope<'_, 'm, I>>> {
        let Some(window) = window else { return Ok(None) };
        let at = window.addr();
        Ok(self.open_and_raise_once(at, open)?.then(|| self.child(at)))
    }
    pub fn external_popup(&mut self, window: Option<GuiWindow>, open: bool) -> Result<Option<Scope<'_, 'm, I>>> {
        let Some(window) = window else { return Ok(None) };
        let at = window.addr();
        if open {
            self.targets.external.insert(at);
        } else {
            self.targets.external.remove(&at);
        }
        self.popup_window(Some(window), open)
    }
    /// A secondary click needs a press lifetime even without a primary action.
    pub(crate) fn fallback_binding(&mut self, id: DisplayedObjectId, intent: I) {
        self.targets.wanted.entry(id).or_insert(intent);
    }
    pub(crate) fn clear_tip(&mut self, id: DisplayedObjectId) {
        self.targets.tips.remove(&id);
    }
    pub fn window_tip<'t>(&mut self, tip: impl Into<TipSpec<'t>>) {
        self.tip(self.root, tip.into());
    }
    /// Editors and dynamically created controls have no named node.
    pub(crate) fn element_tip<'t>(&mut self, id: DisplayedObjectId, tip: impl Into<TipSpec<'t>>) {
        self.tip(id.addr(), tip.into());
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
    fn provinces(&mut self, at: usize, provinces: Option<&[ProvinceId]>) {
        if at != 0 {
            if let Some(ids) = provinces.filter(|ids| !ids.is_empty()) {
                self.targets.highlights.insert(DisplayedObjectId::from_addr(at), Arc::from(ids));
            }
        }
    }
}
