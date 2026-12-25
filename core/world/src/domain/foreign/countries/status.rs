//! The diplomacy page enumerates agreements, groups subjects by type, and
//! builds the two strings for each shield in one pass. Give that pass a
//! private destination. The game still owns its temporary lists and strings.
use super::{rivals, rows, text, Ctx, GResult, GameText, Tag};
use crate::domain::dialogs::formatting::{self, Tip, Values};
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::{
    game_string,
    memory::{hooked_memory, memory, Memory},
    mid_hook,
    mid_hook::MidContext,
    objects::{gui::overlapping, World},
    points::{GameFunction, Point},
    replace_hook,
};
use std::cell::RefCell;

const ENUMERATE: GameFunction<2> = GameFunction::at(0xf01fb0);
const ICON: GameFunction<3> = GameFunction::at(0xef6d10);
const PROGRESS_TIP: GameFunction<3> = GameFunction::at(0xef63b0);
const ROW_BOX: usize = 0x58;
const MAIN: usize = 0x60;
const DELAYED: usize = 0x80;
const SUBJECT: usize = 0xa0;
const SHIELD_TAG: usize = 0x50;
const SHIELD_SUBJECT: usize = 0x58;
const SHIELD_MAIN: usize = 0x198;
const SHIELD_DELAYED: usize = 0x1b8;
const SHIELD_METHOD: usize = 0x60;
const LIMIT: usize = 32768;
const PLAIN_TEMPLATE: &[u8] = b"countrydiplomacyview_shielditem";
const PROGRESS_TEMPLATE: &[u8] = b"countrydiplomacyview_shieldprogressitem";
const VALUE_TEMPLATE: &[u8] = b"countrydiplomacyview_shieldvalueitem";

pub(super) fn points() -> Vec<Point> {
    const ROW: &str = "48 89 5c 24 10 48 89 6c 24 18 56 57 41 56";
    const VALUE_BOX: &str = "48 8b 4e 58 48 81 c1 f0 00 00 00";
    vec![
        Point::keep(ENUMERATE, "48 85 d2 0f 84 aa 8c 00 00 48 89 4c 24 08 55 53 56 57", "Enumerate diplomatic status rows"),
        Point::keep(0xf01ff3, "48 8d 4d 88 e8 74 a2 fd ff", "Diplomacy list builder lifetime begins"),
        Point::mid_hook(0xf02004, "4c 8b b8 00 1e 00 00", "Omit the map manager from private status rows", &MANAGER).uses(&[World::MAP_MANAGER]),
        Point::keep(0xf0ac47, "48 8d 4d 88 e8 e0 16 fd ff", "Diplomacy list builder lifetime ends"),
        Point::keep(0xf02698, "e8 43 82 46 ff", "Collect status lists from the selected country"),
        Point::keep(0xf031b9, "48 8b 78 60", "Status row shield writer").uses(&[SHIELD_METHOD]),
        Point::keep(0xf028c1, "48 8d 4e 60 48 8d 95 e0 0b 00 00 e8 1f 5d 19 ff", "Set the war summary after collecting countries").uses(&[MAIN]),
        Point::keep(0xeda0eb, "48 83 c1 60 e9 1c b0 1b ff", "Set the casus belli summary").uses(&[MAIN]),
        Point::keep(0xeda100, "48 89 91 a0 00 00 00 c3", "Status row subject").uses(&[SUBJECT]),
        Point::replace_hook(0xedc270, "48 89 5c 24 08 57 48 83 ec 20", "Begin collecting private diplomatic status rows", &BEGIN),
        Point::replace_hook(0xedc330, "48 89 5c 24 08 48 89 74 24 10", "Finish collecting private diplomatic status rows", &END),
        Point::replace_hook(0xedc5d0, ROW, "Collect war status", &WAR),
        Point::replace_hook(0xedc690, ROW, "Collect diplomatic progress", &PROGRESS),
        Point::replace_hook(0xedc750, ROW, "Collect improved relations", &IMPROVE),
        Point::replace_hook(0xedc830, ROW, "Collect diplomatic agreements", &PLAIN),
        Point::replace_hook(0xef7110, "40 53 48 83 ec 20 48 8b 49 40", "Leave tutorial hints to live diplomacy rows", &HINT),
        Point::replace_hook(0xef6c50, "40 53 48 83 ec 20 48 8b 49 58", "Test an existing casus belli shield", &CONTAINS),
        Point::keep(0xef6c27, "48 8b 84 24 90 00 00 00 48 89 47 58", "Supporting independence shield subject").uses(&[SHIELD_SUBJECT]),
        Point::keep(0xef6c90, "4c 8b 42 50 48 8b c3 49 c1 e8 20 48 c1 e8 20 66 44 3b c0", "Match shields by country index"),
        Point::replace_hook(0xef7560, "48 89 5c 24 10 48 89 6c 24 18 56 57 41 54", "Collect a diplomatic progress shield", &ADD_PROGRESS),
        Point::keep(0xef77f4, "48 8b 84 24 a8 00 00 00 48 89 47 58", "Progress shield subject").uses(&[SHIELD_SUBJECT]),
        Point::keep(0xef772f, "41 81 3f 18 fc ff ff", "Hide absent diplomatic progress"),
        Point::mid_hook(0xef729d, VALUE_BOX, "Collect war scores without creating shields", &WAR_VALUE).uses(&[ROW_BOX, overlapping::ENTRIES]),
        Point::keep(0xef730a, "48 8d 45 c0 48 89 45 78", "Begin formatting war score text"),
        Point::mid_hook(0xef798a, VALUE_BOX, "Collect improved relations without creating shields", &IMPROVE_VALUE).uses(&[ROW_BOX, overlapping::ENTRIES]),
        Point::keep(0xef79f9, "48 8d 45 1f 48 89 45 7f", "Begin formatting improved relations text"),
        Point::keep(0xef74a4, "41 c6 86 90 01 00 00 01", "Mark a war score shield used").uses(&[0x190]),
        Point::keep(0xef7a78, "c6 87 90 01 00 00 01", "Mark an improved relations shield used").uses(&[0x190]),
        Point::keep(0xef5c3c, "49 8b d0 4c 8b f9", "Diplomatic value shield tag and receiver"),
        Point::mid_hook(0xef5c4c, "45 33 c9 45 33 c0", "Format the value without looking up the shield or text box", &VALUE_START),
        Point::keep(0xef5c6e, "8b 0b 8b d1", "Read the diplomatic value"),
        Point::mid_hook(0xef5fb7, "45 33 c0 48 8b d0 49 8b cc", "Collect the formatted diplomatic value", &VALUE_TEXT),
        Point::keep(0xef5fc0, "e8 4b 4e 63 00", "Set the value on a live shield"),
        Point::keep(0xef61ac, "48 8b 9d b0 00 00 00", "Diplomatic value tooltip argument").uses(&[0xb0]),
        Point::keep(0xef61d9, "48 8b b5 b8 00 00 00", "Delayed diplomatic value tooltip argument").uses(&[0xb8]),
        Point::keep(0xef61cd, "49 8d 8f 98 01 00 00", "Diplomatic value tooltip storage").uses(&[SHIELD_MAIN]),
        Point::keep(0xef61f9, "49 8d 8f b8 01 00 00", "Delayed diplomatic value tooltip storage").uses(&[SHIELD_DELAYED]),
        Point::keep(0xef6209, "48 8b cb e8 4f f4 19 ff 90 48 8b ce", "Destroy the first tooltip argument and load the second"),
        Point::keep(0xef6235, "e9 26 f4 19 ff", "Destroy the second tooltip argument"),
        Point::keep(0xef73f4, "c7 44 24 30 00 00 00 00 48 89 74 24 28 48 89 44 24 20", "War score strings and precision"),
        Point::keep(0xef7a4f, "c7 44 24 30 02 00 00 00 48 8d 45 1f 48 89 44 24 28 48 8d 45 b7 48 89 44 24 20", "Improved relations strings and precision"),
        Point::keep(ICON, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20", "Diplomatic status icon tooltip"),
        Point::keep(0xef6d45, "4c 8d a1 a0 00 00 00", "Status subject in the icon tooltip").uses(&[SUBJECT]),
        Point::mid_hook(0xef6d4c, "33 d2 49 8b 0c 24", "Keep map highlights out of private status tooltips", &ICON_HIGHLIGHT),
        Point::keep(0xef6d52, "e8 69 3f f2 ff", "Map highlight for a live status icon"),
        Point::keep(0xef6dc8, "48 8d 53 60", "Status summary").uses(&[MAIN]),
        Point::keep(0xef6df4, "48 8d 93 80 00 00 00", "Delayed status summary").uses(&[DELAYED]),
        Point::keep(PROGRESS_TIP, "48 89 5c 24 18 48 89 54 24 10 55 56 57", "Diplomatic progress shield tooltip"),
        Point::mid_hook(0xef63de, "33 d2 48 8b 49 50", "Keep map highlights out of private progress tooltips", &SHIELD_HIGHLIGHT).uses(&[SHIELD_TAG]),
        Point::keep(0xef63e4, "e8 d7 48 f2 ff", "Map highlight for a live progress shield"),
        Point::keep(0xef6422, "48 8d 97 98 01 00 00", "Diplomatic progress text").uses(&[SHIELD_MAIN]),
        Point::keep(0xef6452, "48 8d 97 b8 01 00 00", "Delayed diplomatic progress text").uses(&[SHIELD_DELAYED]),
        Point::keep(0xef6497, "4c 8d 67 58", "Diplomatic progress subject").uses(&[SHIELD_SUBJECT]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statuses {
    pub rows: Box<[Status]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub sprite: GameText,
    pub tip: Tip,
    pub shields: Box<[Shield]>,
    pub template: &'static [u8],
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shield {
    pub tag: Tag,
    pub enabled: bool,
    pub tip: Tip,
    pub progress: Option<i32>,
    pub value: Option<GameText>,
}
impl Statuses {
    pub(super) fn bytes(&self) -> usize {
        rows(&self.rows, |r| r.sprite.byte_len() + r.tip.bytes() + rows(&r.shields, |s| s.tip.bytes() + s.value.as_ref().map_or(0, GameText::byte_len)))
    }
}

// The enumerator can keep several row pointers at once. Values keeps each
// one stable and also owns the strings assigned later for wars and claims.
// The two value writers mark byte +0x190 and copy both strings into
// +0x198 and +0x1b8 before destroying their by-value arguments.
struct Draft {
    inputs: Values<'static, 59>,
    receiver: usize,
    template: &'static [u8],
    sprite: GameText,
    shields: Vec<Collected>,
}
struct Collected {
    shield: Shield,
    subject: Tag,
}
struct Walk {
    m: &'static Memory,
    destination: usize,
    builder: Option<usize>,
    methods: usize,
    rows: Vec<Draft>,
    count: usize,
    failed: bool,
    finished: bool,
}
thread_local! {
    static ACTIVE: RefCell<Option<Walk>> = const {RefCell::new(None)};
}
struct Scope;
impl Scope {
    fn enter(m: &'static Memory, destination: usize, methods: usize) -> GResult<Self> {
        ACTIVE.with(|slot| {
            let Ok(mut slot) = slot.try_borrow_mut() else {
                return Err("busy diplomatic relations enumeration".to_string().into());
            };
            if slot.is_some() {
                return Err("nested diplomatic relations enumeration".to_string().into());
            }
            *slot = Some(Walk { m, destination, builder: None, methods, rows: Vec::new(), count: 0, failed: false, finished: false });
            Ok(Self)
        })
    }

    fn finish(self) -> GResult<Vec<Draft>> {
        let walk = ACTIVE.take().filter(|w| !w.failed && w.finished).ok_or_else(|| "incomplete diplomatic relations".to_string())?;
        Ok(walk.rows)
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        ACTIVE.take();
    }
}

fn copy(m: &Memory, at: usize) -> GResult<GameText> {
    let mut data = game_string::read(m, at)?;
    if let Some(n) = data.iter().position(|&c| c == 0) {
        data.truncate(n);
    }
    while data.last().is_some_and(u8::is_ascii_whitespace) {
        data.pop();
    }
    text(data)
}
fn pair(m: &Memory, main: usize, delayed: usize) -> GResult<Tip> {
    Ok(Tip { main: copy(m, main)?, delayed: copy(m, delayed)? })
}
fn collect(ctx: &MidContext, template: &'static [u8]) -> Option<usize> {
    // Release the borrow before constructing strings through the game.
    let (m, methods) = ACTIVE.with_borrow(|active| {
        let walk = active.as_ref().filter(|w| w.builder == Some(ctx.rcx))?;
        Some((walk.m, walk.methods))
    })?;
    let mut inputs = Values::new(m);
    let mut sprite = GameText::empty();
    let source = m.ptr(ctx.stack_addr(0x28)).map_err(Into::into).and_then(|delayed| pair(m, ctx.r9, delayed));
    let failed = source.is_err();
    let tip = source.unwrap_or_default();
    let result = (|| -> GResult<()> {
        inputs.put(0, &methods.to_le_bytes())?;
        if template == VALUE_TEMPLATE {
            inputs.string(SHIELD_MAIN, &GameText::empty())?;
            inputs.string(SHIELD_DELAYED, &GameText::empty())?;
        }
        inputs.put(SUBJECT, &Tag::NONE.0.to_le_bytes())?;
        inputs.string(MAIN, &tip.main)?;
        inputs.string(DELAYED, &tip.delayed)?;
        sprite = copy(m, ctx.r8)?;
        Ok(())
    })();
    ACTIVE.with_borrow_mut(|active| {
        let walk = active.as_mut()?;
        if walk.rows.len() >= LIMIT {
            walk.failed = true;
            return Some(walk.rows[LIMIT - 1].receiver);
        }
        walk.failed |= failed || result.is_err();
        let receiver = inputs.addr();
        walk.rows.push(Draft { inputs, receiver, template, sprite, shields: Vec::new() });
        Some(receiver)
    })
}
impl Walk {
    fn row_mut(&mut self, receiver: usize) -> Option<&mut Draft> {
        self.rows.iter_mut().rev().find(|r| r.receiver == receiver)
    }
    fn push(&mut self, receiver: usize, shield: GResult<Collected>) {
        let Ok(shield) = shield else {
            self.failed = true;
            return;
        };
        if self.count >= LIMIT {
            self.failed = true;
            return;
        }
        let Some(row) = self.row_mut(receiver) else {
            self.failed = true;
            return;
        };
        row.shields.push(shield);
        self.count += 1;
    }
}

fn private_row(receiver: usize) -> bool {
    ACTIVE.with_borrow(|active| active.as_ref().is_some_and(|w| w.rows.iter().rev().any(|r| r.receiver == receiver)))
}

// Scope the entire list lifetime to the exact destination and the builder
// the enumerator put on its stack. Live lists still do all their own work.
replace_hook! {
    BEGIN(ctx) => {
        ACTIVE.with_borrow_mut(|active| {
            let Some(w) = active.as_mut().filter(|w| w.destination == ctx.rdx && w.builder.is_none() && !w.finished) else {
                return Replace::Original;
            };
            w.builder = Some(ctx.rcx);
            ctx.rax = ctx.rcx;
            Replace::Return
        })
    }
}
// The map manager is only forwarded to the four row constructors. None
// of the private constructors needs it, even for the war status.
mid_hook! {
    MANAGER(ctx) -> Continue = 0xf0200b => {
        let private = ACTIVE.with_borrow(|active| active.as_ref().is_some_and(|w| w.builder == Some(ctx.frame_addr(-0x78))));
        ctx.r15 = if private { 0 } else { hooked_memory().ptr(ctx.rax + World::MAP_MANAGER).unwrap_or_default() };
        Exit::Continue
    }
}
replace_hook! {
    END(ctx) => {
        ACTIVE.with_borrow_mut(|active| {
            let Some(w) = active.as_mut().filter(|w| w.builder == Some(ctx.rcx)) else { return Replace::Original };
            w.builder = None;
            w.finished = true;
            Replace::Return
        })
    }
}
macro_rules! collect_row {
    ($name:ident, $template:expr) => {
        replace_hook! {
            $name(ctx) => {
                let Some(receiver) = collect(ctx, $template) else { return Replace::Original };
                ctx.rax = receiver;
                Replace::Return
            }
        }
    };
}
collect_row!(PLAIN, PLAIN_TEMPLATE);
collect_row!(WAR, VALUE_TEMPLATE);
collect_row!(IMPROVE, VALUE_TEMPLATE);
collect_row!(PROGRESS, PROGRESS_TEMPLATE);

replace_hook! {
    HINT(ctx) => {
        if private_row(ctx.rcx) { Replace::Return } else { Replace::Original }
    }
}
replace_hook! {
    CONTAINS(ctx) => {
        ACTIVE.with_borrow_mut(|active| {
            let Some(row) = active.as_mut().and_then(|w| w.row_mut(ctx.rcx)) else { return Replace::Original };
            let index = Tag(ctx.rdx as u64).index();
            ctx.rax = usize::from(row.shields.iter().any(|s| s.shield.tag.index() == index));
            Replace::Return
        })
    }
}

#[called_by_game]
extern "C" fn plain(receiver: usize, tag: u64, main: usize, delayed: usize, subject: u64) {
    ACTIVE.with_borrow_mut(|active| {
        let Some(w) = active else { return };
        let shield = (|| {
            let tip = pair(w.m, main, delayed)?;
            Ok(Collected { shield: Shield { tag: Tag(tag), enabled: true, tip, progress: None, value: None }, subject: Tag(subject) })
        })();
        w.push(receiver, shield);
    });
}

replace_hook! {
    ADD_PROGRESS(ctx) => {
        if !private_row(ctx.rcx) { return Replace::Original; }
        ACTIVE.with_borrow_mut(|active| {
            let Some(w) = active else { return };
            let shield = (|| {
                let m = w.m;
                let scaled = m.i32(ctx.r8)?;
                let subject = Tag(m.u64(ctx.stack_addr(0x30))?);
                let tip = pair(m, ctx.r9, m.ptr(ctx.stack_addr(0x28))?)?;
                let progress = (scaled > -1000).then_some(scaled / 1000);
                let shield = Shield { tag: Tag(ctx.rdx as u64), enabled: true, tip, progress, value: None };
                Ok(Collected { shield, subject })
            })();
            w.push(ctx.rcx, shield);
        });
        Replace::Return
    }
}

// The writers also highlight countries on the map. Only the private
// formatter's receiver and selector may skip those calls.
mid_hook! {
    ICON_HIGHLIGHT(ctx) -> Native = 0xef6d52, Text = 0xef6d57 => {
        if formatting::formatting(ctx.rbx, ctx.rsi) { return Exit::Text; }
        ctx.rdx = 0;
        ctx.rcx = hooked_memory().ptr(ctx.r12).unwrap_or_default();
        Exit::Native
    }
}
mid_hook! {
    SHIELD_HIGHLIGHT(ctx) -> Native = 0xef63e4, Text = 0xef63e9 => {
        if formatting::formatting(ctx.rdi, ctx.r8) { return Exit::Text; }
        ctx.rdx = 0;
        ctx.rcx = hooked_memory().ptr(ctx.rcx + SHIELD_TAG).unwrap_or_default();
        Exit::Native
    }
}

// Keep the native war score and improve relations breakdowns. For private
// rows bypass the overlapping box and use the row as the value recipient.
mid_hook! {
    WAR_VALUE(ctx) -> Native = 0xef72a8, Text = 0xef730a => {
        if private_row(ctx.rsi) {
            ctx.r14 = ctx.rsi;
            return Exit::Text;
        }
        ctx.rcx = hooked_memory().ptr(ctx.rsi + ROW_BOX).unwrap_or_default() + overlapping::ENTRIES;
        Exit::Native
    }
}
mid_hook! {
    IMPROVE_VALUE(ctx) -> Native = 0xef7995, Text = 0xef79f9 => {
        if private_row(ctx.rsi) {
            ctx.rdi = ctx.rsi;
            return Exit::Text;
        }
        ctx.rcx = hooked_memory().ptr(ctx.rsi + ROW_BOX).unwrap_or_default() + overlapping::ENTRIES;
        Exit::Native
    }
}

// On the private path R12 holds the tag in place of a text box. Retain the
// game's number formatter and the destruction of both tooltip arguments.
mid_hook! {
    VALUE_START(ctx) -> Native = 0xef5c52, Format = 0xef5c6e => {
        if private_row(ctx.r15) {
            ctx.r12 = ctx.rdx;
            return Exit::Format;
        }
        ctx.r9 = 0;
        ctx.r8 = 0;
        Exit::Native
    }
}
mid_hook! {
    VALUE_TEXT(ctx) -> Native = 0xef5fc0, Cleanup = 0xef5fc5 => {
        if !private_row(ctx.r15) {
            ctx.r8 = 0;
            ctx.rdx = ctx.rax;
            ctx.rcx = ctx.r12;
            return Exit::Native;
        }
        ACTIVE.with_borrow_mut(|active| {
            let Some(w) = active else { return };
            let m = w.m;
            let result = (|| {
                let tip = pair(m, m.ptr(ctx.frame_addr(0xb0))?, m.ptr(ctx.frame_addr(0xb8))?)?;
                let value = Some(copy(m, ctx.rax)?);
                let shield = Shield { tag: Tag(ctx.r12 as u64), enabled: true, tip, progress: None, value };
                Ok(Collected { shield, subject: Tag::NONE })
            })();
            w.push(ctx.r15, result);
        });
        Exit::Cleanup
    }
}

impl Collected {
    fn finish(self, m: &Memory, ctx: &Ctx, template: &[u8]) -> GResult<Shield> {
        let mut shield = self.shield;
        if shield.tag.valid() {
            let country = rivals::shield(m, ctx, shield.tag, false, false)?;
            shield.enabled = country.enabled;
            if template == PLAIN_TEMPLATE && (!country.enabled || (shield.tip.main.is_empty() && shield.tip.delayed.is_empty())) {
                shield.tip = Tip { main: country.tip.main, delayed: country.tip.delayed };
            }
        }
        if self.subject.valid() && template == PROGRESS_TEMPLATE {
            let mut fields = Values::<59>::new(m);
            fields.put(SHIELD_SUBJECT, &self.subject.0.to_le_bytes())?;
            fields.string(SHIELD_MAIN, &shield.tip.main)?;
            fields.string(SHIELD_DELAYED, &shield.tip.delayed)?;
            shield.tip = formatting::native(m, PROGRESS_TIP, fields.addr(), c"shield")?;
        } else if self.subject.valid() && shield.enabled {
            // The ordinary shield and the status icon append the same
            // liberty desire text when supporting independence.
            let mut fields = Values::<21>::new(m);
            fields.put(SUBJECT, &self.subject.0.to_le_bytes())?;
            fields.string(MAIN, &shield.tip.main)?;
            fields.string(DELAYED, &shield.tip.delayed)?;
            shield.tip = formatting::native(m, ICON, fields.addr(), c"icon")?;
        }
        Ok(shield)
    }
}

pub(super) fn read(m: &Memory, ctx: &Ctx, target: Tag) -> GResult<Statuses> {
    if [&BEGIN, &END, &PLAIN, &WAR, &PROGRESS, &IMPROVE, &HINT, &CONTAINS, &ADD_PROGRESS].iter().any(|h| h.original_addr() == 0) {
        return Err("diplomatic relation hooks are unavailable".to_string().into());
    }
    let mut destination = 0usize;
    let destination = &raw mut destination as usize;
    let mut methods = [0usize; SHIELD_METHOD / 8 + 1];
    methods[SHIELD_METHOD / 8] = plain as *const () as usize;
    let scope = Scope::enter(memory().ok_or_else(|| "no diplomacy memory".to_string())?, destination, methods.as_ptr() as usize)?;
    ENUMERATE.call(m, [target.0 as usize, destination])?;
    let rows = scope.finish()?;
    let mut result = Vec::with_capacity(rows.len());
    for mut row in rows {
        let tip = formatting::native(m, ICON, row.inputs.addr(), c"icon")?;
        let shields = row.shields.into_iter().map(|s| s.finish(m, ctx, row.template)).collect::<GResult<_>>()?;
        result.push(Status { tip, sprite: row.sprite, shields, template: row.template });
    }
    Ok(Statuses { rows: result.into_boxed_slice() })
}

#[cfg(test)]
mod tests {
    use super::*;
    static MEMORY: Memory = Memory { base: 0 };

    #[test]
    fn only_the_current_enumeration_can_capture_a_shield() {
        let scope = Scope::enter(&MEMORY, 1, 2).unwrap();
        assert!(Scope::enter(&MEMORY, 3, 4).is_err());
        let mut inputs = Values::new(&MEMORY);
        let receiver = inputs.addr();
        ACTIVE.with_borrow_mut(|active| {
            let walk = active.as_mut().unwrap();
            walk.rows.push(Draft { inputs, receiver, template: PLAIN_TEMPLATE, sprite: GameText::empty(), shields: vec![] });
        });
        assert!(private_row(receiver));
        assert!(!private_row(receiver + 1));
        assert!(!std::thread::spawn(move || private_row(receiver)).join().unwrap());
        let mut main = game_string::empty();
        main[0] = usize::from_le_bytes(*b"\xa7Yabc\xa7!\0");
        main[2] = 7;
        let mut delayed = game_string::empty();
        delayed[0] = 0xa4;
        delayed[2] = 1;
        plain(receiver, 11, main.as_ptr() as usize, delayed.as_ptr() as usize, 22);
        ACTIVE.with_borrow_mut(|active| active.as_mut().unwrap().finished = true);
        let rows = scope.finish().unwrap();
        assert!(!private_row(receiver));
        let collected = &rows[0].shields[0];
        assert_eq!(collected.subject, Tag(22));
        assert_eq!(collected.shield.tag, Tag(11));
        assert_eq!(collected.shield.tip.main.as_bytes(), b"\xa7Yabc\xa7!");
        assert_eq!(collected.shield.tip.delayed.as_bytes(), b"\xa4");
    }

    #[test]
    fn an_interrupted_list_cannot_be_published_or_block_its_successor() {
        let scope = Scope::enter(&MEMORY, 1, 2).unwrap();
        assert!(scope.finish().is_err());
        let scope = Scope::enter(&MEMORY, 3, 4).unwrap();
        drop(scope);
        assert!(ACTIVE.with_borrow(Option::is_none));
    }
}
