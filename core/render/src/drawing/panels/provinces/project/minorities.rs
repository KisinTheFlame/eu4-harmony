//! The panel owns both picker windows. The province list is a child of
//! the group window, which stays open when the player chooses a group.
use super::*;
use crate::drawing::publication::OrderedCommand;
use eu4_harmony_core_world::domain::provinces::{Choice, Minority};

const GROUPS: &[u8] = b"select_minority_culture_window";
const HOMES: &[u8] = b"select_minority_province_window";

fn row_key(group: Minority) -> u64 {
    match group {
        Minority::Culture(token) => u64::from(token),
        Minority::Religion(token) => (1 << 32) | u64::from(token),
    }
}

pub(in crate::drawing::panels::provinces) fn hide_minorities(m: &Memory, idler: usize, live: Live) -> Result<()> {
    let current = || !controllers::bypass() && controllers::live(m, idler, View::Colony) == Ok(Some(live));
    let w = WidgetPass::new(m, &current);
    let parent = w.child_window(live.root.addr(), GROUPS)?;
    if parent != 0 && m.ptr(parent)? == m.at(classes::WINDOW) {
        let child = w.child_window(parent, HOMES)?;
        if child != 0 && m.ptr(child)? == m.at(classes::WINDOW) {
            w.window(child, false)?;
        }
        w.window(parent, false)?;
    }
    Ok(())
}

pub(in crate::drawing::panels::provinces) fn submit_colonist(
    m: &Memory,
    idler: usize,
    live: Live,
    context: PublicationRoot,
    actor: panels::Tag,
    picker: MinorityPicker,
    command: &Command,
) -> Result<ApplyOutcome> {
    if controllers::bypass() || controllers::live(m, idler, View::Colony)? != Some(live) {
        return Ok(ApplyOutcome::Handled);
    }
    let Some(root) = panels::ordered_root().filter(|r| r.same_context(&context)) else { return Ok(ApplyOutcome::Handled) };
    let active = HOSTS.with_borrow(|hosts| hosts.get(&View::Colony).is_some_and(|h| h.live == live && h.local.minorities == picker));
    if !active {
        return Ok(ApplyOutcome::Handled);
    }
    let order = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Provinces(command.clone()) };
    panels::map_prompts::submit(root, [order]).map_err(|e| format!("colonist command refused {e:?}"))?;
    HOSTS.with_borrow_mut(|hosts| {
        if let Some(host) = hosts.get_mut(&View::Colony).filter(|h| h.live == live) {
            host.local.minorities = MinorityPicker::Closed;
        }
    });
    hide_minorities(m, idler, live)?;
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
    Ok(ApplyOutcome::Rebuild)
}

impl Pass<'_> {
    pub(super) fn minorities(&mut self, root: usize, send: usize, host: &mut Host) -> Result<()> {
        let picker = self.page.query.minorities;
        let groups = self.child(root, GROUPS)?;
        let homes = self.child(groups, HOMES)?;
        let options = self.page.expulsions.as_deref();
        let open = options.is_some() && picker != MinorityPicker::Closed;
        let show_homes = options.is_some_and(|data| !data.homes.is_empty());
        self.w.window(groups, open)?;
        self.w.window(homes, show_homes)?;
        if !show_homes {
            self.retire_minorities(host, homes)?;
        }
        if !open {
            self.retire_minorities(host, groups)?;
        }
        let plain = self.page.choices.iter().find(|c| c.action == Action::Colonist);
        let Some(options) = options else {
            host.local.minorities = MinorityPicker::Closed;
            if send != 0 {
                self.colonist_order(send, c"send_colonist", plain)?;
            }
            return Ok(());
        };
        // The outer send button never posts while the destination offers
        // expulsion, even if the country has no listed minorities.
        if send != 0 {
            if let Some(button) = self.w.button(send, c"send_colonist")? {
                self.w.button_frame(button, 1)?;
                self.w.enabled(button, true)?;
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Minorities(MinorityPicker::Groups)));
                if let Some(c) = plain {
                    self.tips.pair(button.0, &c.tip, &c.delayed);
                }
            }
        }
        if !open || groups == 0 {
            return Ok(());
        }
        self.windows.push(HostWindowId::from_addr(groups));
        self.local(groups, c"cancel_button", Local::Minorities(MinorityPicker::Closed))?;
        self.colonist_order(groups, c"send_colonist_button", plain)?;
        if let Some(label) = self.w.label(groups, c"send_colonist_label")? {
            self.tips.tip(label.0, &options.colonize_label);
        }
        if let Some(label) = self.w.label(groups, c"expel_minority_label")? {
            self.tips.tip(label.0, &options.expel_label);
        }
        let keys = options.groups.iter().map(|g| row_key(g.minority)).collect::<Vec<_>>();
        for (at, group) in self.list(host, groups, b"listbox", b"send_colonist_button", &keys)?.into_iter().zip(&options.groups) {
            self.label(at, c"list_item_label", group.label.as_bytes())?;
            if let Some(button) = self.w.button(at, c"list_button")? {
                self.w.enabled(button, group.enabled)?;
                self.tips.tip(button.0, &group.tip);
                let intent = if group.enabled { Intent::Local(Local::Minorities(MinorityPicker::Provinces(group.minority))) } else { Intent::Disabled };
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), intent);
            }
        }
        if !show_homes || homes == 0 {
            return Ok(());
        }
        self.windows.push(HostWindowId::from_addr(homes));
        self.local(homes, c"cancel_button", Local::Minorities(MinorityPicker::Closed))?;
        let orders = self
            .page
            .choices
            .iter()
            .filter_map(|c| match c.action {
                Action::Expel(province) => Some((province, c)),
                _ => None,
            })
            .collect::<BTreeMap<_, _>>();
        let keys = options.homes.iter().map(|h| u64::from(h.province.get())).collect::<Vec<_>>();
        for (at, home) in self.list(host, homes, b"listbox", b"expel_colonist_entry", &keys)?.into_iter().zip(&options.homes) {
            self.label(at, c"list_item_label", home.label.as_bytes())?;
            self.label(at, c"dev_bonus", home.bonus.as_bytes())?;
            self.label(at, c"settler_chance", home.chance.as_bytes())?;
            if let Some(icon) = self.w.icon(at, c"cross_icon")? {
                self.w.frame(panels::widgets::FrameTarget::Icon(icon), home.faith)?;
            }
            self.colonist_order(at, c"list_button", orders.get(&home.province).copied())?;
        }
        Ok(())
    }

    fn colonist_order(&mut self, at: usize, name: &CStr, choice: Option<&Choice>) -> Result<()> {
        let Some(button) = self.w.button(at, name)? else { return Ok(()) };
        let command = choice.and_then(|c| c.command.as_ref());
        if name == c"send_colonist" && command.is_none() && self.page.owner == self.page.actor {
            self.w.button_frame(button, 2)?;
            self.w.enabled(button, true)?;
        } else {
            if name == c"send_colonist" {
                self.w.button_frame(button, 1)?;
            }
            self.w.enabled(button, command.is_some())?;
        }
        if let Some(options) = self.page.expulsions.as_deref().filter(|_| choice.is_some_and(|c| c.action == Action::Colonist)) {
            self.tips.tip(button.0, &options.send_tip);
        } else if let Some(c) = choice {
            self.tips.pair(button.0, &c.tip, &c.delayed);
        }
        let intent = match (command, self.page.query.minorities) {
            (None, _) => Intent::Disabled,
            (Some(c), MinorityPicker::Closed) => Intent::Order(c.clone(), None),
            (Some(c), picker) => Intent::SendColonist(picker, c.clone()),
        };
        self.wanted.insert(DisplayedObjectId::from_addr(button.0), intent);
        Ok(())
    }

    fn retire_minorities(&self, host: &mut Host, window: usize) -> Result<()> {
        if window != 0 {
            let at = self.w.listbox(window, b"listbox")?;
            if let Some(mut list) = host.lists.remove(&at) {
                list.retire(self.w.m)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_and_cancel_clear_the_nested_picker() {
        let mut ui = Settings::default();
        ui.apply(Local::Minorities(MinorityPicker::Groups));
        let faith = Minority::Religion(52);
        assert_ne!(row_key(faith), row_key(Minority::Culture(52)));
        ui.apply(Local::Minorities(MinorityPicker::Provinces(faith)));
        assert_eq!(ui.minorities, MinorityPicker::Provinces(faith));
        assert_eq!(ui.preserved_across_selection().minorities, MinorityPicker::Closed);
        ui.apply(Local::Minorities(MinorityPicker::Closed));
        assert_eq!(ui.minorities, MinorityPicker::Closed);
    }
}
