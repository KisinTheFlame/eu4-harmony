//! Resolve button identities while the main thread owns the world. A
//! later hit can copy the original order without consulting a country or
//! calling a native listener.
use super::super::{find_button, Roots};
use crate::drawing::actions::{displayed_war_taxes, BoundAction};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::gui::{button, classes},
};

#[derive(Default, PartialEq, Eq)]
pub(super) struct Bindings {
    taxes: Option<Button>,
}

#[derive(PartialEq, Eq)]
struct Button {
    owner: usize,
    action: Command,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::drawing::panels) enum Command {
    Ready(BoundAction),
    Stale,
}

pub(super) fn capture(m: &Memory, roots: &Roots) -> Result<Bindings> {
    read(m, roots.pages[0])
}

fn read(m: &Memory, economy: usize) -> Result<Bindings> {
    if economy == 0 {
        return Ok(Bindings::default());
    }
    let owner = find_button(m, economy, c"raise_wartaxes")?;
    let taxes = if owner == 0 || m.ptr(owner)? != m.at(classes::BUTTON) {
        None
    } else {
        // Keep a stale button bound. Giving it back to the ordinary
        // listener would toggle the new value under the old picture.
        let action = displayed_war_taxes(m, m.i32(owner + button::FRAME)?)?.map_or(Command::Stale, Command::Ready);
        Some(Button { owner, action })
    };
    Ok(Bindings { taxes })
}

impl Bindings {
    // Called after replay under world ownership, once the panel roots
    // have been checked against the live idler.
    pub(super) fn unchanged(&self, m: &Memory, economy: usize) -> bool {
        read(m, economy).is_ok_and(|fresh| fresh == *self)
    }

    pub(super) fn action(&self, owner: usize) -> Option<Command> {
        self.taxes.as_ref().filter(|button| button.owner == owner).map(|button| button.action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::panels::BUTTON;
    use eu4_harmony_core_native::{
        objects::{
            campaign::globals::{COUNTRY_MANAGER, WORLD},
            gui::classes,
            Country, CountryManager, World,
        },
        test_image::{Image, Object},
    };

    extern "C" fn button(root: usize, name: *const std::ffi::c_char, out: usize) -> usize {
        // The lookup accepts a borrowed, null-terminated name.
        if unsafe { std::ffi::CStr::from_ptr(name) } != c"raise_wartaxes" {
            return 0;
        }
        let m = Memory { base: 0 };
        let value = m.ptr(root + 8).unwrap_or_default();
        usize::from(m.write(out, &value.to_le_bytes()).is_ok() && value != 0)
    }

    #[test]
    fn reusing_a_button_for_the_next_publication_preserves_the_original_toggle() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let player = 0x0100_0001_0041_5246;
        let world = Object::new(World::CLEARING + 1).u64(World::PLAYER, player);
        let country = Object::new(Country::WAR_TAXES + 1).u64(Country::TAG, player);
        let manager =
            Object::new(CountryManager::COUNT + 4).i32(CountryManager::COUNT, 2).points_to(CountryManager::LIST, Object::new(16).u64(8, country.at() as u64));
        image
            .u64(WORLD, world.at() as u64)
            .u64(COUNTRY_MANAGER, manager.at() as u64)
            .u64(classes::WINDOW + 0x78, m.at(BUTTON) as u64)
            .function(BUTTON.rva(), button as *const ());
        let control = Object::new(0x300).u64(0, m.at(classes::BUTTON) as u64).i32(button::FRAME, 1);
        let root = Object::new(0xa80).u64(0, m.at(classes::WINDOW) as u64).u64(8, control.at() as u64);
        let mut roots = Roots::default();
        roots.pages[0] = root.at();
        let first = capture(m, &roots).unwrap();
        let pressed = first.action(control.at()).unwrap();
        assert!(matches!(pressed, Command::Ready(_)));
        assert!(first.unchanged(m, root.at()));
        root.set(8, &0u64.to_le_bytes());
        assert!(!first.unchanged(m, root.at()));
        root.set(8, &control.at().to_le_bytes());
        country.set(Country::WAR_TAXES, &[1]);
        assert_eq!(capture(m, &roots).unwrap().action(control.at()), Some(Command::Stale));
        control.set(button::FRAME, &2i32.to_le_bytes());
        let next = capture(m, &roots).unwrap();
        assert!(matches!(next.action(control.at()), Some(Command::Ready(_))));
        assert!(!first.unchanged(m, root.at()));
        assert_ne!(next.action(control.at()).unwrap(), pressed);
        assert_eq!(next.action(0), None);
        world.set(World::PLAYER, &0u64.to_le_bytes());
        assert!(!next.unchanged(m, root.at()));
        assert_eq!(capture(m, &roots).unwrap().action(control.at()), Some(Command::Stale));
        assert_eq!(first.action(control.at()), Some(pressed));
    }
}
