use super::*;
use crate::{
    reconciler::{ButtonNode, CheckboxNode, Click, HiddenEnablement, IconNode, LabelNode, ListSpec, RowSpec, Scope, TipSpec, Visibility},
    IdlerId,
};
use eu4_harmony_core_domain::Tip;
mod charts;
mod colony;
mod node;
mod province;
pub(super) use charts::TradeChart;
mod center;
mod companies;
mod economics;
mod geography;
mod growth;
mod history;
mod military;
mod minorities;
pub(super) use minorities::{hide_minorities, submit_colonist};
mod overview;
mod rows;
mod siege;
pub(super) use siege::{pending_siege, SiegeDestination};
mod society;
mod subviews;
mod top_tips;
mod trade;
pub(super) use trade::PICKING_MERCHANT;
mod tribal;
mod values;
use super::Local;

use eu4_harmony_core_native::points::CheckedCall;
use eu4_harmony_core_native::{
    containers,
    objects::{
        gui::{classes, overlapping, positions, CRADLE_OF_CIVILIZATION, DLC_DISABLED},
        GuiEditBox, GuiElement, GuiListBox, GuiManager, GuiTextBox, GuiTextRenderer,
    },
};
use std::ffi::CStr;
use Field::*;

enum ShieldAction {
    Diplomacy,
    Selection,
    Inactive,
}

pub(crate) const SET_REBEL_FLAG: usize = 0x130;
pub(crate) const SHOW_REBEL_FLAG: usize = 0x300;
const SET_PROGRESS: usize = 0xa8;
const ROW_CAPTION: usize = 0x290;
pub(crate) const SET_EDITOR_TEXT: usize = 0x80;
pub(crate) static DRAW_NAME: CheckedCall<1> = CheckedCall::direct(0x134764c, "e8 5f d5 1e 00", "display province name");
pub(crate) static CARET: CheckedCall<1> = CheckedCall::direct(0x134765b, "e8 40 e2 1e 00", "update province name caret");
pub(super) fn points() -> Vec<Point> {
    let mut all = rows::points();
    all.extend(charts::points());
    all.extend(trade::points());
    all.extend(center::points());
    all.extend(companies::points());
    all.extend(tribal::points());
    all.extend(geography::points());
    all.extend(growth::points());
    all.extend(history::points());
    all.extend([
        Point::keep(0x1370733, "4c 8b b9 a8 00 00 00", "set construction percent").uses(&[SET_PROGRESS]),
        Point::keep(0x1376a43, "ff 90 30 01 00 00", "rebel flag index").uses(&[SET_REBEL_FLAG]),
        Point::keep(0x1376a91, "ff 90 00 03 00 00", "reveal rebel flag").uses(&[SHOW_REBEL_FLAG]),
        DRAW_NAME.point(),
        CARET.point(),
        Point::keep(0x1347642, "41 ff 90 80 00 00 00", "set province edit text").uses(&[SET_EDITOR_TEXT]),
        Point::keep(0x13c9aac, "48 8b b1 90 02 00 00", "merchant order caption").uses(&[ROW_CAPTION]),
        Point::keep(0x13743a0, "80 3d 7d bb fc 00 00 74 0d 80 3d 26 bb fc 00 00", "exploit development DLC switch in province view")
            .uses(&[CRADLE_OF_CIVILIZATION, DLC_DISABLED]),
    ]);
    all
}
#[derive(Default)]
struct Outputs {
    right_clicks: BTreeMap<DisplayedObjectId, RightClick>,
    windows: Vec<HostWindowId>,
    applied_images: BTreeMap<DisplayedObjectId, eu4_harmony_core_domain::provinces::ModifierIcon>,
}

struct Pass<'a, 'm> {
    scope: Scope<'a, 'm, Intent>,
    w: &'a WidgetPass<'m>,
    live: Live,
    sequence: panels::PublicationSeq,
    page: &'a Page,
    outputs: &'a mut Outputs,
}

pub(super) fn run(w: &WidgetPass, idler: usize, lease: &PublicationLease<'_>, host: &mut Host, page: &Page) -> Result<()> {
    if !page.query.detail.has_edicts() || host.display.edicts_window.as_ref().is_some_and(|e| !e.live(w.m)) {
        host.retire_edicts_window(w.m)?;
    }
    let live = host.live;
    let root = live.root.addr();
    let mut outputs = Outputs::default();
    let scope = host.canvas.begin_pass(w, IdlerId::from_addr(idler))?;
    let mut pass = Pass { scope, w, live, sequence: lease.sequence(), page, outputs: &mut outputs };
    if matches!(page.query.view, View::Province | View::Colony) {
        pass.geography(&mut host.display, root)?;
    }
    match page.query.view {
        View::Province => pass.province(root, &mut host.display)?,
        View::Colony => pass.colony(root, &mut host.display)?,
        View::Siege => pass.siege(root)?,
        View::Trade => pass.trade(root, &mut host.display)?,
    }
    if page.query.view != View::Province {
        pass.outputs.windows.push(live.root);
    }
    // Even a shield without a primary action needs a fresh lifetime after reuse.
    for (&id, target) in &pass.outputs.right_clicks {
        pass.scope.fallback_binding(id, Intent::RightOnly(target.clone()));
    }
    let scope = ScriptedHostScope::province(page.actor, ScriptedProvince::some(page.province.get()));
    host.canvas.commit_scoped(w, lease, scope, outputs.windows, actions::register(live, host.context, page.actor))?;
    host.right_clicks = outputs.right_clicks;
    host.display.images = outputs.applied_images;
    Ok(())
}

fn explanation(page: &Page, field: Field) -> Option<&Tip> {
    page.explanations.iter().find(|(f, _)| *f == field).map(|(_, tip)| tip)
}
fn value(page: &Page, field: Field) -> &[u8] {
    page.values.iter().find(|(f, _)| *f == field).map_or(&[], |(_, t)| t.as_bytes())
}

// The colony controller's original listeners remain attached while a
// selection or picker change is waiting for its first publication.
pub(super) fn pending_colony(w: &WidgetPass, idler: usize, host: &mut Host) -> Result<()> {
    let root = host.live.root.addr();
    let mut scope = host.canvas.begin_pass(w, IdlerId::from_addr(idler))?;
    let mut block = |window, names: &[&CStr]| -> Result<()> {
        if window != 0 && w.m.ptr(window)? == w.m.at(classes::WINDOW) {
            for name in names {
                scope.at_window(GuiWindow::from_addr(window).unwrap()).button(ButtonNode::new(name, Click::Bound(Intent::Disabled), TipSpec::Empty))?;
            }
        }
        Ok(())
    };
    block(w.child_window(root, b"send_envoy_window")?, &[c"send_colonist", c"abandon_colony", c"siberian_frontier"])?;
    block(w.child_window(root, b"present_envoy_window")?, &[c"cancel_colonist", c"goto_home_province"])?;
    for window in [b"no_colonist_window".as_slice(), b"controller_window"] {
        block(w.child_window(root, window)?, &[c"migrate_tribe_button", c"settle_tribe_button", c"add_tribal_land_button"])?;
    }
    let groups = w.child_window(root, b"select_minority_culture_window")?;
    if groups != 0 && w.m.ptr(groups)? == w.m.at(classes::WINDOW) {
        block(groups, &[c"send_colonist_button", c"cancel_button"])?;
        block(w.child_window(groups, b"select_minority_province_window")?, &[c"cancel_button"])?;
    }
    scope.button(ButtonNode::new(c"close_button", Click::Bound(Intent::Local(Local::Close)), TipSpec::Empty))?;
    host.canvas.commit_bindings(actions::register(host.live, host.context, host.context.viewer.seen_as()))
}

fn seat_hidden(parliament: bool, name: &CStr) -> ButtonNode<'_, Intent> {
    // Without an active parliament, leave the previous enabled state alone.
    ButtonNode::new(name, Click::Bound(Intent::Disabled), TipSpec::Empty)
        .show(Visibility::Scripted(false))
        .hidden(if parliament { HiddenEnablement::ForceDisabled } else { HiddenEnablement::Preserve })
        .keep_receiver()
}

fn choice_intent(page: &Page, c: &eu4_harmony_core_domain::provinces::Choice) -> Result<Option<Intent>> {
    let Some(command) = &c.command else { return Ok(None) };
    let intent = match (&c.confirm, command.action) {
        (Some(prompt), Action::BoostProject { index, start, payment, shift: false }) => {
            let shift = Action::BoostProject { index, start, payment, shift: true };
            let Some((other, text)) = page.choices.iter().find(|c| c.action == shift).and_then(|c| c.command.as_ref().zip(c.confirm.as_ref())) else {
                return Err("missing shifted great project boost".into());
            };
            Intent::Boost(Box::new([
                BoostPrompt { command: command.clone(), prompt: prompt.clone() },
                BoostPrompt { command: other.clone(), prompt: text.clone() },
            ]))
        }
        (Some(prompt), Action::CreateClientState | Action::TradingCity) => Intent::Setup(command.clone(), prompt.clone(), Box::new(page.client_setup.clone())),
        (_, Action::Enact(_)) => Intent::Enact(command.clone(), c.confirm.clone()),
        _ => Intent::Order(command.clone(), c.confirm.clone()),
    };

    Ok(Some(intent))
}
fn choice_node<'t>(page: &'t Page, name: &'t CStr, action: Action) -> Result<ButtonNode<'t, Intent>> {
    let choice = page.choices.iter().find(|c| c.action == action);
    let click = match choice.map(|c| choice_intent(page, c)).transpose()?.flatten() {
        Some(intent) => Click::Action { enabled: true, intent },
        None => Click::Decorative { enabled: false },
    };
    Ok(ButtonNode::new(name, click, choice.map(|c| (&c.tip, &c.delayed))))
}

fn local_click(action: Option<Local>) -> Click<Intent> {
    match action {
        Some(action) => Click::Action { enabled: true, intent: Intent::Local(action) },
        None => Click::Decorative { enabled: false },
    }
}
fn caption(w: &WidgetPass, at: usize, text: &[u8]) -> Result<()> {
    game_string::with_string(w.m, text, |s| w.set(at, ROW_CAPTION, &[at, s, 0]))
}
impl<'m> Pass<'_, 'm> {
    fn child(&self, root: usize, name: &[u8]) -> Result<usize> {
        if root == 0 {
            return Ok(0);
        }
        let at = self.w.child_window(root, name)?;
        Ok(if at != 0 && self.w.m.ptr(at)? == self.w.m.at(classes::WINDOW) { at } else { 0 })
    }
    fn show(&self, root: usize, name: &[u8], show: bool) -> Result<usize> {
        let at = self.child(root, name)?;
        self.w.window(at, show)?;
        Ok(if show { at } else { 0 })
    }
    fn show_root(&self, root: usize, name: &[u8], show: bool) -> Result<usize> {
        let at = self.child(root, name)?;
        if show {
            self.w.show_root(at)?;
        } else {
            self.w.hide_root(at)?;
        }
        Ok(if show { at } else { 0 })
    }

    fn at(&mut self, root: usize) -> Scope<'_, 'm, Intent> {
        self.scope.at_window(GuiWindow::from_addr(root).expect("missing province window"))
    }
    fn rows<'t>(
        &mut self,
        root: usize,
        spec: ListSpec,
        rows: impl IntoIterator<Item = RowSpec<'t>>,
        mut render: impl FnMut(&mut Pass, usize, usize) -> Result<()>,
    ) -> Result<()> {
        let Some(window) = GuiWindow::from_addr(root) else { return Ok(()) };
        let Self { scope, w, live, sequence, page, outputs } = self;
        scope.at_window(window).rows(spec, rows, |row, i| {
            let window = row.window();
            let mut pass = Pass { scope: row.at_window(window), w, live: *live, sequence: *sequence, page, outputs };
            render(&mut pass, window.addr(), i)
        })
    }
    fn list(&mut self, root: usize, name: &[u8], template: &[u8], keys: &[u64], render: impl FnMut(&mut Pass, usize, usize) -> Result<()>) -> Result<()> {
        self.rows(root, ListSpec::list(name), keys.iter().map(|&key| RowSpec::new(key as usize, template)), render)
    }
    fn overlap(&mut self, root: usize, name: &CStr, templates: &[&[u8]], render: impl FnMut(&mut Pass, usize, usize) -> Result<()>) -> Result<()> {
        self.rows(root, ListSpec::overlap(name), templates.iter().enumerate().map(|(i, t)| RowSpec::new(i, t)), render)
    }
    fn label(&mut self, root: usize, name: &CStr, bytes: &[u8]) -> Result<()> {
        if root != 0 {
            self.at(root).field(LabelNode::new(name, Some(bytes), TipSpec::Empty))?;
        }
        Ok(())
    }
    fn values(&mut self, root: usize, fields: &[(&CStr, Field)]) -> Result<()> {
        if root == 0 {
            return Ok(());
        }
        let page = self.page;
        let mut scope = self.at(root);
        for &(name, field) in fields {
            scope.field(LabelNode::new(name, Some(value(page, field)), explanation(page, field)))?;
        }
        Ok(())
    }
    fn local(&mut self, root: usize, name: &CStr, action: Local) -> Result<()> {
        if root != 0 {
            self.at(root).local(name, Intent::Local(action), TipSpec::Empty)?;
        }
        Ok(())
    }
    fn choice(&mut self, root: usize, name: &CStr, action: Action) -> Result<()> {
        if root != 0 {
            let node = choice_node(self.page, name, action)?;
            self.at(root).button(node)?;
        }
        Ok(())
    }
    fn guarded(&mut self, root: usize, name: &CStr, action: Action, visibility: Visibility) -> Result<()> {
        let node = if matches!(visibility, Visibility::Scripted(false) | Visibility::Element(false)) {
            ButtonNode::new(name, Click::Bound(Intent::Disabled), TipSpec::Empty).keep_receiver()
        } else {
            choice_node(self.page, name, action)?.or_disabled(Intent::Disabled)
        };
        self.at(root).button(node.show(visibility))?;
        Ok(())
    }
    fn label_explanation(&mut self, root: usize, name: &CStr, field: Field) -> Result<bool> {
        let tip = explanation(self.page, field);
        self.at(root).field(LabelNode::new(name, None, tip))
    }
    fn button_explanation(&mut self, root: usize, name: &CStr, field: Field) -> Result<()> {
        let tip = explanation(self.page, field);
        self.at(root).button(ButtonNode::new(name, Click::Inactive, tip))?;
        Ok(())
    }
    fn button_tip(&mut self, at: usize, field: Field) {
        self.scope.element_tip(DisplayedObjectId::from_addr(at), explanation(self.page, field));
    }
    fn icon_tip(&mut self, root: usize, name: &CStr, field: Field) -> Result<()> {
        if root != 0 {
            let tip = explanation(self.page, field);
            self.at(root).image(IconNode::new(name, tip))?;
        }
        Ok(())
    }
    fn orders(&mut self, root: usize, items: &[(&CStr, Action)]) -> Result<()> {
        for &(name, action) in items {
            self.choice(root, name, action)?
        }
        Ok(())
    }

    fn progress(&mut self, root: usize, bar: Option<&ProgressBar>, military: bool) -> Result<()> {
        if root == 0 {
            return Ok(());
        }
        let (name, frame, icon, cancel) = if military {
            (c"unit_progress", c"unit_progress_frame", c"unit_progress_icon", c"unit_cancel")
        } else {
            (c"mutually_progress", c"mutually_progress_frame", c"mutually_progress_icon", c"mutually_cancel")
        };
        let page = self.page;
        let mut scope = self.at(root);
        let show = Visibility::Element(bar.is_some());
        scope.image(IconNode::new(frame, TipSpec::Empty).show(show))?;
        scope.image(IconNode::new(name, bar.map(|b| &b.tip)).show(show).progress(bar.map(|b| i32::from(b.percent))))?;
        if military {
            scope.image(IconNode::new(icon, bar.map(|b| &b.tip)).show(show).frame(bar.map(|b| b.icon)))?;
        } else {
            scope.paint_button(ButtonNode::new(icon, Click::Inactive, bar.map(|b| &b.tip)).show(show), |w, b| {
                if let Some(bar) = bar {
                    w.frame(panels::widgets::FrameTarget::Button(b), bar.icon)?;
                }
                Ok(())
            })?;
        }
        let node = match bar {
            Some(bar) => choice_node(page, cancel, bar.action)?.tip(&bar.cancel_tip),
            None => ButtonNode::new(cancel, Click::Inactive, TipSpec::Empty),
        };
        scope.button(node.show(show))?;
        Ok(())
    }
    pub(super) fn exploit_dlc_enabled(&self) -> Result<bool> {
        Ok(self.w.m.u8(self.w.m.at(CRADLE_OF_CIVILIZATION))? != 0 && self.w.m.u8(self.w.m.at(DLC_DISABLED))? == 0)
    }
    fn development(&mut self, root: usize) -> Result<()> {
        if root == 0 {
            return Ok(());
        }
        let anchor_y = if self.page.query.view == View::Province {
            let key: &[u8] = if self.exploit_dlc_enabled()? {
                b"development_value_vertical_position_exploitable"
            } else {
                b"development_value_vertical_position_not_exploitable"
            };
            let def = crate::development::rows::template(self.w, key)?;
            (def != 0).then(|| self.w.m.i32(def + positions::VALUE + 4)).transpose()?
        } else {
            None
        };
        let page = self.page;
        let w = self.w;
        let mut scope = self.at(root);
        for (name, field) in [(c"tax_base_value", Tax), (c"prod_base_value", Production), (c"mp_base_value", Manpower)] {
            let mut node = LabelNode::new(name, Some(value(page, field)), explanation(page, field));
            if let Some(y) = anchor_y {
                if let Some(label) = w.label(root, name)? {
                    let renderer = w.m.ptr(label.0 + GuiTextBox::RENDERER)?;
                    if renderer != 0 {
                        let x = w.m.i32(renderer + GuiTextRenderer::POS)?;
                        node.position = Some(eu4_harmony_core_domain::input::GuiPos::new(x, y));
                    }
                }
            }
            scope.field(node)?;
        }
        scope.field(LabelNode::new(c"development_value", Some(value(page, Development)), explanation(page, Development)))?;
        if self.page.query.view != View::Colony || !value(self.page, Devastation).is_empty() {
            self.values(root, &[(c"devastation_value", Devastation)])?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_a_seat_button_disables_it_only_with_an_active_parliament() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn enable(button: usize, enabled: u8) -> usize {
            Memory { base: 0 }.write(button + 8, &[enabled]).unwrap();
            0
        }
        extern "C" fn hide(button: usize) -> usize {
            let m = Memory { base: 0 };
            m.write(button + 9, &[m.u8(button + 8).unwrap()]).unwrap();
            0
        }
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        image.u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, 1);
        let context = panels::panel_bus().install_world(true, crate::SessionId::FIRST, crate::Viewer::Player(panels::Tag(1))).unwrap().root();
        let mut canvas = HostReconciler::default();
        canvas.attach(image.memory(), HostWindowId::from_addr(1), context);
        let m = image.memory();
        image.u64(classes::BUTTON + GuiElement::ENABLE, enable as *const () as u64);
        image.u64(classes::BUTTON + scripted::CTRL_SCRIPT_HIDE_SLOT, hide as *const () as u64);
        let w = WidgetPass::new(m, &|| true);
        for (parliament, initial, expected) in [(false, 1, 1), (false, 0, 0), (true, 1, 0)] {
            let button = Object::new(16).u64(0, m.at(classes::BUTTON) as u64).u8(8, initial).u8(9, 2);
            let mut scope = canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
            scope.button_at(panels::widgets::Button(button.at()), seat_hidden(parliament, c"seat"), |_, _| Ok(())).unwrap();
            assert_eq!(canvas.pending_actions().get(&DisplayedObjectId::from_addr(button.at())), Some(&Intent::Disabled));
            assert_eq!(m.u8(button.at() + 9), Ok(expected));
        }
    }
}
