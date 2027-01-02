//! Resolve both settings entry points against the same published participants.
use super::*;
use crate::drawing::publication::{InputPayload, MessageSettingSlot, WritebackKind};
use eu4_harmony_core_native::objects::campaign::functions::LOAD_CONTEXT as SETTINGS;
const SAVE: GameFunction<1> = GameFunction::at(0x8bfd50);
const REFRESH: GameFunction<1> = GameFunction::at(0x8239f0);
const SLOT: usize = 0x88;
const WINDOW: usize = 0x98;
const DONE: usize = 0x90;
const BUTTON: usize = 0x120;
const STATE: usize = 0x100;
const FILTER_ICON_FN: usize = 0x823fb0;
const ICON_EMBEDDED_MESSAGE: usize = 0x138;
const ICON_FILTER_ME_A: usize = 0x420;
const ICON_FILTER_ME_B: usize = 0x421;
const ICON_FILTER_INTERESTING: usize = 0x422;
const ICON_FILTER_OTHER: usize = 0x423;

pub(in crate::drawing) fn icon_visible(m: &Memory, idler: usize, icon: usize) -> Result<bool> {
    let Some(p) = Participants::resolve(m, icon + ICON_EMBEDDED_MESSAGE) else { return Ok(false) };
    let me = m.u8(idler + ICON_FILTER_ME_A)? != 0 || m.u8(idler + ICON_FILTER_ME_B)? != 0;
    let interesting = m.u8(idler + ICON_FILTER_INTERESTING)? != 0;
    let other = m.u8(idler + ICON_FILTER_OTHER)? != 0;
    Ok((me && p.own()) || (interesting && p.interesting) || (other && !p.interesting))
}

replace_hook! {
    FILTER_ICON(ctx) => {
        if !ordered() {
            return Replace::Original;
        }
        let m = hooked_memory();
        ctx.rax = usize::from(icon_visible(&m, ctx.rcx, ctx.rdx).unwrap_or(false));
        Replace::Return
    }
}

pub(super) fn ordered() -> bool {
    panels::uses_ordered_inputs() && panels::on_gui_thread()
}
pub(super) fn viewer() -> usize {
    panels::with_interface_session(|p| p.root().viewer.seen_as().0 as usize, || 0).unwrap_or(0)
}

#[derive(Clone, Copy)]
pub(super) struct Participants {
    primary: bool,
    secondary: bool,
    pub interesting: bool,
}
impl Participants {
    fn new(viewer: i16, primary: i16, secondary: i16, interest: impl Fn(i16) -> bool) -> Self {
        Self { primary: viewer == primary, secondary: viewer == secondary, interesting: interest(primary) || interest(secondary) }
    }
    pub(super) fn resolve(m: &Memory, msg: usize) -> Option<Self> {
        let primary = (m.u64(msg + 0x28).ok()? >> 32) as i16;
        let secondary = (m.u64(msg + 0x30).ok()? >> 32) as i16;
        panels::with_interface_session(
            |p| Some(Self::new(p.root().viewer.seen_as().index(), primary, secondary, |i| p.countries().by_index(i).is_some_and(|c| c.interesting_to_viewer))),
            || None,
        )
        .flatten()
    }
    pub(super) fn own(self) -> bool {
        self.primary || self.secondary
    }
    fn offset(self) -> usize {
        if self.primary {
            0x88
        } else if self.secondary {
            0x90
        } else if self.interesting {
            0x98
        } else {
            0xa0
        }
    }
}
fn resolve_message_setting_slot(m: &Memory, msg: usize) -> Option<usize> {
    let def = m.ptr(msg + 8).ok().filter(|&d| d != 0)?;
    m.ptr(def + Participants::resolve(m, msg)?.offset()).ok()
}
macro_rules! resolve {
    ($hook:ident,$native:literal,$done:literal) => {
        mid_hook! {
            $hook(ctx) -> Native = $native, Resolved = $done => {
                let m = hooked_memory();
                if ordered() {
                    ctx.rsi = resolve_message_setting_slot(&m, ctx.rbx).unwrap_or(0);
                    return Exit::Resolved;
                }
                ctx.rax = m.ptr(m.at(WORLD)).unwrap_or_default();
                Exit::Native
            }
        }
    };
}
resolve!(FROM_WINDOW, 0x124353f, 0x12435de);
resolve!(FROM_LOG, 0x821e0b, 0x821eaa);
mid_hook! {
    IDLER(ctx) -> Native = 0x1243766, Idler = 0x124376d => {
        if ordered() {
            ctx.rcx = panels::gui_idler_addr();
            return Exit::Idler;
        }
        let m = hooked_memory();
        ctx.rax = m.ptr(m.at(WORLD)).unwrap_or_default();
        Exit::Native
    }
}
macro_rules! rebuild {
    ($hook:ident,$next:literal) => {
        mid_hook! {
            $hook(ctx) -> Next = $next => {
                let m = hooked_memory();
                ctx.rdi = if ordered() { 0 } else { m.ptr(m.at(WORLD)).unwrap_or_default() };
                Exit::Next
            }
        }
    };
}
rebuild!(FIRST, 0x1241d82);
rebuild!(NEXT, 0x1241e10);
mid_hook! {
    REBUILD(ctx) -> Native = 0x1241db0, Filter = 0x1241dcb => {
        if ordered() {
            ctx.r8 = viewer();
            return Exit::Filter;
        }
        ctx.set_zf(hooked_memory().u8(ctx.rdi + World::PLAYER_KIND) == Ok(World::OBSERVE));
        Exit::Native
    }
}

fn confirm(m: &Memory, at: usize) -> Result<()> {
    let slot = m.ptr(at + SLOT)?;
    let win = m.ptr(at + WINDOW)?;
    if slot != 0 && win != 0 {
        let lookup = m.vslot(win, BUTTON)?;
        let checked = |name: &[u8]| -> Result<bool> {
            let field = game_string::with_string(m, name, |s| m.call(lookup, &[win, s]))?;
            Ok(m.i32(field + STATE)? == 1)
        };
        let root = panels::ordered_root().ok_or("expired message settings")?;
        panels::submit_input(
            root,
            InputPayload::UpdateMessageSettings {
                slot: MessageSettingSlot(slot),
                pause: checked(b"pause_button")?,
                popup: checked(b"popup_button")?,
                icon: checked(b"icon_button")?,
                log: checked(b"log_button")?,
                onmap: checked(b"onmap_button")?,
            },
        )?;
    }
    m.write(at + DONE, &[1])
}
replace_hook! {
    CONFIRM(ctx) => {
        if !ordered() {
            return Replace::Original;
        }
        if let Err(e) = confirm(&hooked_memory(), ctx.rcx) {
            log_once!("drawing: message settings unavailable: {e}");
        }
        Replace::Return
    }
}
pub(in crate::drawing) fn save(m: &Memory, slot: MessageSettingSlot, values: [bool; 5]) -> Result<WritebackKind> {
    m.write(slot.0 + native::MESSAGE_SETTINGS_MAP, &values.map(u8::from))?;
    SAVE.call(m, [SETTINGS.call(m, [])?])?;
    Ok(WritebackKind::MessageSettingsSaved)
}
pub(in crate::drawing) fn refresh(m: &Memory, idler: usize) -> Result<()> {
    REFRESH.call(m, [idler]).map(drop)
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x1241d7b, "48 8b 3d f6 e0 0f 01", "Start rebuilding the log", &FIRST).uses(&[WORLD]),
        Point::mid_hook(0x1241da9, "80 bf 66 1e 00 00 07", "Choose the published log viewer", &REBUILD).uses(&[World::PLAYER_KIND]),
        Point::mid_hook(0x1241e09, "48 8b 3d 68 e0 0f 01", "Continue rebuilding the log", &NEXT).uses(&[WORLD]),
        Point::keep(0x1241dcb, "48 8d 56 40 49 8b c9", "Filter a log row"),
        Point::mid_hook(0x1243538, "48 8b 05 39 c9 0f 01", "Settings from a message window", &FROM_WINDOW).uses(&[WORLD]),
        Point::mid_hook(0x821e04, "48 8b 05 6d e0 b1 01", "Settings from the message log", &FROM_LOG).uses(&[WORLD]),
        Point::mid_hook(0x124375f, "48 8b 05 12 c7 0f 01", "Settings window idler", &IDLER).uses(&[WORLD]),
        Point::keep(0x1243579, "49 8b b2 88 00 00 00", "Primary settings").uses(&[0x88]),
        Point::keep(0x124358e, "49 8b b2 90 00 00 00", "Secondary settings").uses(&[0x90]),
        Point::keep(0x12435ce, "49 8b b2 a0 00 00 00 eb 07 49 8b b2 98 00 00 00", "Other and interesting settings").uses(&[0xa0, 0x98]),
        Point::keep(0x12435de, "4c 8b 7d 60", "Construct message settings"),
        Point::keep(0x821eaa, "b9 90 01 00 00", "Construct log settings"),
        Point::keep(0x124376d, "48 8b 01 ff 50 70", "Get settings window parent"),
        Point::replace_hook(0x1243190, "48 89 5c 24 08 48 89 7c 24 10 55 48 8b ec 48 83 ec 40", "Order message settings changes", &CONFIRM),
        Point::keep(
            0x12431a5,
            "48 8b 99 88 00 00 00 48 85 db 0f 84 f8 02 00 00 48 8b 89 98 00 00 00 48 8b 01 4c 8b 80 20 01 00 00",
            "Settings fields and button lookup",
        )
        .uses(&[SLOT, WINDOW, BUTTON]),
        Point::keep(0x12431f7, "83 b8 00 01 00 00 01 0f 94 c0 88 43 13", "Pause setting").uses(&[STATE, 0x13]),
        Point::keep(0x1243453, "88 43 10", "Map text setting").uses(&[0x10]),
        Point::keep(0x12433c2, "88 43 11", "Log setting").uses(&[0x11]),
        Point::keep(0x1243292, "88 43 12", "Window setting").uses(&[0x12]),
        Point::keep(0x124332f, "88 43 14", "Icon setting").uses(&[0x14]),
        Point::keep(0x12434ad, "c6 87 90 00 00 00 01", "Finish editing settings").uses(&[DONE]),
        Point::keep(SAVE, "48 89 5c 24 08 48 89 74 24 20 57 41 54 41 55 41 56 41 57", "Save message settings"),
        Point::keep(REFRESH, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "Refresh message settings"),
        Point::replace_hook(
            FILTER_ICON_FN,
            "48 89 5c 24 08 48 89 74 24 10 48 8b 05 b7 be b1 01",
            "Filter right-side message icons against published participants",
            &FILTER_ICON,
        )
        .uses(&[WORLD]),
    ]
}

#[test]
fn participant_priority_is_independent_of_interest() {
    for (first, second, offset) in [(1, 1, 0x88), (1, 2, 0x88), (2, 1, 0x90), (2, 3, 0x98), (3, 2, 0x98), (3, 4, 0xa0)] {
        let p = Participants::new(1, first, second, |i| i == 2);
        assert_eq!(p.offset(), offset);
        assert_eq!(p.own(), first == 1 || second == 1);
        assert_eq!(p.interesting, first == 2 || second == 2);
    }
}
