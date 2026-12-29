//! Rebuild the interface from the constructor's explicit writes.
use super::super::repayment::{AGREE, BODY, DECLINE, TITLE};
use super::*;
use eu4_harmony_core_native::objects::gui::functions::{SET_FIRST_SHIELD, SET_SECOND_SHIELD};
use std::ffi::CStr;

const RESIZE_TEXT: GameFunction<2> = GameFunction::at(0x152b170);
const RAISE: GameFunction<1> = GameFunction::at(0x83a510);

#[derive(Clone, Copy)]
pub(super) enum Delivery {
    Icon { frame: i32, from: Tag },
    Popup { show: bool, front: bool },
    Open,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Style {
    ButtonDefault,
    Explicit(usize),
}
pub(super) struct Label {
    pub bytes: Vec<u8>,
    pub style: Style,
}
pub(super) struct ShieldSpec {
    pub tag: Tag,
    pub arg3: usize,
    pub arg4: usize,
    pub clickable: u8,
}
pub(in crate::drawing::gui_queue) struct QueuedOffer {
    pub(super) payload: HostedDialog,
    pub(super) table: usize,
    pub(super) extra: u32,
    pub(super) template: Vec<u8>,
    pub(super) title: Option<Vec<u8>>,
    pub(super) description: Option<Vec<u8>>,
    pub(super) labels: [Option<Label>; 2],
    pub(super) shields: [Option<ShieldSpec>; 2],
    pub(super) decline_call: bool,
    pub(super) delivery: Delivery,
    pub(super) from_poll: bool,
    pub(super) date: i32,
}
#[derive(Clone, Copy)]
struct IconBuild {
    date: i32,
    idler: usize,
}
thread_local! {static BUILD:Cell<Option<IconBuild>>=const{Cell::new(None)};}
struct Building(Option<IconBuild>);
impl Drop for Building {
    fn drop(&mut self) {
        BUILD.set(self.0)
    }
}
fn idler() -> usize {
    BUILD.get().map_or_else(panels::gui_idler_addr, |b| b.idler)
}
mid_hook! {ALLOCATE(ctx)->Native=0x828d50,Queued=0x828d5f=>{
    if BUILD.get().is_some()||gui(){return Exit::Queued}
    let m=hooked_memory();
    ctx.rcx=m.ptr(m.at(WORLD)).unwrap_or_default();
    Exit::Native
}}
macro_rules! icon_gui {
    ($name:ident,$native:literal,$queued:literal) => {
        mid_hook! {$name(ctx)->Native=$native,Queued=$queued=>{
            let m=hooked_memory();
            if gui(){
                ctx.rsi=m.ptr(idler()+0x58).unwrap_or_default();
                return Exit::Queued
            }
            ctx.rax=m.ptr(m.at(WORLD)).unwrap_or_default();
            Exit::Native
        }}
    };
}
icon_gui!(WINDOW, 0x1080152, 0x108015d);
icon_gui!(FLAG, 0x1080236, 0x1080241);
mid_hook! {DATE(ctx)->Native=0x108049a,Queued=0x10804a0=>{
    if let Some(b)=BUILD.get(){
        ctx.rcx=b.date as u32 as usize;
        return Exit::Queued
    }
    if gui(){
        ctx.rcx=panels::with_active_lease(|l|l.publication().time().date.raw()).unwrap_or(0) as u32 as usize;
        return Exit::Queued
    }
    let m=hooked_memory();
    ctx.rax=m.ptr(m.at(WORLD)).unwrap_or_default();
    Exit::Native
}}
mid_hook! {CLICK(ctx)->Native=0x10807a6,Queued=0x10807ad=>{
    let m=hooked_memory();
    if gui(){
        if let Some(key)=hosted_offer(ctx.rdx){
            let current=owner();
            if let Some(entry)=ACTIVE.lock().unwrap().iter_mut().find(|e|Some(e.owner)==current&&e.shown.key==key){
                entry.shown.is_icon=false;
            }
        }
        ctx.rcx=m.ptr(ctx.rdx+0x10).ok().filter(|&p|p!=0).unwrap_or_else(idler);
        return Exit::Queued
    }
    ctx.rcx=m.ptr(m.at(WORLD)).unwrap_or_default();
    Exit::Native
}}
fn find(m: &Memory, window: usize, slot: usize, name: &CStr) -> Result<usize> {
    m.call(m.vslot(window, slot)?, &[window, name.as_ptr() as usize])
}
fn measure(m: &Memory, element: usize, slot: usize) -> Result<u64> {
    let mut point = 0u64;
    m.call(m.vslot(element, slot)?, &[element, &mut point as *mut u64 as usize])?;
    Ok(point)
}
fn y(value: u64) -> i32 {
    (value >> 32) as i32
}
fn with_y(point: u64, y: i32) -> usize {
    point as u32 as usize | ((y as u32 as usize) << 32)
}
fn resize(m: &Memory, window: usize, idler: usize) -> Result<()> {
    let gui = m.ptr(idler + 0x58)?;
    if gui == 0 {
        return Ok(());
    }
    let lookup = |name: &[u8]| game_string::with_string(m, name, |s| m.call(m.vslot(gui + 0xc8, 8)?, &[gui + 0xc8, s]));
    let bottom = y(m.u64(lookup(b"popup_bottom_button_pos")? + 0xe0)?);
    let distance = m.i32(lookup(b"popup_textline_dist")? + 0xe0)?;
    let desc = find(m, window, 0x98, c"Description")?;
    let h = bottom + distance + m.i32(m.ptr(desc + 0x118)? + 0x224)? + y(measure(m, desc, 0x270)?);
    let bg = m.call(m.vslot(window, 0x170)?, &[window])?;
    let size = measure(m, bg, 0x2d0)?;
    let inner = m.ptr(bg + 0x168)?;
    m.call(m.vslot(inner, 0x1d0)?, &[inner, with_y(size, h)])?;
    let new_y = y(measure(m, bg, 0x2d0)?) - bottom;
    for name in [c"AgreeButton", c"DeclineButton", c"popup"] {
        let btn = find(m, window, 0x68, name)?;
        if btn != 0 {
            let pos = measure(m, btn, 0x98)?;
            m.call(m.vslot(btn, 0x288)?, &[btn, with_y(pos, new_y)])?;
        }
    }
    Ok(())
}
fn resize_cta(m: &Memory, window: usize) -> Result<()> {
    let title = find(m, window, 0x98, c"Title")?;
    let desc = find(m, window, 0x98, c"Description")?;
    let extra = y(measure(m, title, 0x270)?) + y(measure(m, desc, 0x270)?) - 200;
    if extra <= 0 {
        return Ok(());
    }
    let size = measure(m, window, 0x158)?;
    let new_size = with_y(size, y(size) + extra);
    m.call(m.vslot(window, 0x160)?, &[window, &new_size as *const usize as usize, 0])?;
    for name in [c"AgreeButton", c"DeclineButton"] {
        let btn = find(m, window, 0x68, name)?;
        if btn != 0 {
            let pos = measure(m, btn, 0x98)?;
            m.call(m.vslot(btn, 0x288)?, &[btn, with_y(pos, y(pos) + extra)])?;
        }
    }
    let renderer = m.ptr(desc + 0x118)?;
    let height = m.i32(if renderer == 0 { desc + 0x114 } else { renderer + 0x23c })?;
    RESIZE_TEXT.call(m, [desc, (height + extra) as usize])?;
    Ok(())
}
impl QueuedOffer {
    fn fill(&self, m: &Memory, at: usize, idler: usize) -> Result<()> {
        let subject = match self.payload {
            HostedDialog::Action(_) => 0,
            HostedDialog::SuccessionWar(k) => k.subject.0,
        };
        m.write(at + 0x238, &subject.to_le_bytes())?;
        m.write(at, &m.at(self.table).to_le_bytes())?;
        m.write(at + 0x110, &self.extra.to_le_bytes())?;
        let window = m.ptr(at + GuiDialog::WINDOW)?;
        if window == 0 {
            return Err("missing diplomacy window".into());
        }
        for (text, set) in [(&self.title, TITLE), (&self.description, BODY)] {
            if let Some(bytes) = text {
                game_string::with_string(m, bytes, |s| set.call(m, [at, s]))?;
            }
        }
        for (i, (name, set)) in [(c"AgreeButton", AGREE), (c"DeclineButton", DECLINE)].into_iter().enumerate() {
            if self.labels[i].is_none() && !(i == 1 && self.decline_call) {
                continue;
            }
            let btn = find(m, window, 0x68, name)?;
            if btn == 0 {
                continue;
            }
            if let Some(label) = &self.labels[i] {
                let style = match label.style {
                    Style::ButtonDefault => m.call(m.vslot(btn, 0x298)?, &[btn])?,
                    Style::Explicit(value) => value,
                };
                game_string::with_string(m, &label.bytes, |s| set.call(m, [window, s, style]))?;
            }
            if i == 1 && self.decline_call {
                m.call(m.vslot(btn, 0x2a0)?, &[btn])?;
            }
        }
        for (shield, set) in self.shields.iter().zip([SET_FIRST_SHIELD, SET_SECOND_SHIELD]) {
            if let Some(s) = shield {
                set.call(m, [window, s.tag.0 as usize, s.arg3, s.arg4, s.clickable as usize])?;
            }
        }
        if self.template == b"DefaultDialogResizeable" {
            resize(m, window, idler)?
        }
        if self.table == CTA {
            resize_cta(m, window)?
        }
        {
            let mut h = HOSTED.lock().unwrap_or_else(|e| e.into_inner());
            if h.len() >= 3 * LIMIT {
                return Err("too many hosted diplomacy dialogs".into());
            }
            h.insert(at, self.payload);
        }
        Ok(())
    }
    fn deliver(&self, m: &Memory, at: usize, idler: usize) -> Result<()> {
        match self.delivery {
            Delivery::Icon { frame, from } => {
                let _guard = Building(BUILD.replace(Some(IconBuild { date: self.date, idler })));
                ICON.call(m, [idler, at, frame as usize, from.0 as usize, 0])?;
            }
            Delivery::Popup { show, front } => {
                if show {
                    m.call(m.vslot(at, 0x68)?, &[at])?;
                }
                if front {
                    let win = m.ptr(at + 8)?;
                    if win != 0 {
                        m.call(m.vslot(win, 0x60)?, &[win])?;
                    }
                }
                QUEUE_POPUP.call(m, [idler, at])?;
            }
            Delivery::Open => {
                OPEN.call(m, [idler, at])?;
            }
        }
        Ok(())
    }
    pub(in crate::drawing::gui_queue) fn show(self, m: &Memory, idler: usize) -> Result<()> {
        let at = game_heap::new(m, SIZE)?;
        if at == 0 {
            return Err("missing diplomacy storage".into());
        }
        if let Err(e) = game_string::with_string(m, &self.template, |s| BASE.call(m, [at, idler, s])) {
            game_heap::delete(m, at, SIZE)?;
            return Err(e);
        }
        if let Err(e) = self.fill(m, at, idler).and_then(|()| self.deliver(m, at, idler)) {
            m.call(m.vslot(at, 0)?, &[at, 1])?;
            return Err(e);
        }
        if self.from_poll {
            let lobby = m.ptr(idler + 0x12e0)?;
            if lobby != 0 && m.u8(lobby + 0xbd)? != 0 {
                RAISE.call(m, [lobby])?;
            }
        }
        Ok(())
    }
}
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x106e990, "48 8b b9 70 02 00 00", "measure dialog text").uses(&[0x270]),
        Point::keep(0x106e9f2, "48 8b b8 60 01 00 00 48 8d 55 58 48 8b ce ff 90 58 01 00 00", "resize call to arms window").uses(&[0x160, 0x158]),
        Point::keep(0x106ea54, "48 8b b9 88 02 00 00", "move diplomacy buttons").uses(&[0x288]),
        Point::keep(0x106eb87, "48 8b 88 18 01 00 00 48 85 c9 74 08 8b 89 3c 02 00 00 eb 06 8b 88 14 01 00 00", "read current description height")
            .uses(&[0x118, 0x23c, 0x114]),
        Point::keep(0x1073e74, "48 8d 8b c8 00 00 00 48 8b 01 48 8d 54 24 60 ff 50 08", "look up popup layout").uses(&[0xc8, 8]),
        Point::keep(0x1073f0f, "48 8b 8b 18 01 00 00 8b 99 24 02 00 00", "popup text position").uses(&[0x118, 0x224]),
        Point::keep(0x1073f30, "ff 90 70 01 00 00 48 8b f8 49 8b b5 e0 00 00 00 48 c1 ee 20 41 03 b6 e0 00 00 00", "popup background and spacing")
            .uses(&[0x170, 0xe0]),
        Point::keep(0x1073f6e, "48 8b 8f 68 01 00 00 48 8b 11 4c 8b 82 d0 01 00 00", "resize popup background").uses(&[0x168, 0x1d0]),
        Point::keep(RESIZE_TEXT, "40 53 48 83 ec 20 48 8b 81 18 01 00 00", "resize text box height"),
        Point::mid_hook(0x828d49, "48 8b 0d 28 71 b1 01", "allocate published diplomatic icon", &ALLOCATE).uses(&[WORLD]),
        Point::keep(0x828d5f, "b9 60 01 00 00", "allocate diplomatic message icon"),
        Point::mid_hook(0x108014b, "48 8b 05 26 fd 2b 01", "use local icon window manager", &WINDOW).uses(&[WORLD]),
        Point::keep(0x108015d, "48 8b 06 48 8b 78 48", "create diplomatic message icon window"),
        Point::mid_hook(0x108022f, "48 8b 05 42 fc 2b 01", "use local flag window manager", &FLAG).uses(&[WORLD]),
        Point::keep(0x1080241, "49 8b 4e 18 48 8b 01", "set diplomatic message icon flag"),
        Point::mid_hook(0x1080493, "48 8b 05 de f9 2b 01", "use captured icon date", &DATE).uses(&[WORLD]),
        Point::keep(0x10804a0, "41 89 4e 40 8d 81 e0 04 00 00", "store diplomatic message icon dates"),
        Point::mid_hook(0x108079f, "48 8b 0d d2 f6 2b 01", "open offer on its host", &CLICK).uses(&[WORLD]),
        Point::keep(0x10807ad, "e8 5e c5 66 ff", "open clicked diplomatic message icon dialog"),
        Point::keep(0x8142cc, "49 8b 8d e0 12 00 00 48 85 c9 74 5b 80 b9 bd 00 00 00 00 74 52 e8 2a 62 02 00", "raise open in-game lobby after offer delivery")
            .uses(&[0x12e0, 0xbd]),
        Point::keep(RAISE, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 50", "raise in-game lobby window"),
    ]
}
