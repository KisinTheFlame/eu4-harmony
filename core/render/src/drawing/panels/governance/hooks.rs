//! The binders run before the country page vector is installed. The base
//! constructor has already saved its idler argument. Use it for slide
//! registration and layout, without following the world singleton.
use super::*;
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    objects::{
        campaign::globals::WORLD,
        gui::{classes, functions},
    },
};
use eu4_harmony_core_world::domain::CheckedCall;
const IDLER: usize = 0xb0;
pub(super) const COURT: usize = 0x1d3a168;
pub(super) const ESTATES: usize = 0x1d3ff50;
const COURT_REFRESH: usize = 0xed2be0;
const COURT_UPDATE: usize = 0xed1ad0;
const ESTATE_REFRESH: usize = 0xf295f0;
const ESTATE_UPDATE: usize = 0xf28e00;
const COURT_TIP: usize = 0xed6d90;
const GOV_TIP: usize = 0xf3a8a0;
const ESTATE_TIP: usize = 0xf29710;
static REGISTER: CheckedCall<2> = CheckedCall::direct(0xed10cd, "e8 fe ba 81 ff", "register the page for slides");

fn register(page: usize) {
    let m = hooked_memory();
    if let (Ok(idler), Ok(root)) = (m.ptr(page + IDLER), m.ptr(page + panels::ROOT)) {
        if idler != 0 && root != 0 {
            let _ = REGISTER.target().call(&m, [idler, root]);
        }
    }
}
// Replay the displaced load only on the native path. The image and
// register holding the page are checked at each hook site.
fn native_world() -> usize {
    unsafe { *((hooked_memory().base + WORLD) as *const usize) }
}

macro_rules! binder {
    ($name:ident, $native:literal, $bound:literal) => {
        mid_hook! { $name(ctx) -> Native = $native, Bound = $bound => {
            if panels::uses_ordered_inputs() {
                register(ctx.rsi);
                return Exit::Bound;
            }
            ctx.rax = native_world();
            Exit::Native
        }}
    };
}
binder!(COURT_BIND, 0xed10c6, 0xed1103);
binder!(GOV_BIND, 0xf3388e, 0xf338d2);
binder!(ESTATE_BIND, 0xf278b3, 0xf278f0);

macro_rules! layout {
    ($name:ident, $page:ident, $native:literal, $local:literal) => {
        mid_hook! { $name(ctx) -> Native = $native, Local = $local => {
            if panels::uses_ordered_inputs() {
                ctx.rbx = unsafe { *((ctx.$page + IDLER) as *const usize) };
                return Exit::Local;
            }
            ctx.rax = native_world();
            Exit::Native
        }}
    };
}
layout!(GOV_LAYOUT, rsi, 0xf34ff6, 0xf34ffd);
layout!(ESTATE_LAYOUT, r15, 0xf27b48, 0xf27b4f);

// Slot +0x10 replaces the native root. Drop its receivers and retire the
// standard lists while their windows still exist. The normal rebuild
// continues with the same page object.
fn before_rebuild(page: usize) {
    if !panels::on_gui_thread() {
        return;
    }
    let m = hooked_memory();
    let Ok(root) = m.ptr(page + panels::ROOT) else { return };
    let removed = DISPLAYS.with_borrow_mut(|pages| {
        let index = *pages.iter().find(|(_, d)| d.owner.is_some_and(|(host, _)| host.addr() == root))?.0;
        pages.remove(&index)
    });
    if let Some(mut d) = removed {
        d.retire(&m, true);
    }
    panels::pass::invalidate_projection();
}
macro_rules! rebuild {
    ($($hook:ident),*) => {$(
        replace_hook! { $hook(ctx) => {
            if panels::uses_ordered_inputs() { before_rebuild(ctx.rcx); }
            Replace::Original
        }}
    )*};
}
rebuild!(REBUILD_COURT, REBUILD_GOVERNMENT, REBUILD_ESTATES);

// The shared window builder takes a flag in DL. Its optional toggle
// follows the world singleton to the idler. The ordered projection owns
// visibility, so clear just that flag at these three callers. Replay the
// displaced MOV instructions without disturbing the other bits of RDX.
macro_rules! rebuild_flag {
    ($hook:ident,$page:ident,$resume:literal) => {
        mid_hook! { $hook(ctx) -> Native = $resume => {
            ctx.rcx = ctx.$page;
            ctx.rdx = (ctx.rdx & !0xff) | usize::from(!panels::uses_ordered_inputs());
            Exit::Native
        }}
    };
}
rebuild_flag!(COURT_TOGGLE, rbx, 0xed1a10);
rebuild_flag!(GOVERNMENT_TOGGLE, rsi, 0xf34f71);
rebuild_flag!(ESTATES_TOGGLE, rbx, 0xf2a0c1);

// Slot +0x18 tests the country's estate vector before showing the window.
// Go directly to the original show tail, with the page in RBX.
mid_hook! { ESTATE_SHOW(ctx) -> Native = 0xf2a0dd, Show = 0xf2a1b2 => {
    if panels::uses_ordered_inputs() {
        ctx.rbx = ctx.rcx;
        return Exit::Show;
    }
    ctx.r9 = native_world();
    Exit::Native
}}

// The government constructor calls refresh before the idler installs
// the page. Neither the page array nor a lease is required to return.
macro_rules! content {
    ($($hook:ident),*) => {$(
        replace_hook! { $hook(_ctx) => {
            if panels::uses_ordered_inputs() { Replace::Return } else { Replace::Original }
        }}
    )*};
}
content!(ADVISOR_POOL, COURT_VALUES, COURT_CONTROLS, GOV_VALUES, GOV_CONTROLS, ESTATE_VALUES, ESTATE_CONTROLS);

// +0x60 is an aggregate return, not an existing pair of live strings.
// A miss must still construct the empty result expected by the caller.
fn hover(out: usize, hit: usize) {
    let m = hooked_memory();
    let tip = tooltips::lookup(DisplayedObjectId::from_addr(hit));
    let mut buf = [0u8; 0x4c];
    let empty = game_string::empty();
    for offset in [0, game_string::OBJECT] {
        for (i, word) in empty.iter().enumerate() {
            let index = offset + i * 8;
            buf[index..index + 8].copy_from_slice(&word.to_ne_bytes());
        }
    }
    buf[0x40..0x44].copy_from_slice(&tip.as_ref().map_or([1, 0, 0, 1], |t| t.flags));
    if m.write(out, &buf).is_ok() {
        if let Some(tip) = tip {
            let _ = game_string::append_checked(&m, out, &tip.main);
            let _ = game_string::append_checked(&m, out + game_string::OBJECT, &tip.delayed);
        }
    }
}
macro_rules! provider {
    ($($hook:ident),*) => {$(
        replace_hook! { $hook(ctx) => {
            if !panels::uses_ordered_inputs() { return Replace::Original }
            hover(ctx.rdx, ctx.r8);
            ctx.rax = ctx.rdx;
            Replace::Return
        }}
    )*};
}
provider!(COURT_HOVER, GOV_HOVER, ESTATE_HOVER, PRIVILEGE_HOVER);

// A signal may arrive before demand resolution or after the published
// receiver has been retired. Child windows also get native refreshes.
content!(
    ABDICATE,
    EXTEND_REGENCY,
    DISINHERIT,
    ASSIGN_HEIR,
    SUPPORT_HEIR,
    FOCUS_ADM,
    FOCUS_DIP,
    FOCUS_MIL,
    GOV_RANK,
    STRENGTHEN,
    MODIFIER_BROWSER,
    GOVERNMENT_LEFT,
    GOVERNMENT_RIGHT,
    AGENDA,
    EXPAND_ADMINISTRATION,
    REFORM_REFRESH,
    PRIVILEGE_REFRESH
);
replace_hook! {REFORM_DIRTY(ctx) => {
    if !panels::uses_ordered_inputs() { return Replace::Original }
    ctx.rax = 0;
    Replace::Return
}}

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0xed0abb, "48 8d 05 a6 96 e6 00", "Court page class").uses(&[COURT]),
        Point::keep(0xf24886, "48 8d 05 c3 b6 e1 00", "Estates page class").uses(&[ESTATES]),
        Point::keep(0xf32e1e, "48 8d 05 23 ec e0 00", "Government page class").uses(&[classes::GOVERNMENT_VIEW]),
        Point::keep(0x10546c1, "48 89 9e b0 00 00 00", "page idler argument").uses(&[IDLER]),
        REGISTER.point(),
        Point::replace_hook(0xed18d0, "48 89 5c 24 08 48 89 74 24 10", "retire the court before rebuilding", &REBUILD_COURT),
        Point::replace_hook(0xf34ce0, "4c 8b dc 49 89 5b 10 49 89 6b 18", "retire government before rebuilding", &REBUILD_GOVERNMENT),
        Point::replace_hook(0xf2a070, "40 53 48 83 ec 20 48 8b d9", "retire estates before rebuilding", &REBUILD_ESTATES),
        Point::mid_hook(0xed1a0b, "b2 01 48 8b cb", "ordered court rebuild visibility", &COURT_TOGGLE),
        Point::mid_hook(0xf34f6c, "b2 01 48 8b ce", "ordered government rebuild visibility", &GOVERNMENT_TOGGLE),
        Point::mid_hook(0xf2a0bc, "b2 01 48 8b cb", "ordered estates rebuild visibility", &ESTATES_TOGGLE),
        Point::replace_hook(0xed5ad0, "48 8b c4 89 50 10 48 89 48 08 55 53 56 57 41 54", "published advisor pool after reconstruction", &ADVISOR_POOL),
        Point::replace_hook(0xed60a0, "48 89 5c 24 08 57 48 83 ec 20", "ordered abdicate callback", &ABDICATE),
        Point::replace_hook(0xed60f0, "48 89 5c 24 08 57 48 83 ec 20", "ordered extend regency callback", &EXTEND_REGENCY),
        Point::replace_hook(0xed6140, "48 89 5c 24 08 57 48 83 ec 20", "ordered disinherit callback", &DISINHERIT),
        Point::replace_hook(0xed6190, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56", "ordered assign heir callback", &ASSIGN_HEIR),
        Point::replace_hook(0xed64e0, "48 89 5c 24 08 57 48 83 ec 20", "ordered support heir callback", &SUPPORT_HEIR),
        Point::replace_hook(0xed65f0, "40 53 57 48 83 ec 28", "ordered focus adm callback", &FOCUS_ADM),
        Point::replace_hook(0xed6860, "40 53 57 48 83 ec 28", "ordered focus dip callback", &FOCUS_DIP),
        Point::replace_hook(0xed6ae0, "40 53 57 48 83 ec 28", "ordered focus mil callback", &FOCUS_MIL),
        Point::replace_hook(0xf38340, "48 89 5c 24 08 57 48 83 ec 20", "ordered gov rank callback", &GOV_RANK),
        Point::replace_hook(0xf38390, "48 83 ec 28 48 8b 05 dd 7a 40 01", "ordered strengthen callback", &STRENGTHEN),
        Point::replace_hook(0xf385e0, "48 89 4c 24 08 55 53 56 57 41 54 41 55", "ordered modifier browser callback", &MODIFIER_BROWSER),
        Point::replace_hook(0xf397e0, "48 89 5c 24 08 57 48 83 ec 20", "ordered government left callback", &GOVERNMENT_LEFT),
        Point::replace_hook(0xf398b0, "48 89 5c 24 08 57 48 83 ec 20", "ordered government right callback", &GOVERNMENT_RIGHT),
        Point::replace_hook(0xf28560, "40 53 41 56 48 83 ec 28", "ordered agenda callback", &AGENDA),
        Point::replace_hook(0x1057960, "48 89 5c 24 18 55 56 57 41 56", "ordered expand administration callback", &EXPAND_ADMINISTRATION),
        Point::replace_hook(0x1057ba0, "85 d2 0f 84 39 0c 00 00", "ordered reform refresh callback", &REFORM_REFRESH),
        Point::replace_hook(0x1098cd0, "48 89 5c 24 10 48 89 4c 24 08 55 56 57 41 54", "ordered privilege refresh callback", &PRIVILEGE_REFRESH),
        Point::replace_hook(0x1056ed0, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "ordered reform dirty callback", &REFORM_DIRTY),
        Point::replace_hook(0x1099500, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20", "ordered privilege hover callback", &PRIVILEGE_HOVER),
        Point::keep(0xed1103, "48 8b 8e a0 00 00 00", "court binder continuation"),
        Point::keep(0xf338d2, "48 8b 8e a0 00 00 00", "government binder continuation"),
        Point::keep(0xf278f0, "48 8b 8e a0 00 00 00", "estate binder continuation"),
        Point::keep(0xf34ffd, "48 8b 03 48 8b cb", "government layout continuation"),
        Point::keep(0xf27b4f, "48 8b 03 48 8b cb", "estate layout continuation"),
        Point::keep(0xf2a1b2, "48 8b 8b a0 00 00 00 48 8b 01", "estate show tail"),
        Point::method(classes::REFORM_SELECT, 0, 0x1058810, "reform selector class"),
        Point::mid_hook(0xed10bf, "48 8b 05 b2 ed 46 01", "bind court on its GUI idler", &COURT_BIND),
        Point::mid_hook(0xf33887, "48 8b 05 ea c5 40 01", "bind government on its GUI idler", &GOV_BIND),
        Point::mid_hook(0xf278ac, "48 8b 05 c5 85 41 01", "bind estates on its GUI idler", &ESTATE_BIND),
        Point::mid_hook(0xf34fef, "48 8b 05 82 ae 40 01", "government layout idler", &GOV_LAYOUT),
        Point::mid_hook(0xf27b41, "48 8b 05 30 83 41 01", "estates layout idler", &ESTATE_LAYOUT),
        Point::mid_hook(0xf2a0d6, "4c 8b 0d 9b 5d 41 01", "show estates without resolving the player", &ESTATE_SHOW),
        Point::keep(0xf34628, "48 8b 86 00 05 00 00 48 8b 48 10", "reform chooser root").uses(&[REFORM, REFORM_ROOT]),
        Point::keep(0x1098b66, "48 89 46 28", "privilege picker root").uses(&[PICKER_ROOT]),
        Point::keep(0xf29764, "c7 45 80 01 00 00 01", "default estate tooltip flags"),
        Point::replace_hook(COURT_REFRESH, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "published court refresh", &COURT_VALUES),
        Point::replace_hook(COURT_UPDATE, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "published court update", &COURT_CONTROLS),
        Point::replace_hook(functions::GOVERNMENT_CULTURES.rva(), "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20", "published government refresh", &GOV_VALUES),
        Point::replace_hook(
            functions::GOVERNMENT_CONTROLS.rva(),
            "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57",
            "published government update",
            &GOV_CONTROLS,
        ),
        Point::replace_hook(ESTATE_REFRESH, "48 89 5c 24 08 57 48 83 ec 20", "published estates refresh", &ESTATE_VALUES),
        Point::replace_hook(ESTATE_UPDATE, "40 55 53 56 57 41 54 41 55 41 56 41 57", "published estates update", &ESTATE_CONTROLS),
        Point::replace_hook(COURT_TIP, "48 89 5c 24 10 48 89 74 24 18 55 57 41 54 41 56", "published court hover", &COURT_HOVER),
        Point::replace_hook(GOV_TIP, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "published government hover", &GOV_HOVER),
        Point::replace_hook(ESTATE_TIP, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "published estates hover", &ESTATE_HOVER),
    ];
    for (class, refresh, update, tip) in [
        (COURT, COURT_REFRESH, COURT_UPDATE, COURT_TIP),
        (classes::GOVERNMENT_VIEW, functions::GOVERNMENT_CULTURES.rva(), functions::GOVERNMENT_CONTROLS.rva(), GOV_TIP),
        (ESTATES, ESTATE_REFRESH, ESTATE_UPDATE, ESTATE_TIP),
    ] {
        points.extend([
            Point::method(class, 0x48, refresh, "governance page refresh"),
            Point::method(class, 0x50, update, "governance page update"),
            Point::method(class, 0x60, tip, "governance tooltip provider"),
        ]);
    }
    points
}
