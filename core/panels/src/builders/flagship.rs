//! The designer has its own publication demand, independent of either
//! launcher. The native editor holds the name until the player clicks Build.
use super::*;
use crate::publication::{OrderedCommand, ProvinceId};
use eu4_harmony_core_domain::builders::{Designer, FlagshipDesign};
use eu4_harmony_core_native::points::CheckedCall;
use eu4_harmony_core_native::{
    hooked_memory,
    objects::{gui::classes, GuiEditBox},
    replace_hook,
};
use panels::provinces;

const OWNER: usize = 0x1430;
const ROOT: usize = 0x570;
use panels::widgets::SPRITE;
static DISPLAY_NAME: CheckedCall<1> = CheckedCall::direct(0x10f93b8, "e8 f3 b7 43 00", "Display the flagship name");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x80df33, "48 81 c6 30 14 00 00 48 8b 3e 48 8b 8f 70 05 00 00 80 b9 f5 00 00 00 00", "Flagship designer window").uses(&[
            OWNER,
            ROOT,
            GuiWindow::OPEN,
        ]),
        Point::keep(0x80df54, "ff 50 60", "Raise the flagship designer").uses(&[RAISE]),
        Point::keep(0x10fa7c6, "ff 90 b8 00 00 00", "Find the flagship name editor").uses(&[GuiWindow::FIND_EDIT_BOX]),
        Point::keep(0x10f9357, "48 8b 87 c8 00 00 00 48 8b 98 80 00 00 00", "Set generated ship name").uses(&[GuiEditBox::EDITOR, provinces::SET_EDITOR_TEXT]),
        DISPLAY_NAME.point(),
        Point::keep(0x10fa19b, "48 81 c1 c8 00 00 00 48 8b 01 ff 90 98 00 00 00", "Read the edited ship name").uses(&[GuiEditBox::EDITOR, ledger::EDIT_TEXT]),
        Point::keep(0x10fbc9f, "4c 8b 80 20 01 00 00", "Find modification toggle").uses(&[GuiWindow::FIND_CHECKBOX]),
        Point::keep(0x10f9af4, "48 8b b0 b0 02 00 00", "Selected modification sprite").uses(&[SPRITE]),
        Point::replace_hook(0x10f9280, "40 55 53 56 57 41 54 41 55", "Project the published flagship design", &UPDATE),
        Point::replace_hook(0x10faf00, "48 89 5c 24 18 55 56 57", "Published flagship help", &HELP),
    ]
}

// The native refresh and hover both follow the owner's live country and
// province. The GUI never sets those fields, even for a province click.
replace_hook! {UPDATE(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    ctx.rax=0;
    Replace::Return
}}
replace_hook! {HELP(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    ctx.rax=0;
    if ctx.r8!=0 && panels::on_gui_thread() {
        if let Some(tip)=tooltips::lookup(DisplayedObjectId::from_addr(ctx.rdx)) {
            let m=hooked_memory();
            ctx.rax=usize::from(game_string::append_checked(&m,ctx.r8,&tip.main).is_ok()
                && game_string::append_checked(&m,ctx.r8+game_string::OBJECT,&tip.delayed).is_ok());
        }
    }
    Replace::Return
}}

pub(super) fn localized(m: &Memory, key: &CStr) -> Result<GameText> {
    GameText::from_bytes(game_string::localized(m, key.as_ptr() as usize)?).map_err(|_| "flagship text exceeds capacity".into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    Cancel,
    Hull(u8),
    Toggle(u32),
    Name,
    Build,
}

struct Window {
    root: HostWindowId,
    context: PublicationRoot,
    design: FlagshipDesign,
    generate_name: bool,
    shown: bool,

    canvas: HostReconciler<(FlagshipDesign, Edit)>,
}

thread_local! {
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
}
static DEMAND: PageDemands = PageDemands::new();

pub(super) fn live(m: &Memory, idler: usize) -> Result<Option<HostWindowId>> {
    if idler == 0 {
        return Ok(None);
    }
    let owner = m.ptr(idler + OWNER)?;
    let root = if owner == 0 { 0 } else { m.ptr(owner + ROOT)? };
    Ok((root != 0 && m.u8(root + GuiWindow::DEAD)? == 0).then(|| HostWindowId::from_addr(root)))
}

pub(super) fn reset() {
    if let Some(mut window) = WINDOW.take() {
        window.canvas.discard();
    }
    DEMAND.reset();
}

pub(super) fn close(m: &Memory, idler: usize) -> Result<()> {
    if let Some(window) = WINDOW.take() {
        window.retire(m, idler)?;
    }
    Ok(())
}

pub(crate) fn open(m: &Memory, idler: usize, context: PublicationRoot, province: ProvinceId) -> Result<()> {
    let Some(context) = panels::ordered_root().filter(|r| r.same_context(&context) && r.viewer.acting_country().is_some()) else { return Ok(()) };
    let Some(root) = live(m, idler)? else { return Ok(()) };
    let toggling =
        WINDOW.with_borrow(|state| state.as_ref().is_some_and(|s| s.root == root && s.context.same_context(&context) && s.design.province == province));
    close(m, idler)?;
    if !toggling {
        let window = Window { root, context, design: FlagshipDesign::new(province), generate_name: true, shown: false, canvas: Default::default() };
        window.request()?;
        WINDOW.set(Some(window));
    }
    invalidate();
    Ok(())
}

fn editor(w: &WidgetPass, root: usize) -> Result<GuiEditBox> {
    let at = w.call(root, GuiWindow::FIND_EDIT_BOX, &[root, c"flagship_name".as_ptr() as usize])?;
    GuiEditBox::from_addr(at).filter(|_| w.m.ptr(at) == Ok(w.m.at(classes::EDIT_BOX))).ok_or_else(|| "missing flagship name editor".into())
}

fn edited_name(w: &WidgetPass, root: usize) -> Result<GameText> {
    let at = editor(w, root)?.editor().addr();
    let value = w.call(at, ledger::EDIT_TEXT, &[at])?;
    GameText::from_bytes(game_string::read(w.m, value)?).map_err(|_| "flagship name exceeds capacity".into())
}

fn sprite(w: &WidgetPass, at: usize, texture: &[u8]) -> Result<()> {
    game_string::with_string(w.m, texture, |name| w.set(at, SPRITE, &[at, name]))
}

fn published<'a>(root: HostWindowId, lease: &'a PublicationLease<'_>) -> Option<&'a Designer> {
    let ResolvedDemand::Builders(snapshot) = DEMAND.read(&root, lease)? else { return None };
    let Snapshot::Designer(data) = snapshot.as_ref() else { return None };
    Some(data)
}

impl Window {
    fn request(&self) -> Result<()> {
        let query = if self.generate_name { Query::DesignName(self.design) } else { Query::Design(self.design) };
        DEMAND
            .request(self.root, self.context, DemandKey::new(DemandScope::Viewer, PureOperation::Builders(query)))
            .map_err(|e| format!("flagship demand {e:?}"))?;
        Ok(())
    }

    fn retire(mut self, m: &Memory, idler: usize) -> Result<()> {
        self.canvas.discard();
        DEMAND.remove(&self.root);
        let valid = || panels::uses_ordered_inputs() && live(m, idler) == Ok(Some(self.root));
        if valid() {
            let w = WidgetPass::new(m, &valid);
            w.window(self.root.addr(), false)?;
            self.canvas.retire(m, true);
        }
        Ok(())
    }

    fn project(&mut self, idler: IdlerId, w: &WidgetPass, lease: &PublicationLease<'_>, data: &Designer) -> Result<()> {
        let root = self.root.addr();

        self.canvas.attach(w.m, self.root, self.context);
        let mut p = self.canvas.begin_pass(w, idler)?;
        if self.generate_name {
            let edit = editor(w, root)?;
            let at = edit.editor().addr();
            game_string::with_string(w.m, data.name.as_bytes(), |s| w.set(at, provinces::SET_EDITOR_TEXT, &[at, s]))?;
            DISPLAY_NAME.target().call(w.m, [edit.addr()])?;
            w.check()?;
            self.generate_name = false;
        }

        for (name, value) in [(c"flagship_designer_title", &data.province), (c"nr_modifications", &data.count)] {
            p.field(LabelNode::new(name, Some(value.as_bytes()), TipSpec::Empty).row())?;
        }
        p.field(LabelNode::new(c"total_cost_maintenance", Some(data.maintenance.as_bytes()), &data.maintenance_tip).row())?;
        p.image(IconNode::new(c"flagship_icon", (&localized(w.m, c"FLAGSHIP_ICON_TEXT")?, &data.icon_tip)))?;
        for (field, icon, key, value) in [
            (c"trade_power_value", c"trade_power_icon", c"TRADE_POWER", &data.trade),
            (c"hull_size_value", c"hull_size_icon", c"HULLSIZE", &data.hull_size),
            (c"cannons_value", c"cannons_icon", c"CANNONS", &data.cannons),
            (c"speed_value", c"speed_icon", c"SAILSPEED", &data.speed),
        ] {
            let tip = localized(w.m, key)?;

            p.field(LabelNode::new(field, Some(value.as_bytes()), &tip).row())?;
            p.image(IconNode::new(icon, &tip))?;
        }
        for (name, action) in [
            (c"heavy_checkbox", Edit::Hull(3)),
            (c"light_checkbox", Edit::Hull(4)),
            (c"galley_checkbox", Edit::Hull(5)),
            (c"random_name", Edit::Name),
            (c"cancel", Edit::Cancel),
            (c"build", Edit::Build),
        ] {
            let intent = (self.design, action);
            match action {
                Edit::Hull(hull) => p.button(ButtonNode::new(name, Click::Bound(intent), TipSpec::Empty).frame(1 + i32::from(hull == data.design.hull)))?,
                Edit::Name => p.button(ButtonNode::new(name, Click::Bound(intent), &localized(w.m, c"FLAGSHIP_RANDOM_NAME")?))?,
                Edit::Build => p.button(ButtonNode::new(name, click(data.enabled.then_some(intent)), &data.tooltip))?,
                _ => p.button(ButtonNode::new(name, Click::Bound(intent), TipSpec::Empty))?,
            };
        }
        for (key, id) in [c"modification_1", c"modification_2", c"modification_3"].into_iter().zip(data.design.modifications) {
            if let Some(item) = data.modifications.iter().find(|x| Some(x.id) == id) {
                p.paint(IconNode::new(key, (&item.title, &item.effects)), |w, i| sprite(w, i.0, item.texture.as_bytes()))?;
            } else {
                p.paint(IconNode::new(key, &localized(w.m, c"FLAGSHIP_YOU_CAN_SELECT_MODIFICATION")?), |w, i| {
                    sprite(w, i.0, b"GFX_playeraiprefs_question_mark")
                })?;
            }
        }
        p.rows(
            ListSpec::auto(b"modifications"),
            data.modifications.iter().map(|item| RowSpec::new(item.id as usize, b"flagship_modification_entry")),
            |row, i| {
                let item = &data.modifications[i];
                for (name, value) in [(c"title", &item.title), (c"modifier", &item.modifier), (c"maintenance_cost", &item.maintenance)] {
                    row.field(LabelNode::new(name, Some(value.as_bytes()), TipSpec::Empty).row())?;
                }
                row.paint(IconNode::new(c"modification_icon", TipSpec::Empty), |w, i| sprite(w, i.0, item.texture.as_bytes()))?;
                let mut toggle = CheckboxNode::new(
                    c"button",
                    item.selected,
                    click(item.enabled.then_some((self.design, Edit::Toggle(item.id)))),
                    (&item.title, &item.tooltip),
                );
                toggle.0.lookup = Lookup::Checkbox(item.selected);
                row.checkbox(toggle)?;
                Ok(())
            },
        )?;
        let host = self.root;
        if !self.shown {
            w.set(root, RAISE, &[root])?;
            w.window(root, true)?;
            self.shown = true;
        }
        let actor = lease.root().viewer.seen_as();

        self.canvas.commit_pass(w, actor, Some(lease.sequence()), |button, (design, action)| {
            button.local(move |m, idler| apply_edit(m, idler.addr(), host, design, action))
        })
    }
}

fn apply_edit(m: &Memory, idler: usize, host: HostWindowId, design: FlagshipDesign, action: Edit) -> Result<ApplyOutcome> {
    let Some(context) = panels::ordered_root() else { return Ok(ApplyOutcome::Handled) };
    let current = WINDOW.with_borrow(|window| {
        window.as_ref().is_some_and(|s| {
            s.root == host
                && s.shown
                && s.context.same_context(&context)
                && s.design.province == design.province
                && (action == Edit::Cancel || (!s.generate_name && s.design == design))
        })
    });
    if !current || live(m, idler)? != Some(host) || m.u8(host.addr() + GuiWindow::OPEN)? == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    match action {
        Edit::Cancel => close(m, idler)?,
        Edit::Build => {
            let Some(actor) = context.viewer.acting_country() else { return Ok(ApplyOutcome::Handled) };
            let valid = || live(m, idler) == Ok(Some(host)) && panels::ordered_root().is_some_and(|root| context.same_context(&root));
            let w = WidgetPass::new(m, &valid);
            let name = edited_name(&w, host.addr())?;
            let order = panels::with_active_lease(|lease| {
                let data = published(host, lease)?;
                if data.design != design || !data.enabled {
                    return None;
                }
                data.build(name)
            })
            .flatten();
            let Some(order) = order else { return Ok(ApplyOutcome::Handled) };
            let command = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Builders(order) };
            panels::map_prompts::submit(context, [command]).map_err(|e| format!("flagship admission {e:?}"))?;
            close(m, idler)?;
        }
        _ => WINDOW.with_borrow_mut(|window| -> Result<()> {
            let Some(s) = window.as_mut() else { return Ok(()) };
            match action {
                Edit::Hull(kind) => s.design.hull = kind,
                Edit::Toggle(id) => s.design.toggle(id),
                Edit::Name => {
                    // Even two consecutive requests for the same hull must
                    // wait for a newly generated name.
                    DEMAND.remove(&s.root);
                    s.generate_name = true;
                }
                _ => unreachable!(),
            }
            // Retain the old receivers until replacement. Their design
            // check consumes stale clicks without reaching native handlers.
            s.request()
        })?,
    }
    Ok(ApplyOutcome::Rebuild)
}

pub(super) fn discard() {
    WINDOW.with_borrow_mut(|s| {
        if let Some(window) = s {
            window.canvas.discard();
        }
    });
}
pub(super) fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let Some(mut window) = WINDOW.take() else { return Ok(()) };
    let root = window.root;
    let current = || valid() && live(m, idler) == Ok(Some(root));
    let step = (|| -> Result<bool> {
        if !current() || !window.context.same_context(&lease.root()) || (window.shown && m.u8(root.addr() + GuiWindow::OPEN)? == 0) {
            return Ok(false);
        }
        window.request()?;
        if let Some(data) = published(root, lease) {
            if data.design != window.design {
                return Ok(false);
            }
            window.project(IdlerId::from_addr(idler), &WidgetPass::new(m, &current), lease, data)?;
        } else if !DEMAND.awaiting_publication(&root, lease) {
            return Ok(false);
        }
        Ok(current())
    })();
    if !valid() || lease.is_revoked() {
        window.canvas.discard();
        WINDOW.set(Some(window));
        return Ok(());
    }

    if matches!(step, Ok(true)) {
        WINDOW.set(Some(window));
    } else {
        window.retire(m, idler)?;
    }
    step.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::{gui::window_gui, GuiEditor},
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn the_designer_demand_replaces_the_old_port_and_ignores_releases_for_an_older_draft() {
        extern "C" fn hide(gui: usize) {
            unsafe { *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 0 };
        }
        let _guard = panels::test_publication_lock();
        register_checked(&crate::testing::declared());
        let bus = panels::panel_bus();
        let actor = Tag(0x0100_0001_0041_5246);
        let context = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(actor)).unwrap().root();
        let image = Image::new();
        let m = image.memory();
        let root = Object::new(0x200).points_to(GuiWindow::GUI, Object::new(0xa0).u64(window_gui::HIDE, hide as *const () as u64));
        let idler = Object::new(OWNER + 8).points_to(OWNER, Object::new(ROOT + 8).u64(ROOT, root.at() as u64));
        let host = HostWindowId::from_addr(root.at());
        let first = ProvinceId::new(1).unwrap();
        let second = ProvinceId::new(2).unwrap();
        assert!(construction::map_tool(Query::Flagship));
        assert_eq!(construction::query(Tab::Navy as u32, Some(Query::Flagship)), Some(Query::Flagship));
        assert_eq!(construction::tab(Query::Design(FlagshipDesign::new(first))), None);
        open(m, idler.at(), context, first).unwrap();
        open(m, idler.at(), context, second).unwrap();
        assert_eq!(bus.metrics().tracked_demands, 1);
        let design = FlagshipDesign::new(second);
        root.set(GuiWindow::OPEN, &[1]);
        WINDOW.with_borrow_mut(|window| {
            let s = window.as_mut().unwrap();
            assert_eq!(s.design, design);
            assert!(s.generate_name);
            s.shown = true;
            s.generate_name = false;
        });
        let change = |old, edit| apply_edit(m, idler.at(), host, old, edit).unwrap();
        assert_eq!(change(FlagshipDesign::new(first), Edit::Cancel), ApplyOutcome::Handled);
        assert_eq!(change(design, Edit::Hull(4)), ApplyOutcome::Rebuild);
        assert_eq!(change(design, Edit::Toggle(5)), ApplyOutcome::Handled);
        let light = FlagshipDesign { hull: 4, ..design };
        assert_eq!(change(light, Edit::Toggle(5)), ApplyOutcome::Rebuild);
        let mut chosen = light;
        chosen.toggle(5);
        WINDOW.with_borrow(|window| {
            let s = window.as_ref().unwrap();
            assert_eq!(s.design, chosen);
            assert!(!s.generate_name);
        });
        assert_eq!(change(chosen, Edit::Name), ApplyOutcome::Rebuild);
        assert_eq!(change(chosen, Edit::Build), ApplyOutcome::Handled);
        assert_eq!(change(chosen, Edit::Cancel), ApplyOutcome::Rebuild);
        assert_eq!(bus.metrics().tracked_demands, 0);
        assert_eq!(m.u8(root.at() + GuiWindow::OPEN), Ok(0));
        reset();
    }

    #[test]
    fn build_reads_the_current_editor_bytes_and_checks_the_window_again() {
        extern "C" fn find(root: usize, key: *const std::ffi::c_char) -> usize {
            if unsafe { CStr::from_ptr(key) } == c"flagship_name" {
                root + 0x200
            } else {
                0
            }
        }
        extern "C" fn read(editor: usize) -> usize {
            editor + GuiEditor::TEXT
        }
        let _guard = panels::test_publication_lock();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        let text = 0x200 + GuiEditBox::EDITOR + GuiEditor::TEXT;
        let root = Object::new(0x600)
            .points_to(0, Object::new(0xc0).u64(GuiWindow::FIND_EDIT_BOX, find as *const () as u64))
            .u64(0x200, m.at(classes::EDIT_BOX) as u64)
            .points_to(0x200 + GuiEditBox::EDITOR, Object::new(0xa0).u64(ledger::EDIT_TEXT, read as *const () as u64))
            .string(text, "Rose");
        let w = WidgetPass::new(m, &|| true);
        assert_eq!(edited_name(&w, root.at()).unwrap().as_bytes(), b"Rose");
        root.set(text, b"\xe9cho");
        assert_eq!(edited_name(&w, root.at()).unwrap().as_bytes(), b"\xe9cho");
        assert!(edited_name(&WidgetPass::new(m, &|| false), root.at()).is_err());
    }
}
