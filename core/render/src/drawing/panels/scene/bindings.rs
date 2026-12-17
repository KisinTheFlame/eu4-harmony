//! Page adapters publish actions under GUI owner keys. A display turn
//! only copies values. Native dispatch starts again at the live page.
mod rows;
use super::super::{find_button, Roots, TABS};
use crate::drawing::actions::{displayed_war_taxes, Command};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::gui::{button, classes},
};
pub(in crate::drawing) use rows::Identity as Row;
use std::collections::HashMap;

pub(in crate::drawing::panels::scene) use rows::points;

#[derive(Default, PartialEq, Eq)]
pub(super) struct Bindings {
    pages: [Page; TABS.len()],
}

#[derive(Default, PartialEq, Eq)]
struct Page {
    owners: HashMap<usize, Command>,
    native_only: bool,
}

const ECONOMY: usize = 0;

fn economy(m: &Memory, root: usize, page: &mut Page) -> Result<()> {
    let owner = find_button(m, root, c"raise_wartaxes")?;
    if owner != 0 && m.ptr(owner)? == m.at(classes::BUTTON) {
        // Keep a stale button bound. Giving it back to the ordinary
        // listener would toggle the new value under the old picture.
        let action = displayed_war_taxes(m, m.i32(owner + button::FRAME)?)?.map_or(Command::Stale, Command::Ready);
        page.owners.insert(owner, action);
    }
    Ok(())
}

fn read(m: &Memory, root: usize, index: usize, lists: bool) -> Result<Page> {
    let mut page = Page::default();
    if index == ECONOMY {
        economy(m, root, &mut page)?;
    }
    if lists {
        rows::capture(m, root, &mut page, index)?;
        if page.native_only {
            // Never expose a partial map, including on a native page.
            page.owners.retain(|_, command| !matches!(command, Command::Row(_)));
        }
    }
    Ok(page)
}

pub(super) fn capture(m: &Memory, roots: &Roots, ready: &[bool; TABS.len()]) -> Result<Bindings> {
    let mut bindings = Bindings::default();
    for (index, &root) in roots.pages.iter().enumerate() {
        if root != 0 && (ready[index] || index == ECONOMY) {
            bindings.pages[index] = read(m, root, index, ready[index])?;
        }
    }
    Ok(bindings)
}

pub(in crate::drawing::panels) fn live_action(m: &Memory, roots: &Roots, owner: usize, expected: Command) -> Result<Option<Command>> {
    let Some(index) = roots.selected else { return Ok(None) };
    let page = read(m, roots.pages[index], index, matches!(expected, Command::Row(_)))?;
    Ok(page.owners.get(&owner).copied())
}

impl Bindings {
    pub(super) fn unchanged(&self, m: &Memory, roots: &Roots) -> bool {
        // Every publication scans its current rows, including inherited
        // hidden pages. Only the economy value is sampled between walks.
        read(m, roots.pages[ECONOMY], ECONOMY, false).is_ok_and(|fresh| {
            let previous = &self.pages[ECONOMY].owners;
            fresh.owners.iter().all(|(key, action)| previous.get(key) == Some(action))
                && previous.iter().all(|(key, action)| matches!(action, Command::Row(_)) || fresh.owners.contains_key(key))
        })
    }

    pub(super) fn can_project(&self, page: usize) -> bool {
        !self.pages[page].native_only
    }

    pub(super) fn action(&self, page: usize, owner: usize) -> Option<Command> {
        self.pages[page].owners.get(&owner).copied()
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
        let _owner = crate::drawing::ui::test_owner(m, 1);
        let _pages = crate::drawing::ui::prepare(1).unwrap();
        let control = Object::new(0x300).u64(0, m.at(classes::BUTTON) as u64).i32(button::FRAME, 1);
        let root = Object::new(0xa80).u64(0, m.at(classes::WINDOW) as u64).u64(8, control.at() as u64);
        let mut roots = Roots::default();
        roots.pages[0] = root.at();
        let first = capture(m, &roots, &Default::default()).unwrap();
        let pressed = first.action(0, control.at()).unwrap();
        assert!(matches!(pressed, Command::Ready(_)));
        assert!(first.unchanged(m, &roots));
        root.set(8, &0u64.to_le_bytes());
        assert!(!first.unchanged(m, &roots));
        root.set(8, &control.at().to_le_bytes());
        country.set(Country::WAR_TAXES, &[1]);
        assert_eq!(capture(m, &roots, &Default::default()).unwrap().action(0, control.at()), Some(Command::Stale));
        control.set(button::FRAME, &2i32.to_le_bytes());
        let next = capture(m, &roots, &Default::default()).unwrap();
        assert!(matches!(next.action(0, control.at()), Some(Command::Ready(_))));
        assert!(!first.unchanged(m, &roots));
        assert_ne!(next.action(0, control.at()).unwrap(), pressed);
        assert_eq!(next.action(0, 0), None);
        world.set(World::PLAYER, &0u64.to_le_bytes());
        assert!(!next.unchanged(m, &roots));
        assert_eq!(capture(m, &roots, &Default::default()).unwrap().action(0, control.at()), Some(Command::Stale));
        assert_eq!(first.action(0, control.at()), Some(pressed));
    }
}
