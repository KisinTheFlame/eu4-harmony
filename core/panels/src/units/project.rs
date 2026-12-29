use super::*;
mod regions;

mod cards;
mod combat;
mod leaders;
mod missions;
mod transfer;
use eu4_harmony_core_domain::{
    units::{BattleView, MissionNode, ShipDeployment, Side},
    Tip,
};
use eu4_harmony_core_native::points::CheckedCall;
use eu4_harmony_core_native::{
    game_string,
    objects::{
        gui::{classes, functions, window_gui},
        GuiButton, GuiEditBox, GuiListBox, GuiManager,
    },
};
use missions::{menu_key, open_picker};
pub(super) use missions::{picker, NodeColumn};
use panels::dialogs::rename::Target;
use panels::widgets::{FrameTarget, Icon};
use std::ffi::CStr;
use Visibility::{Element, RowScripted, Scripted};

static POSITION_COUNTER: CheckedCall<2> = CheckedCall::direct(0x1051076, "e8 95 4c 53 00", "Position the combat counter");
pub(super) fn points() -> Vec<Point> {
    vec![
        POSITION_COUNTER.point(),
        Point::keep(0x14590c2, "4c 8b 81 a8 00 00 00 ba 03 00 00 00", "Reorganization category icon frame")
            .uses(&[eu4_harmony_core_native::objects::GuiElement::FRAME]),
        Point::keep(0x145938d, "4c 8b 81 70 01 00 00 b2 01", "Right-click a category to transfer half").uses(&[GuiButton::SET_RIGHT_CLICK]),
        Point::keep(0x141a265, "ff 90 70 01 00 00", "Enable right clicks on naval mission shields").uses(&[GuiButton::SET_RIGHT_CLICK]),
        Point::keep(0x141a3fd, "4c 8b 81 68 01 00 00", "Let clicks through merchant indicators").uses(&[GuiButton::SET_LEFT_CLICK]),
        Point::keep(0x1418685, "49 8d 4e 08", "Naval mission list element").uses(&[GuiListBox::ELEMENT]),
        Point::keep(0x146983b, "ff 90 b8 02 00 00", "Read the current unit sprite").uses(&[0x2b8]),
        Point::keep(0x14663a2, "48 8b 98 90 02 00 00", "Set the unit selection caption").uses(&[0x290]),
        Point::keep(0x1050c89, "48 81 c1 c8 00 00 00 48 8b 01 48 8d 54 24 20 ff 50 08", "Combat layout anchors").uses(&[0xc8, 8]),
        Point::keep(0x1050f8f, "48 8b 9f e0 00 00 00", "Combat anchor position").uses(&[0xe0]),
        Point::keep(0x1050fc5, "4c 8b 80 88 00 00 00", "Create combat icon").uses(&[0x88]),
        Point::keep(0x105107f, "48 8b b0 48 01 00 00", "Register combat counter").uses(&[0x148]),
        Point::keep(0x146543f, "48 8b 88 c8 00 00 00 48 8b 99 80 00 00 00", "Unit name editor and text setter").uses(&[GuiEditBox::EDITOR, 0x80]),
        Point::keep(0x1052a99, "48 8b 98 e8 01 00 00", "Battle counter lookup").uses(&[window_gui::FIND_ELEMENT]),
        Point::keep(0x1052b86, "49 8d 4c 24 30 ff d3", "Battle side GUI").uses(&[GuiWindow::GUI]),
        Point::keep(0x104761b, "49 8b 06 4c 8b 40 30", "Place naval attacker subwindow").uses(&[0x30]),
        Point::keep(0x1051970, "49 8b 7d 58 48 8b 07 48 8b 58 48", "Create combat modifier child window").uses(&[0x58, 0x48]),
        Point::keep(0x10519a6, "49 8b 0c 24 4c 8b 89 48 01 00 00 4c 8d 43 30", "Register combat modifier child window").uses(&[0x148, GuiWindow::GUI]),
        Point::keep(0x1053a4a, "49 8b 06 48 8b d7 49 8b ce ff 90 60 02 00 00", "Position combat modifier child window").uses(&[0x260]),
    ]
    .into_iter()
    .chain(regions::points())
    .collect()
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Totals {
    counts: [usize; 7],
    strength: [i64; 7],
    morale: i64,
}
impl Totals {
    fn of(rows: &[Subunit]) -> Self {
        let mut result = Self::default();
        for r in rows {
            result.counts[r.kind] += 1;
            result.strength[r.kind] += i64::from(r.strength);
            result.morale += i64::from(r.morale);
        }
        if !rows.is_empty() {
            result.morale /= rows.len() as i64;
        }
        result
    }
}

type View<'a, 'm> = Scope<'a, 'm, Intent>;
impl From<Local> for Intent {
    fn from(action: Local) -> Self {
        Self::Local(action)
    }
}

fn click(enabled: bool, intent: Option<Intent>) -> Click<Intent> {
    match intent {
        Some(intent) => Click::Action { enabled, intent },
        None => Click::Decorative { enabled },
    }
}
fn help(c: &Choice) -> (&GameText, &GameText) {
    (&c.help, &c.delayed)
}
fn order<'a>(actor: Tag, name: &'a CStr, choice: Option<&'a Choice>, local: Option<Local>) -> ButtonNode<'a, Intent> {
    let enabled = choice.is_some_and(|c| c.enabled);
    let intent = local.filter(|_| enabled).map(Intent::Local).or_else(|| {
        let c = choice?;
        let cmd = c.command.clone()?;
        Some(match &c.confirm {
            Some(prompt) => Intent::Prompt(actor, cmd, prompt.clone()),
            None => Intent::Order(actor, cmd),
        })
    });
    ButtonNode::new(name, click(enabled, intent), choice.map(help))
}

fn sprite(w: &WidgetPass, object: usize, key: &[u8]) -> Result<()> {
    let current = w.call(object, 0x2b8, &[object])?;
    if current == 0 || game_string::read(w.m, current)? != key {
        panels::development::icons::sprite(w, object, key)?;
    }
    Ok(())
}

impl View<'_, '_> {
    fn sprite_icon(&mut self, key: &CStr, value: &GameText) -> Result<()> {
        self.paint(IconNode::new(key, TipSpec::Empty), |w, icon| sprite(w, icon.0, value.as_bytes())).map(drop)
    }
    fn text(&mut self, name: &CStr, value: impl AsRef<[u8]>) -> Result<()> {
        self.field(LabelNode::new(name, Some(value.as_ref()), TipSpec::Empty).row()).map(drop)
    }
    fn name(&mut self, key: &CStr, target: Target, value: &GameText) -> Result<()> {
        let root = self.window().addr();
        let w = self.widgets();
        let m = w.m;
        w.check()?;
        let edit = functions::FIND_EDIT_BOX.call(m, [root, key.as_ptr() as usize])?;
        let Some(box_view) = GuiEditBox::from_addr(edit) else {
            return self.text(key, value.as_bytes());
        };
        if m.ptr(edit)? == m.at(classes::EDIT_BOX) {
            self.rename_at(box_view, target, value)?;
        }
        w.check()
    }

    fn marker<'t>(&mut self, name: &CStr, show: bool, tip: impl Into<TipSpec<'t>>) -> Result<()> {
        self.image(IconNode::new(name, show.then_some(tip.into())).show(Element(show))).map(drop)
    }
    fn diplomatic_shield(&mut self, name: &CStr, tag: Option<Tag>, row: bool, tip: Option<&GameText>) -> Result<()> {
        let tag = tag.filter(|t| t.valid());
        let target = tag.filter(|t| t.normal());
        let click = target.map_or(Click::Inactive, |tag| Click::Bound(Intent::Local(Local::Diplomacy(tag))));
        let mut node = ButtonNode::new(name, click, tip.filter(|_| tag.is_some())).show(if row { RowScripted(tag.is_some()) } else { Scripted(tag.is_some()) });
        node.keep_receiver = tag.is_some();
        node.shield = tag.map(|tag| (tag, true));
        self.paint_button(node, |w, b| {
            for slot in [GuiButton::SET_LEFT_CLICK, GuiButton::SET_RIGHT_CLICK] {
                w.set(b.0, slot, &[b.0, usize::from(target.is_some())])?;
            }
            Ok(())
        })
        .map(drop)
    }
    fn local_tip(&mut self, name: &CStr, action: Option<Local>, tip: &Tip) -> Result<()> {
        self.button(ButtonNode::new(name, click(action.is_some(), action.map(Intent::Local)), tip)).map(drop)
    }
    fn value(&mut self, name: &CStr, show: bool, value: &GameText, tip: &Tip) -> Result<()> {
        self.optional_label(name, show.then_some(value), tip).map(drop)
    }

    pub(super) fn draw(&mut self, windows: Windows, selection: &Selection, drag: &mut Option<DisplayedObjectId>, page: &Snapshot) -> Result<()> {
        let root = self.window().addr();
        if root == windows.bar {
            self.local_tip(c"deselect_all", Some(Local::Clear), &page.deselect_all)?;

            self.button(order(self.actor(), c"mergebutton", page.actions.iter().find(|a| a.action == Action::Merge), None))?;
            let can_reorganize = page.actions.iter().any(|a| matches!(a.action, Action::TransferKind { .. }));
            self.local_tip(c"reorganizebutton", can_reorganize.then_some(Local::Reorganize), &page.reorganize)?;
            self.text(c"desc", page.desc.as_bytes())?;
            if let Some(c) = page.cards.last() {
                self.sprite_icon(c"multiselect_bg", &c.display.multi_bg)?;
            }

            self.list(b"unitlist", b"unitpanel", page.cards.iter().map(|c| c.id.id as usize), |row, i| {
                if let Some(mut actual) = row.subwindow(b"actual", None)? {
                    actual.card(&page.cards[i], page, selection)?;
                }
                Ok(())
            })?;
        } else if root == windows.single {
            if let [card] = &*page.cards {
                self.single(card, selection)?;
                let busy = native::recruiting(self.memory(), self.idler().addr())?;
                let naval = card.id.kind == MapUnitKind::Navy;
                for (i, keys) in [
                    [c"lu_build_unit_1_button", c"add_infantry"],
                    [c"lu_build_unit_2_button", c"add_cavalry"],
                    [c"lu_build_unit_3_button", c"add_artillery"],
                    [c"nu_build_unit_1_button", c"add_heavy_ship"],
                    [c"nu_build_unit_2_button", c"add_light_ship"],
                    [c"nu_build_unit_3_button", c"add_galley"],
                    [c"nu_build_unit_4_button", c"add_transport"],
                ]
                .into_iter()
                .enumerate()
                {
                    for key in keys {
                        let show = naval == (i >= 3) && page.actions.iter().any(|v| v.action == Action::Reinforce(i));
                        let action = if busy { Action::RecruitmentBusy } else { Action::Reinforce(i) };
                        self.button(order(self.actor(), key, page.actions.iter().find(|v| v.action == action), None).show(Element(show)))?;
                    }
                }
                self.attachments(card, &page.actions, selection)?;
            }
        } else if root == windows.leaders {
            self.leaders(page, selection)?;
        } else if root == windows.reorg {
            // The background stays on the native drag path.
            *drag = eu4_harmony_core_native::objects::gui::drag::window_receiver(self.memory(), self.window())?.map(|b| DisplayedObjectId::from_addr(b.addr()));
            self.reorganize(page, selection)?;
        } else if let Some(b) = &page.battle {
            self.combat(b)?;
        }
        Ok(())
    }
}
