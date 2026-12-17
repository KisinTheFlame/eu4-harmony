//! The native war taxes handler reads the player's current setting twice:
//! it chooses the target before constructing the session command, whose
//! check then tests the opposite value when it runs.
use super::{war_taxes, BoundAction};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{campaign::Tag, Country, CountryManager, World},
    points::{GameFunction, Point},
};

const TOGGLE: GameFunction<0> = GameFunction::at(0xec1560);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(TOGGLE, "40 55 53 41 56 48 8b ec 48 83 ec 70", "toggle war taxes"),
        Point::keep(0x33ce40, "0f b6 81 08 0d 00 00 c3", "country war taxes for the economy page").uses(&[Country::WAR_TAXES]),
        Point::keep(0xec0691, "e8 aa c7 47 ff 8b df 84 c0 0f 95 c3", "read war taxes for the displayed frame"),
        Point::keep(0xec06ab, "48 8d 15 1e 6e e7 00 41 ff d0 48 8b 08 4c 8b 81 a8 00 00 00 8d 53 01 48 8b c8 41 ff d0", "display frame one plus war taxes"),
        Point::keep(0xec1714, "48 8b 82 18 01 00 00 48 8b 3c c8 b9 60 00 00 00 40 38 b7 08 0d 00 00", "war taxes on the player's country")
            .uses(&[CountryManager::LIST, Country::WAR_TAXES]),
    ]
}

pub fn current_war_taxes(m: &Memory) -> Result<Option<BoundAction>> {
    Ok(current(m)?.map(|taxes| war_taxes(taxes.player, taxes.raised)))
}

struct Taxes {
    player: Tag,
    raised: bool,
}

/// A nested frame can publish an economy page whose refresh was skipped.
/// The button's explicit frame still shows the last completed refresh.
pub(in crate::drawing) fn displayed_war_taxes(m: &Memory, frame: i32) -> Result<Option<BoundAction>> {
    Ok(crate::drawing::ui::displayed_war_taxes(m, frame)?.map(|player| war_taxes(player, frame == 2)))
}

fn current(m: &Memory) -> Result<Option<Taxes>> {
    let Some(world) = World::current(m)? else { return Ok(None) };
    let player = world.player(m)?;
    if !player.normal() || world.multiplayer(m)? != 0 || world.clearing(m)? {
        return Ok(None);
    }
    Ok(Some(Taxes { player, raised: setting(m, player)? }))
}

fn setting(m: &Memory, player: Tag) -> Result<bool> {
    let manager = CountryManager::current(m)?.ok_or("missing country manager")?;
    let index = player.index();
    if !player.normal() {
        return Err("invalid player index".into());
    }
    let country = manager.array().get(m, index as usize, i16::MAX as usize + 1)?.ok_or("missing player")?;
    if country.tag(m)? != player {
        return Err("player country changed".into());
    }
    country.war_taxes(m)
}

pub(super) fn post(m: &Memory, world: World, player: Tag, raised: bool, changing: impl FnOnce()) -> Result<()> {
    if world.player(m)? != player || setting(m, player)? != raised {
        return Err("war taxes or player changed".into());
    }
    changing();
    TOGGLE.call(m, [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{
        self,
        actions::{queue::replay, Refusal, Status},
        GameSession, InGameIdler,
    };
    use eu4_harmony_core_native::{
        objects::campaign::globals::{COUNTRY_MANAGER, WORLD},
        points::register_checked,
        test_image::{Image, Object},
    };
    use std::cell::Cell;

    thread_local! {
        static CALLS: Cell<u32> = const { Cell::new(0) };
        static NATIVE_TAIL: Cell<usize> = const { Cell::new(0) };
    }

    extern "C" fn toggle() {
        CALLS.set(CALLS.get() + 1);
        if NATIVE_TAIL.get() != 0 {
            let _ = Memory { base: 0 }.write(NATIVE_TAIL.get(), &41u64.to_le_bytes());
            drawing::TURN.with(|turn| turn.set_test_cancelled(true));
        }
    }

    #[test]
    fn receipts_require_native_admission_and_deduplication_outlives_a_partial_transfer() {
        register_checked(&drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let player = Tag(0x0100_0001_0041_5246);
        let country = Object::new(Country::WAR_TAXES + 1).u64(Country::TAG, player.0);
        let manager = Object::new(CountryManager::COUNT + 4).vector(CountryManager::LIST, &[0, country.at() as u64]).i32(CountryManager::COUNT, 2);
        let queue = Object::new(drawing::TBB_QUEUE_INVALID + 8).u64(drawing::TBB_QUEUE_HEAD, 40).u64(drawing::TBB_QUEUE_TAIL, 40);
        let handler = Object::new(drawing::LOCAL_HANDLER_QUEUE + 8)
            .u64(0, m.at(drawing::LOCAL_HANDLER_VTABLE) as u64)
            .u64(drawing::LOCAL_HANDLER_QUEUE, queue.at() as u64);
        let session = Object::new(GameSession::HELD + 1).u8(drawing::SESSION_ACTIVE_B, 1).u64(drawing::SESSION_HANDLER, handler.at() as u64);
        let app = Object::new(drawing::APP_SESSION + 8).u64(drawing::APP_SESSION, session.at() as u64);
        let idler = Object::new(InGameIdler::RETURN + 8).u64(0, m.at(drawing::MAP_MANAGER) as u64).u64(InGameIdler::APPLICATION, app.at() as u64);
        app.set(drawing::APP_IDLER, &idler.at().to_le_bytes());
        let world = Object::new(World::CLEARING + 1).u64(World::PLAYER, player.0).u64(World::MAP_MANAGER, idler.at() as u64);
        image
            .u64(drawing::APP, app.at() as u64)
            .u64(WORLD, world.at() as u64)
            .u64(COUNTRY_MANAGER, manager.at() as u64)
            .function(TOGGLE.rva(), toggle as *const ());
        let click = current_war_taxes(m).unwrap().unwrap();
        let stale = click.enqueue().unwrap();
        country.set(Country::WAR_TAXES, &[1]);
        let rejected = replay(m);
        assert!(rejected.attempted && !rejected.interface_changed);
        assert_eq!(stale.status(), Status::Rejected);
        country.set(Country::WAR_TAXES, &[0]);
        let refused = click.enqueue().unwrap();
        assert!(replay(m).interface_changed);
        assert_eq!(refused.status(), Status::Rejected);
        NATIVE_TAIL.set(queue.at() + drawing::TBB_QUEUE_TAIL);
        let posted = click.enqueue().unwrap();
        assert!(replay(m).attempted);
        assert!(drawing::TURN.with(drawing::Scheduler::cancelled));
        drawing::TURN.with(|turn| turn.set_test_cancelled(false));
        NATIVE_TAIL.set(0);
        assert_eq!(posted.status(), Status::Posted);
        assert_eq!(CALLS.take(), 2);
        assert!(!replay(m).attempted);
        assert_eq!(click.enqueue(), Err(Refusal::Duplicate));
        queue.set(drawing::TBB_QUEUE_HEAD, &41u64.to_le_bytes());
        handler.set(drawing::LOCAL_HANDLER_LIST_COUNT, &1u32.to_le_bytes());
        assert!(!replay(m).attempted);
        assert_eq!(click.enqueue(), Err(Refusal::Duplicate));
        handler.set(drawing::LOCAL_HANDLER_LIST_COUNT, &0u32.to_le_bytes());
        assert!(!replay(m).attempted);
        assert!(click.accepts_native(click.current(m, 1).unwrap()));
    }

    #[test]
    fn a_toggle_requires_the_same_player_country_and_current_setting() {
        register_checked(&crate::drawing::tests::declared());
        let player = Tag(0x0100_0001_0041_5246);
        let country = Object::new(Country::WAR_TAXES + 1).u64(Country::TAG, player.0);
        let manager = Object::new(CountryManager::COUNT + 4).vector(CountryManager::LIST, &[0, country.at() as u64]).i32(CountryManager::COUNT, 2);
        let world = Object::new(World::CLEARING + 1).u64(World::PLAYER, player.0);
        let image = Image::new();
        image.u64(WORLD, world.at() as u64).u64(COUNTRY_MANAGER, manager.at() as u64).function(TOGGLE.rva(), toggle as *const ());
        let m = image.memory();
        let live = World::current(m).unwrap().unwrap();
        assert_eq!(current_war_taxes(m).unwrap(), Some(war_taxes(player, false)));
        country.set(Country::WAR_TAXES, &[1]);
        assert!(post(m, live, player, false, || {}).is_err());
        world.set(World::PLAYER, &(player.0 + 1).to_le_bytes());
        assert!(post(m, live, player, true, || {}).is_err());
        world.set(World::PLAYER, &player.0.to_le_bytes());
        country.set(Country::TAG, &(player.0 + 1).to_le_bytes());
        assert!(post(m, live, player, true, || {}).is_err());
        country.set(Country::TAG, &player.0.to_le_bytes());
        post(m, live, player, true, || {}).unwrap();
        assert_eq!(CALLS.take(), 1);
    }
}
