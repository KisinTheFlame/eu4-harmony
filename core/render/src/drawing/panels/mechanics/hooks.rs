//! The strip entry is already observed by interface::windows. Branch
//! between its prolog and first world load so its after observer still runs.
use super::*;
use eu4_harmony_core_native::{
    hooked_memory, mid_hook,
    objects::{campaign::globals::WORLD, gui::functions::CLOSE_PAPACY},
    replace_hook,
};
use eu4_harmony_core_world::domain::{
    development::DLC_DISABLED,
    mechanics::{ages::MANDATE_OF_HEAVEN, COURT_HELP, NATIVE_HELP},
};

mid_hook! {
    STRIP_LAYOUT(ctx) -> Native = 0x80ca13, Done = 0x80d578 => {
        if panels::uses_ordered_inputs() {
            return Exit::Done;
        }
        ctx.rdi = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    HERETIC_CLICK(ctx) -> Native = 0x1161c7b, Done = 0x1161dbe => {
        if panels::uses_ordered_inputs() {
            return Exit::Done;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    OFFICIAL_CLICK(ctx) -> Native = 0x1161ddb, Done = 0x1161f1c => {
        if panels::uses_ordered_inputs() {
            return Exit::Done;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    GLOW(ctx) -> Native = 0x814bc0, Done = 0x814c79 => {
        if panels::uses_ordered_inputs() {
            return Exit::Done;
        }
        ctx.rdx = ctx.rbp + 0xc0;
        Exit::Native
    }
}
// The ages window is a popup. Keep the native allocation, queue, close
// receiver, and disposal. Strip the live age pointer and native row build.
mid_hook! {
    AGE_SETUP(ctx) -> Native = 0xdeaf93, Done = 0xdeafa1 => {
        if panels::uses_ordered_inputs() {
            let _ = hooked_memory().write(ctx.rbx + AGE_POINTER, &0usize.to_ne_bytes());
            ctx.rcx = ctx.rbx;
            invalidate();
            return Exit::Done;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    AGE_OPEN(ctx) -> UnorderedEnabled = 0x1437ed4, UnorderedTls = 0x1437ead, Create = 0x1437eec, Skip = 0x1437f1d => {
        let m = hooked_memory();
        if !panels::uses_ordered_inputs() {
            if m.u8(m.at(MANDATE_OF_HEAVEN)) != Ok(0) && m.u8(m.at(DLC_DISABLED)) == Ok(0) {
                return Exit::UnorderedEnabled;
            }
            return Exit::UnorderedTls;
        }
        if !panels::on_gui_thread() || !ages_enabled() {
            return Exit::Skip;
        }
        let Ok(idler) = m.ptr(ctx.rdi + panels::topbar::IDLER) else { return Exit::Skip };
        if idler == 0 || close_others(&m, idler, None).is_err() {
            return Exit::Skip;
        }
        Exit::Create
    }
}
replace_hook! {
    AGES_REFRESH(ctx) => {
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        ctx.rax = usize::from(hooked_memory().u8(ctx.rcx + DISMISS) == Ok(0));
        Replace::Return
    }
}
// The constructor tail-jumps here. Reuse just the checked call to the
// private scripted subscriber, without running the native row constructors.
use eu4_harmony_core_world::domain::CheckedCall;
static BIND_CALL: CheckedCall<2> = CheckedCall::direct(0xdeb7c1, "e8 3a 17 00 00", "Subscribe the ages scripted controls");
const AGE_RECEIVER: usize = 0x210;
fn bind_ages(m: &Memory, owner: usize) -> Result<()> {
    let root = m.ptr(owner + AGE_ROOT)?;
    BIND_CALL.target().call(m, [root, owner + AGE_RECEIVER])?;
    Ok(())
}
replace_hook! {
    AGE_ROWS(ctx) => {
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        if panels::on_gui_thread() {
            if let Err(e) = bind_ages(&hooked_memory(), ctx.rcx) {
                log_once!("drawing: ages receiver binding failed: {e}");
            }
        }
        ctx.rax = 0;
        Replace::Return
    }
}
// CLOSE_PAPACY is a checked shared entry used even at teardown. Leave
// its hide and flag writes intact, skipping only the world lookup.
mid_hook! {
    PAPAL_CLOSE(ctx)->Native = 0x12d0a9c,Hide = 0x12d0ab2 => {
        if panels::ordered_mode() {
            return Exit::Hide;
        }
        ctx.rcx = unsafe { *((ctx.rax + 0x1e00) as *const usize) };
        Exit::Native
    }
}

mid_hook! {
    BLESSINGS_PANEL_CLOSE(ctx) -> Native = 0x80c74e, Hide = 0x80c770 => {
        if panels::ordered_mode() {
            return Exit::Hide;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}

macro_rules! suppress {
    ($name:ident) => {
        replace_hook! {$name(ctx) => {
            if !panels::uses_ordered_inputs() {
                return Replace::Original;
            }
            ctx.rax = 0;
            Replace::Return
        }}
    };
}

macro_rules! window_hook {
    ($name:ident,$view:ident,$mode:ident,$idler:literal) => {
        replace_hook! {$name(ctx) => {
            if !panels::uses_ordered_inputs() {
                return Replace::Original;
            }
            if panels::on_gui_thread() {
                let m = hooked_memory();
                let idler = if $idler { ctx.rcx } else { panels::gui_idler_addr() };
                if $idler || (idler != 0 && m.ptr(idler + $view.slot) == Ok(ctx.rcx)) {
                    if let Err(e) = change(&m, idler, $view, Mode::$mode) {
                        log_once!("drawing: mechanic toggle failed: {e}");
                    }
                } else if matches!(Mode::$mode, Mode::Hide) {
                    let _ = set_view(&m, ctx.rcx, $view, false);
                }
            }
            ctx.rax = 0;
            Replace::Return
        }}
    };
}
use eu4_harmony_core_native::{game_string, points::GameFunction};
pub(super) const BUILD_FACTIONS: GameFunction<1> = GameFunction::at(0x10c2b70);

fn faction_template() -> Vec<u8> {
    panels::with_active_lease(|lease| {
        let ResolvedDemand::Mechanic(data) = DEMANDS.read(&Query::Strip, lease)? else { return None };
        let Snapshot::Strip { slots, .. } = data.as_ref() else { return None };
        slots.iter().find_map(|slot| match slot.kind {
            StripKind::Factions(layout) => Some(layout.template()),
            _ => None,
        })
    })
    .flatten()
    .unwrap_or_else(|| b"default_faction_view".to_vec())
}

// Preserve the effective definition lookup, fallback, construction, and
// receiver subscriptions. The skipped prefix constructed two native strings.
// The checked epilog owns both strings and releases their storage.
mid_hook! {
    FACTION_SETUP(ctx) -> Native = 0x10c2b98, Build = 0x10c2e43, Done = 0x10c3201 => {
        let m = hooked_memory();
        if !panels::uses_ordered_inputs() {
            ctx.rdx = unsafe { *((m.base + WORLD) as *const usize) };
            return Exit::Native;
        }
        if !panels::on_gui_thread() {
            return Exit::Done;
        }
        let name = faction_template();
        let candidate = ctx.rbp - 0x60;
        // The frame reserves both 32-byte string objects before the hook.
        unsafe {
            ((ctx.rbp - 0x20) as *mut [usize; 4]).write(game_string::empty());
            (candidate as *mut [usize; 4]).write(game_string::empty());
        }
        if game_string::append_checked(&m, candidate, &name).is_err() {
            let _ = game_string::destroy_checked(&m, candidate);
            return Exit::Done;
        }
        ctx.rdi = isize::MAX as usize;
        Exit::Build
    }
}
suppress!(FACTION_ROWS);
suppress!(FACTION_BOOST);
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x1161c74, "48 8b 05 fd e1 1d 01", "Route heretic league clicks through published orders", &HERETIC_CLICK),
        Point::keep(0x1161c7b, "83 b8 1c 24 00 00 01", "Native heretic league state check"),
        Point::keep(0x1161dbe, "48 83 c4 28 c3", "Heretic league click epilog"),
        Point::mid_hook(0x1161dd4, "48 8b 05 9d e0 1d 01", "Route official league clicks through published orders", &OFFICIAL_CLICK),
        Point::keep(0x1161ddb, "83 b8 1c 24 00 00 01", "Native official league state check"),
        Point::keep(0x1161f1c, "48 83 c4 28 c3", "Official league click epilog"),
        Point::keep(BUILD_FACTIONS, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20", "Select a faction window"),
        Point::mid_hook(0x10c2b91, "48 8b 15 e0 d2 27 01", "Use published faction template", &FACTION_SETUP),
        Point::keep(0x10c2b98, "80 ba 66 1e 00 00 07", "Native faction viewer"),
        Point::keep(0x10c2e43, "48 8b 0d a6 66 28 01", "Faction definition lookup"),
        Point::keep(0x10c3201, "4c 8d 9c 24 80 00 00 00", "Faction builder epilog"),
        Point::keep(0x10c2c0f, "48 c7 45 e0 00 00 00 00", "Faction tag storage"),
        Point::keep(0x10c2e54, "48 8d 55 a0", "Faction template storage"),
        Point::keep(0x10c2c68, "48 bf ff ff ff ff ff ff ff 7f", "Faction string capacity limit"),
        Point::replace_hook(0x10c3670, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20", "Populate factions from published entries", &FACTION_ROWS),
        Point::replace_hook(0x10c42e0, "48 8b c4 48 89 58 10 48 89 68 18 48 89 70 20", "Use published faction boost orders", &FACTION_BOOST),
        Point::keep(0x830c4b, "48 8b b8 18 03 00 00", "Panel button strip shortcut setter").uses(&[project::SET_BUTTON_SHORTCUT]),
        Point::keep(0xde8d03, "4c 8b 81 b0 02 00 00", "Apply mechanic sprite by name").uses(&[project::SET_MECHANIC_SPRITE]),
        Point::replace_hook(0xdec390, "48 89 5c 24 10 48 89 4c 24 08 55 56 57 41 54", "Ages hover from displayed frame", &AGE_TIP),
        Point::replace_hook(0x10c3380, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "Faction hover from displayed frame", &FACTION_TIP),
        Point::replace_hook(0x115efe0, "48 89 5c 24 10 48 89 4c 24 08 55 56 57 41 54", "Empire hover from displayed frame", &EMPIRE_TIP),
        Point::replace_hook(0x12bfa40, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "Parliament hover from displayed frame", &DEBATE_TIP),
        Point::replace_hook(0x12d0ae0, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Papacy hover from displayed frame", &CURIA_TIP),
        Point::replace_hook(NATIVE_HELP, "48 89 5c 24 10 48 89 74 24 18 55 57 41 54 41 56", "Federation hover from displayed frame", &NATIVE_TIP),
        Point::replace_hook(COURT_HELP, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "Celestial empire hover from displayed frame", &CHINA_TIP),
        BIND_CALL.point(),
        Point::keep(0xdeb7b6, "48 8d 96 10 02 00 00 48 8b 4e 30", "Ages scripted button receiver").uses(&[AGE_RECEIVER]),
        Point::keep(0xdeaf9a, "48 89 4b 48", "Ages popup current age").uses(&[AGE_POINTER]),
        Point::replace_hook(0xdeb070, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20", "Build age rows from published values", &AGE_ROWS),
        Point::keep(0x814bcd, "49 8b 8d 98 11 00 00", "Panel button strip").uses(&[STRIP]),
        Point::keep(0x814c79, "49 8b 8d 80 12 00 00 80 79 30 00", "Empire view").uses(&[HRE.slot]),
        Point::keep(0x814cb1, "49 8b 8d 70 12 00 00 80 b9 c0 00 00 00 00", "Native view").uses(&[NATIVES.slot]),
        Point::keep(0x814cdd, "49 8b 8d b0 12 00 00 48 8b 81 a0 00 00 00 80 b8 f5 00 00 00 00", "Faction view").uses(&[FACTIONS.slot]),
        Point::keep(0x814cf9, "49 8b 8d c8 12 00 00 80 b9 40 04 00 00 00", "Celestial view").uses(&[CHINA.slot]),
        Point::keep(0x814d28, "49 8b 8d 98 12 00 00 80 79 08 00", "Papacy view").uses(&[PAPACY.slot]),
        Point::keep(0x814d3a, "49 8b 8d a0 12 00 00 80 39 00", "Great powers view").uses(&[POWERS.slot]),
        Point::keep(0x814d4b, "49 8b 8d c0 12 00 00 80 79 38 00", "Parliament view").uses(&[PARLIAMENT.slot]),
        Point::keep(0x115ef92, "48 8b 4b 28", "Empire root").uses(&[HRE.root]),
        Point::keep(0x115efa3, "48 8b 83 98 04 00 00 48 8b 88 78 01 00 00", "Empire electoral vote box").uses(&[HRE_VOTE_BOX, HRE_VOTE_BOX_ROOT]),
        Point::keep(0x1161c2a, "ff 50 60", "Raise the electoral vote box").uses(&[GuiWindow::RAISE_NODE]),
        Point::keep(0x1163372, "ff 90 70 01 00 00", "Right-click an electoral candidate").uses(&[eu4_harmony_core_native::objects::GuiButton::SET_RIGHT_CLICK]),
        Point::keep(0x1164041, "48 8b 98 a8 01 00 00", "Electoral candidate list").uses(&[GuiWindow::FIND_LIST_BOX]),
        Point::keep(0x1164b21, "ff 50 68", "Native reform support button lookup").uses(&[GuiWindow::FIND_BUTTON]),
        Point::keep(0xf4a482, "48 8b 8b a0 00 00 00", "Native root").uses(&[NATIVES.root]),
        Point::keep(0x11532c2, "48 8b 8b 80 00 00 00", "Great powers root").uses(&[POWERS.root]),
        Point::keep(0x12bfa12, "48 8b 4b 30", "Parliament root").uses(&[PARLIAMENT.root]),
        Point::keep(0xe27aa1, "48 8b 89 c0 03 00 00", "Celestial root").uses(&[CHINA.root]),
        Point::keep(0x12d0ab2, "48 8b 0b 48 85 c9", "Papacy root").uses(&[PAPACY.root]),
        Point::keep(0xdeaf3e, "48 89 43 30", "Ages popup window").uses(&[AGE_ROOT]),
        Point::keep(0xdea9da, "48 8d 05 4f a4 f3 00", "Ages popup class").uses(&[AGE_CLASS]),
        Point::keep(0xdec130, "c6 41 38 01 c3", "Ages dismissal").uses(&[DISMISS]),
        Point::keep(0x80da51, "8b 42 10", "Strip button kind").uses(&[KIND]),
        Point::keep(0x814cc7, "49 8b 8d 78 12 00 00 80 b9 a0 01 00 00 00", "Religious reforms view").uses(&[RELIGION.slot]),
        Point::keep(0x80d969, "48 8b 88 90 01 00 00", "Religious reforms root").uses(&[RELIGION.root]),
        Point::keep(0x80dd25, "48 8b 83 88 12 00 00 48 8b 48 28", "Blessings root").uses(&[BLESSINGS.slot]),
        Point::keep(0x814c8b, "49 8b 8d 88 12 00 00 80 79 30 00", "Blessings view"),
        Point::keep(0x80ca13, "4c 8b ef", "Native strip viewer"),
        Point::keep(0x80d578, "48 81 c4 f8 00 00 00", "Strip epilog"),
        Point::keep(0x814bc0, "48 8d 8f d0 15 00 00", "Native imperial reform query"),
        Point::keep(0xdeaf93, "48 8b 88 20 24 00 00", "Native age pointer"),
        Point::keep(0xdeafa1, "48 83 c4 20 5b", "Ages setup epilog"),
        Point::keep(0x1437ead, "65 48 8b 04 25 58 00 00 00", "Native ages thread-local switch"),
        Point::keep(0x1437ed4, "48 8b 8f 48 06 00 00", "Native close before ages"),
        Point::keep(0x1437eec, "48 8b 9f 48 06 00 00", "Ages allocation"),
        Point::keep(0x1437f1d, "48 8b 5c 24 38", "Ages popup epilog"),
        Point::keep(0x12d0a9c, "48 8b 01", "Native papacy manager"),
        Point::mid_hook(0x80ca0c, "48 8b 3d 65 34 b3 01", "Use projected strip after the extension observer prolog", &STRIP_LAYOUT),
        Point::mid_hook(0x814bb9, "48 8d 95 c0 00 00 00", "Leave imperial reform checks to simulation", &GLOW),
        Point::mid_hook_after_call(0xdeaf8c, "48 8b 05 e5 4e 55 01", "Bind the ages popup without a world pointer", &AGE_SETUP),
        Point::mid_hook(0x1437e9b, "80 3d 8a 80 f0 00 00", "Use the published ages switch", &AGE_OPEN),
        Point::mid_hook(0x80c747, "48 8b 05 2a 37 b3 01", "Close blessings without accessing the world manager", &BLESSINGS_PANEL_CLOSE),
        Point::keep(0x80c74e, "48 89 5c 24 30", "Native blessings close world list argument"),
        Point::keep(0x80c770, "48 8b 4b 28 48 83 c1 30", "Hide blessings window root"),
        Point::replace_hook(0xe1a170, "40 53 48 83 ec 20 48 8b 05 fb 5c 52 01 48 8b d9", "Hide blessings locally", &BLESSINGS_CLOSE),
        Point::replace_hook(0x139e050, "c6 81 a0 01 00 00 00 48 8b 89 90 01 00 00", "Hide religious reforms locally", &RELIGION_CLOSE),
        Point::mid_hook(CLOSE_PAPACY.rva() + 0x15, "48 8b 88 00 1e 00 00", "Close papacy without accessing the world manager", &PAPAL_CLOSE),
        Point::replace_hook(0x115b7e0, "40 55 53 56 57 41 54 41 55 41 56 41 57", "Empire from publication", &HRE_REFRESH),
        Point::replace_hook(0xe27b60, "48 89 5c 24 08 57 48 83 ec 50 48 8b d9", "Celestial from publication", &CHINA_REFRESH),
        Point::replace_hook(0x12d30e0, "48 8b c4 48 89 58 08 55 56 57 41 54 41 55 41 56", "Papacy from publication", &PAPACY_REFRESH),
        Point::replace_hook(0x11532e0, "48 89 5c 24 08 57 48 83 ec 40 48 8b f9", "Great powers from publication", &GP_REFRESH),
        Point::replace_hook(0x12c1520, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56", "Parliament from publication", &DEBATE_REFRESH),
        Point::replace_hook(0x10c35e0, "40 53 48 83 ec 20 48 83 b9 b0 00 00 00 00", "Factions from publication", &FACTION_REFRESH),
        Point::replace_hook(0xf4a4f0, "48 89 5c 24 10 48 89 74 24 18 55 57 41 54 41 56", "Natives from publication", &NATIVE_REFRESH),
        Point::replace_hook(0x1153450, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "Great power ranking from publication", &GP_LIST),
        Point::replace_hook(0xdec140, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9", "Golden era click from publication", &GOLDEN),
        Point::replace_hook(0x80da30, "48 89 5c 24 10 57 48 83 ec 50", "Panel button strip click from publication", &STRIP_CLICK),
        Point::replace_hook(0xdeb980, "48 89 5c 24 20 55 56 57 41 54 41 55 41 56 41 57", "Ages popup lifetime", &AGES_REFRESH),
        Point::replace_hook(0x80c610, "40 53 48 83 ec 20 48 8b d9", "Toggle hre locally", &HRE_TOGGLE),
        Point::replace_hook(0x80c670, "40 53 48 83 ec 20", "Toggle papacy locally", &PAPAL_TOGGLE),
        Point::replace_hook(0x80d790, "40 53 48 83 ec 20", "Toggle parliament locally", &PARL_TOGGLE),
        Point::replace_hook(0x80d6d0, "40 53 48 83 ec 20", "Toggle powers locally", &GP_TOGGLE),
        Point::replace_hook(0x80d860, "40 53 48 83 ec 20 48 8b d9", "Toggle china locally", &CHINA_TOGGLE),
        Point::replace_hook(0x80d8c0, "40 53 48 83 ec 20 48 8b d9", "Toggle natives locally", &NATIVE_TOGGLE),
        Point::replace_hook(0x80d670, "40 53 48 83 ec 20", "Hide papacy locally", &PAPAL_HIDE),
        Point::replace_hook(0x80d730, "40 53 48 83 ec 20", "Hide powers locally", &GP_HIDE),
        Point::replace_hook(0x80d800, "40 53 48 83 ec 20", "Hide parliament locally", &PARL_HIDE),
        Point::replace_hook(0x80d9e0, "40 53 48 83 ec 20", "Hide factions locally", &FACTION_HIDE),
        Point::replace_hook(0x115cbb0, "40 55 53 56 57 41 54 41 55 41 56 41 57", "Show hre locally", &HRE_SHOW),
        Point::replace_hook(0x12cc970, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "Show papacy locally", &PAPAL_SHOW),
        Point::replace_hook(0x12bf850, "48 89 5c 24 10 57 48 83 ec 40 48 8b f9", "Show parliament locally", &PARL_SHOW),
        Point::replace_hook(0x1153050, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "Show powers locally", &GP_SHOW),
        Point::replace_hook(0x10c3280, "40 53 48 83 ec 20", "Show factions locally", &FACTION_SHOW),
        Point::replace_hook(0xf4a390, "40 53 48 83 ec 20", "Show natives locally", &NATIVE_SHOW),
        Point::replace_hook(0xe27740, "48 89 5c 24 08 48 89 6c 24 20", "Show china locally", &CHINA_SHOW),
        Point::replace_hook(0x115ef60, "40 53 48 83 ec 20", "Hide hre locally", &HRE_CLOSE),
        Point::replace_hook(0x12bf9e0, "40 53 48 83 ec 20", "Hide parliament locally", &PARL_CLOSE),
        Point::replace_hook(0x1153290, "40 53 48 83 ec 20", "Hide powers locally", &GP_CLOSE),
        Point::replace_hook(0x10c3330, "40 53 48 83 ec 20", "Hide factions locally", &FACTION_CLOSE),
        Point::replace_hook(0xf4a450, "40 53 48 83 ec 20", "Hide natives locally", &NATIVE_CLOSE),
        Point::replace_hook(0xe27a80, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Hide china locally", &CHINA_CLOSE),
    ]
}
suppress!(HRE_REFRESH);
suppress!(CHINA_REFRESH);
suppress!(PAPACY_REFRESH);
suppress!(GP_REFRESH);
suppress!(DEBATE_REFRESH);
suppress!(FACTION_REFRESH);
suppress!(NATIVE_REFRESH);
suppress!(GP_LIST);
suppress!(GOLDEN);
replace_hook! {
    STRIP_CLICK(ctx) => {
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        panels::actions::panel_signal(DisplayedObjectId::from_addr(ctx.rdx));
        Replace::Return
    }
}
window_hook!(HRE_TOGGLE, HRE, Toggle, true);
window_hook!(PAPAL_TOGGLE, PAPACY, Toggle, true);
window_hook!(PARL_TOGGLE, PARLIAMENT, Toggle, true);
window_hook!(GP_TOGGLE, POWERS, Toggle, true);
window_hook!(CHINA_TOGGLE, CHINA, Toggle, true);
window_hook!(NATIVE_TOGGLE, NATIVES, Toggle, true);
window_hook!(PAPAL_HIDE, PAPACY, Hide, true);
window_hook!(GP_HIDE, POWERS, Hide, true);
window_hook!(PARL_HIDE, PARLIAMENT, Hide, true);
window_hook!(FACTION_HIDE, FACTIONS, Hide, true);
window_hook!(HRE_SHOW, HRE, Show, false);
window_hook!(PAPAL_SHOW, PAPACY, Show, false);
window_hook!(PARL_SHOW, PARLIAMENT, Show, false);
window_hook!(GP_SHOW, POWERS, Show, false);
window_hook!(FACTION_SHOW, FACTIONS, Show, false);
window_hook!(NATIVE_SHOW, NATIVES, Show, false);
window_hook!(CHINA_SHOW, CHINA, Show, false);
window_hook!(HRE_CLOSE, HRE, Hide, false);
window_hook!(PARL_CLOSE, PARLIAMENT, Hide, false);
window_hook!(GP_CLOSE, POWERS, Hide, false);
window_hook!(FACTION_CLOSE, FACTIONS, Hide, false);
window_hook!(NATIVE_CLOSE, NATIVES, Hide, false);
window_hook!(CHINA_CLOSE, CHINA, Hide, false);
window_hook!(BLESSINGS_CLOSE, BLESSINGS, Hide, false);
window_hook!(RELIGION_CLOSE, RELIGION, Hide, false);
// Most providers return a new aggregate in the caller's uninitialized
// storage. Missing content falls back to scripted controls or an empty result.
macro_rules! provider {
    ($name:ident, $root:expr) => {
        replace_hook! {$name(ctx) => {
            if !panels::uses_ordered_inputs() {
                return Replace::Original;
            }
            ctx.rax = tooltips::owner_hover(ctx.rcx, $root, ctx.rdx, ctx.r8, None);
            Replace::Return
        }}
    };
}
provider!(AGE_TIP, AGE_ROOT);
provider!(FACTION_TIP, FACTIONS.root);
provider!(EMPIRE_TIP, HRE.root);
provider!(DEBATE_TIP, PARLIAMENT.root);
provider!(CURIA_TIP, PAPACY.root);
replace_hook! {
    NATIVE_TIP(ctx) => {
        if eu4_harmony_core_world::domain::dialogs::formatting::formatting(ctx.rcx, ctx.r8) || !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        ctx.rax = tooltips::owner_hover(ctx.rcx, NATIVES.root, ctx.rdx, ctx.r8, None);
        Replace::Return
    }
}
// The celestial provider receives a live aggregate after the hit and
// returns a boolean. The shared hover router handles its published text.
replace_hook! {
    CHINA_TIP(ctx) => {
        if eu4_harmony_core_world::domain::dialogs::formatting::formatting(ctx.rcx, ctx.rdx) || !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        ctx.rax = 0;
        Replace::Return
    }
}
