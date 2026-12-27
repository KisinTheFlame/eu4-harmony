use super::{panels, select, Page, CAPTION, QUERY};
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    memory::Memory,
    objects::{
        campaign::{globals, Tag},
        gui::{classes, diplomacy_page},
        GuiManager, GuiSignal,
    },
    points::Point,
};
use eu4_harmony_core_world::domain::CheckedCall;

const PAGE_IDLER: usize = 0xb0;
static REGISTER_SLIDES: CheckedCall<2> = CheckedCall::direct(0xef8bed, "e8 de 3f 7f ff", "register the foreign page for slides");

fn register_slides(m: &Memory, page: usize) {
    if let (Ok(idler), Ok(root)) = (m.ptr(page + PAGE_IDLER), m.ptr(page + panels::ROOT)) {
        if idler != 0 && root != 0 {
            let _ = REGISTER_SLIDES.target().call(m, [idler, root]);
        }
    }
}

pub(super) fn points() -> Vec<Point> {
    const DIP: usize = Page::Diplomacy.class();
    const TRADE: usize = Page::Trade.class();
    const SUBJECTS: usize = Page::Subjects.class();
    vec![
        Point::keep(0xef7bd4, "48 8d 05 65 30 e4 00", "diplomacy page class").uses(&[DIP]),
        Point::keep(0x101f2be, "48 8d 05 53 16 d3 00", "trade page class").uses(&[TRADE]),
        Point::keep(0xf532bf, "4d 8b 8d c0 00 00 00", "subject viewer").uses(&[super::SUBJECT_VIEWER]),
        Point::keep(0xf53391, "49 8b 8d c8 00 00 00", "selected subject").uses(&[super::SELECTED_SUBJECT]),
        Point::keep(0xf5e7ee, "41 ff 90 60 02 00 00", "subject benefit icon state").uses(&[super::subjects::BONUS_STATE]),
        Point::keep(0xf5cbda, "f3 0f 10 0d e6 49 e6 00 ff 90 e8 02 00 00", "subject benefit icon scale")
            .uses(&[super::subjects::BONUS_SCALE, super::subjects::ICON_SCALE_SLOT]),
        Point::keep(0xf5c758, "4c 8b 82 80 00 00 00", "interaction icon availability").uses(&[eu4_harmony_core_native::objects::GuiElement::ENABLE]),
        Point::keep(0xf4ee86, "48 8d 05 2b 52 df 00", "subjects page class").uses(&[SUBJECTS]),
        Point::keep(0xf5caa8, "ff 90 18 02 00 00", "subject flag country").uses(&[eu4_harmony_core_native::objects::GuiButton::SET_COUNTRY]),
        Point::keep(0xf5dc63, "ff 90 b0 02 00 00", "subject type sprite").uses(&[super::subjects::SUBJECT_SPRITE_SLOT]),
        Point::method(classes::ICON_SIGNAL, GuiSignal::SUBSCRIBE, 0xfbe3f0, "Subject and trade company icon click subscription"),
        Point::replace_hook(0xefd450, "40 55 53 56 57 41 54 41 55 41 56 41 57", "published diplomacy refresh", &DIP_REFRESH),
        Point::replace_hook(0xefa000, "48 89 4c 24 08 55 53 56 57 41 54 41 55", "published diplomacy update", &DIP_UPDATE),
        Point::replace_hook(0xefc090, "40 55 53 56 57 41 54 41 55 41 56 41 57", "published opinion list", &OPINIONS),
        Point::replace_hook(0x10230f0, "40 55 53 56 57 41 54 41 55 41 56 41 57", "published trade refresh", &TRADE_REFRESH),
        Point::replace_hook(0x10215a0, "48 8b c4 48 89 58 20 55 56 57 41 54", "published trade update", &TRADE_UPDATE),
        Point::replace_hook(0xf52d10, "48 89 5c 24 08 48 89 74 24 10 57", "published subject refresh", &SUBJECT_REFRESH),
        Point::replace_hook(0xf50d20, "40 55 53 56 57 41 54 41 55 41 56 41 57", "published subject update", &SUBJECT_UPDATE),
        Point::replace_hook(0xf0bdc0, "48 89 5c 24 10 48 89 4c 24 08 55 56", "published selected diplomacy tab", &TAB_REFRESH),
        Point::replace_hook(0xf0d9b0, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "published refresh after diplomacy", &AFTER_ACTION),
        Point::replace_hook(diplomacy_page::HOVER, "48 89 5c 24 18 48 89 54 24 10", "published diplomacy tooltip", &DIP_HOVER),
        Point::replace_hook(0x1024c40, "48 89 5c 24 18 48 89 54 24 10", "published trade tooltip", &TRADE_HOVER),
        Point::replace_hook(0xf53210, "4c 89 44 24 18 48 89 54 24 10", "published subjects tooltip", &SUBJECT_HOVER),
        Point::method(Page::Diplomacy.class(), 0x48, 0xefd450, "Diplomacy refresh"),
        Point::method(Page::Diplomacy.class(), 0x50, 0xefa000, "Diplomacy update"),
        Point::method(Page::Trade.class(), 0x48, 0x10230f0, "Trade refresh"),
        Point::method(Page::Trade.class(), 0x50, 0x10215a0, "Trade update"),
        Point::method(Page::Trade.class(), 0x60, 0x1024c40, "Trade tooltip"),
        Point::method(Page::Subjects.class(), 0x48, 0xf52d10, "Subjects refresh"),
        Point::method(Page::Subjects.class(), 0x50, 0xf50d20, "Subjects update"),
        Point::method(Page::Subjects.class(), 0x60, 0xf53210, "Subjects tooltip"),
        Point::mid_hook(0x82143e, "48 8b 70 20 48 8b ce", "open diplomacy without native action setup", &OPEN),
        Point::keep(0x82144a, "ba 04 00 00 00 48 8b cf e8 39 f5 ff ff", "open the diplomacy page before selecting"),
        Point::mid_hook(0xf0188e, "4c 8b 15 e3 e5 43 01", "select the country before the first world load", &SELECT),
        Point::keep(0xf01db2, "48 83 c4 58 5f 5b c3", "diplomacy selector early return"),
        Point::keep(0xf018c6, "4c 89 97 48 01 00 00", "diplomacy viewer").uses(&[panels::scripted::DIPLOMACY_FROM_COUNTRY]),
        REGISTER_SLIDES.point(),
        Point::mid_hook(0xef8bdf, "48 8b 05 92 72 44 01", "keep diplomacy initialization on the GUI", &INIT),
        Point::keep(0xef8c2b, "48 8b 8e a0 00 00 00", "resume diplomacy control binding").uses(&[panels::ROOT]),
        Point::mid_hook(0xef8cbe, "48 8b 05 b3 71 44 01", "initialize diplomacy from the publication", &VIEWER),
        Point::keep(0xef8ce7, "48 8b 96 38 01 00 00", "compare initial diplomacy target").uses(&[diplomacy_page::TARGET]),
        Point::mid_hook(0xf00679, "48 8b 05 50 d2 43 01", "skip live enemy lookup on diplomacy switch", &SWITCH),
        Point::keep(0xf006bf, "48 8b 5c 24 50 48 8b 74 24 58 48 83 c4 40 5f", "diplomacy switch exit"),
        Point::keep(0xf1611c, "48 8d 9f 78 0a 00 00", "folded opinion search text").uses(&[QUERY]),
        Point::keep(0xef3493, "4c 8b b8 90 02 00 00", "diplomatic action caption").uses(&[CAPTION]),
        Point::keep(0xef3573, "45 33 c0 48 8d 55 f7 48 8b cf 41 ff d7", "set localized category caption"),
        Point::mid_hook(0x101f7d0, "48 8b 05 a1 06 32 01", "initialize trade without the world", &TRADE_INIT),
        Point::keep(0x101f81b, "49 8b 8e a0 00 00 00", "bind trade controls").uses(&[panels::ROOT]),
        Point::mid_hook(0xf4fc2a, "48 8b 05 47 02 3f 01", "initialize subjects without the world", &SUBJECT_INIT),
        Point::keep(0xf4fc7e, "48 8b b3 a0 00 00 00", "bind subject controls").uses(&[panels::ROOT]),
        Point::mid_hook(0x101ffe2, "48 8b 05 e7 d8 31 01", "defer initial trade figures to publication", &TRADE_LAYOUT),
        Point::keep(0x1020690, "4c 89 65 a0 4c 89 65 b0 4c 89 65 a8", "trade chart scratch vector").uses(&[CHART_DISPLACEMENT]),
        Point::keep(0x10214c2, "48 8d 4d 68 e8 95 41 07 ff", "second trade chart slice label destruction").uses(&[SECOND_SLICE_LABEL]),
        Point::keep(0x10214cc, "48 8d 8d b8 00 00 00 e8 88 41 07 ff", "first trade chart slice label destruction").uses(&[FIRST_SLICE_LABEL]),
        Point::keep(0x10214d9, "48 8d 4d a0 e8 ce 80 eb ff", "trade chart scratch destruction").uses(&[CHART_DISPLACEMENT]),
        Point::keep(0x1020aae, "49 8b be a0 00 00 00", "trade layout from GUI height").uses(&[panels::ROOT]),
        Point::mid_hook(0xf50585, "48 8b 05 ec f8 3e 01", "subject layout from GUI height", &SUBJECT_LAYOUT),
        Point::keep(0xf505ab, "49 8b 8e a0 00 00 00", "resume subject scaling").uses(&[panels::ROOT]),
        Point::mid_hook(0xef9a48, "48 8b 05 29 64 44 01", "diplomacy scaling GUI manager", &DIP_MANAGER),
        Point::keep(0xef9a5a, "49 8b 9c 24 c0 01 00 00", "resume diplomacy layout"),
        Point::mid_hook(0xef9c42, "48 8b 0d 2f 62 44 01", "diplomacy scaling height", &DIP_HEIGHT),
        Point::keep(0xef9c61, "41 c6 85 bf 09 00 00 00", "apply diplomacy layout"),
        Point::mid_hook(0x821bc1, "48 8b 05 b0 e2 b1 01", "use published country tab eligibility", &TAB_STATUS),
        Point::keep(0x821cef, "48 8b 5c 24 50 48 8b 74 24 58 48 83 c4 40 5f c3", "tab strip exit"),
        Point::keep(0x821c04, "80 bf eb 12 00 00 00", "subjects tab lock").uses(&[super::SUBJECTS_LOCKED]),
    ]
}

replace_hook! { DIP_REFRESH(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){panels::pass::invalidate_projection();}
    Replace::Return
}}
replace_hook! { DIP_UPDATE(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){panels::pass::invalidate_projection();}
    Replace::Return
}}
replace_hook! { OPINIONS(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){panels::pass::invalidate_projection();}
    Replace::Return
}}
replace_hook! { TRADE_REFRESH(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){panels::pass::invalidate_projection();}
    Replace::Return
}}
replace_hook! { TRADE_UPDATE(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){panels::pass::invalidate_projection();}
    Replace::Return
}}
replace_hook! { SUBJECT_REFRESH(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){panels::pass::invalidate_projection();}
    Replace::Return
}}
replace_hook! { SUBJECT_UPDATE(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){panels::pass::invalidate_projection();}
    Replace::Return
}}
replace_hook! { TAB_REFRESH(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){panels::pass::invalidate_projection();}
    Replace::Return
}}
replace_hook! { AFTER_ACTION(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){panels::pass::invalidate_projection();}
    Replace::Return
}}
replace_hook! { DIP_HOVER(ctx)=>{
    if !panels::uses_ordered_inputs() || eu4_harmony_core_world::domain::dialogs::formatting::formatting(ctx.rcx,ctx.r8) {
        return Replace::Original;
    }
    ctx.rax = panels::tooltips::country_hover(ctx.rcx, ctx.rdx, ctx.r8, Some((panels::scripted::DIPLOMACY_FROM_COUNTRY, diplomacy_page::TARGET)));
    Replace::Return
}}
replace_hook! { TRADE_HOVER(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    ctx.rax = panels::tooltips::country_hover(ctx.rcx, ctx.rdx, ctx.r8, None);
    Replace::Return
}}
replace_hook! { SUBJECT_HOVER(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    ctx.rax = panels::tooltips::subject_hover(ctx.rcx, ctx.rdx, ctx.r8);
    Replace::Return
}}

mid_hook! { OPEN(ctx)-> Native=0x821445,Local=0x82144a=>{
    ctx.rsi=hooked_memory().ptr(ctx.rax+8*4).unwrap_or_default();
    ctx.rcx=ctx.rsi;
    if panels::uses_ordered_inputs(){Exit::Local}else{Exit::Native}
}}
mid_hook! { SELECT(ctx)-> Native=0xf01895,Local=0xf01db2=>{
    let m=hooked_memory();
    if !panels::uses_ordered_inputs(){
        ctx.r10=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
        return Exit::Native
    }
    if panels::on_gui_thread(){let _=select(&m,ctx.rdi,Tag(ctx.rbx as u64));}
    Exit::Local
}}
mid_hook! { INIT(ctx)-> Native=0xef8be6,Local=0xef8c2b=>{
    let m=hooked_memory();
    if panels::uses_ordered_inputs(){
        register_slides(&m,ctx.rsi);
        return Exit::Local
    }
    ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
    Exit::Native
}}
mid_hook! { VIEWER(ctx)-> Native=0xef8cc5,Local=0xef8ce7=>{
    if panels::uses_ordered_inputs(){
        ctx.rax=panels::ordered_root().map_or(0,|r|r.viewer.seen_as().0 as usize);
        return Exit::Local
    }
    let m=hooked_memory();ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
    Exit::Native
}}
mid_hook! { SWITCH(ctx)-> Native=0xf00680,Local=0xf006bf=>{
    if panels::uses_ordered_inputs(){return Exit::Local}
    let m=hooked_memory();ctx.rax=m.ptr(m.at(globals::COUNTRY_MANAGER)).unwrap_or_default();
    Exit::Native
}}

mid_hook! { TRADE_INIT(ctx)-> Native=0x101f7d7,Local=0x101f81b=>{
    let m=hooked_memory();
    if panels::uses_ordered_inputs(){
        register_slides(&m,ctx.r14);
        return Exit::Local
    }
    ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
    Exit::Native
}}
mid_hook! { SUBJECT_INIT(ctx)-> Native=0xf4fc31,Local=0xf4fc7e=>{
    let m=hooked_memory();
    if panels::uses_ordered_inputs(){
        register_slides(&m,ctx.rbx);
        return Exit::Local
    }
    ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
    Exit::Native
}}
const CHART: usize = 0x60;
const CHART_DISPLACEMENT: usize = 0usize.wrapping_sub(CHART);
const SECOND_SLICE_LABEL: usize = 0x68;
const FIRST_SLICE_LABEL: usize = 0xb8;

fn height(m: &Memory, manager: GuiManager) -> usize {
    manager.scene(m).ok().flatten().and_then(|scene| scene.size().read_array(m).ok()).map_or(0, |[_, h]| h as usize)
}
mid_hook! { TRADE_LAYOUT(ctx)-> Native=0x101ffe9,Local=0x1020aae=>{
    let m=hooked_memory();
    if !panels::uses_ordered_inputs(){
        ctx.rax=m.ptr(m.at(globals::COUNTRY_MANAGER)).unwrap_or_default();
        return Exit::Native
    }
    // The epilogue always destroys this scratch vector and both pie-slice label
    // strings constructed inside the skipped native chart builder.
    let _=m.write(ctx.rbp-CHART,&[0;24]);
    unsafe {
        ((ctx.rbp + SECOND_SLICE_LABEL) as *mut [usize; 4]).write(game_string::empty());
        ((ctx.rbp + FIRST_SLICE_LABEL) as *mut [usize; 4]).write(game_string::empty());
    }
    let manager=GuiManager::current(&m).ok().flatten();
    ctx.rsi=manager.map_or(0,|g|g.addr());
    ctx.r15=manager.map_or(0,|g|height(&m,g));
    Exit::Local
}}
mid_hook! { SUBJECT_LAYOUT(ctx)-> Native=0xf5058c,Local=0xf505ab=>{
    let m=hooked_memory();
    if !panels::uses_ordered_inputs(){
        ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
        return Exit::Native
    }
    let manager=GuiManager::current(&m).ok().flatten();
    ctx.rbx=manager.map_or(0,|g|g.addr());
    ctx.r13=manager.map_or(0,|g|height(&m,g));
    Exit::Local
}}

mid_hook! { DIP_MANAGER(ctx)->Native=0xef9a4f,Local=0xef9a5a=>{
    let m=hooked_memory();
    if !panels::uses_ordered_inputs(){ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();return Exit::Native}
    ctx.r14=GuiManager::current(&m).ok().flatten().map_or(0,|g|g.addr());
    Exit::Local
}}
mid_hook! { DIP_HEIGHT(ctx)->Native=0xef9c49,Local=0xef9c61=>{
    let m=hooked_memory();
    if !panels::uses_ordered_inputs(){ctx.rcx=m.ptr(m.at(globals::WORLD)).unwrap_or_default();return Exit::Native}
    ctx.rcx=GuiManager::current(&m).ok().flatten().map_or(0,|g|height(&m,g));
    Exit::Local
}}
mid_hook! { TAB_STATUS(ctx)->Native=0x821bc8,Local=0x821cef=>{
    let m=hooked_memory();
    if panels::uses_ordered_inputs(){return Exit::Local}
    ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
    Exit::Native
}}
