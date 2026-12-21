//! Pure-value war taxes snapshot binding, single-voice GUI sound playback, and
//! explicit target command payloads.
//!
//! Never reads `CWorld`, `CountryManager`, or `CCountry` on the GUI thread,
//! never infers settings from a button's sprite frame, and never falls back to
//! native toggle replay on a publication miss.

use super::{war_taxes_order, BoundAction};
use crate::drawing::{
    panels::{self, HostWindowId},
    publication::{world_executor, BindingLifetime, PressStamp, SessionId, SpriteFrame, ViewerSerial, WarTaxesSnapshot, WorldIncarnation},
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    memory::Memory,
    objects::{application, campaign::Tag, gui::classes, GuiButton, GuiElement, GuiWindow},
    points::{GameFunction, Point},
};

use std::{cell::RefCell, sync::Mutex};

const TOGGLE: usize = 0xec1560;
pub const BUTTON_DISABLED: usize = GuiButton::TRANSPARENT;
const LOOK_UP_SOUND: GameFunction<3> = GameFunction::at(0x16a32d0);
const ACTIVE_VOICE: GameFunction<1> = GameFunction::at(0x5c3070);
const PLAY_SOUND: usize = 0x16a7d00;
const AUDIO_SYSTEM: usize = 0x348;

pub fn active_war_taxes_snapshot() -> Option<WarTaxesSnapshot> {
    panels::with_active_lease(|lease| {
        let snap = lease.player().war_taxes.as_ref()?;
        (snap.actor.valid() && lease.root().viewer.seen_as() == snap.actor && snap.frame == SpriteFrame::new(1 + i32::from(snap.raised))).then(|| snap.clone())
    })
    .flatten()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Display {
    host: HostWindowId,
    session: SessionId,
    incarnation: WorldIncarnation,
    viewer: ViewerSerial,
    actor: Tag,
    raised: bool,
}

// The country view has a single economy page. A later revision displaying
// the same transition keeps the same lifetime. Returning from B to A does not.
static DISPLAY: Mutex<Option<(Display, BindingLifetime)>> = Mutex::new(None);

pub(in crate::drawing) fn war_binding(host: HostWindowId, snap: &WarTaxesSnapshot) -> BindingLifetime {
    let Some(root) = panels::with_active_lease(|lease| lease.root()) else { return BindingLifetime::NONE };
    let key = Display { host, session: root.session, incarnation: root.incarnation, viewer: root.viewer_serial, actor: snap.actor, raised: snap.raised };
    let mut display = DISPLAY.lock().unwrap();
    if let Some((prior, lifetime)) = *display {
        if prior == key {
            return lifetime;
        }
        world_executor().invalidate_binding(lifetime);
    }
    let lifetime = world_executor().next_binding_lifetime();
    *display = Some((key, lifetime));
    lifetime
}

pub(in crate::drawing) fn war_host_destroyed(host: HostWindowId) {
    let mut display = DISPLAY.lock().unwrap();
    if display.is_some_and(|(key, _)| key.host == host) {
        if let Some((_, lifetime)) = display.take() {
            world_executor().invalidate_binding(lifetime);
        }
    }
}

pub(super) fn reset() {
    if let Some((_, lifetime)) = DISPLAY.lock().unwrap().take() {
        world_executor().invalidate_binding(lifetime);
    }
    ADMITTED.take();
}

struct Admission {
    order: BoundAction,
    stamp: Option<PressStamp>,
    consumed: bool,
}
thread_local! {
    static ADMITTED:RefCell<Option<Admission>>=const{RefCell::new(None)};
}

/// Keep a native button signal on the admitted target, including across
/// receivers that change the selection before the economy receiver runs.
pub fn with_admitted_war_taxes<R>(order: BoundAction, stamp: Option<PressStamp>, run: impl FnOnce() -> R) -> R {
    struct Restore(Option<Admission>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ADMITTED.replace(self.0.take());
        }
    }
    let _restore = Restore(ADMITTED.replace(Some(Admission { order, stamp, consumed: false })));
    run()
}

pub(super) fn submit(m: &Memory, order: &BoundAction, stamp: Option<PressStamp>, serial: panels::InputSerial) -> std::result::Result<(), super::Refusal> {
    if !order.is_war_taxes() {
        return Err(super::Refusal::Expired);
    }
    order.enqueue_serial(stamp, serial)?;
    panels::record_war_taxes_replacement();
    let _ = play_war_taxes_sound_once(m);
    Ok(())
}

fn toggle(m: &Memory, page: usize) -> Result<()> {
    let admission = ADMITTED.with_borrow_mut(|slot| slot.as_mut().map(|a| (!std::mem::replace(&mut a.consumed, true)).then(|| (a.order.clone(), a.stamp))));
    if let Some(bound) = admission {
        if let Some((order, stamp)) = bound {
            let _ = submit(m, &order, stamp, panels::next_input_serial());
        }
        return Ok(());
    }
    // 0x836430 forwards the economy page as RCX. Without an
    // enclosing signal, identify the page and its current button again.
    let Some(snap) = active_war_taxes_snapshot() else { return Ok(()) };
    if page == 0 || !snap.eligible || !snap.actor.normal() {
        return Ok(());
    }
    let root = m.ptr(page + panels::ROOT)?;
    if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 || m.u8(root + GuiWindow::OPEN)? == 0 {
        return Ok(());
    }
    let button = panels::find_button_direct(m, root, c"raise_wartaxes")?;
    if button == 0
        || m.ptr(button)? != m.at(classes::BUTTON)
        || m.i32(button + GuiButton::FRAME)? != snap.frame.raw()
        || m.u8(button + GuiElement::DEAD)? != 0
        || m.u8(button + GuiElement::VISIBLE)? == 0
        || m.u8(button + BUTTON_DISABLED)? != 0
        || m.i32(button + GuiButton::STATE)? == GuiButton::STATE_DISABLED
        || m.u8(button + panels::scripted::BUTTON_PROHIBIT_SHOW)? != 0
    {
        return Ok(());
    }
    let lifetime = war_binding(HostWindowId::from_addr(root), &snap);
    if !lifetime.is_none() {
        let _ = submit(m, &war_taxes_order(&snap, lifetime), world_executor().capture_press(lifetime), panels::next_input_serial());
    }
    Ok(())
}

eu4_harmony_core_native::replace_hook! {
    TOGGLE_WAR_TAXES(ctx) => {
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        let m = hooked_memory();
        let _pass = panels::GuiPassGuard::enter(&m, None);
        if let Err(err) = toggle(&m, ctx.rcx) {
            log!("drawing: skipped war taxes click: {err}");
        }
        Replace::Return
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(TOGGLE, "40 55 53 41 56 48 8b ec 48 83 ec 70 0f b6 05 cd 61 e0 00", "toggle war taxes", &TOGGLE_WAR_TAXES),
        Point::keep(0xec06ab, "48 8d 15 1e 6e e7 00 41 ff d0 48 8b 08 4c 8b 81 a8 00 00 00 8d 53 01 48 8b c8 41 ff d0", "display frame one plus war taxes"),
        Point::keep(LOOK_UP_SOUND, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 44 88 44 24 18", "look up a sound by name"),
        Point::keep(ACTIVE_VOICE, "48 89 6c 24 18 56 48 83 ec 20", "check for an active voice matching a sound"),
        Point::keep(PLAY_SOUND, "48 8b c4 48 89 68 18 48 89 70 20 57 48 83 ec 50", "play a UI sound once"),
        Point::keep(0xec158b, "48 8b 05 be a9 56 01", "war taxes sound application pointer").uses(&[application::globals::APP]),
        Point::keep(0xec15a7, "48 8b 88 48 03 00 00 48 8b 09 e8 1a 1d 7e 00 48 8b c8 e8 b2 1a 70 ff", "war taxes active voice check before playback")
            .uses(&[AUDIO_SYSTEM]),
    ]
}

/// Preserves the exact native `war_taxes` sound condition (`0xec156c..0xec16d4`)
/// once on the GUI: looks up `"war_taxes"`, checks `0x5c3070` for an active
/// matching voice, and plays it via `0x16a7d00` only when no voice is active.
pub fn play_war_taxes_sound_once(m: &Memory) -> Result<bool> {
    let app = m.ptr(m.at(application::globals::APP))?;
    if app == 0 {
        return Ok(false);
    }
    let holder = m.ptr(app + AUDIO_SYSTEM)?;
    if holder == 0 {
        return Ok(false);
    }
    let system = m.ptr(holder)?;
    if system == 0 {
        return Ok(false);
    }
    let sound = lookup_sound(m, system, b"war_taxes")?;
    let active = ACTIVE_VOICE.call(m, [sound])? as u8 != 0;
    if active {
        return Ok(false);
    }
    // Re-read the audio system and sound pointer before playback, matching
    // `0xec1635..0xec1688`.
    let app = m.ptr(m.at(application::globals::APP))?;
    let holder = if app != 0 { m.ptr(app + AUDIO_SYSTEM)? } else { 0 };
    let system = if holder != 0 { m.ptr(holder)? } else { 0 };
    if system == 0 {
        return Ok(false);
    }
    play_named(m, system, b"war_taxes")?;
    Ok(true)
}

pub(super) fn click(m: &Memory) -> Result<()> {
    let app = m.ptr(m.at(application::globals::APP))?;
    if app != 0 {
        let holder = m.ptr(app + AUDIO_SYSTEM)?;
        if holder != 0 {
            let system = m.ptr(holder)?;
            if system != 0 {
                play_named(m, system, b"click")?;
            }
        }
    }
    Ok(())
}

fn play_named(m: &Memory, system: usize, key: &[u8]) -> Result<()> {
    let sound = lookup_sound(m, system, key)?;
    let play: unsafe extern "C" fn(usize, usize, u32, f32, f32) = unsafe { std::mem::transmute(m.at(PLAY_SOUND)) };
    unsafe { play(system, sound, 0, 1.0, 0.0) };
    Ok(())
}

fn lookup_sound(m: &Memory, system: usize, key: &[u8]) -> Result<usize> {
    let mut name = game_string::empty();
    let at = name.as_mut_ptr() as usize;
    unsafe { game_string::set_inline(at as *mut u8, key) };
    LOOK_UP_SOUND.call(m, [system, at, 1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::publication::{
        InputPayload, OrderedCommand, OrderedInputReport, PublishedPlayerState, Revision, SimulationCompletion, SimulationWork, TicketOutcome, Viewer,
    };
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };
    use std::cell::Cell;

    thread_local! {
        static VOICE_ACTIVE: Cell<bool> = const { Cell::new(false) };
        static PLAYED_COUNT: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn observe_mode_preserves_the_displayed_country_across_revisions_and_checks_the_press_again_at_submission() {
        let _lock = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let bus = world_executor();
        let sender = Tag(0x0107_0000_0030_304f);
        let actor = Tag(0x0100_0001_0041_5246);
        let other = Tag(0x0100_0002_0047_4e45);
        let host = HostWindowId::from_addr(1);
        bus.install_world(true, SessionId::new(1).unwrap(), Viewer::from_tags(sender, actor)).unwrap();
        let publish = |rev, raised, frame| {
            let snap = WarTaxesSnapshot {
                actor,
                raised,
                frame: SpriteFrame::new(frame),
                eligible: true,
                main_tooltip: Default::default(),
                delayed_tooltip: Default::default(),
            };
            bus.publish_initial(Revision::new(rev), |b| {
                b.set_player(PublishedPlayerState { session_sender: sender, actor_country: Some(actor), war_taxes: Some(snap), ..Default::default() }).unwrap();
                Ok(())
            })
            .unwrap();
            let _guard = panels::GuiPassGuard::enter(m, None);
            active_war_taxes_snapshot().map(|s| war_taxes_order(&s, war_binding(host, &s)))
        };
        assert!(publish(1, false, 2).is_none());
        let order = publish(2, false, 1).unwrap();
        assert_eq!(Some(&order), publish(3, false, 1).as_ref());
        let action = super::super::Action::from(order.clone());
        let press = bus.capture_press(action.lifetime()).unwrap();
        assert_eq!(order.enqueue_with_press(None), Err(super::super::Refusal::Expired));
        let ticket = order.enqueue_with_press(Some(press)).unwrap();
        assert_eq!(order.enqueue(), Err(super::super::Refusal::Duplicate));
        assert_eq!(ticket.status(), super::super::Status::Pending);
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!("missing ordered input") };
        assert_eq!(batch.inputs.len(), 1);
        assert_eq!(
            batch.inputs[0].payload,
            InputPayload::Command { binding: press.binding, command: OrderedCommand::WarTaxes { actor, expected_raised: false, target_raised: true } }
        );
        let native = batch.inputs[0].ticket;
        bus.complete_simulation(
            dispatch.token,
            SimulationCompletion {
                input_reports: vec![OrderedInputReport::CommandPosted { ticket: native, postponements: 0, settled: None }],
                ..Default::default()
            },
        );
        assert_eq!(ticket.status(), super::super::Status::Posted);
        assert_eq!(order.enqueue(), Err(super::super::Refusal::Duplicate));
        assert!(bus.settle_posted_ticket(native, TicketOutcome::Rejected, None));
        assert_eq!(ticket.status(), super::super::Status::Rejected);
        assert_ne!(Some(&order), publish(4, true, 2).as_ref());
        assert_ne!(Some(&order), publish(5, false, 1).as_ref());
        war_host_destroyed(host);
        bus.switch_viewer(true, Viewer::from_tags(sender, other)).unwrap();
        assert!(publish(6, false, 1).is_none());
        assert_eq!(order.enqueue_with_press(Some(press)), Err(super::super::Refusal::Expired));
    }

    #[test]
    fn sound_condition_plays_once_only_when_no_matching_voice_is_active() {
        extern "C" fn lookup_sound(_system: usize, name_ptr: usize, flag: u8) -> usize {
            let text = unsafe { game_string::text(name_ptr as *const u8) };
            assert_eq!(text, b"war_taxes");
            assert_eq!(flag, 1);
            0xdead_beef
        }
        extern "C" fn active_voice(sound: usize) -> u8 {
            assert_eq!(sound, 0xdead_beef);
            u8::from(VOICE_ACTIVE.get())
        }
        extern "C" fn play_sound(_system: usize, sound: usize, flags: u32, volume: f32, pan: f32) {
            assert_eq!(sound, 0xdead_beef);
            assert_eq!(flags, 0);
            assert_eq!(volume.to_bits(), 1.0f32.to_bits());
            assert_eq!(pan.to_bits(), 0.0f32.to_bits());
            PLAYED_COUNT.set(PLAYED_COUNT.get() + 1);
        }

        register_checked(&crate::drawing::tests::declared());
        PLAYED_COUNT.set(0);
        let audio_sys = Object::new(0x20).u64(0, 1);
        let holder = Object::new(0x10).u64(0, audio_sys.at() as u64);
        let app = Object::new(AUDIO_SYSTEM + 8).u64(AUDIO_SYSTEM, holder.at() as u64);
        let image = Image::new();
        image
            .u64(application::globals::APP, app.at() as u64)
            .function(LOOK_UP_SOUND.rva(), lookup_sound as *const ())
            .function(ACTIVE_VOICE.rva(), active_voice as *const ())
            .function(PLAY_SOUND, play_sound as *const ());
        let m = image.memory();

        VOICE_ACTIVE.set(true);
        assert!(!play_war_taxes_sound_once(m).unwrap());
        assert_eq!(PLAYED_COUNT.get(), 0);

        VOICE_ACTIVE.set(false);
        assert!(play_war_taxes_sound_once(m).unwrap());
        assert_eq!(PLAYED_COUNT.get(), 1);
    }
}
