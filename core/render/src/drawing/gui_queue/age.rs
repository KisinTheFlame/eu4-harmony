//! The age definition is static. Evaluate its objectives on simulation,
//! then register and build the window exclusively on the GUI thread.
use super::*;
use crate::drawing::on_sim_work;
use eu4_harmony_core_native::objects::gui::globals::MANAGER;
use eu4_harmony_core_world::{conditions::Scope, GResult, Tag};
use std::cell::Cell;

const BUILD: GameFunction<1> = GameFunction::at(0xded0f0);
const REGISTER: GameFunction<2> = GameFunction::at(0x14e1f60);
const UNREGISTER: GameFunction<2> = GameFunction::at(0x14e0fa0);
const OWNED_NAME: usize = 8;
const NAME: usize = 0x1fd66c8;
const TABLE: usize = 0x1d253f8;
pub(in crate::drawing) const POPUP_VTABLE: usize = 0x1d25410;
const POPUP: usize = 0x28;
const AGE: usize = 0x30;
const IDLER: usize = 0x48;
const OBJECTIVES: usize = 0xb0;
const TRIGGERS: usize = 0x70;
const COUNT: usize = 0x7c;
const TEST: usize = 0x30;
const PLAYER: usize = 0xa0;
const SIZE: usize = 0x130;

#[derive(Clone, Copy)]
struct Projection {
    at: usize,
    idler: usize,
    mask: u64,
}
thread_local! {
    static ACTIVE_NEW_AGE: Cell<Option<Projection>> = const { Cell::new(None) };
}
struct Guard(Option<Projection>);
impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE_NEW_AGE.set(self.0);
    }
}
fn projection(at: usize) -> Option<Projection> {
    ACTIVE_NEW_AGE.get().filter(|p| p.at == at)
}

fn eligible(m: &Memory, at: usize) -> GResult<u64> {
    let idler = m.ptr(at + IDLER)?;
    let mut tag = Tag::default();
    let out = m.call(m.vslot(idler, PLAYER)?, &[idler, &mut tag.0 as *mut u64 as usize])?;
    let mut scope = Scope::new(m, Tag(m.u64(out)?), 0)?;
    let vector = m.ptr(at + AGE)? + OBJECTIVES;
    let start = m.ptr(vector)?;
    let end = m.ptr(vector + 8)?;
    let mut mask = 0;
    'objectives: for i in 0..(end.saturating_sub(start) / 8).min(64) {
        let obj = m.ptr(start + i * 8)?;
        let first = m.ptr(obj + TRIGGERS)?;
        let count = m.i32(obj + COUNT)?;
        if !(0..=65536).contains(&count) {
            continue;
        }
        for j in 0..count as usize {
            let trigger = m.ptr(first + j * 8)?;
            if m.call(m.vslot(trigger, TEST)?, &[trigger, scope.address()])? as u8 == 0 {
                continue 'objectives;
            }
        }
        mask |= 1u64 << i;
    }
    Ok(mask)
}

// The deleting destructor unconditionally dereferences the GUI root at
// +0x38, which is first written inside BUILD. Leave the registration and
// its owned string unconstructed until delivery so discard only frees raw storage.
pub(super) struct Window {
    at: usize,
    mask: u64,
}
impl Drop for Window {
    fn drop(&mut self) {
        if self.at != 0 {
            let _ = game_heap::delete(&hooked_memory(), self.at, SIZE);
        }
    }
}
impl Window {
    pub(super) fn show(mut self, m: &Memory, idler: usize) -> Result<()> {
        let at = self.at;
        let lookup = m.ptr(m.at(MANAGER))? + 0xc8;
        let definition = m.call(m.vslot(lookup, 8)?, &[lookup, m.at(NAME)])?;
        if definition == 0 {
            return Err("missing age window definition".into());
        }
        m.write(at + IDLER, &idler.to_le_bytes())?;
        REGISTER.call(m, [at, definition + 0x30])?;
        let _guard = Guard(ACTIVE_NEW_AGE.replace(Some(Projection { at, idler, mask: self.mask })));
        if let Err(e) = m.write(at, &m.at(TABLE).to_le_bytes()).and_then(|()| BUILD.call(m, [at])) {
            let _ = UNREGISTER.call(m, [at + OWNED_NAME, at]);
            let _ = game_string::destroy_checked(m, at + OWNED_NAME);
            return Err(e);
        }
        self.at = 0;
        if let Err(e) = QUEUE_POPUP.call(m, [idler, at + POPUP]) {
            m.call(m.vslot(at + POPUP, 0)?, &[at + POPUP, 1])?;
            return Err(e);
        }
        Ok(())
    }
}

mid_hook! {
    REGISTRATION(ctx) -> Lookup = 0x771a07, Fields = 0x771a2c => {
        if on_sim_work() && panels::uses_ordered_inputs() {
            return Exit::Fields;
        }
        let m = hooked_memory();
        ctx.rcx = m.ptr(m.at(MANAGER)).unwrap_or_default();
        Exit::Lookup
    }
}
mid_hook! {
    NEW_AGE(ctx) -> Done = 0x771bab => {
        let m = hooked_memory();
        if on_sim_work() && panels::uses_ordered_inputs() {
            let mut window = Window { at: ctx.rsi, mask: 0 };
            match eligible(&m, window.at) {
                Ok(mask) => {
                    window.mask = mask;
                    enqueue(Item::Age(window));
                }
                Err(e) => {
                    log_once!("drawing: age objectives unavailable: {e:?}");
                }
            }
        } else {
            let _ = BUILD.call(&m, [ctx.rsi]);
            let _ = QUEUE_POPUP.call(&m, [ctx.r14, ctx.rsi + POPUP]);
        }
        Exit::Done
    }
}
mid_hook! {
    AGE_VIEWER(ctx) -> Native = 0xded35c, Ready = 0xded373 => {
        if projection(ctx.r13).is_some() {
            return Exit::Ready;
        }
        let m = hooked_memory();
        ctx.rcx = m.ptr(ctx.r13 + IDLER).unwrap_or_default();
        ctx.rax = m.ptr(ctx.rcx).unwrap_or_default();
        Exit::Native
    }
}
mid_hook! {
    OBJECTIVE(ctx) -> Native = 0xded3af, Show = 0xded3de, Skip = 0xded632 => {
        if let Some(p) = projection(ctx.r13) {
            return if ctx.r15 < 64 && p.mask & (1 << ctx.r15) != 0 { Exit::Show } else { Exit::Skip };
        }
        let m = hooked_memory();
        ctx.rbx = m.ptr(ctx.rsi + TRIGGERS).unwrap_or_default();
        ctx.rax = m.i32(ctx.rsi + COUNT).unwrap_or_default() as usize;
        Exit::Native
    }
}
macro_rules! manager {
    ($name:ident,$next:literal) => {
        mid_hook! {
            $name(ctx) -> Ready = $next => {
                if let Some(p) = projection(ctx.r13) {
                    ctx.rcx = p.idler;
                } else {
                    let m = hooked_memory();
                    ctx.rax = m.ptr(m.at(WORLD)).unwrap_or_default();
                    ctx.rcx = m.ptr(ctx.rax + World::MAP_MANAGER).unwrap_or_default();
                }
                Exit::Ready
            }
        }
    };
}
manager!(OBJECTIVE_ICON, 0xded4d9);
manager!(PICTURE, 0xdedb1e);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(BUILD, "48 89 5c 24 18", "Build the new age window"),
        Point::keep(0x7719de, "4d 8b b5 00 1e 00 00 b9 30 01 00 00 e8 e5 18 2c 01", "Age storage").uses(&[SIZE]),
        Point::mid_hook(0x771a00, "48 8b 0d e9 7a bd 01", "Age window registration", &REGISTRATION).uses(&[MANAGER]),
        Point::keep(
            0x771a07,
            "48 81 c1 c8 00 00 00 48 8b 11 4c 8b 42 08 48 8d 15 ac 4c 86 01 41 ff d0 48 8d 50 30 48 8b ce e8 35 05 d7 00",
            "Age definition lookup",
        )
        .uses(&[0xc8, 8, NAME, 0x30]),
        Point::keep(REGISTER, "48 89 5c 24 10 48 89 4c 24 08", "Register a window by name"),
        Point::keep(UNREGISTER, "48 89 5c 24 08 48 89 6c 24 10", "Release a window name"),
        Point::keep(0xded09e, "48 8b d6 48 8d 4e 08 e8 f6 3e 6f 00 48 8d 4e 08 e8 ad 85 2a ff", "Remove the age window and destroy its name")
            .uses(&[OWNED_NAME]),
        Point::keep(0xded12f, "49 89 45 38", "Store the new age window root"),
        Point::keep(0x771a2c, "48 8d 05 c5 39 5b 01 48 89 06", "Age window table").uses(&[TABLE]),
        Point::keep(0x771a36, "48 8d 05 d3 39 5b 01 48 89 46 28 4c 89 7e 30 c6 46 40 00 48 89 5e 48", "Age window fields").uses(&[POPUP, AGE, IDLER]),
        Point::method(POPUP_VTABLE, 0, 0xdee048, "Release a built age window"),
        Point::keep(0xdee048, "48 83 e9 28 e9 ef ef ff ff", "Age window base adjustment"),
        Point::keep(0xded069, "48 8b 49 38 48 8b 01 ff 90 30 01 00 00", "Age window requires a constructed root"),
        Point::mid_hook(0x771b96, "48 8b ce e8 52 b5 67 00 90 48 8d 56 28 49 8b ce e8 35 af f7 ff", "Queue the new age", &NEW_AGE),
        Point::keep(0x771bab, "48 8b 9c 24 c0 02 00 00", "Continue after the new age"),
        Point::mid_hook(0xded355, "49 8b 4d 48 48 8b 01", "Age viewer", &AGE_VIEWER),
        Point::keep(0xded35c, "48 8d 95 f0 00 00 00 ff 90 a0 00 00 00", "Age player tag").uses(&[PLAYER]),
        Point::keep(0xded373, "49 8b 55 30 48 81 c2 b0 00 00 00", "Age objectives").uses(&[AGE, OBJECTIVES]),
        Point::keep(0xded388, "48 8b 0a 48 8b 42 08", "Objective range").uses(&[8]),
        Point::mid_hook(0xded3a7, "48 8b 5e 70 48 63 46 7c", "Objective eligibility", &OBJECTIVE).uses(&[TRIGGERS, COUNT]),
        Point::keep(0xded3af, "48 8d 3c c3 48 3b df", "Test objective conditions"),
        Point::keep(0xded3ca, "ff 50 30", "Objective condition").uses(&[TEST]),
        Point::keep(0xded3de, "b9 58 00 00 00", "Show objective"),
        Point::keep(0xded632, "33 f6 41 ff c7", "Skip objective"),
        Point::mid_hook(0xded4cb, "48 8b 05 a6 29 55 01 48 8b 88 00 1e 00 00", "Objective icon manager", &OBJECTIVE_ICON).uses(&[WORLD, World::MAP_MANAGER]),
        Point::keep(0xded4d9, "48 8b 01 ff 50 70", "Read objective icon"),
        Point::mid_hook(0xdedb10, "48 8b 05 61 23 55 01 48 8b 88 00 1e 00 00", "Age picture manager", &PICTURE).uses(&[WORLD, World::MAP_MANAGER]),
        Point::keep(0xdedb1e, "48 8b 01 ff 50 70", "Read age picture"),
    ]
}
