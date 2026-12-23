//! Succession choices belong to the pending actor and subject, even after a load.
use super::*;
use eu4_harmony_core_native::{containers, game_heap, points::GameFunction};

pub const VALID: usize = 0x106fe30;
const REMOVE: GameFunction<2> = GameFunction::at(0x756ae0);
const SIZE: usize = 0x68;
const TABLE: usize = 0x1c55d48;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(REMOVE, "40 56 48 8b b1 c0 1e 00 00 4c 8b c9 4c 63 91 cc 1e 00 00", "remove pending succession war").uses(&[0x1ec0, 0x1ecc]),
        Point::keep(0x106fc92, "b9 68 00 00 00", "succession war command size").uses(&[SIZE]),
        Point::keep(
            0x106fce8,
            "c7 43 08 65 01 00 00 c6 43 10 00 45 33 c9 4c 89 4b 18 4c 89 4b 28 48 c7 43 30 0f 00 00 00 44 88 4b 18",
            "succession war command header",
        )
        .uses(&[8, 0x10, 0x18, 0x28, 0x30]),
        Point::keep(0x106fd0a, "c7 43 38 ff ff ff ff 44 89 4b 3c 66 44 89 4b 40", "succession war command defaults").uses(&[0x38, 0x3c, 0x40]),
        Point::keep(
            0x106fd1a,
            "c7 43 44 fe 29 00 00 48 c7 43 48 ff ff 00 00 4c 8d 05 18 60 be 00 4c 89 03 48 89 4b 50 48 89 43 58 48 89 53 60",
            "succession war command vtable and tags",
        )
        .uses(&[TABLE, 0x50, 0x58, 0x60]),
        Point::keep(VALID, "40 53 48 83 ec 20 48 8b 81 38 02 00 00 48 8b d9 48 c1 e8 20 4c 0f", "succession war dialog validity"),
        Point::keep(0x106fe5a, "83 b8 44 13 00 00 00 75 0a 80 78 26 07", "succession war subject alive check").uses(&[0x1344, 0x26]),
        Point::keep(0x106fac8, "48 8b 92 f0 18 00 00", "succession war subject overlord").uses(&[0x18f0]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SuccessionWarKey {
    pub actor: Tag,
    pub subject: Tag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub key: SuccessionWarKey,
    pub valid: bool,
}

impl SuccessionWarKey {
    fn matches(self, actor: Tag, subject: Tag) -> bool {
        self.actor.index() == actor.index() && self.subject.index() == subject.index()
    }
}

pub fn is_valid(m: &Memory, ctx: &World, key: SuccessionWarKey) -> GResult<bool> {
    if ctx.player.acting() != Some(key.actor) {
        return Ok(false);
    }
    let data = m.ptr(ctx.world.addr() + 0x1ec0)?;
    let count = containers::bounded(m.i32(ctx.world.addr() + 0x1ecc)?.max(0), 1024)?;
    for i in 0..count {
        let p = data + i * 16;
        if data == 0 || !key.matches(Tag(m.u64(p)?), Tag(m.u64(p + 8)?)) {
            continue;
        }
        let subject = crate::country(m, ctx, key.subject)?;
        if m.i32(subject.addr() + 0x1344)? == 0 && m.u8(subject.addr() + 0x26)? != 7 {
            return Ok(false);
        }
        let actor = crate::country(m, ctx, key.actor)?;
        let Some(relation) = actor.relations().get(m, key.subject.index() as usize, 32768)? else { return Ok(false) };
        let Some(owner) = relation.diplomacy(m)? else { return Ok(false) };
        let other = i32::from(relation.other(m)?.index());
        let wars = m.ptr(owner.addr() + 0x50)?;
        for j in 0..containers::bounded(m.i32(owner.addr() + 0x5c)?.max(0), 32768)? {
            if wars == 0 || m.i32(wars + 16 * j)? == other {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn read(m: &Memory, ctx: &World, keys: &[SuccessionWarKey]) -> GResult<Snapshot> {
    if keys.len() > 1024 {
        return Err("too many succession choices".to_owned().into());
    }
    keys.iter().map(|&key| Ok(Choice { key, valid: is_valid(m, ctx, key)? })).collect::<GResult<_>>().map(Snapshot::SuccessionWars)
}

pub enum DialogCommandBuild<'m> {
    Post(NativeCommand<'m>),
    ExecutedDirect,
}

fn command_bytes(table: usize, key: SuccessionWarKey, overlord: Tag) -> [u8; SIZE] {
    let mut bytes = [0; SIZE];
    for (at, value) in [
        (0, table as u64),
        (8, 0x165),
        (0x30, game_string::INLINE as u64),
        (0x38, u32::MAX as u64),
        (0x48, 0xffff),
        (0x50, key.subject.0),
        (0x58, overlord.0),
        (0x60, key.actor.0),
    ] {
        bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }
    bytes[0x44..0x48].copy_from_slice(&0x29feu32.to_le_bytes());
    bytes
}

pub fn build<'m>(m: &'m Memory, ctx: &World, key: SuccessionWarKey, accept: bool) -> Option<DialogCommandBuild<'m>> {
    if !is_valid(m, ctx, key).ok()? {
        return None;
    }
    let result = if accept {
        let subject = crate::country(m, ctx, key.subject).ok()?;
        let overlord = Tag(m.u64(subject.addr() + 0x18f0).ok()?);
        let tmp = game_heap::new(m, SIZE).ok().filter(|&p| p != 0)?;
        if m.write(tmp, &command_bytes(m.at(TABLE), key, overlord)).is_err() {
            let _ = game_heap::delete(m, tmp, SIZE);
            return None;
        }
        let written = crate::commands::text(m, tmp).ok();
        m.call(m.vslot(tmp, 0).ok()?, &[tmp, 1]).ok()?;
        DialogCommandBuild::Post(NativeCommand::from_written(m, &written?).ok()?)
    } else {
        DialogCommandBuild::ExecutedDirect
    };
    REMOVE.call(m, [ctx.world.addr(), key.subject.0 as usize]).ok()?;
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn succession_matches_both_indices_and_preserves_command_tag_order() {
        let key = SuccessionWarKey { actor: Tag(3 << 32), subject: Tag(4 << 32) };
        assert!(key.matches(Tag(key.actor.0 | 1), key.subject));
        assert!(!key.matches(key.subject, key.actor));
        let bytes = command_bytes(1, key, Tag(9));
        assert_eq!(&bytes[0x50..0x58], &key.subject.0.to_le_bytes());
        assert_eq!(&bytes[0x58..0x60], &9u64.to_le_bytes());
        assert_eq!(&bytes[0x60..], &key.actor.0.to_le_bytes());
    }
}
