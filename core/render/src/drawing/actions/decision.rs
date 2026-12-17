//! The view makes a row once and can leave it in place across many days.
//! Its country's current random seed is then the wrong seed for this order.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    hooks::Call,
    memory::Memory,
    objects::{
        campaign::{
            functions::{SCOPE, SCOPE_DESTROY},
            globals::DECISIONS,
            Tag,
        },
        World,
    },
    points::{GameFunction, Point},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, Weak},
};

const DEFINITION: usize = 0x2f0;
const ROW_SCOPE: usize = 0x300;
const KEY: usize = 0x10;
const ROOT: usize = 0x10;
const FROM: usize = 0x18;
const PREV: usize = 0x20;
const PROVINCE: usize = 0x28;
const COUNTRY: usize = 0x2c;
const FLAGS: usize = 0x34;
const SEED: usize = 0x38;
const EXTRA: usize = 0x44;
const VECTORS: [usize; 3] = [0x68, 0x80, 0x98];
const SCOPE_SIZE: usize = 0xd0;
const FIND: GameFunction<2> = GameFunction::at(0x8e9f0);
const POST: GameFunction<3> = GameFunction::at(0x488050);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(0x1062710, "48 89 5c 24 18 4c 89 4c 24 20 48 89 54 24 10", "build a decision row", 6, Some(begin), Some(built)),
        Point::observe(0x1062ef0, "48 89 5c 24 08 57 48 83 ec 20", "destroy a decision row", 2, Some(retire), None),
        Point::replace_hook(0x1063660, "40 53 48 83 ec 20", "take a decision", &TAKE),
        Point::keep(0x106366e, "48 8b 93 f0 02 00 00 4c 8d 83 00 03 00 00 48 83 c4 20 5b e9 ca 49 42 ff", "the row's decision and scope")
            .uses(&[DEFINITION, ROW_SCOPE]),
        Point::keep(POST, "48 85 d2 0f 84 03 01 00 00 48 89 5c 24 10 48 89 6c 24 18", "post a decision"),
        Point::keep(0x4880a4, "48 8d 57 10 c7 40 08 65 01 00 00", "decision key").uses(&[KEY]),
        Point::keep(0x488130, "48 8d 4b 70 48 8b d6 e8 64 75 c4 ff 90 48 8b d3 48 8b cd e8 88 21 04 01", "copy the scope and submit the decision"),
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
            .uses(&[SEED, SCOPE_SIZE]),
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

struct Order {
    key: Vec<u8>,
    scope: CountryScope,
}

#[derive(Default)]
struct Rows {
    generation: usize,
    entries: BTreeMap<usize, Arc<Order>>,
}

static ROWS: Mutex<Rows> = Mutex::new(Rows { generation: 0, entries: BTreeMap::new() });

fn begin(call: &mut Call) {
    let mut rows = ROWS.lock().unwrap();
    rows.entries.remove(&call.arg(0));
    call.set_state(rows.generation);
}

fn built(call: &mut Call) {
    // A nested world reset can retire the row while its constructor runs.
    // Check the generation before following even the returned pointer.
    if !super::super::on_main() || call.state() != ROWS.lock().unwrap().generation {
        return;
    }
    let Some(row) = call.result().filter(|&row| row != 0 && row == call.arg(0)) else { return };
    let binding = match bind(&call.memory(), row) {
        Ok(Some(binding)) => binding,
        Ok(None) => return,
        Err(e) => {
            log_once!("drawing: decision row unavailable: {e}");
            return;
        }
    };
    let mut rows = ROWS.lock().unwrap();
    if call.state() == rows.generation && rows.entries.len() < 10_000 {
        rows.entries.insert(row, binding);
    }
}

fn retire(call: &mut Call) {
    ROWS.lock().unwrap().entries.remove(&call.arg(0));
}

pub(super) fn reset() {
    ROWS.lock().unwrap().reset();
}

fn player(m: &Memory) -> Result<Option<Tag>> {
    let Some(world) = World::current(m)? else { return Ok(None) };
    if world.clearing(m)? || world.multiplayer(m)? != 0 || world.map_manager(m)?.is_none() {
        return Ok(None);
    }
    let tag = world.player(m)?;
    Ok(tag.normal().then_some(tag))
}

fn bind(m: &Memory, row: usize) -> Result<Option<Arc<Order>>> {
    let Some(order) = read_row(m, row)? else { return Ok(None) };
    Ok((player(m)? == Some(order.scope.country)).then(|| Arc::new(order)))
}

fn read_row(m: &Memory, row: usize) -> Result<Option<Order>> {
    let Some(scope) = CountryScope::read(m, row + ROW_SCOPE)? else { return Ok(None) };
    let definition = m.ptr(row + DEFINITION)?;
    if definition == 0 || m.u64(definition + KEY + game_string::SIZE)? > 512 {
        return Ok(None);
    }
    let key = game_string::read(m, definition + KEY)?;
    if key.is_empty() || key.contains(&0) {
        return Ok(None);
    }
    Ok(Some(Order { key, scope }))
}

replace_hook! {
    TAKE(ctx) => {
        if super::take_decision(ctx.rcx) { Replace::Return } else { Replace::Original }
    }
}

/// The callback identifies one still-bound row. The tooltip can use the
/// random cursors without changing the seed copied by the command.
pub(super) fn lookup(row: usize) -> Result<Option<Decision>> {
    let decision = ROWS.lock().unwrap().lookup(row);
    #[cfg(feature = "dev")]
    if let Some(Decision(order)) = &decision {
        // Compare with the exact inputs the original listener would use
        // after a hover or list update. Never pass the row to submit.
        let bound = order.upgrade().ok_or("decision row retired before comparison")?;
        let current = read_row(&eu4_harmony_core_native::hooked_memory(), row)?;
        if current.is_none_or(|value| value.scope != bound.scope || value.key != bound.key) {
            return Err("decision changed since binding".into());
        }
        log!("drawing: matched decision {} with native row, seed {}", String::from_utf8_lossy(&bound.key), bound.scope.seed);
    }
    Ok(decision)
}

impl Rows {
    fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.entries.clear();
    }

    fn lookup(&self, row: usize) -> Option<Decision> {
        self.entries.get(&row).map(|order| Decision(Arc::downgrade(order)))
    }
}

/// Rebuilding even at the same address revokes the old order.
pub(super) struct Decision(Weak<Order>);

impl Decision {
    pub(super) fn submit(self, m: &Memory) -> Result<()> {
        let order = self.0.upgrade().ok_or("decision row retired")?;
        let database = m.ptr(m.at(DECISIONS))?;
        if database == 0 || player(m)? != Some(order.scope.country) {
            return Err("decision owner changed".into());
        }
        let definition = resolve(m, database, &order.key)?;
        if definition == 0 {
            return Err("decision no longer exists".into());
        }
        // 0x488050 copies the scope before it posts. The native command
        // still checks allow and potential at execution, in that order.
        let mut storage = [0u64; SCOPE_SIZE / 8];
        let scope = storage.as_mut_ptr() as usize;
        SCOPE.call(m, [scope, order.scope.country.0 as usize, 0, order.scope.seed as usize])?;
        let posted = POST.call(m, [database, definition, scope]);
        SCOPE_DESTROY.call(m, [scope])?;
        posted?;
        #[cfg(feature = "dev")]
        log!("drawing: submitted decision {}", String::from_utf8_lossy(&order.key));
        Ok(())
    }
}

fn resolve(m: &Memory, database: usize, key: &[u8]) -> Result<usize> {
    let mut string = game_string::empty();
    let at = string.as_mut_ptr() as usize;
    if key.len() <= game_string::INLINE {
        // SAFETY: empty() initializes a live inline string with capacity 15.
        unsafe { game_string::set_inline(string.as_mut_ptr().cast(), key) };
        return FIND.call(m, [database, at]);
    }
    game_string::append_checked(m, at, key)?;
    let found = FIND.call(m, [database, at]);
    game_string::destroy_checked(m, at)?;
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::campaign::globals::WORLD,
        points::register_checked,
        test_image::{Image, Object},
    };
    use std::cell::RefCell;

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
        let row = entry().u32(ROW_SCOPE + 0x3c, 55).u32(ROW_SCOPE + 0x40, 88);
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

    #[derive(Debug, PartialEq, Eq)]
    enum CallRecord {
        Find(Vec<u8>),
        Make { country: u64, province: u32, seed: u32 },
        Post,
        Destroy,
    }

    thread_local! {
        static CALLS: RefCell<Vec<CallRecord>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn find(database: usize, key: usize) -> usize {
        let key = unsafe { game_string::text(key as *const u8) }.to_vec();
        CALLS.with_borrow_mut(|calls| calls.push(CallRecord::Find(key)));
        database - 1
    }

    extern "C" fn make(scope: usize, country: u64, province: u32, seed: u32) -> usize {
        CALLS.with_borrow_mut(|calls| calls.push(CallRecord::Make { country, province, seed }));
        scope
    }

    extern "C" fn post(_: usize, _: usize, _: usize) {
        CALLS.with_borrow_mut(|calls| calls.push(CallRecord::Post));
    }

    extern "C" fn destroy(_: usize) {
        CALLS.with_borrow_mut(|calls| calls.push(CallRecord::Destroy));
    }

    #[test]
    fn the_native_listener_submits_each_valid_order_once_without_the_row() {
        register_checked(&crate::drawing::tests::declared());
        let world = Object::new(World::CLEARING + 1).u64(World::PLAYER, TAG).u64(World::MAP_MANAGER, 1);
        let image = Image::new();
        image
            .u64(WORLD, world.at() as u64)
            .u64(DECISIONS, 2)
            .function(FIND.rva(), find as *const ())
            .function(SCOPE.rva(), make as *const ())
            .function(POST.rva(), post as *const ())
            .function(SCOPE_DESTROY.rva(), destroy as *const ());
        let m = image.memory();
        let row = entry();
        let address = row.at();
        let mut rows = Rows::default();
        let bind_row = || bind(m, address).unwrap().unwrap();
        rows.entries.insert(address, bind_row());
        let click = |rows: &Rows| rows.lookup(address).unwrap();
        let retired = click(&rows);
        rows.entries.insert(address, bind_row());
        assert!(retired.submit(m).is_err());
        let prior_world = click(&rows);
        rows.reset();
        assert!(rows.lookup(address).is_none());
        rows.entries.insert(address, bind_row());
        assert!(prior_world.submit(m).is_err());
        world.set(World::PLAYER, &(TAG + 1).to_le_bytes());
        assert!(click(&rows).submit(m).is_err());
        world.set(World::PLAYER, &TAG.to_le_bytes());
        world.set(World::MULTIPLAYER, &1i32.to_le_bytes());
        assert!(bind(m, address).unwrap().is_none());
        world.set(World::MULTIPLAYER, &0i32.to_le_bytes());
        image.u64(DECISIONS, 1);
        assert!(click(&rows).submit(m).is_err());
        assert_eq!(CALLS.take(), [CallRecord::Find(b"qa_click".to_vec())]);
        image.u64(DECISIONS, 2);
        let order = click(&rows);
        drop(row);
        order.submit(m).unwrap();
        assert_eq!(
            CALLS.take(),
            [CallRecord::Find(b"qa_click".to_vec()), CallRecord::Make { country: TAG, province: 0, seed: RANDOM }, CallRecord::Post, CallRecord::Destroy,]
        );
    }
}
