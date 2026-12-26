//! The simulation checks pending calls by country, without following GUI pointers.
use super::*;
use eu4_harmony_core_native::objects::campaign::functions::COUNTRY_NAME;
const APPEND: GameFunction<3> = GameFunction::at(0x14bb940);
fn append(m: &Memory, tooltip: usize, caller: Tag) -> Result<()> {
    let name = COUNTRY_NAME.call(m, [&caller.0 as *const u64 as usize, 0, 0, 0])?;
    let text = game_string::read(m, name)?;
    let mut value = [0u64; game_string::VALUE / 8];
    let at = value.as_mut_ptr() as usize;
    game_string::VALUE_NEW.call(m, [at])?;
    let result = (|| {
        m.write(at, &(c"CALLER".as_ptr() as usize).to_le_bytes())?;
        m.write(at + 0x28, &1u32.to_le_bytes())?;
        game_string::append_checked(m, at + game_string::VALUE_TEXT, &text)?;
        game_string::with_output(m, |out| {
            game_string::localize_into(m, out, c"HAVE_PENDING_CTA".as_ptr() as usize, at, 1)?;
            APPEND.call(m, [tooltip, out, 0]).map(drop)
        })
    })();
    game_string::VALUE_DESTROY.call(m, [at])?;
    result
}
fn blocked(m: &Memory, recipient: Tag, sender: Option<Tag>, tooltip: usize) -> bool {
    let current = owner();
    let callers = ACTIVE
        .lock()
        .unwrap()
        .iter()
        .filter(|e| Some(e.owner) == current)
        .map(|e| e.shown.key)
        .filter(|k| k.check.is_call_to_arms() && k.to.index() == recipient.index() && sender.is_none_or(|s| s.index() == k.from.index()))
        .map(|k| k.from)
        .collect::<Vec<_>>();
    if tooltip != 0 {
        for &caller in &callers {
            if let Err(e) = append(m, tooltip, caller) {
                log_once!("drawing: pending call tooltip unavailable: {e}");
            }
        }
    }
    !callers.is_empty()
}
mid_hook! {PUSH(ctx)->Native=0x106c0b6,Skip=0x106c0d8=>{
    if panels::uses_ordered_inputs(){return Exit::Skip}
    let m=hooked_memory();
    ctx.rdx=m.ptr(m.at(0x23582e0usize)).unwrap_or_default();
    Exit::Native
}}
mid_hook! {ERASE(ctx)->Native=0x106ec70,Skip=0x106ece5=>{
    if panels::uses_ordered_inputs(){return Exit::Skip}
    let m=hooked_memory();
    ctx.r9=m.ptr(m.at(0x23582d8usize)).unwrap_or_default();
    Exit::Native
}}
mid_hook! {WAR(ctx)->Native=0x509f22,Blocked=0x50a06e,Allowed=0x50a072=>{
    let m=hooked_memory();
    if !panels::uses_ordered_inputs(){
        ctx.r12=m.ptr(m.at(0x23582e0usize)).unwrap_or_default();
        return Exit::Native
    }
    if blocked(&m,Tag(ctx.rbx as u64),None,ctx.r15){Exit::Blocked}else{Exit::Allowed}
}}
mid_hook! {ALLIANCE(ctx)->Native=0x512ac5,Continue=0x512a97,Blocked=0x512c49=>{
    let m=hooked_memory();
    if !panels::uses_ordered_inputs(){
        ctx.rax=m.ptr(m.at(0x23582e0usize)).unwrap_or_default();
        return Exit::Native
    }
    let from=Tag(m.u64(ctx.rsi+DiplomaticAction::FROM).unwrap_or_default());
    let to=Tag(m.u64(ctx.rsi+DiplomaticAction::TO).unwrap_or_default());
    if blocked(&m,from,Some(to),ctx.rbp){
        if ctx.rbp==0{return Exit::Blocked}
        ctx.r14&=!0xff;
    }
    Exit::Continue
}}
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x106c0af, "48 8b 15 2a c2 2e 01", "track calls without the shared vector", &PUSH).uses(&[0x23582e0]),
        Point::keep(0x106c0d8, "4d 8b 87 38 02 00 00", "continue call to arms constructor"),
        Point::mid_hook(0x106ec69, "4c 8b 0d 68 96 2e 01", "skip shared vector erase", &ERASE).uses(&[0x23582d8]),
        Point::keep(0x106ece5, "48 8b cb e8 e3 7c ff ff", "call base diplomacy dialog destructor"),
        Point::keep(APPEND, "48 89 5c 24 10 55 48 8d 6c 24 a9", "append bulleted tooltip reason"),
        Point::mid_hook(0x509f1b, "4c 8b 25 be e3 e4 01", "check pending calls before declaring war", &WAR),
        Point::keep(0x50a06e, "32 c0 eb 04", "declaration blocked by pending call"),
        Point::keep(0x50a072, "40 0f b6 c5 48 8b 9c 24 00 01 00 00", "finish pending call check"),
        Point::mid_hook(0x512abe, "48 8b 05 1b 58 e4 01", "check pending calls before alliance", &ALLIANCE),
        Point::keep(0x512a97, "45 0f b6 c5 48 8b d5 48 8b ce", "continue alliance check"),
        Point::keep(0x512c49, "32 c0 48 8b 9c 24 08 01 00 00", "alliance blocked without tooltip"),
    ]
}
