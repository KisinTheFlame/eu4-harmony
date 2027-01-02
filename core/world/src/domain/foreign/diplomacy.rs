use crate::{Ctx, GResult, Tag};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{diplomacy::classes, ActionList, DiplomaticAction, DiplomaticCommand},
    points::{GameFunction, Point},
};
const ROOM: usize = 512;
const DESTROY_LIST: GameFunction<2> = GameFunction::at(0xf19cc0);
/// The panel's list maker: (the player's country, the other country's tag,
/// the [`ActionList`]), adding each action the panel shows, made for the
/// player toward the other country.
pub const PANEL_ACTIONS: GameFunction<3> = GameFunction::at(0x35c230);
/// The factors' list of the calling thread, which the panel's entries fill
/// to show whether the other country would accept: (the key's address, out),
/// answering the list; and emptying a list of factors, (list).
pub const THREAD_BREAKDOWN: GameFunction<2> = GameFunction::at(0xdf320);
pub const BREAKDOWN_KEY: usize = 0x1fd1c38;
pub const BREAKDOWN_CLEAR: GameFunction<1> = GameFunction::at(0x5ae8a0);
/// A call to arms, whose acceptance the panel asks with the byte at `+0x54`
/// set.
pub const CALL_TO_ARMS: u32 = 0x294d;
pub const CALL_TO_ARMS_ASKING: usize = 0x54;
/// Demanding unlawful territory, whose acceptance the panel asks province by
/// province; the framework gives none.
pub const UNLAWFUL_TERRITORY: u32 = 0x2e0b;
/// The actions the panel's list maker made in a list of the framework's;
/// each destroyed, as the panel destroys them, when dropped.
pub struct Panel<'a> {
    m: &'a Memory,
    list: Box<[u64]>,
    pub actions: Vec<DiplomaticAction>,
}

impl<'a> Panel<'a> {
    pub fn list(m: &'a Memory, ctx: &Ctx, country: Tag) -> GResult<Self> {
        let mut list = vec![0u64; ActionList::INLINE / 8 + ROOM].into_boxed_slice();
        let at = list.as_ptr() as usize;
        list[0] = m.at(classes::ACTION_LIST) as u64;
        list[ActionList::ITEMS / 8] = (at + ActionList::INLINE) as u64;
        list[ActionList::CAPACITY / 8] = ROOM as u64;
        let mut panel = Self { m, list, actions: Vec::new() };
        PANEL_ACTIONS.call(m, [ctx.country.addr(), country.0 as usize, at])?;
        let (items, count) = panel.items()?;
        for i in 0..count {
            if let Some(action) = DiplomaticAction::from_addr(m.ptr(items + i * 8)?) {
                panel.actions.push(action);
            }
        }
        Ok(panel)
    }

    /// A mod can supply enough actions for the native list to grow.
    fn items(&self) -> GResult<(usize, usize)> {
        let at = self.list.as_ptr() as usize;
        let (items, count) = (self.list[ActionList::ITEMS / 8] as usize, (self.list[ActionList::COUNT / 8] >> 32) as usize);
        let capacity = self.list[ActionList::CAPACITY / 8] as u32 as usize;
        if items == 0 || count > capacity || capacity > i32::MAX as usize || (items == at + ActionList::INLINE && capacity > ROOM) {
            return Err("invalid diplomacy action list".to_string().into());
        }
        Ok((items, count))
    }
}

impl Drop for Panel<'_> {
    fn drop(&mut self) {
        let Ok((items, count)) = self.items() else { return };
        for i in 0..count {
            let destroyed = self.m.ptr(items + i * 8).and_then(|a| match DiplomaticAction::from_addr(a) {
                None => Ok(()),
                Some(action) => action.destroy(self.m, 1),
            });
            if let Err(e) = destroyed {
                log!("diplomacy: destroying the panel's action: {e}");
            }
        }
        // Flag zero releases only an expanded buffer. Rust owns the list itself.
        let at = self.list.as_mut_ptr() as usize;
        if items != at + ActionList::INLINE {
            if let Err(e) = DESTROY_LIST.call(self.m, [at, 0]) {
                log!("diplomacy: releasing the action list: {e}");
            }
        }
    }
}

pub const COMMAND_DESTROY: GameFunction<2> = GameFunction::at(0x4e7470);
pub const CAN_RIVAL: GameFunction<3> = GameFunction::at(0x3d2760);
pub const CAN_DROP_RIVAL: GameFunction<3> = GameFunction::at(0x3d2970);
/// The favors the trade favors for trust window spends at each press of its
/// button, and the trust they buy (i32 each, the defines it reads).
pub const TRUST_STEP_FAVORS: usize = 0x233db7c;
pub const TRUST_STEP_TRUST: usize = 0x233db80;

pub fn points() -> Vec<Point> {
    vec![
        // The trade favors for trust window's button reading the favors and
        // the trust of a press.
        Point::keep(0xeebc39usize, "8b 1d 41 1f 45 01 48 89 6c 24 38 48 8b a9 c0 01 00 00 48 89 7c 24 40 8b 3d 26 1f 45 01", "favors for trust's step")
            .uses(&[TRUST_STEP_TRUST, TRUST_STEP_FAVORS]),
        Point::method(classes::ACTION_LIST, 0, DESTROY_LIST.rva(), "Diplomatic action list destructor"),
        Point::keep(DESTROY_LIST, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 c7 41 14", "Release expanded diplomatic action storage"),
        Point::keep(PANEL_ACTIONS, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 41 56 41 57 48 83 ec 40 48 8b c2 49 8b e8", "diplomacy panel's actions"),
        Point::keep(THREAD_BREAKDOWN, "40 53 55 57 41 54 41 56 48 83 ec 30 4c 8b f1 48 8b da", "thread's factors"),
        Point::keep(0xef2a0ausize, "48 8d 0d 27 f2 0d 01 e8 0a c9 1e ff 48 8b f8 48 8b c8 e8 7f be 6b ff", "panel's factors").uses(&[BREAKDOWN_KEY]),
        Point::keep(BREAKDOWN_CLEAR, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48 8b 71 08 48 8b f9 48 8b 19", "factors emptied"),
        Point::keep(CAN_RIVAL, "48 89 5c 24 08 48 89 54 24 10 55 56 57 48 83 ec 70 49 8b e8", "whether a country may rival another"),
        Point::keep(CAN_DROP_RIVAL, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41 55 41 56 41", "whether a country may drop a rival"),
        Point::keep(
            COMMAND_DESTROY,
            "48 89 5c 24 08 57 48 83 ec 20 8b fa 48 8b d9 48 8d 05 2a a0 79 01 48 89 01 48 8b 49 50",
            "diplomatic action command destructor",
        )
        .uses(&[classes::ACTION_COMMAND, DiplomaticCommand::ACTION]),
    ]
}
