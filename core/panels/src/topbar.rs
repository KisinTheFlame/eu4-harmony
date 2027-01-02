//! Single-player top bar. Only the outer GUI pass writes widgets. Native
//! refreshes (including construction before the first publication) cannot
//! fall through to the country manager while waiting for a pass.
mod camera;
pub(crate) use camera::focus_province;
mod controls;
mod display;
mod format;
#[cfg(test)]
mod tests;

use super::{
    on_gui_thread,
    reconciler::{HostReconciler, Scope},
    scripted, uses_ordered_inputs,
    widgets::{Button, FrameTarget, Icon, WidgetPass, SPRITE},
    HostWindowId, IdlerId, PublicationLease, PublicationRoot, Tag, TOP, TOP_WINDOW,
};
pub(super) use controls::government_reforms;
use controls::Intent;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::PublishedTopbar;
use eu4_harmony_core_native::{
    hooked_memory,
    memory::Memory,
    objects::{GuiButton, GuiElement, GuiWindow, InGameIdler, Province, RouteOptions},
    points::{GameFunction, Point},
};
use eu4_harmony_remote::countries::LegitimacyKind;
use std::{
    cell::Cell,
    collections::BTreeMap,
    ffi::CStr,
    sync::atomic::{AtomicU64, Ordering},
};

pub const IDLER: usize = 0x648;
pub const SPEED: usize = 0x680;
const AGE_ICON: usize = 0x6b8;
const INITIALIZED: usize = 0x640;
const STABILITY: usize = 0x618;
const FREE: [usize; 4] = [0x61c, 0x620, 0x624, 0x62c];
const GOLDEN: usize = 0x2458ff8;
const NOTIFICATION_SIZE: usize = 0x20;
const NOTIFICATION: GameFunction<2> = GameFunction::at(0x116ba00);
const LOCATION: usize = 0x360;
const LAST_PROVINCE: usize = 0x28;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0x1435530, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "use the published top bar", &REFRESH),
        Point::keep(0x14355be, "e8 0d cc ff ff", "top bar calls the time and score refresh"),
        Point::keep(0x1436d7f, "66 c7 85 b0 00 00 00 2d 2d c7 85 b2 00 00 00 2d 00 00 00 66 c7 85 b6 00 00 00 00 00 41 b9 ff ff ff ff 4c 8b 85 b0 00 00 00 48 8b d6 49 8b 8e 58 06 00 00 e8 99 4f 06 00", "player scope for scripted top bar controls").uses(&[TOP_WINDOW]),
        Point::replace_hook(0x1437a20, "48 89 4c 24 08 56 57 48 83 ec 58", "cycle the published envoy pool", &CYCLE),
        Point::keep(0x1437a2b, "48 8b 81 48 06 00 00", "top bar map manager").uses(&[IDLER]),
        Point::keep(0x1437a38, "4c 8b 80 f0 12 00 00 41 80 b8 f5 00 00 00 00", "menu blocks envoy clicks").uses(&[InGameIdler::MENU, GuiWindow::OPEN]),
        Point::keep(0x1437a93, "ff 90 a0 00 00 00", "envoy button name").uses(&[GuiElement::NAME]),
        Point::keep(
            0x1437c5a,
            "e8 c1 81 3d ff 48 8b 87 48 06 00 00 48 8b 88 30 03 00 00 8b 43 20 48 8b 91 60 03 00 00 89 42 28",
            "remember the envoy camera destination",
        )
        .uses(&[IDLER, InGameIdler::APPLICATION, Province::ID, LOCATION, LAST_PROVINCE]),
        Point::keep(0x1436fe2, "48 89 ae b8 06 00 00", "age icon button").uses(&[AGE_ICON]),
        Point::keep(0x143592b, "48 89 75 a0 66 c7 45 a8 01 00", "player shield tag and flag options"),
        Point::keep(0x1435938, "4c 8b 81 18 02 00 00 48 8d 55 a0 48 8b c8 41 ff d0", "set player shield country").uses(&[GuiButton::SET_COUNTRY]),
        Point::keep(0x14359a3, "48 8b 07 48 8b cf ff 50 10 48 8b 03 33 d2 48 8b cb ff 90 70 01 00 00", "retire the generic shield right click")
            .uses(&[scripted::SIGNAL_UNSUBSCRIBE_SLOT, scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT]),
        Point::keep(0x1433c42, "ff 90 b0 02 00 00", "replace an age icon sprite").uses(&[SPRITE]),
        Point::keep(0x1433c7f, "ff 90 b0 02 00 00", "replace the age button sprite").uses(&[SPRITE]),
        Point::keep(0x14339aa, "44 88 2d 47 56 02 01", "last golden age appearance").uses(&[GOLDEN]),
        Point::keep(0x1436289, "41 80 be 40 06 00 00 00 74 56 45 39 a6 18 06 00 00", "compare stability after initialization").uses(&[INITIALIZED, STABILITY]),
        Point::keep(0x1436617, "41 89 96 1c 06 00 00", "remember free colonists").uses(&[FREE[0]]),
        Point::keep(0x14367e7, "41 89 96 20 06 00 00", "remember free merchants").uses(&[FREE[1]]),
        Point::keep(0x1436927, "41 89 96 24 06 00 00", "remember free missionaries").uses(&[FREE[2]]),
        Point::keep(0x1436a67, "41 89 96 2c 06 00 00", "remember free diplomats").uses(&[FREE[3]]),
        Point::keep(0x14362a3, "b9 20 00 00 00 e8 27 d0 5f 00", "allocate a top bar notification").uses(&[NOTIFICATION_SIZE]),
        Point::keep(NOTIFICATION, "48 89 4c 24 08 53 48 83 ec 20 48 8b d9 48 8d 05 e4 6d bf 00", "flash the changed top bar icon"),
    ]
}

fn ordered(m: &Memory, top: usize) -> Option<usize> {
    if !uses_ordered_inputs() {
        return None;
    }
    m.ptr(top + IDLER).ok().filter(|&id| id != 0)
}

replace_hook! {
    REFRESH(ctx) => {
        let m = hooked_memory();
        if let Some(idler) = ordered(&m, ctx.rcx) {
            if on_gui_thread() && m.ptr(idler + TOP) == Ok(ctx.rcx) {
                let _pass = super::GuiPassGuard::enter(&m, Some(idler));
            }
            Replace::Return
        } else {
            invalidate();
            Replace::Original
        }
    }
}

replace_hook! {
    CYCLE(ctx) => {
        let m = hooked_memory();
        let Some(idler) = ordered(&m, ctx.rcx) else { return Replace::Original };
        if on_gui_thread() && m.ptr(idler + TOP) == Ok(ctx.rcx) {
            if let Err(e) = camera::cycle(&m, idler, ctx.rcx, ctx.rdx) {
                log_once!("drawing: envoy camera unavailable: {e}");
            }
        }
        Replace::Return
    }
}

const ENVOYS: [(&CStr, &CStr); 4] = [
    (c"icon_settler", c"text_settlers"),
    (c"icon_merchant", c"text_merchants"),
    (c"icon_missionary", c"text_missionaries"),
    (c"icon_diplomat", c"text_diplomats"),
];

static GENERATION: AtomicU64 = AtomicU64::new(0);
thread_local! {
    static DISPLAY: Cell<Option<Display>> = const { Cell::new(None) };
}

pub fn invalidate() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
    if super::on_gui_thread() {
        DISPLAY.take();
        camera::reset();
    }
}

#[derive(Clone, Copy)]
struct Binding {
    generation: u64,
    top: HostWindowId,
    root: PublicationRoot,
}

impl Binding {
    fn new(top: usize, root: PublicationRoot) -> Self {
        Self { generation: GENERATION.load(Ordering::Relaxed), top: HostWindowId::from_addr(top), root }
    }

    fn matches(self, other: Self) -> bool {
        self.generation == other.generation && self.top == other.top && self.root.same_context(&other.root)
    }
}

#[derive(Default)]
struct Values {
    // Store final bytes, so sub-unit changes and different values in the
    // same abbreviated thousands bucket never reach the text renderer.
    texts: BTreeMap<&'static CStr, Vec<u8>>,
    gold: Option<bool>,
    age: Option<i32>,
    glow: Option<bool>,
    legitimacy: Option<Option<LegitimacyKind>>,
    subject: Option<Subject>,
    golden: Option<bool>,
    shield: Option<Tag>,
    country_locked: Option<bool>,
    sequence: Option<super::PublicationSeq>,
    missing_text: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Subject {
    Liberty(i32),
    Projection(i32),
}

struct Display {
    binding: Binding,
    main: usize,
    speed: usize,
    values: Values,
    controls: HostReconciler<Intent>,
    bound: bool,
}

struct Pass<'a, 'm> {
    top: usize,
    view: Scope<'a, 'm, Intent>,
}

pub fn project(m: &Memory, idler: IdlerId, lease: &PublicationLease<'_>) -> bool {
    if let Err(error) = update(m, idler.addr(), lease) {
        log_once!("drawing: top bar projection unavailable: {error}");
        return false;
    }
    true
}

fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>) -> Result<()> {
    let p = lease.publication();
    let player = p.player();
    let seen_as = p.root().viewer.seen_as();
    let country_locked = p
        .root()
        .viewer
        .acting_country()
        .is_none_or(|tag| !p.countries().summaries().is_empty() && p.countries().find_by_tag(tag).is_none_or(|c| c.owned_provinces == 0));
    let top = m.ptr(idler + TOP)?;
    if top == 0 || m.ptr(top + IDLER)? != idler {
        DISPLAY.take();
        camera::reset();
        return Ok(());
    }
    let (Some(bar), true) = (&player.topbar, seen_as.valid()) else {
        let _ = government_reforms(&WidgetPass::new(m, &|| !lease.is_revoked()), idler, eu4_harmony_core_domain::mechanics::ReformStatus::default());
        let _ = super::sync_country_view_lock(m, idler, country_locked, &|| !lease.is_revoked());
        DISPLAY.take();
        camera::reset();
        return Ok(());
    };
    let binding = Binding::new(top, p.root());
    let main = m.ptr(top + TOP_WINDOW)?;
    let speed = m.ptr(top + SPEED)?;
    if main == 0 {
        DISPLAY.take();
        return Ok(());
    }
    // No TLS borrow across callbacks. A reload may reuse every address.
    let mut display = DISPLAY.take().filter(|d| d.binding.matches(binding) && d.main == main && d.speed == speed).unwrap_or_else(|| Display {
        binding,
        main,
        speed,
        values: Values::default(),
        controls: HostReconciler::default(),
        bound: false,
    });
    let valid = || GENERATION.load(Ordering::Relaxed) == binding.generation && !lease.is_revoked();
    let w = WidgetPass::new(m, &valid);
    let host = &mut display.controls;
    host.attach(m, HostWindowId::from_addr(main), p.root());
    if !display.bound && uses_ordered_inputs() && on_gui_thread() {
        controls::bind(&mut host.begin_pass(&w, IdlerId::from_addr(idler))?)?;
        host.commit_bindings(|button, intent| controls::register(button, intent, binding.top))?;
        display.bound = true;
    }
    let v = &mut display.values;
    if v.sequence != Some(p.sequence()) || v.missing_text {
        let mut pass = Pass { top, view: host.begin_pass(&w, IdlerId::from_addr(idler))? };
        pass.apply(v, speed, bar)?;
        // The skipped native tail normally registers this host. Subsequent
        // publications are applied by scripted::reproject in the GUI pass.
        if v.sequence.is_none() && uses_ordered_inputs() {
            w.check()?;
            // Enter the same replace_hook as every other scripted host on first binding.
            w.refresh_scripted_host(main, seen_as, Tag(RouteOptions::NO_TAG))?;
        }
        v.missing_text = w.missing_text.get();
        v.sequence = Some(p.sequence());
    }
    if v.shield != Some(seen_as) && controls::shield(&w, main, idler, seen_as)? {
        v.shield = Some(seen_as);
    }
    if v.country_locked != Some(country_locked) && super::sync_country_view_lock(m, idler, country_locked, &valid)? {
        v.country_locked = Some(country_locked);
    }
    w.check()?;
    if w.changed.get() {
        crate::host().bump_gui_reuse_epoch();
    }
    DISPLAY.set(Some(display));
    Ok(())
}
