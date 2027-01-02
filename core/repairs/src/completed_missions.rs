//! Null mission pointers in `CCompleteMissionEffect::Execute` (`0x6b9110`):
//! `CCompleteMissionEffect::Validate` (`0x6b8f70`) looks up the mission key in
//! the mission database (`0x70f9b0`) and stores the result at `this + 0x38`.
//! When a mod script references a removed or misspelled mission key, `Validate`
//! leaves `this + 0x38` null, logs `"Unknown mission in CCompleteMissionEffect"`,
//! and returns `false` — which `InitGame`'s validation loop (`0x205d60`) ignores,
//! leaving the broken effect node live in its event/decision/effect tree.
//!
//! Unlike `GetTooltip` (`0x6b94a0`, checks `this + 0x38 != 0`), save loading
//! (`0x2da3e7`), the mission reward command (`0x8d7bbf`), and the console
//! command (`0xe99b1d`), `CCompleteMissionEffect::Execute` (`0x6b9110`) never
//! checks `this + 0x38` before inserting it into `country + 0x9998`
//! (`completed_missions`, via `0x429ad0`). On the next save, `CCountry::Write`
//! (`0x2dc6b0`, at `0x2e101c`) passes that null pointer to `0x9a920`
//! (`lea rax, [rcx + 0x10]`) and then `0x170a10` -> `0x170b20`, crashing at
//! `0x170baa` with an access violation reading `0x28` (`0x10 + 0x18`).
//!
//! Guarding `0x6b9439` skips the set insertion when `this + 0x38` is null and
//! jumps to the shared epilogue at `0x6b9476` with `rax = 0` (distinct from
//! `rsp + 0x60`, so `court::COMPLETED_BY_SCRIPT` at `0x6b9476` does not emit
//! a false `MissionCompleted` signal either). See docs/game/countries/government.md.
use eu4_harmony_core_native::layout::NativeString;
use eu4_harmony_core_native::mid_hook::MidContext;
use eu4_harmony_core_native::objects::{campaign::COMPLETE_MISSION_EPILOGUE, script::CompleteMissionEffect, Country};
use eu4_harmony_core_native::points::Point;

/// `CCompleteMissionEffect`'s resolved `CMission*` pointer (`this + 0x38`).
const EFFECT_MISSION: usize = CompleteMissionEffect::MISSION;
/// `CCompleteMissionEffect`'s parsed mission key `std::string` (`this + 0x40`).
const EFFECT_KEY: usize = CompleteMissionEffect::KEY;
/// Stack argument slot (`[rbp + 0xb8]`) holding the `CMission*` passed to `0x429ad0`.
const MISSION_ARG: isize = 0xb8;
/// `CCountry`'s `completed_missions` set offset (`country + 0x9998`).
const COMPLETED_MISSIONS: usize = Country::COMPLETED_MISSIONS;
/// In `0x6b9110`: `mov rax, [rdi + 0x38]; mov [rbp + 0xb8], rax`.
const MISSION_LOAD: usize = 0x6b9439;
/// Next instruction after [`MISSION_LOAD`]: `shr rdx, 0x20; movsx rdx, dx`.
const MISSION_INSERT: usize = 0x6b9444;

/// The repair as the world reset sees it ([`super::REPAIRS`]): it counts
/// nothing.
pub(super) const REPAIR: super::Repair = super::Repair { points, ..super::Repair::NONE };

/// Replaces `0x6b9439..0x6b9444` in `0x6b9110`:
/// `mov rax, [rdi + 0x38]; mov [rbp + 0xb8], rax`.
///
/// Returns `true` when `this + 0x38` is non-null (replaying both instructions
/// before resuming at [`MISSION_INSERT`]), or `false` when it is null (leaving
/// `rax = 0` so the epilogue at [`COMPLETE_MISSION_EPILOGUE`] and
/// `COMPLETED_BY_SCRIPT` treat this call as having inserted nothing).
unsafe fn guard_complete_mission(ctx: &mut MidContext) -> bool {
    let mission = unsafe { *((ctx.rdi + EFFECT_MISSION) as *const usize) };
    ctx.rax = mission;
    if mission == 0 {
        return false;
    }
    unsafe { *(ctx.frame_addr(MISSION_ARG) as *mut usize) = mission };
    true
}

mid_hook! {
    COMPLETE_MISSION_GUARD(ctx) -> Present = MISSION_INSERT, Skip = COMPLETE_MISSION_EPILOGUE => {
        if unsafe { guard_complete_mission(ctx) } {
            Exit::Present
        } else {
            log_once!(
                "repair: skipped complete_mission for unknown mission {:?} (null mission pointer)",
                NativeString::from_addr(ctx.rdi.wrapping_add(EFFECT_KEY))
                    .and_then(|s| s.key(&eu4_harmony_core_native::hooked_memory()).ok())
                    .unwrap_or_default()
            );
            Exit::Skip
        }
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x6b8f8ausize, "48 8d 7b 40 48 8b d7 48 8b c8 e8 17 6a 05 00 48 89 43 38", "complete_mission validates key into mission pointer")
            .uses(&[EFFECT_KEY, EFFECT_MISSION]),
        Point::keep(0x6b9153usize, "0f 85 e0 02 00 00", "complete_mission valid-scope branch to insertion"),
        Point::mid_hook(MISSION_LOAD, "48 8b 47 38 48 89 85 b8 00 00 00", "complete_mission loads mission pointer", &COMPLETE_MISSION_GUARD)
            .uses(&[EFFECT_MISSION, MISSION_ARG as usize]),
        Point::keep(MISSION_INSERT, "48 c1 ea 20 48 0f bf d2", "complete_mission decodes country tag index"),
        Point::keep(0x6b945eusize, "48 81 c1 98 99 00 00", "complete_mission country completed_missions set").uses(&[COMPLETED_MISSIONS]),
        Point::keep(COMPLETE_MISSION_EPILOGUE, "4c 8d 9c 24 a0 01 00 00", "complete_mission shared epilogue"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_skips_null_mission_and_forwards_resolved_mission() {
        let mut effect = [0usize; 10];
        let mut frame = [0xdead_beefusize; 0x30];

        let mut ctx: MidContext = unsafe { std::mem::zeroed() };
        ctx.rdi = effect.as_ptr() as usize;
        ctx.rbp = frame.as_mut_ptr() as usize;
        ctx.rax = 0x1234;
        ctx.rdx = 0x0100_0042_0052_4247;
        ctx.rbx = 0x5678;

        // Null mission pointer: skip insertion, zero rax, preserve other registers and frame slot.
        assert!(!unsafe { guard_complete_mission(&mut ctx) });
        assert_eq!(ctx.rax, 0);
        assert_eq!(ctx.rdx, 0x0100_0042_0052_4247);
        assert_eq!(ctx.rbx, 0x5678);
        assert_eq!(ctx.rdi, effect.as_ptr() as usize);
        assert_eq!(ctx.rbp, frame.as_ptr() as usize);
        assert_eq!(ctx.rflags(), 0);
        assert_eq!(frame[MISSION_ARG as usize / size_of::<usize>()], 0xdead_beef);

        // Resolved mission pointer: refresh raw pointers after reading `frame` and verify forwarding.
        let fake_mission = 0x7fff_0000_1000usize;
        effect[EFFECT_MISSION / size_of::<usize>()] = fake_mission;
        ctx.rdi = effect.as_ptr() as usize;
        ctx.rbp = frame.as_mut_ptr() as usize;
        assert!(unsafe { guard_complete_mission(&mut ctx) });
        assert_eq!(ctx.rax, fake_mission);
        assert_eq!(ctx.rdx, 0x0100_0042_0052_4247);
        assert_eq!(ctx.rbx, 0x5678);
        assert_eq!(ctx.rdi, effect.as_ptr() as usize);
        assert_eq!(ctx.rbp, frame.as_ptr() as usize);
        assert_eq!(ctx.rflags(), 0);
        assert_eq!(frame[MISSION_ARG as usize / size_of::<usize>()], fake_mission);
    }
}
