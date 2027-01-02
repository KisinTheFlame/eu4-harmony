//! The marker pass has already resolved discovery, fog, movement and stack
//! representatives. Capture its surviving objects, never the province's
//! unit list. Only the camera tests belong to subsequent draws.
use super::records::{read, Span};
use crate::drawing::icons::province::{
    marker_provinces, Frustum, Province, CITY_SETTING, FIRST_ENTITY, MARKERS, MARKER_COUNT, MARKER_SIZE, MARKER_STATE, SELECTION, UNITS, UNIT_COUNT,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{containers::MOST, memory::Memory, objects::application::globals::SETTINGS, points::Point};
use std::collections::HashMap;

const CITIES: usize = 0x728;
const CITY_COUNT: usize = 5;
pub(in crate::drawing) const DETAIL_RANGE: usize = 0x233ea7c;
pub(in crate::drawing) const CAPITAL_HEIGHT: usize = 0x233ea54;
const CAPITAL: u32 = 10;
const DIRECT_OBJECT: usize = 0x20;
const DIRECT_SIZE: usize = 0x30;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x132351a, "44 0f b6 85 b8 01 00 00 ba 05 00 00 00 49 8d 8c 24 f8 13 00 00", "save marker activity in bit five").uses(&[MARKER_STATE]),
        Point::keep(0x132355a, "e9 41 c9 d8 ff", "set or clear the marker activity bit"),
        Point::keep(
            0x10a7f90,
            "48 8b 0f 48 85 c9 74 09 41 0f b6 d5 e8 af 45 45 00 48 83 c7 08 48 83 ee 01 75 e5",
            "apply province intersection only to the first group of entities",
        ),
        Point::keep(0x10a7b5e, "48 8b 05 83 42 38 01", "read map detail settings").uses(&[SETTINGS]),
        Point::keep(0x10a7b73, "f3 0f 10 35 01 6f 29 01 f3 0f 59 f6", "square the province detail distance").uses(&[DETAIL_RANGE]),
        Point::keep(
            0x10a7f04,
            "0f 2f f0 41 0f 97 c2 76 13 80 bc 24 68 01 00 00 00 74 09 45 84 ed 74 04 b1 01 eb 02 33 c9",
            "province detail distance, setting and intersection",
        ),
        Point::keep(0x10a8023, "49 8d b6 28 07 00 00 41 be 05 00 00 00", "five city entity lists").uses(&[CITIES, CITY_COUNT]),
        Point::keep(0x10a8040, "48 8b 46 08 48 2b 06 48 c1 f8 03", "count city entity pointers"),
        Point::keep(0x10a8060, "45 84 ed 74 08 84 db 74 04 b2 01 eb 02 33 d2 e8 dc 44 45 00", "city visibility follows the setting and intersection"),
        Point::keep(0x10a807c, "48 83 c6 18", "next city vector"),
        Point::keep(0x10a7fe0, "49 8b 86 88 02 00 00 48 8b 4c 07 20", "direct marker graphics object").uses(&[SELECTION, DIRECT_OBJECT]),
        Point::keep(0x10a7ff1, "48 8b 01 48 8b d5 ff 50 08", "test the direct object in the province view"),
        Point::keep(0x10a800d, "43 0f b6 54 fc 04 4c 8b c5 ff 50 78 48 83 c7 30", "submit each direct object once in the province view").uses(&[DIRECT_SIZE]),
        Point::keep(0x1329439, "45 39 1c d2 75 07", "match the direct record class"),
        Point::keep(0x13225c3, "ba 0a 00 00 00 49 8b cc e8 30 6e 00 00", "capital indicator class").uses(&[CAPITAL as usize]),
        Point::keep(0x13225af, "f3 0f 5e 05 9d c4 01 01 41 0f 28 f8 f3 0f 5f f8", "scale the capital indicator by camera height").uses(&[CAPITAL_HEIGHT]),
        Point::keep(
            0x13225fa,
            "f3 0f 10 0d 52 c4 01 01 f3 0f 59 0d 86 77 a7 00 f3 0f 10 41 04 0f b6 42 50 0f 2f c1 72 08",
            "hide a capital at three times its reference height",
        ),
        Point::keep(0x1d99d90, "00 00 40 40", "capital indicator height multiplier"),
        Point::keep(0x132266f, "0f 28 df 41 0f 28 d1 48 8d 55 a8 49 8b ce e8 be f9 27 00", "position a capital without rotation"),
    ]
}

#[derive(Clone, Copy)]
enum Kind {
    Inactive,
    Unit,
    Fixed,
    City { range_squared: f32 },
    Direct,
    Capital { height: f32 },
}

#[derive(Clone, Copy)]
pub(super) struct Owner {
    province: Province,
    kind: Kind,
}

impl Owner {
    pub(super) fn is_unit(&self) -> bool {
        matches!(self.kind, Kind::Unit)
    }

    pub(super) fn is_capital(&self) -> bool {
        matches!(self.kind, Kind::Capital { .. })
    }

    pub(super) fn visible(&self, views: &[Option<Frustum>; 3]) -> bool {
        match self.kind {
            Kind::Inactive => false,
            // The two calls to 0x14fc550 skip all 21 unit slots. A moving
            // representative may cross a plane before its province does.
            // Keep the entity's own visibility byte and sphere test.
            Kind::Unit => true,
            Kind::Fixed | Kind::City { .. } => {
                let p = self.province.project(views.iter().enumerate().filter_map(|(i, v)| Some((i, v.as_ref()?))));
                p.intersects
                    && match self.kind {
                        Kind::City { range_squared } => p.distance_squared < range_squared,
                        _ => true,
                    }
            }
            _ => self.view(views).is_some(),
        }
    }

    pub(super) fn view(&self, views: &[Option<Frustum>; 3]) -> Option<usize> {
        let index = self.province.choose(views.iter().enumerate().filter_map(|(i, v)| Some((i, v.as_ref()?))))?;
        let view = views[index].as_ref()?;
        match self.kind {
            Kind::Inactive => None,
            Kind::Capital { height } if view.eye[1] >= height * 3.0 => None,
            _ => Some(index),
        }
    }

    pub(super) fn transform(&self, view: &Frustum, mut transform: [u32; 16]) -> [u32; 16] {
        if let Kind::Capital { height } = self.kind {
            // 0x15a2040 starts from identity with zero yaw. Replace the
            // diagonal absolutely, preserving signed zeros and translation.
            let scale = (view.eye[1] / height).max(1.).to_bits();
            for i in [0, 5, 10] {
                transform[i] = scale;
            }
        }
        transform
    }
}

#[derive(Default)]
pub(super) struct Markers {
    pub(super) provinces: Vec<Province>,
    entities: HashMap<usize, Owner>,
    direct: Vec<(usize, Owner)>,
}

#[derive(Clone, Copy)]
struct Detail {
    gui_selection: bool,
    cities: bool,
    range_squared: f32,
    capital_height: f32,
}

const SLOT_COUNT: usize = (UNITS - FIRST_ENTITY) / size_of::<usize>() + UNIT_COUNT;
const _: () = assert!(FIRST_ENTITY + SLOT_COUNT * size_of::<usize>() == SELECTION);

impl Markers {
    pub(super) fn capture(m: &Memory, map: usize) -> Result<Self> {
        let provinces = marker_provinces();
        let count = m.u32(map + MARKER_COUNT)? as usize;
        if count != provinces.len() || count > MOST {
            return Err("incomplete province marker pass".into());
        }
        let base = m.ptr(map + MARKERS)?;
        let range = f32::from_bits(m.u32(m.at(DETAIL_RANGE))?);
        let detail = Detail {
            gui_selection: crate::drawing::panels::uses_ordered_inputs(),
            cities: m.u8(m.ptr(m.at(SETTINGS))? + CITY_SETTING)? != 0,
            range_squared: range * range,
            capital_height: f32::from_bits(m.u32(m.at(CAPITAL_HEIGHT))?),
        };
        let mut out = Self::default();
        for (index, &province) in provinces.iter().enumerate().skip(1) {
            out.province(m, base + index * MARKER_SIZE, province, detail)?;
        }
        out.provinces = provinces;
        Ok(out)
    }

    fn province(&mut self, m: &Memory, marker: usize, province: Province, detail: Detail) -> Result<()> {
        // An old entity left on an inactive marker must not fall through
        // to the unowned scenery path, even if it retains a visible byte.
        let active = m.u8(marker + MARKER_STATE)? & 0x20 != 0;
        let owner = |kind| Owner { province, kind: if active { kind } else { Kind::Inactive } };
        let mut slots = [0usize; SLOT_COUNT];
        let mut cities = [Span::default(); CITY_COUNT];
        let mut direct = Span::default();
        unsafe {
            read(m, marker + FIRST_ENTITY, &mut slots)?;
            read(m, marker + CITIES, &mut cities)?;
            read(m, marker + SELECTION, std::slice::from_mut(&mut direct))?;
        }
        for (i, &entity) in slots.iter().enumerate() {
            if entity != 0 {
                let kind = if i < SLOT_COUNT - UNIT_COUNT { Kind::Fixed } else { Kind::Unit };
                self.entities.insert(entity, owner(kind));
            }
        }
        let city = owner(if detail.cities { Kind::City { range_squared: detail.range_squared } } else { Kind::Inactive });
        for span in cities {
            let count = span.count::<usize>(MOST.saturating_sub(self.entities.len()))?;
            for i in (0..count).step_by(SLOT_COUNT) {
                let chunk = &mut slots[..(count - i).min(SLOT_COUNT)];
                unsafe {
                    read(m, span.start + i * size_of::<usize>(), chunk)?;
                }
                for &entity in chunk.iter() {
                    if entity != 0 {
                        self.entities.insert(entity, city);
                    }
                }
            }
        }
        if !active {
            return Ok(());
        }
        // Cleanup has already removed inactive records. Only read the class
        // and graphics object, never the class-dependent live key at +8.
        let count = direct.count::<[u8; DIRECT_SIZE]>(MOST - self.direct.len())?;
        for i in 0..count {
            let entry = direct.start + i * DIRECT_SIZE;
            let mesh = m.ptr(entry + DIRECT_OBJECT)?;
            if mesh != 0 {
                let kind = match m.u32(entry)? {
                    0..=5 if detail.gui_selection => continue,
                    CAPITAL => Kind::Capital { height: detail.capital_height },
                    _ => Kind::Direct,
                };
                self.direct.push((mesh, owner(kind)));
            }
        }
        Ok(())
    }

    pub(super) fn get(&self, entity: usize) -> Option<Owner> {
        self.entities.get(&entity).copied()
    }

    // Only vtable 0x1d92408 identifies CPdxMesh here. The native vector
    // also contains effects with a different representation.
    pub(super) fn take_rings(&mut self) -> Vec<(usize, Owner)> {
        std::mem::take(&mut self.direct)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DETAIL: Detail = Detail { gui_selection: false, cities: true, range_squared: 100., capital_height: 100. };

    fn camera(x: f32, y: f32) -> Frustum {
        Frustum { eye: [x, y, 0.], ..Default::default() }
    }

    fn clipped() -> Frustum {
        let mut view = camera(0., 19.);
        view.planes[0][3] = 1.;
        view
    }

    #[test]
    fn native_slot_groups_and_direct_order_survive_the_end_of_the_marker_pass() {
        let mut captured = Markers::default();
        {
            let mut marker = [0usize; MARKER_SIZE / 8];
            marker[MARKER_STATE / 8] = 0x20;
            marker[UNITS / 8 - 1] = 101;
            marker[UNITS / 8] = 102;
            marker[SELECTION / 8 - 1] = 103;
            let mut entities = [0usize; SLOT_COUNT + 1];
            entities[SLOT_COUNT] = 104;
            let mut direct = [[0usize; DIRECT_SIZE / 8]; 3];
            direct[0][DIRECT_OBJECT / 8] = 201;
            direct[0][1] = usize::MAX; // The live key must never be followed.
            direct[2][DIRECT_OBJECT / 8] = 202;
            direct[2][0] = CAPITAL as usize;
            let cities = CITIES + (CITY_COUNT - 1) * size_of::<Span>();
            unsafe {
                marker.as_mut_ptr().byte_add(cities).cast::<Span>().write(Span::of(&entities));
                marker.as_mut_ptr().byte_add(SELECTION).cast::<Span>().write(Span::of(&direct));
            }
            captured.province(&Memory { base: 0 }, marker.as_ptr() as usize, Province::default(), DETAIL).unwrap();
        }

        let away = [Some(clipped()), None, None];
        let wrapped = [Some(clipped()), None, Some(camera(9., 19.))];
        let fixed = captured.get(101).unwrap();
        assert!(!fixed.is_unit());
        assert!(!fixed.visible(&away));
        assert!(fixed.visible(&wrapped));
        for entity in [102, 103] {
            let unit = captured.get(entity).unwrap();
            assert!(unit.is_unit());
            assert!(unit.visible(&away));
        }
        let city = captured.get(104).unwrap();
        assert!(city.visible(&wrapped));
        assert!(!city.visible(&[Some(camera(10., 19.)), None, None]));
        assert!(captured.get(0).is_none());
        let rings = captured.take_rings();
        assert_eq!(rings.iter().map(|&(mesh, _)| mesh).collect::<Vec<_>>(), [201, 202]);
        for (mesh, owner) in rings {
            assert_eq!(owner.is_capital(), mesh == 202);
            assert_eq!(owner.view(&away), None);
            assert_eq!(owner.view(&wrapped), Some(2));
            assert_eq!(owner.view(&[Some(camera(0., 19.)), None, wrapped[2]]), Some(0));
            assert_eq!(owner.view(&away), None);
        }
    }

    #[test]
    fn gui_selection_excludes_native_unit_rings_but_keeps_other_marker_classes() {
        let mut marker = [0usize; MARKER_SIZE / 8];
        marker[MARKER_STATE / 8] = 0x20;
        let mut direct = [[0usize; DIRECT_SIZE / 8]; 11];
        for (class, record) in direct.iter_mut().enumerate() {
            record[0] = class;
            record[DIRECT_OBJECT / 8] = 100 + class;
        }
        unsafe { marker.as_mut_ptr().byte_add(SELECTION).cast::<Span>().write(Span::of(&direct)) };
        let mut captured = Markers::default();
        captured.province(&Memory { base: 0 }, marker.as_ptr() as usize, Province::default(), Detail { gui_selection: true, ..DETAIL }).unwrap();
        assert_eq!(captured.take_rings().iter().map(|&(mesh, _)| mesh).collect::<Vec<_>>(), [106, 107, 108, 109, 110]);
    }

    #[test]
    fn inactive_slots_cannot_return_as_unowned_scenery() {
        let mut marker = [0usize; MARKER_SIZE / 8];
        marker[UNITS / 8] = 102;
        let mut captured = Markers::default();
        captured.province(&Memory { base: 0 }, marker.as_ptr() as usize, Province::default(), DETAIL).unwrap();
        assert!(!captured.get(102).unwrap().visible(&[Some(camera(0., 19.)), None, None]));
    }

    #[test]
    fn a_forced_update_only_overrides_the_province_gate() {
        let province = Province { forced: true, ..Default::default() };
        let away = [Some(clipped()), None, None];
        assert_eq!(Owner { province, kind: Kind::Direct }.view(&away), Some(0));
        assert!(!Owner { province, kind: Kind::Fixed }.visible(&away));
        assert!(!Owner { province, kind: Kind::City { range_squared: 100. } }.visible(&away));
        let zoomed_out = [Some(camera(0., 1800.)), None, None];
        assert_eq!(Owner { province, kind: Kind::Capital { height: 100. } }.view(&zoomed_out), None);
    }

    #[test]
    fn a_disabled_city_stays_hidden_and_an_incomplete_direct_record_is_rejected() {
        let mut marker = [0usize; MARKER_SIZE / 8];
        marker[MARKER_STATE / 8] = 0x20;
        let entities = [105usize];
        unsafe { marker.as_mut_ptr().byte_add(CITIES).cast::<Span>().write(Span::of(&entities)) };
        let mut captured = Markers::default();
        let memory = Memory { base: 0 };
        let address = marker.as_ptr() as usize;
        captured.province(&memory, address, Province::default(), Detail { cities: false, ..DETAIL }).unwrap();
        assert!(!captured.get(105).unwrap().visible(&[Some(camera(0., 19.)), None, None]));
        marker[SELECTION / 8] = address;
        marker[SELECTION / 8 + 1] = address + DIRECT_SIZE - 1;
        assert!(captured.province(&memory, marker.as_ptr() as usize, Province::default(), DETAIL).is_err());
    }

    #[test]
    fn capital_scale_and_visibility_follow_the_current_view_without_accumulating() {
        let capital = Owner { province: Province::default(), kind: Kind::Capital { height: DETAIL.capital_height } };
        let close = camera(0., 80.);
        let high = camera(0., 250.);
        let mut matrix = [0; 16];
        matrix[12] = 123f32.to_bits();
        matrix[15] = 1f32.to_bits();
        let near = capital.transform(&close, matrix);
        let far = capital.transform(&high, near);
        assert_eq!(capital.view(&[Some(high), None, None]), Some(0));
        assert_eq!(capital.view(&[Some(camera(0., 300.)), None, None]), None);
        assert_eq!(capital.transform(&close, far), near);
        assert_eq!(far[12..], matrix[12..]);
        for i in [0, 5, 10] {
            assert_eq!(near[i], 1f32.to_bits());
            assert_eq!(far[i], 2.5f32.to_bits());
        }
        let ring = Owner { kind: Kind::Direct, ..capital };
        assert_eq!(ring.transform(&high, near), near);
        assert_eq!(ring.view(&[Some(camera(0., 300.)), None, None]), Some(0));
        assert_eq!(ring.view(&[Some(camera(550., 19.)), None, None]), None);
    }
}
