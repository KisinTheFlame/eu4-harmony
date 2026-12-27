//! A dynamic country finishes creation before its dialog can request data.
//! Neither the creation arguments nor the interaction outlive the native call.
use super::{enqueue, hooked_memory, panels, Item, Point, Result, World, WORLD_EXECUTOR};
use crate::drawing::{on_sim_work, publication::ViewerSerial};
use eu4_harmony_core_world::Tag;

// All three branches construct and queue a dialog. Simulation resumes at
// the first diplomatic cache refresh, beyond the displaced instructions.
pub(super) const CREATE_START: usize = 0x482bed;
pub(super) const CREATE_RESUME: usize = 0x482d54;
const CREATOR: usize = 0x40;
const CREATED: usize = 0x48;
const SUBJECT: usize = 0x58;

pub(super) struct Request {
    viewer: ViewerSerial,
    target: Tag,
    is_new: bool,
}

impl Request {
    pub(super) fn show(self) -> Result<()> {
        if panels::ordered_root().is_some_and(|r| r.viewer_serial == self.viewer) {
            panels::dialogs::customize::open(self.target, self.is_new)?;
        }
        Ok(())
    }
}

fn eligible(kind: u8, creator: Tag, viewer: Tag) -> bool {
    matches!(kind, 2 | 4 | 5) && creator.index() == viewer.index()
}

fn created(kind: u8, arguments: usize) -> Result<()> {
    let Some(context) = WORLD_EXECUTOR.active_context() else { return Ok(()) };
    let m = hooked_memory();
    if eligible(kind, Tag(m.u64(arguments + CREATOR)?), context.viewer.seen_as()) {
        enqueue(Item::CustomizeCountry(Request { viewer: context.viewer_serial, target: Tag(m.u64(arguments + CREATED)?), is_new: true }));
    }
    Ok(())
}

mid_hook! {
    CREATE(ctx) -> Done = CREATE_RESUME, Other = 0x482c65, Observer = 0x482bfa, Player = 0x482c0c => {
        let kind = ctx.rax as u8;
        if on_sim_work() && panels::uses_ordered_inputs() {
            if let Err(e) = created(kind, ctx.r14) {
                log_once!("drawing: cannot queue a new country: {e}");
            }
            Exit::Done
        } else if kind != 2 {
            Exit::Other
        } else if hooked_memory().u8(ctx.rsi + World::PLAYER_KIND) == Ok(World::OBSERVE) {
            Exit::Observer
        } else {
            Exit::Player
        }
    }
}

replace_hook! {
    CUSTOMIZE(ctx) => {
        if !on_sim_work() || !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        if let Some(context) = WORLD_EXECUTOR.active_context() {
            match hooked_memory().u64(ctx.rdx + SUBJECT) {
                Ok(raw) => enqueue(Item::CustomizeCountry(Request { viewer: context.viewer_serial, target: Tag(raw), is_new: false })),
                Err(e) => log_once!("drawing: cannot queue subject customization: {e}"),
            }
        }
        Replace::Return
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(CREATE_START, "3c 02 75 74 80 be 66 1e 00 00 07 75 12", "Queue new country customization", &CREATE)
            .uses(&[World::PLAYER_KIND, World::OBSERVE as usize]),
        Point::keep(0x482bfa, "80 be 6f 1e 00 00 00 74 09 48 8b 8e 68 1e 00 00", "Resume the viewed country check")
            .uses(&[World::IN_VIEW_VALID, World::IN_VIEW]),
        Point::keep(0x482c0c, "48 8b 8e 60 1e 00 00 48 c1 e9 20 49 8b 46 40 48 c1 e8 20 66 3b c1", "Compare the creator and viewer indices")
            .uses(&[World::PLAYER, CREATOR]),
        Point::keep(0x482c53, "49 8b 56 48 48 8b c8 e8 41 8e 9a 00", "New subject tag argument").uses(&[CREATED]),
        Point::keep(0x482c65, "3c 05 75 71", "Resume the second dynamic country case"),
        Point::keep(0x482cda, "3c 04 75 76", "Third dynamic country case"),
        Point::keep(CREATE_RESUME, "48 8d 15 9d 38 7e 01 49 8b cd e8 cd d0 4b 00", "Resume the creator's diplomatic cache refresh"),
        Point::replace_hook(0xb0fa40, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 30", "Queue existing subject customization", &CUSTOMIZE),
        Point::keep(0xb0fa59, "48 8b 42 58 48 c1 e8 20", "Subject interaction target").uses(&[SUBJECT]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::publication::Viewer;

    #[test]
    fn only_the_creator_receives_the_three_customizable_country_kinds() {
        let observed = Tag(0x0100_0001_0041_5246);
        let viewer = Viewer::from_tags(Tag(0x0107_0002_0030_304f), observed);
        let creator = Tag(0x0102_0001_0042_4148);
        for kind in 0..=6 {
            assert_eq!(eligible(kind, creator, viewer.seen_as()), [2, 4, 5].contains(&kind));
            assert!(!eligible(kind, creator, viewer.sender_tag()));
        }
    }
}
