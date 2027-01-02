//! The panel owns both picker windows. The province list is a child of
//! the group window, which stays open when the player chooses a group.
use super::*;
use crate::publication::OrderedCommand;
use eu4_harmony_core_domain::provinces::{Choice, Minority};

const GROUPS: &[u8] = b"select_minority_culture_window";
const HOMES: &[u8] = b"select_minority_province_window";

fn row_key(group: Minority) -> u64 {
    match group {
        Minority::Culture(token) => u64::from(token),
        Minority::Religion(token) => (1 << 32) | u64::from(token),
    }
}

pub(in crate::provinces) fn hide_minorities(m: &Memory, idler: usize, live: Live) -> Result<()> {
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

pub(in crate::provinces) fn submit_colonist(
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
    let active = HOSTS.with_borrow(|hosts| hosts.get(&View::Colony).is_some_and(|h| h.live == live && h.display.local.minorities == picker));
    if !active {
        return Ok(ApplyOutcome::Handled);
    }
    let order = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Provinces(command.clone()) };
    panels::map_prompts::submit(root, [order]).map_err(|e| format!("colonist command refused {e:?}"))?;
    HOSTS.with_borrow_mut(|hosts| {
        if let Some(host) = hosts.get_mut(&View::Colony).filter(|h| h.live == live) {
            host.display.local.minorities = MinorityPicker::Closed;
        }
    });
    hide_minorities(m, idler, live)?;
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(ApplyOutcome::Rebuild)
}

impl Pass<'_, '_> {
    pub(super) fn minorities(&mut self, root: usize, send: usize, host: &mut Display) -> Result<()> {
        let picker = self.page.query.minorities;
        let groups = self.child(root, GROUPS)?;
        let homes = self.child(groups, HOMES)?;
        let options = self.page.expulsions.as_deref();
        let open = options.is_some() && picker != MinorityPicker::Closed;
        let show_homes = options.is_some_and(|data| !data.homes.is_empty());
        self.w.window(groups, open)?;
        self.w.window(homes, show_homes)?;
        if !show_homes {
            self.retire_minorities(homes)?;
        }
        if !open {
            self.retire_minorities(groups)?;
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
            self.at(send).button(
                ButtonNode::local(c"send_colonist", Intent::Local(Local::Minorities(MinorityPicker::Groups)), plain.map(|c| (&c.tip, &c.delayed))).frame(1),
            )?;
        }
        if !open || groups == 0 {
            return Ok(());
        }
        self.outputs.windows.push(HostWindowId::from_addr(groups));
        self.local(groups, c"cancel_button", Local::Minorities(MinorityPicker::Closed))?;
        self.colonist_order(groups, c"send_colonist_button", plain)?;
        self.at(groups).field(LabelNode::new(c"send_colonist_label", None, &options.colonize_label))?;
        self.at(groups).field(LabelNode::new(c"expel_minority_label", None, &options.expel_label))?;
        self.rows(
            groups,
            ListSpec::list(b"listbox"),
            options.groups.iter().map(|g| RowSpec::new(row_key(g.minority) as usize, b"send_colonist_button")),
            |pass, _, i| {
                let group = &options.groups[i];
                pass.scope.label(c"list_item_label", &group.label)?;
                let intent = if group.enabled { Intent::Local(Local::Minorities(MinorityPicker::Provinces(group.minority))) } else { Intent::Disabled };
                pass.scope.button(ButtonNode::new(c"list_button", Click::Action { enabled: group.enabled, intent }, &group.tip))?;
                Ok(())
            },
        )?;
        if !show_homes || homes == 0 {
            return Ok(());
        }
        self.outputs.windows.push(HostWindowId::from_addr(homes));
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
        self.list(homes, b"listbox", b"expel_colonist_entry", &keys, |pass, at, i| {
            let home = &options.homes[i];
            pass.label(at, c"list_item_label", home.label.as_bytes())?;
            pass.label(at, c"dev_bonus", home.bonus.as_bytes())?;
            pass.label(at, c"settler_chance", home.chance.as_bytes())?;
            pass.scope.image(IconNode::new(c"cross_icon", TipSpec::Empty).frame(Some(home.faith)))?;
            pass.colonist_order(at, c"list_button", orders.get(&home.province).copied())?;

            Ok(())
        })?;
        Ok(())
    }

    fn colonist_order(&mut self, at: usize, name: &CStr, choice: Option<&Choice>) -> Result<()> {
        let command = choice.and_then(|c| c.command.as_ref());
        let own = name == c"send_colonist" && command.is_none() && self.page.owner == self.page.actor;
        let tip = if let Some(options) = self.page.expulsions.as_deref().filter(|_| choice.is_some_and(|c| c.action == Action::Colonist)) {
            TipSpec::from(&options.send_tip)
        } else {
            TipSpec::from(choice.map(|c| (&c.tip, &c.delayed)))
        };
        let intent = match (command, self.page.query.minorities) {
            (None, _) => Intent::Disabled,
            (Some(c), MinorityPicker::Closed) => Intent::Order(c.clone(), None),
            (Some(c), picker) => Intent::SendColonist(picker, c.clone()),
        };
        let mut node = ButtonNode::new(name, Click::Action { enabled: own || command.is_some(), intent }, tip);
        if name == c"send_colonist" {
            node = node.frame(if own { 2 } else { 1 });
        }
        self.at(at).button(node)?;
        Ok(())
    }
    fn retire_minorities(&mut self, window: usize) -> Result<()> {
        if window != 0 {
            self.at(window).clear_list(ListSpec::list(b"listbox"))?;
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
