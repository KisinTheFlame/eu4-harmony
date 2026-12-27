//! Single-player top bar. Only the outer GUI pass writes widgets. Native
//! refreshes (including construction before the first publication) cannot
//! fall through to the country manager while waiting for a pass.
use super::scripted;
#[cfg(test)]
use super::scripted::UPDATE_SCRIPTED_WINDOW;
use super::widgets::{Button, FrameTarget, Icon, WidgetPass};
use super::{
    actions::ApplyOutcome,
    local_actions::{self, PublishedLocalAction},
    DisplayedObjectId,
};
use super::{on_gui_thread, staged, uses_ordered_inputs, HostWindowId, IdlerId, PublicationLease, PublicationRoot, Tag, TOP, TOP_WINDOW};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::game_string::with_string;
#[cfg(test)]
use eu4_harmony_core_native::objects::gui::functions;
use eu4_harmony_core_native::{
    game_heap, game_string, hooked_memory,
    memory::Memory,
    objects::{
        camera::functions::LOOK_AT_PROVINCE, campaign::functions::QUEUE_POPUP, gui::window_gui, GuiButton, GuiElement, GuiWindow, InGameIdler, Map, Province,
        RouteOptions,
    },
    points::{GameFunction, Point},
};

use eu4_harmony_core_world::{
    domain::{EnvoySlotTarget, LegitimacyKind, ProvinceId, PublishedTopbar},
    envoys::EnvoyCount,
    MAX_PROVINCES,
};
use std::{
    cell::Cell,
    collections::BTreeMap,
    ffi::CStr,
    sync::atomic::{AtomicU64, Ordering},
};

pub(in crate::drawing) const IDLER: usize = 0x648;
pub(in crate::drawing) const SPEED: usize = 0x680;
const AGE_ICON: usize = 0x6b8;
const INITIALIZED: usize = 0x640;
const STABILITY: usize = 0x618;
const FREE: [usize; 4] = [0x61c, 0x620, 0x624, 0x62c];
use super::widgets::SPRITE;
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
    m.ptr(top + IDLER).ok().filter(|&id| id != 0 && m.u8(id + InGameIdler::MULTIPLAYER) == Ok(0))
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
            if let Err(e) = cycle(&m, idler, ctx.rcx, ctx.rdx) {
                log_once!("drawing: envoy camera unavailable: {e}");
            }
        }
        Replace::Return
    }
}

const LEGITIMACY: [(LegitimacyKind, &CStr, &CStr); 5] = [
    (LegitimacyKind::HordeUnity, c"icon_unity", c"text_unity"),
    (LegitimacyKind::Meritocracy, c"icon_meritocracy", c"text_meritocracy"),
    (LegitimacyKind::Devotion, c"icon_dev", c"text_dev"),
    (LegitimacyKind::RepublicanTradition, c"icon_rep", c"text_rep"),
    (LegitimacyKind::Legitimacy, c"icon_leg", c"text_leg"),
];
const ENVOYS: [(&CStr, &CStr); 4] = [
    (c"icon_settler", c"text_settlers"),
    (c"icon_merchant", c"text_merchants"),
    (c"icon_missionary", c"text_missionaries"),
    (c"icon_diplomat", c"text_diplomats"),
];

fn treasury(milli: i64) -> String {
    let amount = milli / 1000;
    if amount.unsigned_abs() >= 10_000 {
        format!("{}k", amount / 1000)
    } else {
        amount.to_string()
    }
}

fn personnel(n: i32) -> String {
    match n {
        ..1000 => n.to_string(),
        1000..100_000 => format!("{},{:03}", n / 1000, n % 1000),
        _ => format!("{}k", n / 1000),
    }
}

fn corruption(milli: i32) -> i32 {
    let ceil = milli / 1000 + i32::from(milli % 1000 > 0);
    if milli < 100_000 {
        ceil.min(99)
    } else {
        ceil
    }
}

// The section sign in game text is one Windows-1252 byte.
fn colored(color: u8, number: impl std::fmt::Display, reset: bool) -> Vec<u8> {
    let mut text = vec![0xa7, color];
    text.extend(number.to_string().bytes());
    if reset {
        text.extend_from_slice(b"\xa7W");
    }
    text
}

fn signed(n: i32, stability: bool) -> Vec<u8> {
    if n < 0 {
        colored(b'R', n, false)
    } else if n == 0 && !stability {
        colored(b'Y', n, false)
    } else {
        colored(b'W', format_args!("{n:+}"), false)
    }
}

fn power(n: i32, cap: i32) -> Vec<u8> {
    let color = if n == cap {
        b'G'
    } else if n > 0 && n < cap {
        b'W'
    } else {
        b'g'
    };
    colored(color, n, true)
}

fn legitimacy(kind: LegitimacyKind, milli: i32) -> Vec<u8> {
    let color = match milli {
        ..=33000 => b'R',
        33001..=66000 => b'Y',
        _ => b'W',
    };
    let mut bytes = colored(color, milli / 1000, false);
    if matches!(kind, LegitimacyKind::Meritocracy | LegitimacyKind::HordeUnity) {
        bytes.extend_from_slice(b"\xa7!");
    }
    bytes
}

pub(super) fn government_reforms(w: &WidgetPass, idler: usize, status: eu4_harmony_core_world::domain::mechanics::ReformStatus) -> Result<()> {
    let top = w.m.ptr(idler + TOP)?;
    if top == 0 {
        return Ok(());
    }
    let root = w.m.ptr(top + TOP_WINDOW)?;
    if root == 0 {
        return Ok(());
    }
    if let Some(b) = w.button(root, c"government_reforms_button")? {
        if (w.m.i32(b.0 + GuiButton::STATE)? == GuiButton::STATE_DISABLED) == status.enabled {
            let sprite: &[u8] = if status.enabled { b"GFX_government_reforms_button" } else { b"GFX_government_reforms_button_disabled" };
            with_string(w.m, sprite, |s| w.set(b.0, SPRITE, &[b.0, s]))?;
            w.enabled(b, status.enabled)?;
        }
    }
    if let Some(progress) = status.progress {
        if let Some(icon) = w.icon(root, c"government_reforms_progress")? {
            w.frame(FrameTarget::Icon(icon), progress)?;
        }
    }
    Ok(())
}

fn envoy(EnvoyCount { free, total }: EnvoyCount) -> Vec<u8> {
    let color = if free == 0 {
        b'g'
    } else if free == total {
        b'G'
    } else {
        b'W'
    };
    colored(color, format_args!("{free}/{total}"), true)
}

static GENERATION: AtomicU64 = AtomicU64::new(0);
thread_local! {
    static DISPLAY: Cell<Option<Display>> = const { Cell::new(None) };
    static CURSORS: Cell<Option<Cursors>> = const { Cell::new(None) };
}

pub(in crate::drawing) fn invalidate() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
    DISPLAY.take();
    CURSORS.take();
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

#[derive(Clone, Copy)]
struct Cursors {
    binding: Binding,
    next: [usize; 4],
}

fn destination(targets: &[EnvoySlotTarget], cursor: &mut usize, capital: Option<ProvinceId>) -> Option<ProvinceId> {
    // Only locatable entries count toward a match. The last physical
    // slot is a fallback only if that slot is itself locatable.
    let wanted = *cursor;
    *cursor = if wanted + 1 < targets.len() { wanted + 1 } else { 0 };
    let mut count = 0;
    for (index, target) in targets.iter().enumerate() {
        let province = match *target {
            EnvoySlotTarget::Unlocatable => continue,
            EnvoySlotTarget::AssignedWithoutProvince => None,
            EnvoySlotTarget::IdleCapital(id) => capital.or(id),
            EnvoySlotTarget::Province(id) => Some(id),
        };
        if count == wanted || index + 1 == targets.len() {
            return province;
        }
        count += 1;
    }
    None
}

fn cycle(m: &Memory, idler: usize, top: usize, button: usize) -> Result<()> {
    let menu = m.ptr(idler + InGameIdler::MENU)?;
    if button == 0 || (menu != 0 && m.u8(menu + GuiWindow::OPEN)? != 0) {
        return Ok(());
    }
    let name = m.call(m.vslot(button, GuiElement::NAME)?, &[button])?;
    let bytes = game_string::read_truncated(m, name, 32)?;
    let Some(index) = ENVOYS.iter().position(|(icon, _)| icon.to_bytes() == bytes) else { return Ok(()) };
    let target = super::with_interface_session(
        |p| {
            let player = p.player();
            let actor = player.actor_country?;
            let bar = player.topbar.as_ref()?;
            let pools = [&bar.colonist_targets, &bar.merchant_targets, &bar.missionary_targets, &bar.diplomat_targets];
            let capital = p.countries().find_by_tag(actor).and_then(|c| c.capital);
            let binding = Binding::new(top, p.root());
            let mut cursors = CURSORS.get().filter(|c| c.binding.matches(binding)).unwrap_or(Cursors { binding, next: [0; 4] });
            let id = destination(pools[index], &mut cursors.next[index], capital);
            CURSORS.set(Some(cursors));
            id
        },
        || None,
    )
    .flatten();
    let Some(id) = target else { return Ok(()) };
    // 0x80fe20 uses only the stable ID and map geometry. Resolve the
    // index against CMap's own bounded vector, never the world mirror.
    let Some(map) = Map::current(m)? else { return Ok(()) };
    let Some(province) = map.provinces().get(m, id.get() as usize, MAX_PROVINCES + 1)? else { return Ok(()) };
    if province.id(m)? as u32 != id.get() {
        return Ok(());
    }
    LOOK_AT_PROVINCE.call(m, [idler, province.addr()])?;
    let app = m.ptr(idler + InGameIdler::APPLICATION)?;
    if app != 0 {
        let location = m.ptr(app + LOCATION)?;
        if location != 0 {
            m.write(location + LAST_PROVINCE, &id.get().to_le_bytes())?;
        }
    }
    Ok(())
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
    actions: Option<BTreeMap<DisplayedObjectId, PublishedLocalAction>>,
}

struct Pass<'a> {
    m: &'a Memory,
    idler: usize,
    top: usize,
    main: usize,
    widgets: WidgetPass<'a>,
}

impl Pass<'_> {
    fn bind_buttons(&self) -> Result<BTreeMap<DisplayedObjectId, PublishedLocalAction>> {
        use eu4_harmony_core_world::domain::mechanics::Window;
        type Open = fn(&Memory, usize) -> Result<()>;
        let buttons: [(&CStr, Open); 5] = [
            (c"current_age_button", super::mechanics::open_ages_on_gui),
            (c"age_icon", super::mechanics::open_ages_on_gui),
            (c"great_power_button", |m, idler| super::mechanics::toggle(m, idler, Window::GreatPowers)),
            (c"open_build_interface_button", |m, idler| {
                if !super::close_builder_on_gui(m, idler, false)? {
                    super::builders::reopen_on_gui(m, idler)?;
                }
                Ok(())
            }),
            (c"government_reforms_button", |m, idler| {
                if super::governance::reforms_open(m, idler) {
                    super::close_country_pages(m, idler)?;
                } else if let Some(page) = super::CountryPageIndex::try_from_usize(3) {
                    super::close_conflicting_panels(m, idler)?;
                    super::open_country_page(m, idler, page)?;
                    super::governance::open_reforms(m, idler)?;
                }
                Ok(())
            }),
        ];
        let host = HostWindowId::from_addr(self.main);
        let mut actions = BTreeMap::new();
        for (name, open) in buttons {
            let button = DisplayedObjectId::from_addr(self.widgets.find(self.main, GuiWindow::FIND_BUTTON, name)?);
            if button.is_null() || actions.contains_key(&button) {
                continue;
            }
            let action = local_actions::register(host, button, move |m, idler| {
                open(m, idler.addr())?;
                Ok(ApplyOutcome::Rebuild)
            })
            .ok_or("top bar action capacity")?;
            actions.insert(button, action);
        }
        let top = self.top;
        for (name, _) in ENVOYS {
            let button = DisplayedObjectId::from_addr(self.widgets.find(self.main, GuiWindow::FIND_BUTTON, name)?);
            if button.is_null() || actions.contains_key(&button) {
                continue;
            }
            let action = local_actions::register(host, button, move |m, idler| {
                cycle(m, idler.addr(), top, button.addr())?;
                Ok(ApplyOutcome::Handled)
            })
            .ok_or("top bar envoy action capacity")?;
            actions.insert(button, action);
        }
        Ok(actions)
    }

    fn text(&self, values: &mut Values, window: usize, name: &'static CStr, bytes: &[u8]) -> Result<()> {
        let unchanged = values.texts.get(name).is_some_and(|old| old == bytes);
        self.widgets.update_text(
            unchanged,
            bytes,
            || self.widgets.label(window, name),
            || {
                values.texts.insert(name, bytes.to_vec());
            },
        )
    }

    fn child(&self, name: &[u8], show: Option<bool>) -> Result<usize> {
        self.widgets.check()?;
        let child = with_string(self.m, name, |at| self.widgets.call(self.main, GuiWindow::FIND_WINDOW, &[self.main, at, 1]))?;
        if let Some(show) = show.filter(|_| child != 0) {
            let gui = child + GuiWindow::GUI;
            self.widgets.set(gui, if show { window_gui::SHOW } else { window_gui::HIDE }, &[gui])?;
        }
        Ok(child)
    }

    fn sprite(&self, window: usize, slot: usize, name: &CStr, base: &str, golden: bool) -> Result<()> {
        let object = self.widgets.find(window, slot, name)?;
        if object != 0 {
            let key = if golden { format!("{base}_golden") } else { base.to_owned() };
            with_string(self.m, key.as_bytes(), |at| self.widgets.set(object, SPRITE, &[object, at]))?;
            // Replacing a single-frame icon leaves the sprite setter's -1 sentinel.
            if slot == GuiWindow::FIND_ICON {
                self.widgets.frame(FrameTarget::Icon(Icon(object)), 1)?;
            }
        }
        Ok(())
    }

    fn age_and_subject(&self, v: &mut Values, b: &PublishedTopbar) -> Result<()> {
        let subject = match b.liberty_desire_milli {
            Some(value) => Subject::Liberty(value / 1000),
            None => Subject::Projection(b.power_projection_milli / 1000),
        };
        let golden = b.in_golden_age;
        let swap = v.golden != Some(golden);
        if swap
            || v.subject != Some(subject)
            || !v.texts.contains_key(match subject {
                Subject::Liberty(_) => c"topbar_liberty_value",
                Subject::Projection(_) => c"text_powerprojection",
            })
        {
            let liberty = matches!(subject, Subject::Liberty(_));
            let switch = v.subject.is_none_or(|old| matches!(old, Subject::Liberty(_)) != liberty);
            let desire = self.child(b"liberty_desire_topbar", switch.then_some(liberty))?;
            let projection = self.child(b"powerprojection_topbar", switch.then_some(!liberty))?;
            match subject {
                Subject::Liberty(value) => self.text(v, desire, c"topbar_liberty_value", value.to_string().as_bytes())?,
                Subject::Projection(value) => self.text(v, projection, c"text_powerprojection", &signed(value, false))?,
            }
            if swap {
                for child in [desire, projection] {
                    self.sprite(child, GuiWindow::FIND_ICON, c"topbar_liberty_overlay", "GFX_topbar_liberty_overlay", golden)?;
                }
            }
            let active = if liberty { desire } else { projection };
            v.subject = (active != 0).then_some(subject);
        }
        if swap {
            for (slot, name, base) in [
                (GuiWindow::FIND_ICON, c"button_base", "GFX_age_frame_addon"),
                (GuiWindow::FIND_BUTTON, c"current_age_button", "GFX_age_button"),
                (GuiWindow::FIND_ICON, c"topbar_upper_left_bg", "GFX_topbar_bg"),
                (GuiWindow::FIND_ICON, c"topbar_upper_left_bg2", "GFX_topbar_portrait_value_bg"),
            ] {
                self.sprite(self.main, slot, name, base, golden)?;
            }
            self.widgets.check()?;
            // Native refresh compares this byte on return to synchronous play.
            self.m.write(self.m.at(GOLDEN), &[u8::from(golden)])?;
        }
        v.golden = Some(golden);
        self.text(v, self.main, c"age_title", b.age_title.as_bytes())?;
        let frame = b.age_icon_frame.raw();
        if v.age != Some(frame) {
            self.widgets.check()?;
            let age = self.m.ptr(self.top + AGE_ICON)?;
            if age != 0 {
                self.widgets.frame(FrameTarget::Icon(Icon(age)), frame)?;
                v.age = Some(frame);
            }
        }
        Ok(())
    }

    fn delta(&self, offset: usize, value: i32, slot: usize, name: &CStr) -> Result<()> {
        self.widgets.check()?;
        let address = self.top + offset;
        if self.m.i32(address)? == value {
            return Ok(());
        }
        let initialized = self.m.u8(self.top + INITIALIZED)? != 0;
        self.m.write(address, &value.to_le_bytes())?;
        if !initialized {
            return Ok(());
        }
        let icon = self.widgets.find(self.main, slot, name)?;
        if icon == 0 {
            return Ok(());
        }
        self.widgets.check()?;
        let storage = game_heap::new(self.m, NOTIFICATION_SIZE)?;
        if storage == 0 {
            return Ok(());
        }
        let popup = match NOTIFICATION.call(self.m, [storage, icon]) {
            Ok(popup) => popup,
            Err(e) => {
                game_heap::delete(self.m, storage, NOTIFICATION_SIZE)?;
                return Err(e);
            }
        };
        // The queue owns the allocation even if it rejects a duplicate.
        QUEUE_POPUP.call(self.m, [self.idler, popup])?;
        Ok(())
    }

    fn apply(&self, v: &mut Values, speed: usize, b: &PublishedTopbar) -> Result<()> {
        let main = self.main;
        self.text(v, main, c"PlayerNationText", b.player_nation_text.as_bytes())?;
        if v.glow != Some(b.player_shield_glow) {
            let glow = self.widgets.find(main, GuiWindow::FIND_ICON, c"player_shield_glow")?;
            if glow != 0 {
                self.widgets.visible(glow, b.player_shield_glow)?;
                v.glow = Some(b.player_shield_glow);
            }
        }
        if v.gold != Some(b.net_balance_negative) {
            if let Some(icon) = self.widgets.icon(main, c"icon_gold")? {
                self.widgets.frame(FrameTarget::Icon(icon), 1 + i32::from(b.net_balance_negative))?;
                v.gold = Some(b.net_balance_negative);
            }
        }
        self.text(v, main, c"text_gold", treasury(b.treasury_milli).as_bytes())?;
        self.text(v, main, c"text_manpower", personnel(b.manpower).as_bytes())?;
        self.text(v, main, c"text_sailors", personnel(b.sailors).as_bytes())?;
        self.text(v, main, c"text_corruption", corruption(b.corruption_milli).to_string().as_bytes())?;
        self.text(v, main, c"text_stability", &signed(b.stability, true))?;
        self.delta(STABILITY, b.stability, GuiWindow::FIND_ICON, c"icon_stability")?;
        self.text(v, main, c"text_prestige", &signed(b.prestige_milli / 1000, false))?;
        self.age_and_subject(v, b)?;
        government_reforms(&self.widgets, self.idler, b.government_reforms)?;
        for (kind, icon, text) in LEGITIMACY {
            let show = b.legitimacy_kind == Some(kind);
            if v.legitimacy != Some(b.legitimacy_kind) {
                self.widgets.visible(self.widgets.find(main, GuiWindow::FIND_ICON, icon)?, show)?;
                if let Some(label) = self.widgets.label(main, text)? {
                    self.widgets.visible(label.0, show)?;
                }
            }
            if show {
                self.text(v, main, text, &legitimacy(kind, b.legitimacy_equivalent_milli))?;
            }
        }
        v.legitimacy = Some(b.legitimacy_kind);
        for (i, pool) in [b.colonists, b.merchants, b.missionaries, b.diplomats].into_iter().enumerate() {
            let (icon, text) = ENVOYS[i];
            self.text(v, main, text, &envoy(pool))?;
            self.delta(FREE[i], pool.free as i32, GuiWindow::FIND_BUTTON, icon)?;
        }
        for (name, n, cap) in
            [(c"text_ADM", b.adm_power, b.adm_power_cap), (c"text_DIP", b.dip_power, b.dip_power_cap), (c"text_MIL", b.mil_power, b.mil_power_cap)]
        {
            self.text(v, main, name, &power(n, cap))?;
        }
        self.text(v, speed, c"text_score", &colored(if b.score_all_ranks_green { b'G' } else { b'W' }, b.score, false))?;
        self.text(v, speed, c"text_score_rank", b.score_rank_text.as_bytes())?;
        self.widgets.check()?;
        if self.m.u8(self.top + INITIALIZED)? == 0 {
            self.m.write(self.top + INITIALIZED, &[1])?;
        }
        Ok(())
    }

    fn shield(&self, tag: Tag) -> Result<bool> {
        let shield = self.widgets.find(self.main, GuiWindow::FIND_BUTTON, c"player_shield")?;
        if shield == 0 {
            return Ok(false);
        }
        let applied = self.widgets.country_shield(self.idler, Button(shield), tag, true)?;
        if applied {
            self.widgets.set(shield, GuiElement::INDEX, &[shield, 0])?;
        }
        Ok(applied)
    }
}

pub(in crate::drawing) fn project(m: &Memory, idler: IdlerId, lease: &PublicationLease<'_>) -> bool {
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
        CURSORS.take();
        return Ok(());
    }
    let (Some(bar), true) = (&player.topbar, seen_as.valid()) else {
        let _ = government_reforms(&WidgetPass::new(m, &|| !lease.is_revoked()), idler, eu4_harmony_core_world::domain::mechanics::ReformStatus::default());
        let _ = super::sync_country_view_lock(m, idler, country_locked, &|| !lease.is_revoked());
        DISPLAY.take();
        CURSORS.take();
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
        actions: None,
    });
    let valid = || GENERATION.load(Ordering::Relaxed) == binding.generation && !lease.is_revoked();
    let pass = Pass { m, idler, top, main, widgets: WidgetPass::new(m, &valid) };
    if display.actions.is_none() && uses_ordered_inputs() && on_gui_thread() {
        display.actions = Some(pass.bind_buttons()?);
    }
    let v = &mut display.values;
    if v.sequence != Some(p.sequence()) || v.missing_text {
        pass.apply(v, speed, bar)?;
        // The skipped native tail normally registers this host. Subsequent
        // publications are applied by scripted::reproject in the GUI pass.
        if v.sequence.is_none() && uses_ordered_inputs() {
            pass.widgets.check()?;
            // Enter the same replace_hook as every other scripted host on first binding.
            pass.widgets.refresh_scripted_host(main, seen_as, Tag(RouteOptions::NO_TAG))?;
        }
        v.missing_text = pass.widgets.missing_text.get();
        v.sequence = Some(p.sequence());
    }
    if v.shield != Some(seen_as) && pass.shield(seen_as)? {
        v.shield = Some(seen_as);
    }
    if v.country_locked != Some(country_locked) && super::sync_country_view_lock(m, idler, country_locked, &valid)? {
        v.country_locked = Some(country_locked);
    }
    pass.widgets.check()?;
    if pass.widgets.changed.get() {
        staged::bump_gui_reuse_epoch();
    }
    DISPLAY.set(Some(display));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::panels::{self, Revision, SessionId, Viewer};
    use eu4_harmony_core_native::{
        objects::{campaign::globals, gui::classes},
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn resource_thresholds_truncate_and_corruption_rounds_up() {
        for (amount, text) in [(9999999, "9999"), (10000000, "10k"), (-9999999, "-9999"), (-10999999, "-10k"), (-999, "0")] {
            assert_eq!(treasury(amount), text);
        }
        for (n, text) in [(-1, "-1"), (999, "999"), (1000, "1,000"), (10001, "10,001"), (99999, "99,999"), (100000, "100k"), (100999, "100k")] {
            assert_eq!(personnel(n), text);
        }
        for (milli, n) in [(-1001, -1), (-1, 0), (0, 0), (1, 1), (1000, 1), (99001, 99), (99999, 99), (100000, 100), (100001, 101)] {
            assert_eq!(corruption(milli), n);
        }
    }

    #[test]
    fn colors_use_game_bytes_and_only_power_and_envoys_reset_to_white() {
        assert_eq!(signed(0, true), b"\xa7W+0");
        assert_eq!(signed(0, false), b"\xa7Y0");
        assert_eq!(signed(13, false), b"\xa7W+13");
        assert_eq!(signed(-2, true), b"\xa7R-2");
        let ordinary = |n| legitimacy(LegitimacyKind::Legitimacy, n);
        assert_eq!(ordinary(33000), b"\xa7R33");
        assert_eq!(ordinary(33001), b"\xa7Y33");
        assert_eq!(ordinary(66000), b"\xa7Y66");
        assert_eq!(ordinary(66001), b"\xa7W66");
        assert_eq!(legitimacy(LegitimacyKind::Meritocracy, 99710), b"\xa7W99\xa7!");
        assert_eq!(legitimacy(LegitimacyKind::HordeUnity, 99710), b"\xa7W99\xa7!");
        assert_eq!(power(0, 999), b"\xa7g0\xa7W");
        assert_eq!(power(998, 999), b"\xa7W998\xa7W");
        assert_eq!(power(999, 999), b"\xa7G999\xa7W");
        assert_eq!(power(1000, 999), b"\xa7g1000\xa7W");
        assert_eq!(envoy(EnvoyCount { free: 0, total: 0 }), b"\xa7g0/0\xa7W");
        assert_eq!(envoy(EnvoyCount { free: 1, total: 2 }), b"\xa7W1/2\xa7W");
        assert_eq!(envoy(EnvoyCount { free: 2, total: 2 }), b"\xa7G2/2\xa7W");
    }

    #[test]
    fn envoy_matching_uses_locatable_order_but_wraps_at_physical_size() {
        use EnvoySlotTarget::*;
        let capital = ProvinceId::new(183).unwrap();
        let target = ProvinceId::new(42).unwrap();
        let mut cursor = 0;
        let targets = [Unlocatable, IdleCapital(None), AssignedWithoutProvince, Province(target)];
        for expected in [Some(capital), None, Some(target), Some(target), Some(capital)] {
            assert_eq!(destination(&targets, &mut cursor, Some(capital)), expected);
        }
        assert_eq!(destination(&[Province(target), Unlocatable], &mut cursor, Some(capital)), None);
        assert_eq!(cursor, 0);
        assert_eq!(destination(&[IdleCapital(Some(capital))], &mut cursor, None), Some(capital));
        assert_eq!(destination(&[], &mut cursor, None), None);
        assert_eq!(cursor, 0);
    }

    #[test]
    fn replacing_an_age_sprite_restores_the_single_icon_frame_only() {
        extern "C" fn find(root: usize, _: usize) -> usize {
            root
        }
        extern "C" fn replace(root: usize, _: usize) {
            unsafe {
                *((root + 8) as *mut i32) = -1;
            }
        }
        extern "C" fn frame(root: usize, frame: i32) {
            unsafe {
                *((root + 8) as *mut i32) = frame;
            }
        }
        let methods = Object::new(SPRITE + 8)
            .u64(GuiWindow::FIND_ICON, find as *const () as u64)
            .u64(GuiWindow::FIND_BUTTON, find as *const () as u64)
            .u64(SPRITE, replace as *const () as u64)
            .u64(GuiElement::FRAME, frame as *const () as u64);
        let root = Object::new(16).points_to(0, methods);
        let m = &Memory { base: 0 };
        let pass = Pass { m, idler: 0, top: 0, main: root.at(), widgets: WidgetPass::new(m, &|| true) };
        for golden in [false, true, false] {
            pass.sprite(root.at(), GuiWindow::FIND_ICON, c"button_base", "GFX_test", golden).unwrap();
            assert_eq!(m.i32(root.at() + 8), Ok(1));
            pass.sprite(root.at(), GuiWindow::FIND_BUTTON, c"current_age_button", "GFX_test", golden).unwrap();
            assert_eq!(m.i32(root.at() + 8), Ok(-1));
        }
    }

    #[test]
    fn text_writes_compare_displayed_bytes_and_rebinding_discards_them() {
        extern "C" fn find(root: usize, _: usize) -> usize {
            root + 8
        }
        extern "C" fn set(field: *mut u32, _: usize, _: usize) {
            unsafe { *field.add(2) += 1 }
        }
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(functions::TEXT_SET.rva(), set as *const ());
        let m = image.memory();
        let window = Object::new(24).u64(8, m.at(classes::TEXT_BOX) as u64).points_to(0, Object::new(0xa0).u64(GuiWindow::FIND_TEXT, find as *const () as u64));
        let valid = Cell::new(true);
        let bound = || valid.get();
        let pass = Pass { m, idler: 0, top: 0, main: window.at(), widgets: WidgetPass::new(m, &bound) };
        let mut values = Values::default();
        let write = |v: &mut Values, n| pass.text(v, window.at(), c"text_gold", treasury(n).as_bytes());
        write(&mut values, 10000000).unwrap();
        write(&mut values, 10999999).unwrap();
        assert_eq!(m.u32(window.at() + 16), Ok(1));
        write(&mut values, 11000000).unwrap();
        write(&mut Values::default(), 11000000).unwrap();
        valid.set(false);
        assert!(write(&mut values, 12000000).is_err());
        assert_eq!(m.u32(window.at() + 16), Ok(3));
    }

    #[test]
    fn unchanged_publications_skip_setters_and_only_changes_after_initialization_flash() {
        extern "C" fn find(root: usize, _: usize) -> usize {
            root
        }
        extern "C" fn set(root: usize, _: usize, _: usize) {
            unsafe { *((root + 8) as *mut u32) += 1 }
        }
        extern "C" fn frame(root: usize, n: u32) {
            unsafe {
                *((root + 12) as *mut u32) = n;
                *((root + 16) as *mut u32) += 1
            }
        }
        extern "C" fn show(root: usize) {
            unsafe { *((root + 20) as *mut u32) += 1 }
        }
        extern "C" fn hide(root: usize) {
            unsafe { *((root + 24) as *mut u32) += 1 }
        }
        extern "C" fn alloc(size: usize) -> usize {
            size
        }
        extern "C" fn flash(size: usize, icon: usize) -> usize {
            if size == 32 {
                icon
            } else {
                0
            }
        }
        extern "C" fn queue(idler: usize, icon: usize) {
            if icon == idler {
                unsafe { *((idler + 28) as *mut u32) += 1 }
            }
        }
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image
            .function(functions::TEXT_SET.rva(), set as *const ())
            .function(game_heap::NEW.rva(), alloc as *const ())
            .function(NOTIFICATION.rva(), flash as *const ())
            .function(QUEUE_POPUP.rva(), queue as *const ());
        let m = image.memory();
        let methods = classes::TEXT_BOX;
        image
            .u64(methods + GuiWindow::FIND_ICON, find as *const () as u64)
            .u64(methods + GuiWindow::FIND_BUTTON, find as *const () as u64)
            .u64(methods + GuiWindow::FIND_TEXT, find as *const () as u64)
            .u64(methods + GuiElement::FRAME, frame as *const () as u64)
            .u64(methods + GuiElement::SHOW, show as *const () as u64)
            .u64(methods + GuiElement::HIDE, hide as *const () as u64);
        let main = Object::new(TOP + 8).u64(0, m.at(methods) as u64);
        let speed = Object::new(32).u64(0, m.at(methods) as u64);
        let top = Object::new(0x700).i32(STABILITY, -1);
        let pass = Pass { m, idler: main.at(), top: top.at(), main: main.at(), widgets: WidgetPass::new(m, &|| true) };
        // The child windows and the age sprites have already been bound.
        let mut values = Values { golden: Some(false), subject: Some(Subject::Projection(0)), ..Default::default() };
        values.texts.insert(c"text_powerprojection", Vec::new());
        let mut bar = PublishedTopbar { legitimacy_kind: Some(LegitimacyKind::Devotion), net_balance_negative: true, ..Default::default() };
        pass.apply(&mut values, speed.at(), &bar).unwrap();
        assert_eq!(m.u8(top.at() + INITIALIZED), Ok(1));
        assert_eq!(m.u32(main.at() + 28), Ok(0));
        assert_eq!(m.u32(main.at() + 12), Ok(2));
        assert_eq!(m.u32(main.at() + 20), Ok(2));
        assert_eq!(m.u32(main.at() + 24), Ok(9));
        let writes = m.u32(main.at() + 8).unwrap();
        assert_eq!(m.u32(speed.at() + 8), Ok(2));
        bar.treasury_milli = 999;
        pass.widgets.changed.set(false);
        pass.apply(&mut values, speed.at(), &bar).unwrap();
        assert!(!pass.widgets.changed.get());
        assert_eq!(m.u32(main.at() + 8), Ok(writes));
        assert_eq!(m.u32(main.at() + 16), Ok(1));
        bar.legitimacy_kind = None;
        bar.stability = 1;
        bar.merchants = EnvoyCount { free: 1, total: 2 };
        bar.score_all_ranks_green = true;
        pass.apply(&mut values, speed.at(), &bar).unwrap();
        pass.apply(&mut values, speed.at(), &bar).unwrap();
        assert_eq!(m.u32(main.at() + 28), Ok(2));
        assert_eq!(m.u32(main.at() + 8), Ok(writes + 2));
        assert_eq!(m.u32(main.at() + 24), Ok(19));
        assert_eq!(m.u32(speed.at() + 8), Ok(3));
        assert_eq!(values.texts[c"text_score"], b"\xa7G0");
    }

    #[test]
    fn duplicate_top_bar_lookups_share_one_action_until_invalidation() {
        extern "C" fn find(root: usize, _: usize) -> usize {
            root + 8
        }
        let _lock = panels::test_publication_lock();
        let root = panels::world_executor().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let image = Image::new();
        let m = image.memory();
        let main = Object::new(16).points_to(0, Object::new(0x100).u64(GuiWindow::FIND_BUTTON, find as *const () as u64));
        let pass = Pass { m, idler: 0, top: 0, main: main.at(), widgets: WidgetPass::new(m, &|| true) };
        let actions = pass.bind_buttons().unwrap();
        assert_eq!(actions.len(), 1);
        let button = DisplayedObjectId::from_addr(main.at() + 8);
        DISPLAY.set(Some(Display { binding: Binding::new(main.at(), root), main: main.at(), speed: 0, values: Values::default(), actions: Some(actions) }));
        assert!(panels::actions::published(button).is_some());
        invalidate();
        assert!(panels::actions::published(button).is_none());
    }

    #[test]
    fn observe_without_a_country_projects_the_sender_without_an_actor() {
        extern "C" fn find_none(_: usize, _: usize) -> usize {
            0
        }
        extern "C" fn refresh(main: usize, tag: u64, _: usize, _: usize) {
            (Memory { base: 0 }).write(main + 8, &tag.to_le_bytes()).unwrap();
        }
        let _lock = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        image.function(UPDATE_SCRIPTED_WINDOW.rva(), refresh as *const ());
        let observer = Tag(0x0107_0384_0030_304f);
        let bus = panels::world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Observe { session_sender: observer, country_in_view: None }).unwrap();
        let root = bus
            .publish_initial(Revision::new(1), |b| {
                b.set_player(panels::PublishedPlayerState { session_sender: observer, topbar: Some(PublishedTopbar::default()), ..Default::default() })?;
                Ok(())
            })
            .unwrap();
        let main = Object::new(16).points_to(
            0,
            Object::new(0x100)
                .u64(GuiWindow::FIND_ICON, find_none as *const () as u64)
                .u64(GuiWindow::FIND_TEXT, find_none as *const () as u64)
                .u64(GuiWindow::FIND_BUTTON, find_none as *const () as u64),
        );
        let idler = Object::new(0x2000);
        let top = Object::new(0x700).u64(IDLER, idler.at() as u64).u64(TOP_WINDOW, main.at() as u64);
        idler.set(TOP, &top.at().to_le_bytes());
        // Keep age sprites and child windows bound, as in the setter test.
        let mut values = Values { golden: Some(false), subject: Some(Subject::Projection(0)), ..Default::default() };
        values.texts.insert(c"text_powerprojection", Vec::new());
        DISPLAY.set(Some(Display { binding: Binding::new(top.at(), root), main: main.at(), speed: 0, values, actions: None }));
        let lease = bus.acquire().unwrap();
        update(m, idler.at(), &lease).unwrap();
        assert_eq!(m.u64(main.at() + 8), Ok(observer.0));
        assert_eq!(m.u8(top.at() + INITIALIZED), Ok(1));
        assert_eq!(m.u8(idler.at() + panels::COUNTRY_VIEW_LOCKED), Ok(1));
        assert_eq!(DISPLAY.take().unwrap().values.sequence, Some(lease.sequence()));
    }

    #[test]
    fn envoy_clicks_use_only_the_published_actor_and_map_geometry() {
        extern "C" fn name(button: usize) -> usize {
            button + 8
        }
        extern "C" fn pan(idler: usize, province: usize) {
            unsafe {
                *(idler as *mut usize) = province;
            }
        }
        let _lock = panels::test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let actor = Tag(0x0100_0001_0041_5246);
        let bus = panels::world_executor();
        let idler = Object::new(0x2000)
            .points_to(InGameIdler::MENU, Object::new(0x100))
            .points_to(InGameIdler::APPLICATION, Object::new(LOCATION + 8).points_to(LOCATION, Object::new(0x30)));
        let top = Object::new(0x700).u64(IDLER, idler.at() as u64);
        idler.set(TOP, &top.at().to_ne_bytes());
        assert_eq!(ordered(m, top.at()), None);
        bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
        assert_eq!(ordered(m, top.at()), Some(idler.at()));
        let binding = Binding::new(top.at(), panels::ordered_root().unwrap());
        assert!(!binding.matches(Binding::new(top.at() + 8, binding.root)));
        invalidate();
        assert!(!binding.matches(Binding::new(top.at(), binding.root)));
        idler.set(InGameIdler::MULTIPLAYER, &[1]);
        assert_eq!(ordered(m, top.at()), None);
        idler.set(InGameIdler::MULTIPLAYER, &[0]);
        let provinces = Object::new(3 * Province::SIZE).i32(Province::SIZE + Province::ID, 1).i32(2 * Province::SIZE + Province::ID, 2);
        let map =
            Object::new(Map::PROVINCES + 24).u64(Map::PROVINCES, provinces.at() as u64).u64(Map::PROVINCES + 8, (provinces.at() + 3 * Province::SIZE) as u64);
        image.u64(globals::MAP, map.at() as u64).function(LOOK_AT_PROVINCE.rva(), pan as *const ());
        let button = Object::new(40).string(8, "icon_merchant").points_to(0, Object::new(0xa8).u64(GuiElement::NAME, name as *const () as u64));
        let click = || cycle(m, idler.at(), top.at(), button.at()).unwrap();
        click();
        assert_eq!(m.ptr(idler.at()), Ok(0));
        let bar = PublishedTopbar {
            merchant_targets: Box::new([EnvoySlotTarget::Province(ProvinceId::new(2).unwrap()), EnvoySlotTarget::IdleCapital(ProvinceId::new(1))]),
            ..Default::default()
        };
        bus.publish_initial(Revision::new(1), |b| {
            b.set_player(panels::PublishedPlayerState { actor_country: Some(actor), session_sender: actor, topbar: Some(bar), ..Default::default() })?;
            Ok(())
        })
        .unwrap();
        let menu = m.ptr(idler.at() + InGameIdler::MENU).unwrap();
        m.write(menu + GuiWindow::OPEN, &[1]).unwrap();
        click();
        assert_eq!(m.ptr(idler.at()), Ok(0));
        m.write(menu + GuiWindow::OPEN, &[0]).unwrap();
        let location = m.ptr(m.ptr(idler.at() + InGameIdler::APPLICATION).unwrap() + LOCATION).unwrap();
        for expected in [2, 1, 2] {
            click();
            assert_eq!(m.ptr(idler.at()), Ok(provinces.at() + expected * Province::SIZE));
            assert_eq!(m.u32(location + LAST_PROVINCE), Ok(expected as u32));
        }
        invalidate();
        click();
        assert_eq!(m.u32(location + LAST_PROVINCE), Ok(2));
    }
}
