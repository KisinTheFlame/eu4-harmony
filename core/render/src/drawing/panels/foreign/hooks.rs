use super::{panels, select, Page, CAPTION, QUERY};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    memory::Memory,
    objects::{
        campaign::{globals, Tag},
        gui::diplomacy_page,
        GuiManager,
    },
    points::Point,
};
use eu4_harmony_core_world::domain::CheckedCall;
use panels::DisplayedObjectId;

static SCRIPTED: CheckedCall<6> = CheckedCall::direct(0xf0ef84, "e8 f7 bf 58 00", "scripted country page hover");
const FLAGS: usize = game_string::OBJECT * 2;
pub(super) fn points() -> Vec<Point> {
    const DIP: usize = Page::Diplomacy.class();
    const TRADE: usize = Page::Trade.class();
    const SUBJECTS: usize = Page::Subjects.class();
    vec![
        Point::keep(0xef7bd4, "48 8d 05 65 30 e4 00", "diplomacy page class").uses(&[DIP]),
        Point::keep(0x101f2be, "48 8d 05 53 16 d3 00", "trade page class").uses(&[TRADE]),
        Point::keep(0xf4ee86, "48 8d 05 2b 52 df 00", "subjects page class").uses(&[SUBJECTS]),
        Point::keep(0xf5caa8, "ff 90 18 02 00 00", "subject flag country").uses(&[eu4_harmony_core_native::objects::GuiButton::SET_COUNTRY]),
        Point::keep(0xf5dc63, "ff 90 b0 02 00 00", "subject type sprite").uses(&[super::subjects::SUBJECT_SPRITE_SLOT]),
        Point::replace_hook(0xefd450, "40 55 53 56 57 41 54 41 55 41 56 41 57", "published diplomacy refresh", &DIP_REFRESH),
        Point::replace_hook(0xefa000, "48 89 4c 24 08 55 53 56 57 41 54 41 55", "published diplomacy update", &DIP_UPDATE),
        Point::replace_hook(0xefc090, "40 55 53 56 57 41 54 41 55 41 56 41 57", "published opinion list", &OPINIONS),
        Point::replace_hook(0x10230f0, "40 55 53 56 57 41 54 41 55 41 56 41 57", "published trade refresh", &TRADE_REFRESH),
        Point::replace_hook(0x10215a0, "48 8b c4 48 89 58 20 55 56 57 41 54", "published trade update", &TRADE_UPDATE),
        Point::replace_hook(0xf52d10, "48 89 5c 24 08 48 89 74 24 10 57", "published subject refresh", &SUBJECT_REFRESH),
        Point::replace_hook(0xf50d20, "40 55 53 56 57 41 54 41 55 41 56 41 57", "published subject update", &SUBJECT_UPDATE),
        Point::replace_hook(0xf0bdc0, "48 89 5c 24 10 48 89 4c 24 08 55 56", "published selected diplomacy tab", &TAB_REFRESH),
        Point::replace_hook(0xf0d9b0, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "published refresh after diplomacy", &AFTER_ACTION),
        Point::replace_hook(0xf0eef0, "48 89 5c 24 18 48 89 54 24 10", "published diplomacy tooltip", &DIP_HOVER),
        Point::replace_hook(0x1024c40, "48 89 5c 24 18 48 89 54 24 10", "published trade tooltip", &TRADE_HOVER),
        Point::replace_hook(0xf53210, "4c 89 44 24 18 48 89 54 24 10", "published subjects tooltip", &SUBJECT_HOVER),
        Point::method(Page::Diplomacy.class(), 0x48, 0xefd450, "Diplomacy refresh"),
        Point::method(Page::Diplomacy.class(), 0x50, 0xefa000, "Diplomacy update"),
        Point::method(Page::Diplomacy.class(), 0x60, 0xf0eef0, "Diplomacy tooltip"),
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
        Point::mid_hook(0xef8bdf, "48 8b 05 92 72 44 01", "keep diplomacy initialization on the GUI", &INIT),
        Point::keep(0xef8c2b, "48 8b 8e a0 00 00 00", "resume diplomacy control binding").uses(&[panels::ROOT]),
        Point::mid_hook(0xef8cbe, "48 8b 05 b3 71 44 01", "initialize diplomacy from the publication", &VIEWER),
        Point::keep(0xef8ce7, "48 8b 96 38 01 00 00", "compare initial diplomacy target").uses(&[diplomacy_page::TARGET]),
        Point::mid_hook(0xf00679, "48 8b 05 50 d2 43 01", "skip live enemy lookup on diplomacy switch", &SWITCH),
        Point::keep(0xf006bf, "48 8b 5c 24 50 48 8b 74 24 58 48 83 c4 40 5f", "diplomacy switch exit"),
        Point::keep(0xf1611c, "48 8d 9f 78 0a 00 00", "folded opinion search text").uses(&[QUERY]),
        Point::keep(0xef3493, "4c 8b b8 90 02 00 00", "diplomatic action caption").uses(&[CAPTION]),
        Point::keep(0xef3573, "45 33 c0 48 8d 55 f7 48 8b cf 41 ff d7", "set localized category caption"),
        Point::keep(0x8db19, "48 89 41 20 48 89 41 30 48 89 41 38", "delayed tooltip string").uses(&[game_string::OBJECT]),
        Point::keep(
            0x8db44,
            "0f b6 42 40 88 41 40 0f b6 42 41 88 41 41 0f b6 42 42 88 41 42 0f b6 42 43 88 41 43 48 8b 42 44 48 89 41 44",
            "tooltip flags and position",
        )
        .uses(&[FLAGS, FLAGS + 4]),
        Point::mid_hook(0x101f7d0, "48 8b 05 a1 06 32 01", "initialize trade without the world", &TRADE_INIT),
        Point::keep(0x101f81b, "49 8b 8e a0 00 00 00", "bind trade controls").uses(&[panels::ROOT]),
        Point::mid_hook(0xf4fc2a, "48 8b 05 47 02 3f 01", "initialize subjects without the world", &SUBJECT_INIT),
        Point::keep(0xf4fc7e, "48 8b b3 a0 00 00 00", "bind subject controls").uses(&[panels::ROOT]),
        Point::mid_hook(0x101ffe2, "48 8b 05 e7 d8 31 01", "defer initial trade figures to publication", &TRADE_LAYOUT),
        Point::keep(0x1020690, "4c 89 65 a0 4c 89 65 b0 4c 89 65 a8", "trade chart scratch vector").uses(&[CHART_DISPLACEMENT]),
        Point::keep(0x10214d9, "48 8d 4d a0 e8 ce 80 eb ff", "trade chart scratch destruction").uses(&[CHART_DISPLACEMENT]),
        Point::keep(0x1020aae, "49 8b be a0 00 00 00", "trade layout from GUI height").uses(&[panels::ROOT]),
        Point::mid_hook(0xf50585, "48 8b 05 ec f8 3e 01", "subject layout from GUI height", &SUBJECT_LAYOUT),
        Point::keep(0xf505ab, "49 8b 8e a0 00 00 00", "resume subject scaling").uses(&[panels::ROOT]),
        Point::mid_hook(0xef9a48, "48 8b 05 29 64 44 01", "diplomacy scaling GUI manager", &DIP_MANAGER),
        Point::keep(0xef9a5a, "49 8b 9c 24 c0 01 00 00", "resume diplomacy layout"),
        Point::mid_hook(0xef9c42, "48 8b 0d 2f 62 44 01", "diplomacy scaling height", &DIP_HEIGHT),
        Point::keep(0xef9c61, "41 c6 85 bf 09 00 00 00", "apply diplomacy layout"),
        Point::mid_hook(0x821bc1, "48 8b 05 b0 e2 b1 01", "defer country tab eligibility for foreign pages", &TAB_STATUS),
        Point::keep(0x821cef, "48 8b 5c 24 50 48 8b 74 24 58 48 83 c4 40 5f c3", "tab strip exit"),
        Point::keep(0x821c04, "80 bf eb 12 00 00 00", "subjects tab lock").uses(&[super::SUBJECTS_LOCKED]),
        SCRIPTED.point(),
    ]
}

fn hover(m: &Memory, page: usize, out: usize, hit: usize) -> Result<()> {
    // +0x60 returns a new aggregate through RDX. Never call a live provider on a miss.
    let mut empty = [0u8; FLAGS + 12];
    empty[game_string::CAPACITY] = game_string::INLINE as u8;
    empty[game_string::OBJECT + game_string::CAPACITY] = game_string::INLINE as u8;
    m.write(out, &empty)?;
    if !panels::on_gui_thread() || hit == 0 {
        return Ok(());
    }
    if let Some(content) = panels::tooltips::lookup(DisplayedObjectId::from_addr(hit)) {
        game_string::append_checked(m, out, &content.main)?;
        game_string::append_checked(m, out + game_string::OBJECT, &content.delayed)?;
        m.write(out + FLAGS, &content.flags)?;
    } else if let Some(root) = panels::ordered_root() {
        let viewer = root.viewer.seen_as();
        let target = if m.ptr(page)? == m.at(Page::Diplomacy.class()) { Tag(m.u64(page + diplomacy_page::TARGET)?) } else { viewer };
        let window = m.ptr(page + panels::ROOT)?;
        if window != 0 && target.valid() {
            SCRIPTED.target().call(m, [window, out, hit, viewer.0 as usize, target.0 as usize, u32::MAX as usize])?;
        }
    }
    Ok(())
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
    if !panels::uses_ordered_inputs(){return Replace::Original}
    let _=hover(&hooked_memory(),ctx.rcx,ctx.rdx,ctx.r8);ctx.rax=ctx.rdx;
    Replace::Return
}}
replace_hook! { TRADE_HOVER(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    let _=hover(&hooked_memory(),ctx.rcx,ctx.rdx,ctx.r8);ctx.rax=ctx.rdx;
    Replace::Return
}}
replace_hook! { SUBJECT_HOVER(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    let _=hover(&hooked_memory(),ctx.rcx,ctx.rdx,ctx.r8);ctx.rax=ctx.rdx;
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
    if panels::uses_ordered_inputs(){return Exit::Local}
    let m=hooked_memory();ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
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
    if panels::uses_ordered_inputs(){return Exit::Local}
    let m=hooked_memory();ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
    Exit::Native
}}
mid_hook! { SUBJECT_INIT(ctx)-> Native=0xf4fc31,Local=0xf4fc7e=>{
    if panels::uses_ordered_inputs(){return Exit::Local}
    let m=hooked_memory();ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
    Exit::Native
}}
const CHART: usize = 0x60;
const CHART_DISPLACEMENT: usize = 0usize.wrapping_sub(CHART);

fn height(m: &Memory, manager: GuiManager) -> usize {
    manager.scene(m).ok().flatten().and_then(|scene| scene.size().read_array(m).ok()).map_or(0, |[_, h]| h as usize)
}
mid_hook! { TRADE_LAYOUT(ctx)-> Native=0x101ffe9,Local=0x1020aae=>{
    let m=hooked_memory();
    if !panels::uses_ordered_inputs(){
        ctx.rax=m.ptr(m.at(globals::COUNTRY_MANAGER)).unwrap_or_default();
        return Exit::Native
    }
    // The epilogue always destroys this vector. The skipped chart builder
    // normally initializes it after reusing a temporary string's storage.
    let _=m.write(ctx.rbp-CHART,&[0;24]);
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
    if panels::uses_ordered_inputs()&&panels::on_gui_thread()&&matches!(m.u32(ctx.rdi+panels::CURRENT),Ok(4|5|12)){return Exit::Local}
    ctx.rax=m.ptr(m.at(globals::WORLD)).unwrap_or_default();
    Exit::Native
}}
