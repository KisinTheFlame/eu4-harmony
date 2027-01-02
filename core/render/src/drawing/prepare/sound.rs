//! Keep the game's sampling cadence, camera projection, terrain weights and
//! audio mixer. Only the viewer and the two province tests need a publication.
use crate::drawing::{
    map::SHAPES,
    on_main, panels,
    publication::{ProvinceId, ProvinceStateFlags, ProvinceVisibility},
    IDLER_MAP, SETTINGS,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    hooked_memory,
    memory::Memory,
    objects::{campaign::globals::WORLD, InGameIdler, Province, ProvinceGeometry},
    points::{GameFunction, Point},
};
use std::cell::Cell;

const MASTER_VOLUME: usize = 0xb4;
const VOLUME_FLOOR: usize = 0x1dc19d8;
const IDLER_SOUND: usize = 0x5a0;
const AMBIENT: GameFunction<3> = GameFunction::at(0x6e7a50);

pub(in crate::drawing) fn ambient(m: &Memory, idler: usize) -> Result<()> {
    if !on_main() || (panels::uses_ordered_inputs() && panels::with_active_lease(|_| ()).is_none()) {
        return Ok(());
    }
    let settings = m.ptr(m.at(SETTINGS))?;
    let volume = f32::from_bits(m.u32(settings + MASTER_VOLUME)?);
    let floor = f32::from_bits(m.u32(m.at(VOLUME_FLOOR))?);
    if volume > floor {
        let map = m.ptr(idler + IDLER_MAP)?;
        let camera = m.ptr(idler + InGameIdler::CAMERA)?;
        AMBIENT.call(m, [idler + IDLER_SOUND, map, camera])?;
    }
    Ok(())
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x8185f6, "0f 2f 05 db 93 5a 01", "the ambient sound's volume floor").uses(&[VOLUME_FLOOR]),
        Point::keep(0x8185ff, "49 8d 8f a0 05 00 00 4d 8b 87 00 12 00 00 49 8b 97 c0 11 00 00 e8 37 f4 ec ff", "the ambient sound's inputs").uses(&[
            IDLER_SOUND,
            InGameIdler::CAMERA,
            IDLER_MAP,
        ]),
        Point::keep(AMBIENT, "48 8b c4 4c 89 40 18 48 89 50 10 48 89 48 08 55 53 56 57", "the ambient sound"),
        Point::mid_hook(0x6e7ac2, "48 8b 1d af 83 c5 01", "the world for the ambient sound's viewer", &VIEWER).uses(&[WORLD]),
        Point::keep(0x6e7ac9, "80 bb 66 1e 00 00 07 75 12", "select the native sound viewer"),
        Point::keep(0x6e7aeb, "0f 57 c0 f3 0f 7f 44 24 30", "begin the ambient sound's camera samples"),
        Point::mid_hook(0x6e802c, "4d 03 8b c0 06 00 00 0f 84 a5 00 00 00", "resolve a terrain sample's geometry", &SAMPLE).uses(&[SHAPES]),
        Point::keep(0x6e8039, "4d 8b 51 38 41 f6 82 59 09 00 00 10", "native sound discovery test").uses(&[Province::FOGGED]),
        Point::keep(0x6e8082, "49 8b 51 30 48 85 d2 74 53", "accumulate a discovered terrain sample").uses(&[ProvinceGeometry::TERRAIN_TYPE]),
        Point::mid_hook(0x6e80d1, "41 39 ba 80 05 00 00 7c 04", "test positive winter severity for sound", &WINTER).uses(&[Province::WINTER_SEVERITY]),
        Point::keep(0x6e80da, "ff 44 95 b0", "count a winter sample"),
        Point::keep(0x6e80de, "48 8b 48 10 48 8b c1", "advance to the next sound sample"),
    ]
}

// Every path into the sample loop passes VIEWER once. Latch its decision
// through the loop so revoking a lease can only silence samples, never
// reinterpret a published winter bit as a native province address.
thread_local! {
    static PUBLISHED: Cell<bool> = const { Cell::new(false) };
}

mid_hook! {
    VIEWER(ctx) -> Native = 0x6e7ac9, Published = 0x6e7aeb => {
        PUBLISHED.set(on_main() && panels::uses_ordered_inputs());
        if PUBLISHED.get() {
            return Exit::Published;
        }
        ctx.rbx = unsafe { *(hooked_memory().at(WORLD) as *const usize) };
        Exit::Native
    }
}

/// A missing or undiscovered sample contributes to neither terrain nor winter.
fn published_winter(m: &Memory, shape: ProvinceGeometry) -> Option<bool> {
    let id = ProvinceId::new(shape.id(m).ok()? as u32)?;
    panels::with_active_lease(|lease| {
        let province = lease.provinces().get(id)?;
        (province.visibility != ProvinceVisibility::TerraIncognita).then(|| province.state_flags.contains(ProvinceStateFlags::HAS_WINTER))
    })?
}

mid_hook! {
    SAMPLE(ctx) -> Native = 0x6e8039, Terrain = 0x6e8082, Next = 0x6e80de => {
        ctx.r9 = ctx.r9.wrapping_add(unsafe { *((ctx.r11 + SHAPES) as *const usize) });
        let Some(shape) = ProvinceGeometry::from_addr(ctx.r9) else { return Exit::Next };
        if !PUBLISHED.get() {
            return Exit::Native;
        }
        let Some(winter) = published_winter(&hooked_memory(), shape) else { return Exit::Next };
        // The terrain code preserves R10 until the winter comparison.
        ctx.r10 = usize::from(winter);
        Exit::Terrain
    }
}

mid_hook! {
    WINTER(ctx) -> Count = 0x6e80da, Next = 0x6e80de => {
        let winter = if PUBLISHED.get() {
            ctx.r10 != 0
        } else {
            unsafe { *((ctx.r10 + Province::WINTER_SEVERITY) as *const i32) >= ctx.rdi as i32 }
        };
        if winter { Exit::Count } else { Exit::Next }
    }
}

#[test]
fn sound_uses_geometry_and_the_active_viewers_discovery_and_winter() {
    use crate::drawing::publication::{ContentKey, ProvinceSummary, Revision, SessionId, Viewer};
    use eu4_harmony_core_native::{
        objects::campaign::Tag,
        test_image::{Image, Object},
    };
    let _guard = panels::test_publication_lock();
    let bus = panels::world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
    let summary = |index, visibility, flags| ProvinceSummary {
        displayable_siege: None,
        id: ProvinceId::new(index).unwrap(),
        owner: None,
        controller: None,
        base_tax_milli: 0,
        base_production_milli: 0,
        base_manpower_milli: 0,
        culture: ContentKey::default(),
        state_flags: ProvinceStateFlags::from_bits(flags),
        visibility,
    };
    bus.publish_initial(Revision::new(1), |builder| {
        builder.fill_provinces([
            summary(1, ProvinceVisibility::Visible, ProvinceStateFlags::OCCUPIED),
            summary(2, ProvinceVisibility::Fogged, ProvinceStateFlags::HAS_WINTER),
            summary(3, ProvinceVisibility::TerraIncognita, ProvinceStateFlags::HAS_WINTER),
        ])?;
        Ok(())
    })
    .unwrap();
    let image = Image::new();
    let m = image.memory();
    let geometry = Object::new(ProvinceGeometry::ID + 4);
    let shape = ProvinceGeometry::from_addr(geometry.at()).unwrap();
    let sample = |id: i32| {
        geometry.set(ProvinceGeometry::ID, &id.to_le_bytes());
        published_winter(m, shape)
    };
    assert_eq!(sample(2), None);
    let _pass = panels::GuiPassGuard::enter(m, None);
    assert_eq!(sample(1), Some(false));
    assert_eq!(sample(2), Some(true));
    assert_eq!(sample(3), None);
    assert_eq!(sample(4), None);
    assert_eq!(sample(-1), None);
    bus.reset_world(true);
    assert_eq!(sample(2), None);
}
