//! Each attachment follows its root's selected view, including descendants
//! of an entity whose own model was suppressed. Retire particle instances
//! through the same check as skeletons. The draw loop needs
//! only the instance, enabled bit and scale from the particle object.
use super::super::{prepare::MESH_VIEW_COUNT, APP};
use super::*;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::containers::span;
use std::collections::HashSet;
use std::mem::{offset_of, size_of};

const SERVICES_ENTITY_MGR: usize = 0x28;
const ATTACHMENTS_ENABLED: usize = 0xa0;
const ATTACHMENTS: usize = 0x80;
const ATTACHMENTS_END: usize = 0x88;
const VTABLE: usize = 0x1d99c90;
const KIND: usize = 8;
const KIND_ORDER: usize = 0x38;
const FLAGS: usize = 0x50;
const INSTANCE: usize = 0x58;
const SCALE: usize = 0x60;
const VIEWS: usize = 0x2367f40;
#[cfg(test)]
mod tests;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(
            0x14c5a33,
            "48 8b 83 48 03 00 00 48 8b 48 28 48 85 c9 74 16 44 8b 4d 40 4c 8b c7 0f 28 ce e8 2e 27 03 00",
            "entity manager for particle submission",
        )
        .uses(&[APP_SERVICES, SERVICES_ENTITY_MGR]),
        Point::keep(0x14f7f95, "41 80 be a0 00 00 00 00 74 55 41 8b df 49 8b 8d 80 00 00 00 49 8b 85 88 00 00 00", "entity attachments and submission switch")
            .uses(&[ATTACHMENTS_ENABLED, ATTACHMENTS, ATTACHMENTS_END]),
        Point::keep(0x14f7fc0, "8b c3 48 8b 0c c1 48 8b 09 48 85 c9 74 0b 48 8b 01 45 33 c0 8b d6 ff 50 78", "submit each attachment in its parent view"),
        Point::keep(0x1588590, "48 8d 05 f9 16 81 00 48 89 03", "particle object vtable").uses(&[VTABLE]),
        Point::keep(0x15a7540, "48 8b 51 58 48 85 d2 74 09 0f b6 41 50 24 01 88 42 54", "particle activation follows object visibility").uses(&[
            FLAGS,
            INSTANCE,
            PARTICLE_INST_ACTIVE,
        ]),
        Point::keep(
            0x15a75d6,
            "48 8b 41 08 48 8b d9 48 89 4c 24 30 48 8d 0d 57 09 dc 00 44 0f bf 48 38 48 63 c2 49 c1 e1 05 48 8d 04 40",
            "particle type order and view stride",
        )
        .uses(&[KIND, KIND_ORDER, VIEWS]),
        Point::keep(
            0x15a75f9,
            "48 8b 0c c1 48 83 c1 08 49 03 c9 48 8b 51 08 48 3b 51 10 74 16 48 89 1a 48 83 41 08 08 48 8b 43 58 c6 40 55 01",
            "submit a particle and latch the instance",
        )
        .uses(&[INSTANCE, PARTICLE_INST_VISIBLE]),
        Point::keep(0x15a7c21, "48 63 85 90 07 00 00 4c 8d 0c 40 4c 89 8d 38 02 00 00", "particle view index times three"),
        Point::mid_hook(0x15a7c33, "48 8d 35 06 03 dc 00", "select projected particle lists", &FIRST).uses(&[VIEWS]),
        Point::keep(0x15a7c3a, "48 63 15 bf 19 da 00", "read particle scratch count"),
        Point::keep(0x15a7cea, "4a 8b 44 ce 08 4a 2b 04 ce 48 c1 f8 05", "count particle type records"),
        Point::keep(0x15a7d10, "4a 8b 14 ce 48 89 95 e0 00 00 00 48 8b 44 11 10 48 2b 44 11 08", "count a particle type's submitted objects"),
        Point::keep(0x15a7d72, "48 8b 44 11 08 48 8b 1c d8 f6 43 50 01 0f 84 7d 06 00 00 48 8b 4b 58 48 85 c9", "visible particle object and instance")
            .uses(&[FLAGS, INSTANCE]),
        Point::keep(0x15a7db4, "f3 0f 10 73 60", "particle object scale").uses(&[SCALE]),
        Point::keep(0x15a8438, "4c 8b 8d 38 02 00 00", "restore particle view stride"),
        Point::mid_hook(0x15a843f, "48 8d 35 fa fa db 00", "continue projected particle lists across types", &NEXT).uses(&[VIEWS]),
        Point::keep(0x15a8446, "48 83 c1 20 48 89 4d 28", "advance one particle type"),
    ]
}

#[derive(Default)]
pub(in crate::drawing) struct Bindings {
    enabled: Option<bool>,
    manager: usize,
    entries: Vec<Effect>,
    instances: HashSet<usize>,
    other_scenes: Vec<usize>,
}

struct Effect {
    view: View,
    kind: usize,
    instance: usize,
    scale: u32,
    order: u16,
    activate: bool,
}

enum View {
    Root(usize),
    Native(usize),
}

#[repr(C)]
struct Draw {
    unused: [u8; FLAGS],
    flags: u64,
    instance: usize,
    scale: u32,
}

impl Bindings {
    pub(in crate::drawing) fn reset(&mut self) {
        self.enabled = None;
        self.manager = 0;
        self.entries.clear();
        self.instances.clear();
        self.other_scenes.clear();
    }

    pub(in crate::drawing) fn contains(&self, resource: usize) -> bool {
        self.instances.contains(&resource)
    }

    pub(in crate::drawing) fn capture(&mut self, m: &Memory, entity: usize, root: usize, camera_visibility: bool) -> Result<()> {
        if self.enabled.is_none() {
            let services = m.ptr(m.ptr(m.at(APP))? + APP_SERVICES)?;
            let entities = m.ptr(services + SERVICES_ENTITY_MGR)?;
            self.enabled = Some(entities != 0 && m.u8(entities + ATTACHMENTS_ENABLED)? != 0);
        }
        if self.enabled != Some(true) {
            return Ok(());
        }
        let start = m.ptr(entity + ATTACHMENTS)?;
        let count = span(start, m.ptr(entity + ATTACHMENTS_END)?, 8, MAX_INSTANCES)?;
        for i in 0..count {
            let object = m.ptr(m.ptr(start + i * 8)?)?;
            if object != 0 && m.ptr(object)? == m.at(VTABLE) {
                self.add(m, object, View::Root(root), camera_visibility)?;
            }
        }
        Ok(())
    }

    fn add(&mut self, m: &Memory, object: usize, view: View, camera_visibility: bool) -> Result<()> {
        let instance = m.ptr(object + INSTANCE)?;
        if instance == 0 || !self.instances.insert(instance) {
            return Ok(());
        }
        if self.instances.len() > MAX_INSTANCES {
            return Err("particle attachment limit".into());
        }
        let hidden = m.u8(object + FLAGS)? & 1 == 0;
        if hidden && !camera_visibility {
            return Ok(());
        }
        #[cfg(feature = "dev")]
        if matches!(view, View::Native(_)) {
            log_once!("drawing: map particle outside the captured entity roots");
        }
        let kind = m.ptr(object + KIND)?;
        let order = m.u16(kind + KIND_ORDER)?;
        let scale = m.u32(object + SCALE)?;
        let activate = hidden && m.u8(instance + PARTICLE_INST_ACTIVE)? == 0;
        self.entries.push(Effect { view, kind, instance, scale, order, activate });
        Ok(())
    }

    pub(in crate::drawing) fn finish(&mut self, m: &Memory) -> Result<()> {
        let services = m.ptr(m.ptr(m.at(APP))? + APP_SERVICES)?;
        self.manager = m.ptr(services + SERVICES_PARTICLE_MGR)?;
        // Preserve native map submissions without an entity attachment.
        // They have no root from which to infer another camera.
        self.read_lists(m, m.at(VIEWS))
    }

    fn read_lists(&mut self, m: &Memory, views: usize) -> Result<()> {
        let mut remaining = MAX_INSTANCES;
        for view in 0..MESH_VIEW_COUNT {
            let header = views + view * size_of::<Span>();
            let start = m.ptr(header)?;
            let kinds = span(start, m.ptr(header + 8)?, size_of::<Group>(), i16::MAX as usize + 1)?;
            for i in 0..kinds {
                let list = start + i * size_of::<Group>() + offset_of!(Group, objects);
                let items = m.ptr(list)?;
                let n = span(items, m.ptr(list + 8)?, 8, remaining)?;
                remaining -= n;
                for j in 0..n {
                    self.add(m, m.ptr(items + j * 8)?, View::Native(view), false)?;
                }
            }
        }
        self.entries.sort_by_key(|e| e.order);
        VISIBLE_PARTICLES.with_borrow_mut(|snap| -> Result<()> {
            if snap.part_mgr == self.manager && self.manager != 0 {
                let begin = m.ptr(self.manager + PARTICLE_MGR_BEGIN)?;
                let count = vec_ptr_count(begin, m.ptr(self.manager + PARTICLE_MGR_END)?);
                if count == Some(snap.count) {
                    for &(index, instance) in &snap.entries {
                        if m.ptr(begin + index * 8)? == instance && self.instances.insert(instance) {
                            self.other_scenes.push(instance);
                        }
                    }
                }
            }
            snap.clear();
            Ok(())
        })
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Span {
    first: usize,
    end: usize,
    limit: usize,
}

impl Span {
    fn of<T>(items: &[T]) -> Self {
        let first = items.as_ptr() as usize;
        let end = first + std::mem::size_of_val(items);
        Self { first, end, limit: end }
    }
}

#[repr(C)]
struct Group {
    kind: usize,
    objects: Span,
}

const _: () = {
    assert!(size_of::<Span>() == 0x18);
    assert!(size_of::<Group>() == 0x20);
    assert!(offset_of!(Draw, flags) == FLAGS);
    assert!(offset_of!(Draw, instance) == INSTANCE);
    assert!(offset_of!(Draw, scale) == SCALE);
};

#[derive(Default)]
struct Projection {
    views: [Span; MESH_VIEW_COUNT],
    groups: Vec<Group>,
    objects: Vec<usize>,
    draws: Vec<Draw>,
    visible: Vec<usize>,
    wake: Vec<usize>,
}

impl Projection {
    fn build(&mut self, bindings: &Bindings, roots: &[Option<usize>]) {
        let entries = &bindings.entries;
        self.groups.clear();
        self.objects.clear();
        self.draws.clear();
        self.visible.clear();
        self.wake.clear();
        // Every object selects at most one camera. Reserve the upper
        // bound before taking any pointers into the backing arrays.
        self.groups.reserve(entries.len());
        self.objects.reserve(entries.len());
        self.draws.reserve(entries.len());
        self.visible.extend_from_slice(&bindings.other_scenes);
        for (view, header) in self.views.iter_mut().enumerate() {
            let first = self.groups.len();
            for group in entries.chunk_by(|a, b| a.kind == b.kind) {
                let start = self.objects.len();
                for effect in group {
                    let selected = match effect.view {
                        View::Native(native) => Some(native),
                        View::Root(root) => roots.get(root).copied().flatten(),
                    };
                    if selected != Some(view) {
                        continue;
                    }
                    let index = self.draws.len();
                    self.draws.push(Draw { unused: [0; FLAGS], flags: 1, instance: effect.instance, scale: effect.scale });
                    self.objects.push(std::ptr::from_ref(&self.draws[index]) as usize);
                    self.visible.push(effect.instance);
                    if effect.activate {
                        self.wake.push(effect.instance);
                    }
                }
                if start != self.objects.len() {
                    self.groups.push(Group { kind: group[0].kind, objects: Span::of(&self.objects[start..]) });
                }
            }
            *header = Span::of(&self.groups[first..]);
        }
    }

    fn advance(&mut self, m: &Memory, idler: usize, manager: usize) -> Result<()> {
        // 0x14fc550 mirrored the old camera gate into +0x54. Let the
        // native workers see the newly visible attachments, then restore
        // the original bits before any subsequent native update.
        self.with_active(m, |visible| advance_visible_particles(m, idler, manager, visible))
    }

    fn with_active(&mut self, m: &Memory, advance: impl FnOnce(&[usize]) -> Result<()>) -> Result<()> {
        let mut changed = 0;
        let result = (|| {
            // A callback may have enabled the instance after capture.
            // Keep only the writes we owe in the prefix of the list.
            for index in 0..self.wake.len() {
                let instance = self.wake[index];
                if m.u8(instance + PARTICLE_INST_ACTIVE)? != 0 {
                    continue;
                }
                m.write(instance + PARTICLE_INST_ACTIVE, &[1])?;
                self.wake.swap(index, changed);
                changed += 1;
            }
            advance(&self.visible)
        })();
        let mut restored = Ok(());
        for &instance in &self.wake[..changed] {
            restored = restored.and(m.write(instance + PARTICLE_INST_ACTIVE, &[0]));
        }
        result.and(restored)
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<Projection>> = const { RefCell::new(None) };
    static SPARE: RefCell<Option<Projection>> = const { RefCell::new(None) };
}

pub(super) fn reset() {
    SPARE.take();
}

impl Bindings {
    pub(in crate::drawing) fn project(&self, m: &Memory, idler: usize, roots: &[Option<usize>], is_display: bool) -> Result<impl Drop + use<>> {
        struct Restore(Option<Projection>, std::marker::PhantomData<*const ()>);
        impl Drop for Restore {
            fn drop(&mut self) {
                SPARE.replace(ACTIVE.replace(self.0.take()));
            }
        }
        let mut projection = SPARE.take().unwrap_or_default();
        projection.build(self, roots);
        if is_display {
            projection.advance(m, idler, self.manager)?;
        }
        #[cfg(feature = "dev")]
        super::super::camera_test::particles(projection.draws.len());
        Ok(Restore(ACTIVE.replace(Some(projection)), std::marker::PhantomData))
    }
}

fn headers(stride: usize) -> usize {
    if stride < MESH_VIEW_COUNT * 3 {
        if let Some(base) = ACTIVE.with_borrow(|a| a.as_ref().map(|p| p.views.as_ptr() as usize)) {
            return base;
        }
    }
    eu4_harmony_core_native::hooked_memory().at(VIEWS)
}

mid_hook! {
    FIRST(ctx) -> Next = 0x15a7c3a => {
        ctx.rsi = headers(ctx.r9);
        Exit::Next
    }
}

mid_hook! {
    NEXT(ctx) -> Next = 0x15a8446 => {
        ctx.rsi = headers(ctx.r9);
        Exit::Next
    }
}
