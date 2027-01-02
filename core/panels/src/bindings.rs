//! A panel describes the desired button intents each pass. Keep the exact
//! registration across equal passes and retire stale presses before reuse.
use super::{actions, local_actions, BindingLifetime, DisplayedObjectId, DomainCommand, HostWindowId, IdlerId, PublishedReceiver, Tag};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use std::collections::BTreeMap;

pub(super) struct BindingSet<I>(BTreeMap<DisplayedObjectId, Binding<I>>);

struct Binding<I> {
    intent: I,
    host: HostWindowId,
    lifetime: BindingLifetime,
    _registration: Registration,
}

pub(super) enum Registration {
    Local { _action: local_actions::PublishedLocalAction },
    Command { _receiver: PublishedReceiver },
}

pub(super) struct Button {
    host: HostWindowId,
    pub id: DisplayedObjectId,
}

impl Button {
    pub fn local(self, run: impl Fn(&Memory, IdlerId) -> Result<actions::ApplyOutcome> + 'static) -> Result<Registration> {
        let action = local_actions::register(self.host, self.id, run).ok_or("local button unavailable")?;
        Ok(Registration::Local { _action: action })
    }

    pub fn confirm(
        self,
        root: super::PublicationRoot,
        actor: Tag,
        command: DomainCommand,
        text: eu4_harmony_core_domain::ConfirmPrompt,
        after: Option<fn(&Memory, usize)>,
    ) -> Result<Registration> {
        self.confirm_batch(root, actor, Box::new([command]), text, after)
    }

    pub fn confirm_batch(
        self,
        root: super::PublicationRoot,
        actor: Tag,
        commands: Box<[DomainCommand]>,
        text: eu4_harmony_core_domain::ConfirmPrompt,
        after: Option<fn(&Memory, usize)>,
    ) -> Result<Registration> {
        self.local(move |m, idler| {
            super::map_prompts::confirm_domain_batch(m, idler.addr(), root, actor, commands.clone(), text.clone(), after)?;
            Ok(actions::ApplyOutcome::Handled)
        })
    }

    pub fn command(self, actor: Tag, command: DomainCommand) -> Result<Registration> {
        self.command_with_sound(actor, command, None)
    }

    pub fn command_with_sound(self, actor: Tag, command: DomainCommand, sound: Option<&'static [u8]>) -> Result<Registration> {
        let receiver = PublishedReceiver::with_sound(self.host, self.id, Some(actor), command, sound).ok_or("panel command unavailable")?;
        Ok(Registration::Command { _receiver: receiver })
    }
}

impl<I> Default for BindingSet<I> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<I: Clone + Eq> BindingSet<I> {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn intent(&self, id: DisplayedObjectId) -> Option<&I> {
        self.0.get(&id).map(|binding| &binding.intent)
    }

    pub fn has_intent(&self, intent: &I) -> bool {
        self.0.values().any(|binding| &binding.intent == intent)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&I) -> bool) {
        self.0.retain(|_, binding| keep(&binding.intent));
    }

    pub fn sync(
        &mut self,
        host: HostWindowId,
        mut wanted: BTreeMap<DisplayedObjectId, I>,
        mut register: impl FnMut(Button, I) -> Result<Registration>,
    ) -> Result<()> {
        self.0.retain(|id, old| {
            let keep = old.host == host && wanted.get(id) == Some(&old.intent) && actions::published(*id).is_some_and(|live| live.lifetime() == old.lifetime);
            if keep {
                wanted.remove(id);
            }
            keep
        });
        for (id, intent) in wanted {
            let registration = register(Button { host, id }, intent.clone())?;
            let lifetime = actions::published(id).ok_or("button retired during registration")?.lifetime();
            self.0.insert(id, Binding { host, intent, lifetime, _registration: registration });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{panel_bus, test_publication_lock, SessionId, Viewer};

    #[test]
    fn keeps_only_equal_live_intents_and_replaces_another_hosts_registration() {
        let _guard = test_publication_lock();
        panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let host = HostWindowId::from_addr(1);
        let id = DisplayedObjectId::from_addr(2);
        let second = DisplayedObjectId::from_addr(3);
        let mut set = BindingSet::default();
        let register = |button: Button, _: u8| button.local(|_, _| Ok(actions::ApplyOutcome::Handled));
        set.sync(host, BTreeMap::from([(id, 1), (second, 2)]), register).unwrap();
        let lifetime = || actions::published(id).unwrap().lifetime();
        let first = lifetime();
        set.sync(host, BTreeMap::from([(id, 1)]), |_, _| unreachable!()).unwrap();
        assert_eq!(lifetime(), first);
        assert!(actions::published(second).is_none());
        set.sync(host, BTreeMap::from([(id, 2)]), register).unwrap();
        assert_ne!(lifetime(), first);
        let other = register(Button { host: HostWindowId::from_addr(4), id }, 2).unwrap();
        let replaced = lifetime();
        set.sync(host, BTreeMap::from([(id, 2)]), register).unwrap();
        drop(other);
        assert_ne!(lifetime(), replaced);
        set.clear();
        assert!(actions::published(id).is_none());
    }

    #[test]
    fn failed_registration_retires_the_old_press_and_can_retry() {
        use eu4_harmony_core_domain::{development, economy::GameText};
        let _guard = test_publication_lock();
        let actor = Tag(0x0100_0001_0041_5246);
        panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
        let host = HostWindowId::from_addr(1);
        let id = DisplayedObjectId::from_addr(2);
        let mut set = BindingSet::default();
        let register = |button: Button, _: bool| button.command(actor, DomainCommand::Development(development::Command::Written(GameText::empty())));
        set.sync(host, BTreeMap::from([(id, false)]), register).unwrap();
        assert!(set.sync(host, BTreeMap::from([(id, true)]), |_, _| Err("unavailable".into())).is_err());
        assert!(actions::published(id).is_none());
        set.sync(host, BTreeMap::from([(id, true)]), register).unwrap();
        assert_eq!(set.intent(id), Some(&true));
    }
}
