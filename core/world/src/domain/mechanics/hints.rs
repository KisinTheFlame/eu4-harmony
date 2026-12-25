//! The database reader appends trigger-bearing definitions to the pending
//! list in file order. Only the GUI owns that list and the disabled flags.
//! Simulation evaluates the immutable triggers by their definition indices.
use crate::{conditions, GResult, World};
use eu4_harmony_core_native::{containers, memory::Memory, points::Point};

const MANAGER_LOAD: usize = 0x1156b54;
const DEFINITIONS: usize = 0x30;
const HINT_TRIGGER: usize = 0x368;
const HINT_TUTORIAL: usize = 0x7483;
const HINT_PLAYER_PRESENT: usize = 0x7484;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(MANAGER_LOAD, "48 8b 05 2d 95 1e 01", "Read the existing hint manager"),
        Point::keep(0x1155827, "49 8b 4e 30 49 8b 46 38", "Hint definitions").uses(&[DEFINITIONS, DEFINITIONS + 8]),
        Point::keep(0x1153ff5, "48 8d 9f 68 03 00 00", "Hint trigger block").uses(&[HINT_TRIGGER]),
        Point::keep(0x11559cb, "49 63 85 7c 03 00 00", "Hint condition count").uses(&[HINT_TRIGGER + containers::ARRAY_COUNT]),
        Point::keep(0x1155788, "44 38 bf 83 74 00 00", "Tutorial hides hints").uses(&[HINT_TUTORIAL]),
        Point::keep(0x1155bf1, "80 b8 84 74 00 00 00", "Automatic hint display requires a player").uses(&[HINT_PLAYER_PRESENT]),
    ]
}

/// The checked RIP-relative load is read-only. The singleton accessor
/// can construct a GUI manager if the database is absent.
pub fn manager(m: &Memory) -> Result<usize, String> {
    let load = m.at(MANAGER_LOAD);
    m.ptr((load + 7).wrapping_add_signed(m.i32(load + 3)? as isize))
}

pub fn definitions(m: &Memory, manager: usize) -> Result<Vec<usize>, String> {
    containers::pointers(m, manager + DEFINITIONS, 4096)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Suppressed,
    Idle,
    Matched { index: u32, show: bool },
}

pub(super) fn select(m: &Memory, ctx: &World, indices: &[u32]) -> GResult<Selection> {
    let viewer = ctx.player.seen_as();
    if !viewer.valid() || m.u8(ctx.world.addr() + HINT_TUTORIAL)? != 0 {
        return Ok(Selection::Suppressed);
    }
    if indices.is_empty() {
        return Ok(Selection::Idle);
    }
    let manager = manager(m)?;
    if manager == 0 {
        return Ok(Selection::Suppressed);
    }
    let entries = definitions(m, manager)?;
    for &index in indices {
        let Some(&entry) = entries.get(index as usize).filter(|&&entry| entry != 0) else { continue };
        let trigger = entry + HINT_TRIGGER;
        if m.i32(trigger + containers::ARRAY_COUNT)? > 0 && conditions::holds(m, trigger, viewer, 0)? {
            return Ok(Selection::Matched { index, show: m.u8(ctx.world.addr() + HINT_PLAYER_PRESENT)? != 0 });
        }
    }
    Ok(Selection::Idle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{player::Player, CountryTable, NativeWorld, Tag};
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn triggers_use_the_country_in_view_and_stop_at_the_first_match() {
        extern "C" fn seed(scope: &mut u64, viewer: u64, _: usize, _: usize) {
            *scope = viewer;
        }
        extern "C" fn matches(trigger: &u64, scope: &u64) -> bool {
            trigger == scope
        }
        extern "C" fn destroy(_: usize) {}
        let viewer = Tag(u64::from_le_bytes([b'C', b'A', b'S', 0, 2, 0, 0, 1]));
        let image = Image::new();
        let world = Object::new(HINT_PLAYER_PRESENT + 1).u8(HINT_PLAYER_PRESENT, 1);
        let ctx = World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            date: 0,
            player: Player::Observes { own: Tag::NONE, in_view: Some(viewer) },
            countries: CountryTable::from_addr(world.at()).unwrap(),
        };
        let hint = |tag: Tag| Object::new(HINT_TRIGGER + 0x18).u64(HINT_TRIGGER, tag.0).i32(HINT_TRIGGER + containers::ARRAY_COUNT, 1);
        let other = hint(Tag::NONE);
        let matched = hint(viewer);
        let database = Object::new(0x48).vector(DEFINITIONS, &[other.at() as u64, matched.at() as u64, matched.at() as u64]);
        image
            .i32(MANAGER_LOAD + 3, 16)
            .u64(MANAGER_LOAD + 7 + 16, database.at() as u64)
            .function(conditions::SCOPE.rva(), seed as *const ())
            .function(conditions::EVALUATE.rva(), matches as *const ())
            .function(conditions::SCOPE_DESTROY.rva(), destroy as *const ());
        let m = image.memory();
        assert_eq!(select(m, &ctx, &[0]).unwrap(), Selection::Idle);
        assert_eq!(select(m, &ctx, &[0, 2, 1]).unwrap(), Selection::Matched { index: 2, show: true });
        world.set(HINT_PLAYER_PRESENT, &[0]);
        assert_eq!(select(m, &ctx, &[1]).unwrap(), Selection::Matched { index: 1, show: false });
        world.set(HINT_TUTORIAL, &[1]);
        assert_eq!(select(m, &ctx, &[1]).unwrap(), Selection::Suppressed);
    }
}
