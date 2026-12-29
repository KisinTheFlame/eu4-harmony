//! Native constructors write into simulation-local controls. The shell and its
//! cloned action never enter the GUI queue.
use super::display::{Delivery, Label, ShieldSpec, Style};
use super::*;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::{
    game_text,
    objects::gui::functions::{SET_FIRST_SHIELD, SET_SECOND_SHIELD},
};
use eu4_harmony_core_world::domain::dialogs::offers::OfferIdExt;
use std::{cell::RefCell, ffi::CStr};

type Table = [usize; 96];
const DEFAULT_STYLE: usize = usize::MAX;
#[derive(Default)]
struct Capture {
    dialog: usize,
    template: Vec<u8>,
    touched: [bool; 2],
    labels: [Option<Label>; 2],
    shields: [Option<ShieldSpec>; 2],
    decline_call: bool,
    show: bool,
    front: bool,
    error: Option<String>,
}
impl Capture {
    fn set_label(&mut self, index: usize, bytes: Vec<u8>, font: usize) {
        let style = if font == DEFAULT_STYLE { Style::ButtonDefault } else { Style::Explicit(font) };
        self.labels[index] = Some(Label { bytes, style });
    }
}
struct Text {
    field: [usize; 64],
    renderer: [usize; 96],
}
impl Text {
    fn reset(&mut self, table: usize) {
        self.field.fill(0);
        self.renderer.fill(0);
        self.field[0] = table;
        self.field[0x118 / 8] = self.renderer.as_mut_ptr() as usize;
        self.field[0x170 / 8..0x190 / 8].copy_from_slice(&game_string::empty());
        self.renderer[0x1b0 / 8..0x1d0 / 8].copy_from_slice(&game_string::empty());
    }
    fn string(&self) -> usize {
        self.field.as_ptr() as usize + 0x170
    }
}
struct Rig {
    window: [usize; 8],
    buttons: [[usize; 8]; 2],
    fields: [Text; 3],
    window_table: Table,
    button_table: Table,
    text_table: Table,
    active: Option<Capture>,
}
impl Rig {
    fn new() -> Box<Self> {
        let table = [noop as *const () as usize; 96];
        let mut r = Box::new(Self {
            window: [0; 8],
            buttons: [[0; 8]; 2],
            fields: std::array::from_fn(|_| Text { field: [0; 64], renderer: [0; 96] }),
            window_table: table,
            button_table: table,
            text_table: table,
            active: None,
        });
        r.window_table[0x40 / 8] = show as *const () as usize;
        r.window_table[0x60 / 8] = front as *const () as usize;
        r.window_table[0x68 / 8] = button as *const () as usize;
        r.window_table[0x98 / 8] = field as *const () as usize;
        r.window_table[0x158 / 8] = size as *const () as usize;
        r.button_table[0x98 / 8] = size as *const () as usize;
        r.button_table[0x298 / 8] = style as *const () as usize;
        r.button_table[0x290 / 8] = label as *const () as usize;
        r.button_table[0x2a0 / 8] = decline as *const () as usize;
        r.text_table[0x270 / 8] = size as *const () as usize;
        r.window[0] = r.window_table.as_ptr() as usize;
        for b in &mut r.buttons {
            b[0] = r.button_table.as_ptr() as usize
        }
        r
    }
    fn begin(&mut self, m: &Memory, dialog: usize, idler: usize, template: usize) -> Result<()> {
        for t in &mut self.fields {
            t.reset(self.text_table.as_ptr() as usize)
        }
        self.active = Some(Capture { dialog, ..Default::default() });
        m.write(dialog, &[0; SIZE])?;
        for (offset, value) in [
            (0, m.at(0x1d54c28usize)),
            (8, self.window.as_mut_ptr() as usize),
            (0x10, idler),
            (0x18, m.at(0x1cb80c8usize)),
            (0x20, dialog),
            (0x28, m.at(0x10a0f48usize)),
            (0x90, m.at(0x1cb80c8usize)),
            (0x98, dialog),
            (0xa0, m.at(0x10a0f40usize)),
            (0x108, 0xfff0_0000_0000_0000),
            (0x110, 0xbf80_0000),
            (0x130, game_string::INLINE),
            (0x1b8, u32::MAX as usize),
            (0x1c0, m.at(0x1cb80c8usize)),
            (0x1c8, dialog),
            (0x1d0, m.at(0x1079f90usize)),
        ] {
            m.write(dialog + offset, &value.to_le_bytes())?;
        }
        let capture = self.active.as_mut().unwrap();
        capture.template = game_string::read(m, template)?;
        game_string::append_checked(m, dialog + 0x118, &capture.template)?;
        Ok(())
    }
}
thread_local! {static RIG:RefCell<Box<Rig>>=RefCell::new(Rig::new());}
fn active(at: usize) -> bool {
    on_sim() && RIG.with_borrow(|r| r.active.as_ref().is_some_and(|c| c.dialog == at))
}
fn record(f: impl FnOnce(&mut Capture)) {
    RIG.with_borrow_mut(|r| {
        if let Some(c) = &mut r.active {
            f(c)
        }
    })
}
#[called_by_game]
unsafe extern "C" fn noop() -> usize {
    0
}
#[called_by_game]
unsafe extern "C" fn show(_: usize) -> usize {
    record(|c| c.show = true);
    0
}
#[called_by_game]
unsafe extern "C" fn front(_: usize) -> usize {
    record(|c| c.front = true);
    0
}
#[called_by_game]
unsafe extern "C" fn size(_: usize, out: usize) -> usize {
    if out != 0 {
        unsafe { (out as *mut u64).write_unaligned(0) }
    }
    out
}
#[called_by_game]
unsafe extern "C" fn style(_: usize) -> usize {
    DEFAULT_STYLE
}
#[called_by_game]
unsafe extern "C" fn button(_: usize, name: usize) -> usize {
    if name == 0 {
        return 0;
    }
    let index = match unsafe { CStr::from_ptr(name as *const _) }.to_bytes() {
        b"AgreeButton" => 0,
        b"DeclineButton" => 1,
        _ => return 0,
    };
    RIG.with_borrow(|r| r.buttons[index].as_ptr() as usize)
}
#[called_by_game]
unsafe extern "C" fn field(_: usize, name: usize) -> usize {
    let index = match unsafe { CStr::from_ptr(name as *const _) }.to_bytes() {
        b"Title" => 0,
        b"Description" => 1,
        _ => 2,
    };
    if index < 2 {
        record(|c| c.touched[index] = true)
    }
    RIG.with_borrow_mut(|r| r.fields[index].field.as_mut_ptr() as usize)
}
#[called_by_game]
unsafe extern "C" fn label(btn: usize, string: usize, font: usize) -> usize {
    let m = hooked_memory();
    let bytes = game_string::read(&m, string);
    // The callee owns this by-value string, including its heap buffer.
    let freed = game_string::destroy_checked(&m, string);
    let index = RIG.with_borrow(|r| r.buttons.iter().position(|b| b.as_ptr() as usize == btn));
    record(|c| match (bytes, freed, index) {
        (Ok(bytes), Ok(()), Some(i)) => c.set_label(i, bytes, font),
        (Err(e), _, _) | (_, Err(e), _) => c.error = Some(e),
        _ => c.error = Some("unexpected diplomacy button".into()),
    });
    0
}
#[called_by_game]
unsafe extern "C" fn decline(btn: usize) -> usize {
    if RIG.with_borrow(|r| r.buttons[1].as_ptr() as usize == btn) {
        record(|c| c.decline_call = true)
    }
    0
}
macro_rules! shield {
    ($name:ident,$i:expr) => {
        replace_hook! {$name(ctx)=>{
            if !on_sim() || !RIG.with_borrow(|r|r.active.is_some() && r.window.as_ptr() as usize==ctx.rcx){return Replace::Original}
            let clickable=hooked_memory().u8(ctx.rsp()+0x28).unwrap_or(1);
            record(|c|c.shields[$i]=Some(ShieldSpec{tag:Tag(ctx.rdx as u64),arg3:ctx.r8,arg4:ctx.r9,clickable}));
            Replace::Return
        }}
    };
}
shield!(FIRST, 0);
shield!(SECOND, 1);
replace_hook! {CONSTRUCT(ctx)=>{
    if !capturing(){return Replace::Original}
    let m=hooked_memory();
    if let Err(e)=RIG.with_borrow_mut(|r|r.begin(&m,ctx.rcx,ctx.rdx,ctx.r8)){
        log!("drawing: diplomacy construction failed: {e}");
        record(|c|c.error=Some(e));
    }
    ctx.rax=ctx.rcx;
    Replace::Return
}}
mid_hook! {CTA_SIZE(ctx)->Native=0x106e984,Skip=0x106ebae=>{
    if active(ctx.r15){return Exit::Skip}
    let m=hooked_memory();
    ctx.rcx=m.ptr(ctx.r15+8).unwrap_or_default();
    ctx.rax=m.ptr(ctx.rcx).unwrap_or_default();
    ctx.rdx=m.at(0x1cc141cusize);
    Exit::Native
}}
mid_hook! {RESIZE(ctx)->Native=0x1073d41,Skip=0x107410c=>{
    if active(ctx.r15){return Exit::Skip}
    let m=hooked_memory();
    ctx.rax=m.ptr(m.at(WORLD)).unwrap_or_default();
    Exit::Native
}}

fn take(m: &Memory, at: usize, delivery: Delivery) -> Result<QueuedOffer> {
    let (c, title, description, cleanup) = RIG.with_borrow_mut(|r| {
        let c = r.active.take();
        let title = game_string::read(m, r.fields[0].string());
        let description = game_string::read(m, r.fields[1].string());
        let mut cleanup = Ok(());
        for t in &r.fields {
            for p in [t.string(), t.renderer.as_ptr() as usize + 0x1b0] {
                cleanup = cleanup.and(game_string::destroy_checked(m, p));
            }
        }
        (c, title, description, cleanup)
    });
    let table = m.ptr(at)?.checked_sub(m.base).ok_or("unexpected dialog vtable")?;
    let raw = m.u64(at + 0x238)?;
    let payload = if table == SUCCESSION {
        let actor = game::world_context_any(m).map_err(|e| e.message)?.player.acting().ok_or("missing succession war actor")?;
        HostedDialog::SuccessionWar(SuccessionWarKey { actor, subject: Tag(raw) })
    } else {
        let rule = ACTIONS.iter().find(|(vt, _)| *vt == table).ok_or_else(|| format!("unexpected diplomacy dialog {table:#x}"))?.1;
        let a = DiplomaticAction::from_addr(raw as usize).ok_or("missing captured diplomatic action")?;
        let key = OfferId::read(m, a, rule);
        m.call(a.vslot(m, 0)?, &[a.addr(), 1])?;
        m.write(at + 0x238, &0usize.to_le_bytes())?;
        HostedDialog::Action(key?)
    };
    cleanup?;
    let c = c.filter(|c| c.dialog == at).ok_or("missing diplomacy capture")?;
    if let Some(e) = c.error {
        return Err(e);
    }
    let delivery = match delivery {
        Delivery::Popup { .. } => Delivery::Popup { show: c.show, front: c.front },
        other => other,
    };
    Ok(QueuedOffer {
        payload,
        table,
        extra: m.u32(at + 0x110)?,
        template: c.template,
        title: c.touched[0].then_some(title?),
        description: c.touched[1].then_some(description?),
        labels: c.labels,
        shields: c.shields,
        decline_call: c.decline_call,
        delivery,
        from_poll: POLLING.get().is_some(),
        date: m.i32(m.ptr(m.at(WORLD))? + World::DATE)?,
    })
}

fn harvest(at: usize, delivery: Delivery) -> Result<()> {
    let m = hooked_memory();
    let result = take(&m, at, delivery);
    let freed = game_string::destroy_checked(&m, at + 0x118);
    game_heap::delete(&m, at, SIZE)?;
    freed?;
    let offer = result?;
    let owner = owner().ok_or("missing offer session")?;
    let entry = if let HostedDialog::Action(key) = offer.payload {
        Some(Entry {
            owner,
            shown: StagedShownOffer {
                key,
                title: game_text::plain(offer.title.as_deref().unwrap_or_default()),
                description: game_text::plain(offer.description.as_deref().unwrap_or_default()),
                is_icon: matches!(delivery, Delivery::Icon { .. }),
            },
        })
    } else {
        None
    };
    admit(&mut QUEUE.lock().unwrap(), owner, offer, entry)
}

fn admit(queue: &mut Queue<Item>, owner: Owner, offer: QueuedOffer, entry: Option<Entry>) -> Result<()> {
    if offer.from_poll && queue.pressured() {
        return Err("offer queue full".into());
    }
    if let Some(entry) = entry {
        let mut offers = ACTIVE.lock().unwrap();
        offers.retain(|e| e.owner != owner || e.shown.key.check.id() != entry.shown.key.check.id());
        if offers.len() >= LIMIT {
            return Err("too many active offers".into());
        }
        offers.push(entry);
    }
    queue.mandatory(owner, Item::DiplomacyOffer(Box::new(offer)));
    Ok(())
}
fn deliver(at: usize, delivery: Delivery) {
    report(harvest(at, delivery));
}

fn report(result: Result<()>) {
    if POLLING.get().is_some() {
        POLLING.set(Some(if result.is_ok() { PollResult::Queued } else { PollResult::Retry }));
    }
    if let Err(e) = result {
        log!("drawing: cannot deliver diplomacy dialog: {e}");
    }
}
replace_hook! {ADD_ICON(ctx)=>{
    if !capturing(){return Replace::Original}
    if ctx.rdx!=0{deliver(ctx.rdx,Delivery::Icon{frame:ctx.r8 as i32,from:Tag(ctx.r9 as u64)})}
    Replace::Return
}}
replace_hook! {POPUP(ctx)=>{
    if !capturing()||!active(ctx.rdx){return Replace::Original}
    deliver(ctx.rdx,Delivery::Popup{show:false,front:false});
    ctx.rax=1;
    Replace::Return
}}
replace_hook! {OPEN_POPUP(ctx)=>{
    if !capturing()||!active(ctx.rdx){return Replace::Original}
    deliver(ctx.rdx,Delivery::Open);
    Replace::Return
}}
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x10a041a, "48 89 53 10 48 8d 15 a3 7c c1 00 48 89 53 18 48 89 5b 20 48 8d 0d 14 0b 00 00 48 89 4b 28", "dialog host and agree callback")
            .uses(&[0x10, 0x18, 0x20, 0x28, 0x10a0f48]),
        Point::keep(0x10a046e, "48 89 93 90 00 00 00 48 89 9b 98 00 00 00 48 8d 0d bd 0a 00 00 48 89 8b a0 00 00 00", "dialog decline callback")
            .uses(&[0x90, 0x98, 0xa0, 0x10a0f40]),
        Point::keep(0x10a04de, "48 b9 00 00 00 00 00 00 f0 ff 48 89 8b 08 01 00 00 c7 83 10 01 00 00 00 00 80 bf", "initial dialog lifetime")
            .uses(&[0x108, 0x110]),
        Point::keep(0x10a0500, "48 8d 8b 18 01 00 00", "dialog template string").uses(&[0x118]),
        Point::keep(0x106635e, "c7 83 b8 01 00 00 ff ff ff ff", "initial popup choice").uses(&[0x1b8]),
        Point::keep(0x1066354, "48 8d 05 cd e8 ce 00", "diplomacy dialog class").uses(&[0x1d54c28]),
        Point::keep(0x10669d9, "48 8d 05 38 db ce 00", "diplomacy dialog class").uses(&[0x1d54518]),
        Point::keep(0x1067a80, "48 8d 0d d1 d2 ce 00", "diplomacy dialog class").uses(&[0x1d54d58]),
        Point::keep(0x1067fcd, "48 8d 0d 24 ce ce 00", "diplomacy dialog class").uses(&[0x1d54df8]),
        Point::keep(0x1068964, "48 8d 0d 4d c3 ce 00", "diplomacy dialog class").uses(&[0x1d54cb8]),
        Point::keep(0x1069ab0, "48 8d 0d e1 ae ce 00", "diplomacy dialog class").uses(&[0x1d54998]),
        Point::keep(0x106c09e, "48 8d 05 53 88 ce 00", "diplomacy dialog class").uses(&[0x1d548f8]),
        Point::keep(0x106eeb3, "48 8d 05 0e 5c ce 00", "diplomacy dialog class").uses(&[0x1d54ac8]),
        Point::keep(0x106fa86, "48 8d 05 ab 4f ce 00", "diplomacy dialog class").uses(&[0x1d54a38]),
        Point::keep(0x1076c86, "48 8d 05 2b d9 cd 00", "diplomacy dialog class").uses(&[0x1d545b8]),
        Point::keep(0x1077c9a, "48 8d 05 17 cb cd 00", "diplomacy dialog class").uses(&[0x1d547b8]),
        Point::replace_hook(BASE, "4c 8b dc 49 89 5b 10 49 89 4b 08 57 48 81 ec b0 00 00 00", "capture simulation diplomacy dialog construction", &CONSTRUCT),
        Point::replace_hook(SET_FIRST_SHIELD, "48 89 5c 24 18 48 89 54 24 10 55 57 41 54 41 55 41 56 48 83 ec 60", "capture first shield", &FIRST),
        Point::replace_hook(SET_SECOND_SHIELD, "48 89 5c 24 18 48 89 54 24 10 55 57 41 54 41 55 41 56 48 83 ec 60", "capture second shield", &SECOND),
        Point::mid_hook(0x106e976, "49 8b 4f 08 48 8b 01 48 8d 15 98 2a c5 00", "defer call to arms layout", &CTA_SIZE).uses(&[0x1cc141c]),
        Point::keep(0x106ebae, "49 8b c7 4c 8d 9c 24 b0 05 00 00", "call to arms constructor epilogue"),
        Point::mid_hook(0x1073d3a, "48 8b 05 37 c1 2c 01", "defer resizable diplomacy dialog layout", &RESIZE).uses(&[WORLD]),
        Point::keep(0x107410c, "49 8b 5f 08 45 33 c9", "resizable diplomacy dialog labels"),
        Point::replace_hook(ICON, "48 85 d2 0f 84 b9 01 00 00 48 89 5c 24 08", "queue diplomatic icon", &ADD_ICON),
        Point::replace_hook(QUEUE_POPUP, "48 89 74 24 10 57 48 83 ec 20 48 8b fa 48 8b f1", "queue diplomacy popup", &POPUP),
        Point::replace_hook(OPEN, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "queue open diplomacy dialog", &OPEN_POPUP),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_queue_retries_the_offer_once_after_drain() {
        let key = Owner { session: SessionId::FIRST, incarnation: WorldIncarnation::new(1) };
        let actor = Tag(1);
        let seen = Mutex::new(Handled { owner: Some(key), actor, ptrs: vec![] });
        let mut queue = Queue(VecDeque::new());
        for _ in 0..MODAL_THRESHOLD {
            queue.mandatory(key, Item::ClearOffers);
        }
        let poll = |queue: &mut Queue<Item>| {
            handle_once(&seen, Some(key), actor, 17, || {
                show_polled(|| {
                    let offer = QueuedOffer {
                        payload: HostedDialog::SuccessionWar(SuccessionWarKey { actor, subject: Tag(2) }),
                        table: 0,
                        extra: 0,
                        template: vec![],
                        title: None,
                        description: None,
                        labels: [None, None],
                        shields: [None, None],
                        decline_call: false,
                        delivery: Delivery::Open,
                        from_poll: true,
                        date: 0,
                    };
                    report(admit(queue, key, offer, None));
                    Ok(())
                })
            })
            .unwrap();
        };
        poll(&mut queue);
        assert!(seen.lock().unwrap().ptrs.is_empty());
        drop(queue.take());
        poll(&mut queue);
        poll(&mut queue);
        assert_eq!(seen.lock().unwrap().ptrs, [17]);
        assert_eq!(queue.0.len(), 1);
        assert!(matches!(queue.0.front(), Some((_, Item::DiplomacyOffer(_)))));
    }

    #[test]
    fn untouched_template_label_differs_from_explicit_zero_and_button_default() {
        let mut capture = Capture::default();
        // The tribute constructor changes only the decline label.
        capture.set_label(1, b"decline".to_vec(), 0);
        assert!(capture.labels[0].is_none());
        assert_eq!(capture.labels[1].as_ref().unwrap().style, Style::Explicit(0));
        capture.set_label(0, Vec::new(), DEFAULT_STYLE);
        let agree = capture.labels[0].as_ref().unwrap();
        assert_eq!(agree.style, Style::ButtonDefault);
        assert!(agree.bytes.is_empty());
    }

    #[test]
    fn each_text_box_resets_both_strings_and_its_renderer() {
        let mut rig = Rig::new();
        for text in &mut rig.fields {
            text.renderer.fill(usize::MAX);
            text.field.fill(usize::MAX);
            text.reset(rig.text_table.as_ptr() as usize);
            assert_eq!(text.field[0x118 / 8], text.renderer.as_ptr() as usize);
            assert_eq!(text.renderer[0x254 / 8], 0);
            assert_eq!(&text.field[0x170 / 8..0x190 / 8], &game_string::empty());
            assert_eq!(&text.renderer[0x1b0 / 8..0x1d0 / 8], &game_string::empty());
        }
    }
}
