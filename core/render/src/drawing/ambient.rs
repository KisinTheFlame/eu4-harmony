//! The game's ambient update owns the instances, including their clocks,
//! destruction and attached effects. Visit off-screen buckets in that same
//! update so a later camera change only needs the frozen bounds and meshes.
use super::{icons::province::Frustum, meshes::MANAGER};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::Camera,
    points::{GameFunction, Point},
};
use std::collections::HashMap;

const INSTANCES: usize = 0x4a0;
const ENTITY: usize = 8;
const BUCKET: usize = 0x20;
const VISIBLE: usize = 0x30;
const MAX_CORNER: usize = 0xc;
const OBJECT_TYPE: usize = 0x58;
const ALWAYS_VISIBLE: usize = 0x84;
const LIMIT: usize = 0x80;
const INSTANCE_SIZE: usize = 0x28;
const TYPE_NAME: usize = 0x10;
const LOOKUP: GameFunction<2> = GameFunction::at(0x14fa230);
const CHILDREN: usize = 0x130;
const STATES: usize = 0x110;
const STATE_SIZE: usize = 0x278;
const RANDOM_OFFSET: usize = 0x220;
const EVENTS: usize = 0x240;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(
            0x10a8247,
            "49 8b 44 24 20 80 b8 78 07 00 00 00 74 12 80 b8 78 06 00 00 00 74 09 4c 8d a8 48 02 00 00",
            "the camera's left world-wrap view",
        )
        .uses(&[Camera::WRAPS, Camera::LEFT_WRAP_ACTIVE, Camera::LEFT_WRAP_VIEW]),
        Point::keep(
            0x10a8272,
            "49 8b 44 24 20 80 b8 78 07 00 00 00 0f 84 fe 02 00 00 80 b8 79 06 00 00 00 0f 84 f1 02 00 00 4c 8d a8 60 04 00 00",
            "the camera's right world-wrap view",
        )
        .uses(&[Camera::WRAPS, Camera::RIGHT_WRAP_ACTIVE, Camera::RIGHT_WRAP_VIEW]),
        Point::keep(0x10a82b9, "48 8d 57 f4 0f 2f d7", "minimum corner precedes the maximum corner").uses(const { &[MAX_CORNER.wrapping_neg()] }),
        Point::keep(0x10a8475, "f3 0f 59 73 fc f3 44 0f 59 43 f8 f3 41 0f 58 f0 f3 0f 59 03 f3 0f 58 f0 f3 0f 58 73 04 0f 2f f7 0f 87 da 00 00 00 49 ff c6 48 83 c3 10 49 83 fe 04 0f 8c f6 fd ff ff", "test ambient bounds against four planes in province projection order"),
        Point::keep(0x10a8596, "84 c0 0f 85 0e ff ff ff", "an override makes the bucket visible"),
        Point::mid_hook(0x10a859e, "88 47 24 eb 41", "retain the visibility of an off-screen bucket while preparing its objects", &OFF_SCREEN).uses(&[VISIBLE - MAX_CORNER]),
        Point::keep(0x10a85e4, "48 8b 9d 38 01 00 00 48 83 c7 38", "advance to the next bucket"),
        Point::keep(0x10a84b0, "4c 8d 77 f4 49 8b 46 20 49 2b 46 18 48 c1 f8 03", "start the bucket's native object loop").uses(const { &[MAX_CORNER.wrapping_neg()] }),
        Point::keep(0x10a84e0, "49 8b 46 18 48 8b 0c d8 48 8b 41 58 48 85 c0 74 16", "load the ambient object type").uses(&[OBJECT_TYPE]),
        Point::keep(0x10a84f1, "8b 90 80 00 00 00 85 d2 7e 0c 39 90 88 00 00 00 0f 8f ca 00 00 00", "check the type's active count against its limit").uses(&[LIMIT]),
        Point::keep(0x10a8507, "80 79 60 00 0f 85 c0 00 00 00 80 79 68 00 0f 85 b6 00 00 00", "skip spawned and hidden objects"),
        Point::keep(0x10a851b, "40 84 ff 75 0d 40 38 b8 84 00 00 00 0f 84 a4 00 00 00", "ambient objects must be enabled or always visible").uses(&[ALWAYS_VISIBLE]),
        Point::mid_hook(0x10a852d, "b9 28 00 00 00", "leave limited and effectful objects on their original activation path", &SPAWN).uses(&[INSTANCE_SIZE]),
        Point::keep(0x10a8532, "e8 9d ad 98 00", "allocate an ambient instance"),
        Point::keep(0x10a85d1, "48 ff c3 49 3b df 0f 8c 03 ff ff ff", "advance to the next object"),
        Point::keep(0x10a8609, "49 8b b4 24 a8 04 00 00 49 2b b4 24 a0 04 00 00", "ambient instance vector").uses(&[INSTANCES, INSTANCES + 8]),
        Point::keep(0x10a865f, "4c 8b 43 08 4d 85 c0 74 29", "an ambient instance's entity pointer").uses(&[ENTITY]),
        Point::keep(0x10a8691, "4c 8b 0b 45 38 79 68", "the source object of an ambient instance"),
        Point::keep(0x10a87a4, "48 8b 43 20 0f b6 50 30 49 8b c8 e8 9c 3d 45 00", "set entity visibility from its bucket").uses(&[BUCKET, VISIBLE]),
        Point::keep(0xe14d66, "48 8d 57 10 48 8b 0d a7 47 53 01 e8 ba 54 6e 00", "look up the ambient entity by name").uses(&[TYPE_NAME, MANAGER]),
        Point::keep(LOOKUP, "48 89 5c 24 08 57 48 83 ec 30 48 83 7a 18 10", "find an entity definition"),
        Point::keep(0x14fa47a, "48 8b 86 38 01 00 00 48 2b 86 30 01 00 00", "entity attachment choices").uses(&[CHILDREN, CHILDREN + 8]),
        Point::keep(0x14fbc91, "4c 8b 90 10 01 00 00 4c 8b 88 18 01 00 00", "entity states").uses(&[STATES, STATES + 8]),
        Point::keep(0x14fbcc2, "48 69 c8 78 02 00 00", "entity state stride").uses(&[STATE_SIZE]),
        Point::keep(0x14f14ba, "f3 0f 10 87 20 02 00 00 0f 2f c1", "random animation offset").uses(&[RANDOM_OFFSET]),
        Point::keep(0x14f632b, "48 8b 82 48 02 00 00 48 2b 82 40 02 00 00", "animation event list").uses(&[EVENTS, EVENTS + 8]),
    ]
}

mid_hook! {
    OFF_SCREEN(ctx) -> Next = 0x10a85e4, Objects = 0x10a84b0 => {
        // Only reached for AL == 0. Keep the original visibility for
        // the native entity update, including its particle side effects.
        unsafe { *((ctx.rdi + VISIBLE - MAX_CORNER) as *mut u8) = 0 };
        if super::on_main() && super::recording_icons() { Exit::Objects } else { Exit::Next }
    }
}

mid_hook! {
    SPAWN(ctx) -> Allocate = 0x10a8532, Skip = 0x10a85d1 => {
        // RAX still holds the ambient type. Original spawns always have
        // a visible bucket and take the unmodified allocation path.
        if unsafe { *((ctx.r14 + VISIBLE) as *const u8) } == 0 &&
            !can_prepare(&eu4_harmony_core_native::hooked_memory(), ctx.rax).unwrap_or(false) {
            return Exit::Skip;
        }
        ctx.rcx = INSTANCE_SIZE;
        Exit::Allocate
    }
}

fn can_prepare(m: &Memory, kind: usize) -> Result<bool> {
    // A hidden instance still counts toward its type's limit. Early creation
    // of a weighted state or attachment can also take a random draw away
    // from the next visible entity. Restrict eager creation to simple types.
    if kind == 0 || m.i32(kind + LIMIT)? > 0 {
        return Ok(false);
    }
    let definition = LOOKUP.call(m, [m.ptr(m.at(MANAGER))?, kind + TYPE_NAME])?;
    simple_definition(m, definition)
}

fn simple_definition(m: &Memory, definition: usize) -> Result<bool> {
    if definition == 0 || m.ptr(definition + CHILDREN)? != m.ptr(definition + CHILDREN + 8)? {
        return Ok(false);
    }
    let first = m.ptr(definition + STATES)?;
    let end = m.ptr(definition + STATES + 8)?;
    Ok(first == end
        || (first != 0
            && end.checked_sub(first) == Some(STATE_SIZE)
            && f32::from_bits(m.u32(first + RANDOM_OFFSET)?) <= 0.0
            && m.ptr(first + EVENTS)? == m.ptr(first + EVENTS + 8)?))
}

// Only the producer uses entity pointers. A submitted mesh carries the
// bounds by value, independent of the instance released at the next update.
pub(super) struct Buckets(HashMap<usize, Bucket>);

impl Buckets {
    pub(super) fn capture(m: &Memory, map: usize) -> Result<Self> {
        let instances = containers::pointers(m, map + INSTANCES, containers::MOST)?;
        let mut by_entity = HashMap::with_capacity(instances.len());
        for instance in instances {
            let entity = m.ptr(instance + ENTITY)?;
            if entity == 0 || m.u8(m.ptr(m.ptr(instance)? + OBJECT_TYPE)? + ALWAYS_VISIBLE)? != 0 {
                // The frame and canals only need the entity's own frustum test.
                continue;
            }
            let bucket = m.ptr(instance + BUCKET)?;
            let mut bytes = [0; MAX_CORNER * 2];
            m.read_into(bucket, &mut bytes)?;
            let corner = |base| {
                std::array::from_fn(|i| {
                    let start = base + i * 4;
                    f32::from_le_bytes(bytes[start..start + 4].try_into().unwrap())
                })
            };
            by_entity.insert(entity, Bucket { min: corner(0), max: corner(MAX_CORNER) });
        }
        Ok(Self(by_entity))
    }

    pub(super) fn get(&self, entity: usize) -> Option<Bucket> {
        self.0.get(&entity).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bucket {
    min: [f32; 3],
    max: [f32; 3],
}

impl Bucket {
    pub(super) fn intersects<'a>(&self, mut views: impl Iterator<Item = &'a Frustum>) -> bool {
        views.any(|view| view.intersects_box(self.min, self.max))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    #[test]
    fn only_unlimited_static_or_single_plain_states_can_be_created_off_screen() {
        let m = Memory { base: 0 };
        let limited = Object::new(LIMIT + 4).i32(LIMIT, 1);
        assert!(!can_prepare(&m, limited.at()).unwrap());
        assert!(!simple_definition(&m, 0).unwrap());
        let empty = Object::new(CHILDREN + 16);
        assert!(simple_definition(&m, empty.at()).unwrap());
        let attached = empty.vector(CHILDREN, &[1]);
        assert!(!simple_definition(&m, attached.at()).unwrap());
        let state = Object::new(STATE_SIZE);
        let one = Object::new(CHILDREN + 16).u64(STATES, state.at() as u64).u64(STATES + 8, (state.at() + STATE_SIZE) as u64);
        assert!(simple_definition(&m, one.at()).unwrap());
        state.set(RANDOM_OFFSET, &0.5f32.to_le_bytes());
        assert!(!simple_definition(&m, one.at()).unwrap());
        state.set(RANDOM_OFFSET, &0f32.to_le_bytes());
        state.set(EVENTS + 8, &1u64.to_le_bytes());
        assert!(!simple_definition(&m, one.at()).unwrap());
        state.set(EVENTS + 8, &0u64.to_le_bytes());
        one.set(STATES + 8, &((state.at() + STATE_SIZE * 2) as u64).to_le_bytes());
        assert!(!simple_definition(&m, one.at()).unwrap());
    }

    #[test]
    fn a_frozen_bucket_can_enter_and_leave_either_wrap_after_native_retirement() {
        let buckets = {
            let instance = |entity, always| {
                let kind = Object::new(ALWAYS_VISIBLE + 1).u8(ALWAYS_VISIBLE, always);
                let object = Object::new(OBJECT_TYPE + 8).points_to(OBJECT_TYPE, kind);
                let bounds = Object::new(0x38).u32(0, 100f32.to_bits()).u32(MAX_CORNER, 140f32.to_bits());
                Object::new(INSTANCE_SIZE).points_to(0, object).u64(ENTITY, entity).points_to(BUCKET, bounds)
            };
            let local = instance(1, 0);
            let frame = instance(2, 1);
            let missing = instance(0, 0);
            let map = Object::new(INSTANCES + 16).vector(INSTANCES, &[local.at() as u64, frame.at() as u64, missing.at() as u64]);
            Buckets::capture(&Memory { base: 0 }, map.at()).unwrap()
        };
        assert_eq!(buckets.get(0), None);
        assert_eq!(buckets.get(2), None);
        let local = buckets.get(1).unwrap();
        let mut left = Frustum::default();
        left.planes[3] = [1., 0., 0., -100.];
        let mut right = Frustum::default();
        right.planes[0] = [-1., 0., 0., 140.];
        let mut main = left;
        main.planes[3][3] = -99.;
        assert!(!local.intersects([&main].into_iter()));
        assert!(local.intersects([&main, &left].into_iter()));
        assert!(local.intersects([&main, &right].into_iter()));
        right.planes[0][3] = 141.;
        assert!(!local.intersects([&main, &right].into_iter()));
    }
}
