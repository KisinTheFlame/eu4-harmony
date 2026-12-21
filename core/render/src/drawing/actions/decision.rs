//! The view makes a row once and can leave it in place across many days.
//! Its country's current random seed is then the wrong seed for this order.
use super::{panels, Binding, BoundAction, DisplayedObjectId, HostWindowId, Receiver, Target};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    hooks::Call,
    memory::Memory,
    objects::{
        campaign::Tag,
        world::{
            decision::{ALLOW, COMMAND_SCOPE, KEY, POTENTIAL},
            scope::{COUNTRY, EXTRA, FIRST_CURSOR, FLAGS, FROM, PREV, PROVINCE, ROOT, SECOND_CURSOR, SEED, SIZE as SCOPE_SIZE, VECTORS},
        },
    },
    points::{GameFunction, Point},
};
use eu4_harmony_core_world::commands::DecisionSeed;
use std::{collections::BTreeMap, sync::Mutex};

const DEFINITION: usize = 0x2f0;
const ROW_SCOPE: usize = 0x300;
const FIND: GameFunction<2> = GameFunction::at(0x8e9f0);
const POST: GameFunction<3> = GameFunction::at(0x488050);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(0x1062710, "48 89 5c 24 18 4c 89 4c 24 20 48 89 54 24 10", "build a decision row", 6, Some(begin), Some(built)),
        Point::mid_hook(0x1062b38, "48 8d 97 00 03 00 00", "remember the decision's select button", &SELECT).uses(&[ROW_SCOPE]),
        Point::keep(0x1062b3f, "e8 bc 56 b3 ff 49 8b 0f 4c 8b 81 80 00 00 00 0f b6 d0 49 8b cf 41 ff d0", "enable the decision button in r15"),
        Point::keep(0x1062b31, "48 81 c1 a8 00 00 00", "decision allow trigger").uses(&[ALLOW]),
        Point::keep(0x48782e, "48 8d 59 30 48 89 5c 24 60 48 8b cb e8 d1 1e 70 00 4c 8d 35 ca 07 7b 01 4c 89 33", "construct the decision potential trigger").uses(&[POTENTIAL]),
        Point::keep(0x48a76b, "48 8b 5e 38 48 63 46 44", "decision potential children").uses(&[POTENTIAL + 8, POTENTIAL + 0x14]),
        Point::observe(0x1062ef0, "48 89 5c 24 08 57 48 83 ec 20", "destroy a decision row", 2, Some(retire), None),
        Point::replace_hook(0x1063660, "40 53 48 83 ec 20", "take a decision", &TAKE),
        Point::keep(0x106366e, "48 8b 93 f0 02 00 00 4c 8d 83 00 03 00 00 48 83 c4 20 5b e9 ca 49 42 ff", "the row's decision and scope")
            .uses(&[DEFINITION, ROW_SCOPE]),
        Point::keep(POST, "48 85 d2 0f 84 03 01 00 00 48 89 5c 24 10 48 89 6c 24 18", "post a decision"),
        Point::keep(0x4880a4, "48 8d 57 10 c7 40 08 65 01 00 00", "decision key").uses(&[KEY]),
        Point::keep(0x488130, "48 8d 4b 70 48 8b d6 e8 64 75 c4 ff 90 48 8b d3 48 8b cd e8 88 21 04 01", "copy the scope and submit the decision").uses(&[COMMAND_SCOPE]),
        Point::keep(FIND, "48 89 5c 24 18 48 89 7c 24 20 41 56 48 83 ec 20 4c 8b 72 18", "look up a script definition by key"),
        Point::keep(0x48a705, "48 8d 51 70 48 8d 4c 24 20 e8 8d 4f c4 ff 90 e8 47 da ff ff 48 8d 53 50 48 8b c8 e8 cb 42 c0 ff", "decision command lookup"),
        Point::keep(0x945a7, "48 89 49 10 48 89 49 18 48 89 49 20 44 89 41 28 c7 41 34 01 00 00 00", "default scope links, province and flags")
            .uses(&[ROOT, FROM, PREV, PROVINCE, FLAGS]),
        Point::keep(0x945d7, "48 89 41 44 48 8b c1 48 89 51 4c 48 89 51 54 48 89 51 5c 48 89 51 68", "extra scope values and first vector")
            .uses(&[EXTRA]),
        Point::keep(0xcf736, "48 83 c1 68 48 83 c2 68 e8 ad 07 00 00 90 48 8d be 80 00 00 00 48 89 7c 24 68 48 8d 95 80 00 00 00 48 8b cf e8 e1 fd ff ff 90 48 8d 4f 18 48 8d 95 98 00 00 00 e8 d0 fd ff ff",
            "copy the three vectors in the scope").uses(&VECTORS),
        Point::keep(0xcf6e5, "48 8b 42 2c 48 89 41 2c", "copy the scope's country").uses(&[COUNTRY]),
        Point::keep(0xcf796, "8b 46 38 89 46 3c 89 46 40 48 8b 5d 10 48 3b dd 74 65 b9 d0 00 00 00", "scope copy resets both random cursors")
            .uses(&[SEED, FIRST_CURSOR, SECOND_CURSOR, SCOPE_SIZE]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CountryScope {
    country: Tag,
    seed: u32,
}

impl CountryScope {
    // Only accept scopes that the view's own constructor reproduces. The
    // tooltip can advance the cursors at +3c/+40. The command's scope copy
    // ignores both, sets both from +38, and ignores the padding at +64.
    fn read(m: &Memory, scope: usize) -> Result<Option<Self>> {
        let country = Tag(m.u64(scope + COUNTRY)?);
        if !country.normal() || m.u32(scope + PROVINCE)? != 0 || m.u32(scope + FLAGS)? != 1 {
            return Ok(None);
        }
        for link in [ROOT, FROM, PREV] {
            if m.ptr(scope + link)? != scope {
                return Ok(None);
            }
        }
        let mut extra = [0u8; 32];
        m.read_into(scope + EXTRA, &mut extra)?;
        if extra[..3] != *b"---" || extra[3..].iter().any(|&v| v != 0) {
            return Ok(None);
        }
        // Effect descriptions can clear the last vector without releasing
        // its storage. Both copy constructors ignore an empty vector.
        for offset in VECTORS {
            if m.ptr(scope + offset)? != m.ptr(scope + offset + 8)? {
                return Ok(None);
            }
        }
        Ok(Some(Self { country, seed: m.u32(scope + SEED)? }))
    }
}

#[derive(Default)]
struct Rows {
    generation: usize,
    entries: BTreeMap<HostWindowId, Receiver>,
    buttons: BTreeMap<HostWindowId, DisplayedObjectId>,
}

static ROWS: Mutex<Rows> = Mutex::new(Rows { generation: 0, entries: BTreeMap::new(), buttons: BTreeMap::new() });

fn begin(call: &mut Call) {
    let mut rows = ROWS.lock().unwrap();
    let row = HostWindowId::from_addr(call.arg(0));
    rows.entries.remove(&row);
    rows.buttons.remove(&row);
    call.set_state(rows.generation);
}

// The constructor takes this path only for select_button. The other
// receivers on a decision row toggle its notice or handle the info icon.
mid_hook! {
    SELECT(ctx) -> Check = 0x1062b3f => {
        ctx.rdx = ctx.rdi + ROW_SCOPE;
        if super::super::on_main() {
            let mut rows = ROWS.lock().unwrap();
            if rows.buttons.len() < 10_000 {
                rows.buttons.insert(HostWindowId::from_addr(ctx.rdi), DisplayedObjectId::from_addr(ctx.r15));
            }
        }
        Exit::Check
    }
}

fn built(call: &mut Call) {
    // A nested world reset can retire the row while its constructor runs.
    // Check the generation before following even the returned pointer.
    if !super::super::on_main() || call.state() != ROWS.lock().unwrap().generation {
        return;
    }
    let Some(row) = call.result().filter(|&row| row != 0 && row == call.arg(0)) else { return };
    let row = HostWindowId::from_addr(row);
    let Some(owner) = ROWS.lock().unwrap().buttons.remove(&row).filter(|o| !o.is_null()) else { return };
    let action = match bind(&call.memory(), row, owner) {
        Ok(Some(action)) => action,
        Ok(None) => return,
        Err(e) => {
            log_once!("drawing: decision row unavailable: {e}");
            return;
        }
    };
    let mut rows = ROWS.lock().unwrap();
    if call.state() == rows.generation && rows.entries.len() < 10_000 {
        rows.entries.insert(row, Receiver::publish(owner, action));
    }
}

fn retire(call: &mut Call) {
    let mut rows = ROWS.lock().unwrap();
    let row = HostWindowId::from_addr(call.arg(0));
    rows.entries.remove(&row);
    rows.buttons.remove(&row);
}

pub(super) fn reset() {
    let mut rows = ROWS.lock().unwrap();
    rows.generation = rows.generation.wrapping_add(1);
    rows.entries.clear();
    rows.buttons.clear();
}

pub(super) fn lookup(row: HostWindowId) -> Option<BoundAction> {
    ROWS.lock().unwrap().entries.get(&row).map(|r| r.action.clone())
}

fn bind(m: &Memory, row: HostWindowId, owner: DisplayedObjectId) -> Result<Option<BoundAction>> {
    let Some(root) = panels::ordered_root() else { return Ok(None) };
    let Some(scope) = CountryScope::read(m, row.addr() + ROW_SCOPE)? else { return Ok(None) };
    let definition = m.ptr(row.addr() + DEFINITION)?;
    if definition == 0 || m.u64(definition + KEY + game_string::SIZE)? > 512 {
        return Ok(None);
    }
    let key = game_string::read(m, definition + KEY)?;
    let Ok(decision_name) = panels::ScriptedName::try_from_bytes(key) else { return Ok(None) };
    if root.viewer.seen_as() != scope.country {
        return Ok(None);
    }
    let Some(binding) = Binding::new(owner, row, root) else { return Ok(None) };
    Ok(Some(BoundAction::new(Target::Decision { binding, actor: scope.country, decision_name, seed: DecisionSeed(scope.seed as i32) })))
}

replace_hook! {
    TAKE(ctx) => {
        if super::take_decision(HostWindowId::from_addr(ctx.rcx)) { Replace::Return } else { Replace::Original }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    const TAG: u64 = u64::from_le_bytes(*b"TUR\0\x04\0\0\x01");
    const RANDOM: u32 = 0xf123_4567;

    fn entry() -> Object {
        let row = Object::new(ROW_SCOPE + SCOPE_SIZE)
            .points_to(DEFINITION, Object::new(KEY + game_string::OBJECT).string(KEY, "qa_click"))
            .u64(ROW_SCOPE + COUNTRY, TAG)
            .u32(ROW_SCOPE + FLAGS, 1)
            .u32(ROW_SCOPE + SEED, RANDOM);
        row.set(ROW_SCOPE + EXTRA, b"---");
        for link in [ROOT, FROM, PREV] {
            row.set(ROW_SCOPE + link, &(row.at() + ROW_SCOPE).to_le_bytes());
        }
        row
    }

    #[test]
    fn the_command_copies_the_seed_even_after_a_tooltip_used_random_numbers() {
        let row = entry().u32(ROW_SCOPE + FIRST_CURSOR, 55).u32(ROW_SCOPE + SECOND_CURSOR, 88);
        let read = || CountryScope::read(&Memory { base: 0 }, row.at() + ROW_SCOPE).unwrap();
        assert_eq!(read(), Some(CountryScope { country: Tag(TAG), seed: RANDOM }));
        for offset in [ROOT, FROM, PREV, PROVINCE, FLAGS, EXTRA, EXTRA + 31, VECTORS[0], VECTORS[1], VECTORS[2]] {
            let address = row.at() + ROW_SCOPE + offset;
            let old = Memory { base: 0 }.u8(address).unwrap();
            row.set(ROW_SCOPE + offset, &[old ^ 1]);
            assert_eq!(read(), None, "non-default byte at {offset:#x}");
            row.set(ROW_SCOPE + offset, &[old]);
        }
        row.set(ROW_SCOPE + VECTORS[2], &128usize.to_le_bytes());
        row.set(ROW_SCOPE + VECTORS[2] + 8, &128usize.to_le_bytes());
        row.set(ROW_SCOPE + VECTORS[2] + 16, &168usize.to_le_bytes());
        assert_eq!(read(), Some(CountryScope { country: Tag(TAG), seed: RANDOM }));
    }

    #[test]
    fn rebound_rows_reject_the_old_press_without_revoking_an_admitted_decision() {
        use panels::{world_executor, SessionId, Viewer};
        let _guard = panels::test_publication_lock();
        let bus = world_executor();
        let row = entry();
        let m = Memory { base: 0 };
        let host = HostWindowId::from_addr(row.at());
        let owner = DisplayedObjectId::from_addr(55);
        assert!(bind(&m, host, owner).unwrap().is_none());
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(TAG))).unwrap();
        let build = || {
            let order = bind(&m, host, owner).unwrap().unwrap();
            ROWS.lock().unwrap().entries.insert(host, Receiver::publish(owner, order.clone()));
            order
        };
        let first = build();
        assert!(matches!(&first.target,Target::Decision{seed:DecisionSeed(s),decision_name,..} if *s==RANDOM as i32 && decision_name.as_bytes()==b"qa_click"));
        assert!(super::super::take_decision(host));
        assert!(!super::super::take_decision(HostWindowId::NONE));
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
        let press = bus.capture_press(first.lifetime());
        let ticket = first.enqueue_with_press(press).unwrap();
        assert_eq!(first.enqueue(), Err(super::super::Refusal::Duplicate));
        let next = build();
        assert_eq!(first.enqueue_with_press(press), Err(super::super::Refusal::Expired));
        assert_eq!(next.enqueue_with_press(press), Err(super::super::Refusal::Expired));
        assert_eq!(ticket.status(), super::super::Status::Pending);
        assert!(next.enqueue().is_ok());
        reset();
        assert_eq!(next.enqueue(), Err(super::super::Refusal::Expired));
    }
}
