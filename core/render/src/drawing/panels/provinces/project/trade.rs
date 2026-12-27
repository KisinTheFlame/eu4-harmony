//! The trade controller owns picker mode. Both the normal and company
//! windows project the same publication and resolve links by node identity.
use super::*;
use crate::drawing::actions;
use eu4_harmony_core_base::{called_by_game, log_once};
use eu4_harmony_core_native::objects::{GuiButton, GuiSignal};
use eu4_harmony_core_world::domain::Tip;
use panels::widgets::IconClicks;

pub(in crate::drawing::panels::provinces) const PICKING_MERCHANT: usize = 0x489;
static SHIELDS: IconClicks = IconClicks::new(clicked);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x13d0893, "41 80 be 89 04 00 00 00", "Trade node merchant picker is open").uses(&[PICKING_MERCHANT]),
        Point::keep(0x13d83d7, "4c 8b 81 18 02 00 00", "Trade power shield country").uses(&[GuiButton::SET_COUNTRY]),
        Point::keep(0x13d83f2, "4c 8b 81 b0 01 00 00", "Trade power shield index").uses(&[GuiElement::INDEX]),
        Point::keep(0x13d846c, "ff 90 70 01 00 00", "Trade power shield right click").uses(&[GuiButton::SET_RIGHT_CLICK]),
        Point::keep(0x13d83ff, "48 8d 9e c8 00 00 00", "Trade power shield signal").uses(&[GuiButton::SIGNAL]),
        Point::keep(0x13d8432, "ff 50 08", "Trade power shield subscription").uses(&[GuiSignal::SUBSCRIBE]),
        Point::method(classes::ICON, GuiButton::SET_COUNTRY, 0x10b58b0, "Set the trade shield country on an icon"),
        Point::method(classes::ICON, GuiElement::INDEX, 0xfaab90, "Set the trade shield index on an icon"),
        Point::method(classes::ICON, GuiButton::SET_RIGHT_CLICK, 0x1593860, "Allow diplomacy on a trade shield icon"),
        Point::keep(0x163cf83, "48 ff a0 c0 02 00 00", "Showing an overlapping box also positions its rows").uses(&[overlapping::FORMAT]),
        Point::keep(0x13d570c, "ff 90 88 00 00 00", "Show incoming links").uses(&[GuiElement::SHOW]),
    ]
}

fn modifier_box(w: &WidgetPass, owner: usize, at: usize, populate: impl FnOnce() -> Result<()>) -> Result<()> {
    if at == 0 {
        return Ok(());
    }
    // The mission choices also use envoy_list outside picker mode.
    // Testing that list's visibility would suppress modifiers permanently.
    if w.m.u8(owner + PICKING_MERCHANT)? != 0 {
        return w.visible(at, false);
    }
    populate()?;
    w.visible(at, true)
}

#[called_by_game]
extern "system" fn clicked(_: usize, sender: usize) {
    if !panels::on_gui_thread() || controllers::bypass() {
        return;
    }
    let id = DisplayedObjectId::from_addr(sender);
    let Some(binding) = actions::published(id) else { return };
    let action = actions::Action::from(binding);
    let live = HOSTS.with_borrow(|hosts| {
        hosts.get(&View::Trade).is_some_and(|host| {
            host.live.root == action.host()
                && matches!(host.bindings.intent(id), Some(Intent::Local(Local::Diplomacy(_))))
                && panels::ordered_root().is_some_and(|r| r.same_context(&host.context))
        })
    });
    if live && action.is_local_gui() {
        let stamp = panels::world_executor().capture_press(action.lifetime());
        if let Err(error) = action.apply(&hooked_memory(), panels::gui_idler_addr(), stamp) {
            log_once!("drawing: trade node shield click failed: {error}");
        }
    }
}

impl Pass<'_> {
    pub(super) fn trade_shield(&mut self, row: usize, name: &CStr, tag: panels::Tag, tip: &Tip) -> Result<()> {
        // Vanilla uses iconType. A layout may supply a shield button instead.
        if let Some(button) = self.w.button(row, name)? {
            self.diplomatic_shield(row, name, tag)?;
            self.tips.tip(button.0, tip);
        } else if let Some(icon) = self.w.icon(row, name)? {
            if self.w.m.ptr(icon.0)? != self.w.m.at(classes::ICON) {
                return Ok(());
            }
            let shown = tag.valid() && self.w.icon_shield(self.idler, icon, tag)?;
            self.w.detach_diplomacy(self.idler, icon.0)?;
            let active = shown && tag.normal();
            self.w.set(icon.0, GuiButton::SET_LEFT_CLICK, &[icon.0, usize::from(active)])?;
            self.right_diplomacy(icon.0, tag, active)?;
            if !shown {
                self.w.visible(icon.0, false)?;
            } else {
                self.tips.tip(icon.0, tip);
                if active {
                    SHIELDS.subscribe(self.w, icon)?;
                    self.wanted.insert(DisplayedObjectId::from_addr(icon.0), Intent::Local(Local::Diplomacy(tag)));
                }
            }
        }
        Ok(())
    }

    fn node_links(&mut self, root: usize, host: &mut Host, name: &CStr, links: &[eu4_harmony_core_world::domain::provinces::IncomingNode]) -> Result<()> {
        let templates = vec![b"TradeNodeLink".as_slice(); links.len()];
        for (row, link) in self.overlap(host, root, name, &templates)?.into_iter().zip(links) {
            self.label(row, c"NextNodeButton_label", link.name.as_bytes())?;
            if let Some(button) = self.w.button(row, c"NextNodeButton")? {
                self.w.enabled(button, link.location.is_some())?;
                let intent = match link.location {
                    Some(location) => Intent::Local(Local::TradeNode { id: link.node, center: Some(location) }),
                    None => Intent::Disabled,
                };
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), intent);
                self.tips.tip(button.0, &link.tip);
            }
            if let Some(label) = self.w.label(row, c"NextNodeButton_label")? {
                self.tips.tip(label.0, &link.tip);
            }
        }
        let box_at = self.w.overlapping_box(root, name)?;
        if box_at != 0 {
            self.w.visible(box_at, true)?;
        }
        Ok(())
    }

    pub(super) fn trade_details(&mut self, root: usize, host: &mut Host) -> Result<()> {
        self.node_links(root, host, c"incoming_nodes_listbox", &self.page.trade_details.incoming)?;
        self.node_links(root, host, c"outgoing_nodes_listbox", &self.page.trade_details.outgoing)?;
        let picking = self.w.m.u8(host.live.owner + PICKING_MERCHANT)? != 0;
        if let Some(label) = self.w.label(root, c"our_from_this")? {
            if picking {
                self.w.visible(label.0, false)?;
            } else {
                self.w.visible(label.0, true)?;
                if self.page.trade_income_raw != host.trade_income_cache {
                    host.trade_income_cache = self.page.trade_income_raw;
                    if self.w.m.ptr(label.0)? == self.w.m.at(classes::TEXT_BOX) {
                        self.w.text(label, value(self.page, Income))?;
                    }
                }
                if self.page.explanations.iter().any(|(f, _)| *f == Income) {
                    self.button_tip(label.0, Income);
                }
            }
        }
        if let Some(label) = self.w.label(root, c"send_merchant_label")? {
            self.w.visible(label.0, true)?;
            let status = if picking { &self.page.trade_details.picking_label } else { &self.page.trade_details.merchant_status };
            if self.w.m.ptr(label.0)? == self.w.m.at(classes::TEXT_BOX) {
                self.w.text(label, status.as_bytes())?;
            }
        }
        if let Some(cancel) = self.w.button(root, c"cancel")? {
            let show_cancel = !picking && self.page.trade_details.show_cancel_button;
            self.w.visible(cancel.0, show_cancel)?;
            if show_cancel {
                self.bind_choice(cancel, Action::Recall, false)?;
            }
            self.wanted.entry(DisplayedObjectId::from_addr(cancel.0)).or_insert(Intent::Disabled);
        }
        if let Some(button) = self.w.button(root, c"piracy_shield")? {
            let tag = self.page.trade_details.pirates.unwrap_or(panels::Tag::NONE);
            self.project_shield(root, c"piracy_shield", tag, ShieldAction::Inactive)?;
            self.w.enabled(button, true)?;
            self.w.set(button.0, GuiButton::SET_LEFT_CLICK, &[button.0, 0])?;
            self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Disabled);
            self.button_tip(button.0, Privateering);
        }
        if let Some(button) = self.w.button(root, c"light_ships_in_node")? {
            self.w.set(button.0, GuiButton::SET_LEFT_CLICK, &[button.0, 0])?;
            self.wanted.entry(DisplayedObjectId::from_addr(button.0)).or_insert(Intent::Disabled);
            self.button_tip(button.0, Ships);
        }
        let name = c"power_modifier_box";
        let at = self.w.overlapping_box(root, name)?;
        modifier_box(self.w, host.live.owner, at, || {
            let modifiers = &self.page.trade_details.modifiers;
            let templates = vec![b"trade_node_modifer".as_slice(); modifiers.len()];
            for (row, item) in self.overlap(host, root, name, &templates)?.into_iter().zip(modifiers) {
                self.trade_shield(row, c"trade_node_trader_shield", item.country, &item.tip)?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    #[test]
    fn merchant_picker_hides_the_modifier_box_and_closing_it_repopulates_the_rows() {
        extern "C" fn hide(at: &mut [usize; 2]) {
            at[1] = 0;
        }
        extern "C" fn show(at: &mut [usize; 2]) {
            at[1] = 1;
        }
        let methods = Object::new(GuiElement::HIDE + 8).u64(GuiElement::SHOW, show as *const () as u64).u64(GuiElement::HIDE, hide as *const () as u64);
        let object = Object::new(16).points_to(0, methods);
        let owner = Object::new(PICKING_MERCHANT + 1);
        let m = Memory { base: 0 };
        let w = WidgetPass::new(&m, &|| true);
        let mut populated = 0;
        for picking in [false, true, false] {
            owner.set(PICKING_MERCHANT, &[picking.into()]);
            modifier_box(&w, owner.at(), object.at(), || {
                populated += 1;
                Ok(())
            })
            .unwrap();
            assert_eq!(m.ptr(object.at() + 8).unwrap(), usize::from(!picking));
        }
        assert_eq!(populated, 2);
    }
}
