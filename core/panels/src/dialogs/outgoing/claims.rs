//! These dialogs send a new action. They do not answer an incoming offer.
use super::*;
const CLAIM_PANEL: usize = 0x248;
const PROVINCE: usize = 0x1075840;
const STATE: usize = 0x1078780;
const PROVINCE_NATIVE: usize = 0x1075353;
const STATE_NATIVE: usize = 0x10783f8;
const REGISTER: usize = 0x107576b;
const FINISH: usize = 0x10786d8;

pub(super) fn accepts(m: &Memory, method: usize) -> bool {
    method == m.at(PROVINCE) || method == m.at(STATE)
}

// Preserve the panel pointer and the idler registration. No temporary
// province list has been allocated, so the release loop starts empty.
mid_hook! {OPEN_PROVINCE(ctx)->Native=PROVINCE_NATIVE,Ready=REGISTER=>{
    let _=eu4_harmony_core_native::hooked_memory().write(ctx.r13+CLAIM_PANEL,&ctx.rdi.to_le_bytes());
    if !active(){return Exit::Native}
    ctx.r14=0;
    panels::pass::invalidate_projection();
    Exit::Ready
}}
mid_hook! {OPEN_STATE(ctx)->Native=STATE_NATIVE,Ready=FINISH=>{
    let _=eu4_harmony_core_native::hooked_memory().write(ctx.r15+CLAIM_PANEL,&ctx.rbx.to_le_bytes());
    if !active(){return Exit::Native}
    panels::pass::invalidate_projection();
    Exit::Ready
}}
select!(SEND_PROVINCE, Send);
select!(SEND_STATE, Send);
select!(CANCEL, Cancel);
macro_rules! open {
    ($name:ident) => {
        replace_hook! {$name(ctx)=>{
            if !active(){return Replace::Original}
            ctx.rax=usize::from(live(ctx.rcx)==Some(true));
            Replace::Return
        }}
    };
}
open!(VALID);
open!(UPDATE_PROVINCE);
open!(UPDATE_STATE);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x107534c, "49 89 bd 48 02 00 00", "open a province claim", &OPEN_PROVINCE).uses(&[CLAIM_PANEL]),
        Point::mid_hook(0x10783f1, "49 89 9f 48 02 00 00", "open a state claim", &OPEN_STATE).uses(&[CLAIM_PANEL]),
        Point::keep(PROVINCE_NATIVE, "49 8b 4d 08 48 85 c9", "province claim window"),
        Point::keep(STATE_NATIVE, "49 8b 4f 08 48 85 c9", "state claim window"),
        Point::keep(REGISTER, "49 8b 45 10 4c 89 a8 50 12 00 00 4d 85 f6", "register the province claim dialog"),
        Point::keep(FINISH, "49 8b c7 48 8b 9c 24 c0 00 00 00", "finish opening a state claim"),
        Point::replace_hook(PROVINCE, "4c 8b dc 49 89 5b 18 49 89 73 20 57 48 83 ec 70", "send a province claim", &SEND_PROVINCE),
        Point::replace_hook(STATE, "4c 8b dc 49 89 5b 18 49 89 73 20 57 48 83 ec 70", "send a state claim", &SEND_STATE),
        Point::replace_hook(0x1075a00, "40 53 48 83 ec 20 48 8b d9 48 8b 89 48 02 00 00", "close a claim locally", &CANCEL),
        Point::replace_hook(0x1075a40, "48 8b 89 48 02 00 00 48 8b 01 48 ff 60 40", "claim picker validity", &VALID),
        Point::replace_hook(0x1075a50, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "display province claims", &UPDATE_PROVINCE),
        Point::replace_hook(0x1078940, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "display state claims", &UPDATE_STATE),
    ]
}

pub(super) fn draw(view: &mut View, pick: Option<ProvinceId>, v: &Verdict) -> Result<()> {
    if view.list_tip(b"provincelist", TipSpec::Empty, |_, _| Ok(()))?.is_none() {
        return Ok(());
    }
    view.label(c"info_text", if v.refusal.is_empty() { &v.description } else { &v.refusal })?;
    view.list(b"provincelist", b"fabricateclaim_province_entry", v.claims.iter().map(|entry| entry.province.get() as usize), |row, i| {
        let entry = &v.claims[i];
        row.field(LabelNode::new(c"info_text", Some(entry.name.as_bytes()), TipSpec::Empty).row())?;
        row.field(LabelNode::new(c"development_text", Some(entry.development.to_string().as_bytes()), TipSpec::Empty).row())?;
        row.button(
            ButtonNode::new(c"sell_prov_button", Click::Bound(Choice::Claim(entry.province)), TipSpec::Empty)
                .frame(1 + i32::from(pick == Some(entry.province))),
        )?;
        Ok(())
    })
}
