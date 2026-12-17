//! Wheel dispatch on an already prepared scene. Only a prefix of transparent
//! controls followed by a self-contained scroller can run without the world.
//! Leave the original event intact when an owner needs the full input pass.
mod layout;
pub(super) mod prefix;
pub(super) use prefix::quiet_motion;

use super::{super::ELEMENT_INPUT, native, pointer, Scene, Wheel};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        gui::{classes, element, functions, list_box, text_box},
        list,
    },
    points::{GameFunction, Point},
    probes::wheel_deferred,
};
use eu4_harmony_core_render::drawing::resources::{
    self,
    sprite::{self, Operation},
};

pub(super) const DISPATCH: usize = 0x10;
pub(super) const LIST_WHEEL: GameFunction<2> = GameFunction::at(0x1531e00);
pub(super) const TEXT_WHEEL: GameFunction<2> = GameFunction::at(0x152ab70);
const LIST_BAR: usize = 0x1e0;
const TEXT_IGNORES_WHEEL: usize = 0x208;
const TEXT_MASK: usize = 0xa8;
pub(super) const BAR_VALUE: usize = 0x4ec;
const HORIZONTAL: usize = 0x508;
const SCREEN_RELATIVE: usize = 0x6b0;
const THUMB_DELEGATE: usize = 0x210;
const NODE_POSITION: usize = 0x178;
const SET_NODE_POSITION: usize = 0x168;
const NODE_ORIGIN: usize = 0x15ba2f0;
const STRETCHED_ORIGIN: usize = 0x162f1b0;
const MOVE_NODE: usize = 0x15ba180;
const MOVE_STRETCHED: usize = 0x162f0b0;
const BAR_INTERFACE: usize = 0xc8;
const BAR_CLASS: usize = 0x1d939b0;
const THUMB: usize = 0x158;
const TRACK: usize = 0x2f0;
const TRACK_NODE: usize = 0x180;
const TRACK_CLASS: usize = 0x1da2940;
const DECREMENT: usize = 0x2f8;
const INCREMENT: usize = 0x3e0;
const LOWER_LIMIT: usize = 0x4c8;
const UPPER_LIMIT: usize = 0x4d0;
const LISTENERS: usize = 0xd0;
const DELEGATE: usize = 0x1d5a7c8;
const RECEIVER: usize = 8;
const CHANGED: usize = 0x10;
const ADJUSTMENT: usize = 0x18;
const VALUE_CALLBACK: usize = 0x40;
const LIST_CHANGED: usize = 0x1531ce0;
const TEXT_CHANGED: usize = 0x152b310;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0x14ea57d, "ff 50 10", "GUI candidate input dispatch").uses(&[DISPATCH]),
        Point::keep(0x152e2c6, "48 8d 05 0b 2d 86 00", "list element handling the wheel").uses(&[list_box::ELEMENT_CLASS]),
        Point::keep(LIST_WHEEL, "48 89 5c 24 08 57 48 83 ec 30 83 7a 50 00", "list wheel handler"),
        Point::keep(0x1531e1a, "48 83 b9 e0 01 00 00 00", "list element scrollbar").uses(&[LIST_BAR]),
        Point::method(classes::TEXT_BOX, element::INPUT, TEXT_WHEEL.rva(), "text wheel method"),
        Point::keep(TEXT_WHEEL, "48 89 5c 24 08 57 48 83 ec 30 48 8b f9 48 8b da", "text wheel handler"),
        Point::keep(0x152ab90, "80 bf 08 02 00 00 00", "text ignores wheel").uses(&[TEXT_IGNORES_WHEEL]),
        Point::keep(0x152ac60, "0f b7 87 a8 00 00 00 66 09 43 54", "text wheel consumption").uses(&[TEXT_MASK]),
        Point::keep(0x1552c06, "48 8d 05 a3 0d 84 00 48 89 81 c8 00 00 00", "scrollbar value interface").uses(&[BAR_CLASS, BAR_INTERFACE]),
        Point::method(BAR_CLASS, 0x20, 0x15554a0, "scrollbar value"),
        Point::method(BAR_CLASS, 0x28, 0x15556c0, "scrollbar range setter"),
        Point::method(BAR_CLASS, 0x30, 0x15557f0, "scrollbar range"),
        Point::method(BAR_CLASS, 0x38, 0x15554b0, "scrollbar value setter"),
        Point::keep(0x15555ec, "f3 0f 11 93 ec 04 00 00", "scrollbar value after snapping").uses(&[BAR_VALUE]),
        Point::keep(0x1553aab, "49 8d 96 10 02 00 00", "thumb movement delegate").uses(&[THUMB_DELEGATE]),
        Point::keep(0x1555215, "66 83 bd 08 05 00 00 00", "horizontal slider").uses(&[HORIZONTAL]),
        Point::keep(0x1555baa, "41 80 be b0 06 00 00 00", "screen-relative slider").uses(&[SCREEN_RELATIVE]),
        Point::method(classes::BACKGROUND, element::PLACE, functions::ICON_PLACES[1], "move the thumb"),
        Point::method(classes::BUTTON, 0xd8, 0x15aede0, "scroll arrow screen position"),
        Point::method(classes::BUTTON, 0x2d0, 0x15aeb90, "scroll arrow dimensions"),
        Point::keep(0x15aedf8, "ff 90 78 01 00 00", "read arrow node position").uses(&[NODE_POSITION]),
        Point::keep(0x1571d16, "ff 90 68 01 00 00", "set thumb node position").uses(&[SET_NODE_POSITION]),
        Point::keep(NODE_ORIGIN, "48 89 5c 24 10 57 48 83 ec 20", "read node position"),
        Point::keep(STRETCHED_ORIGIN, "0f b7 81 50 01 00 00 f3 0f 10", "read stretched node position"),
        Point::keep(MOVE_NODE, "48 89 5c 24 10 57 48 81 ec 80 00 00 00", "move measured node"),
        Point::keep(MOVE_STRETCHED, "48 83 ec 58 66 0f 6e 02 48 8d", "move stretched node"),
        Point::keep(0x1555990, "48 8b 89 58 01 00 00 48 8b 01 ff 90 88 00 00 00 48 8b 8b f0 02 00 00 48 8b 01 ff 90 88 00 00 00 48 8b 8b f8 02 00 00 48 8b 01 ff 90 88 00 00 00 48 8b 8b e0 03 00 00 48 8b 01 ff 90 88 00 00 00", "scrollbar child controls").uses(&[THUMB, TRACK, DECREMENT, INCREMENT]),
        Point::keep(0x15530bf, "4d 89 86 c8 04 00 00 4d 89 86 d0 04 00 00", "scrollbar limit controls").uses(&[LOWER_LIMIT, UPPER_LIMIT]),
        Point::keep(0x15f6b9b, "48 8d 05 9e bd 7a 00", "scrollbar track class").uses(&[TRACK_CLASS]),
        Point::keep(0x15f7427, "48 8b 89 80 01 00 00", "scrollbar track node").uses(&[TRACK_NODE]),
        Point::keep(0x1555636, "48 8b 9b d0 00 00 00 48 85 db 74 12 48 8b 0b 48 8b 01 ff 50 08 48 8b 5b 10", "notify scrollbar subscribers").uses(&[LISTENERS, list::NEXT]),
        Point::keep(0x152f82f, "48 8d 05 aa 24 00 00 48 89 45 a7 89 75 af 48 8d 05 84 af 82 00", "list scrollbar delegate").uses(&[LIST_CHANGED, DELEGATE]),
        Point::keep(0x1529f21, "48 8d 0d e8 13 00 00", "text scrollbar delegate").uses(&[TEXT_CHANGED]),
        Point::method(DELEGATE, 8, 0x474180, "notify control of scrollbar change"),
        Point::method(DELEGATE, 0x10, 0x10ddb50, "notify control of scrollbar value"),
        Point::keep(0x474180, "48 8b 51 10 48 8b c1 48 85 d2 74 0b 48 63 49 18 48 03 48 08 48 ff e2", "scrollbar receiver and member callback").uses(&[CHANGED, ADJUSTMENT, RECEIVER]),
        Point::keep(0x10ddb54, "4c 8b 51 40", "optional scrollbar value callback").uses(&[VALUE_CALLBACK]),
    ];
    points.extend(layout::points());
    points.extend(prefix::points());
    points
}

/// The setter walks the same list twice: first for value callbacks, then
/// for changes. Only the control's own change handler may be installed.
fn own_listener(m: &Memory, bar: usize, receiver: usize, callback: usize) -> Result<bool> {
    Ok(only_receiver(m, bar, callback)? == Some(receiver))
}

fn only_receiver(m: &Memory, bar: usize, callback: usize) -> Result<Option<usize>> {
    let first = m.ptr(bar + LISTENERS)?;
    if first == 0 || m.ptr(first + list::NEXT)? != 0 {
        return Ok(None);
    }
    let delegate = m.ptr(first + list::ITEM)?;
    if delegate == 0
        || m.ptr(delegate)? != m.at(DELEGATE)
        || m.ptr(delegate + CHANGED)? != callback
        || m.i32(delegate + ADJUSTMENT)? != 0
        || m.ptr(delegate + VALUE_CALLBACK)? != 0
    {
        return Ok(None);
    }
    Ok(Some(m.ptr(delegate + RECEIVER)?))
}

/// A drag starts at the captured background, not at the list under the
/// cursor. Follow both links back to the same live list before allowing
/// the native thumb calculation to notify its subscriber.
pub(super) fn list_thumb(m: &Memory, bar: usize, delegate: usize, bg: usize) -> Result<bool> {
    if bar == 0
        || delegate != bar + THUMB_DELEGATE
        || !ordinary_bar(m, bar)?
        || m.ptr(bar + THUMB)? != bg
        || m.u16(bar + HORIZONTAL)? != 0
        || m.u8(bar + SCREEN_RELATIVE)? != 0
    {
        return Ok(false);
    }
    let Some(root) = only_receiver(m, bar, m.at(LIST_CHANGED))? else { return Ok(false) };
    let owner = root + list_box::ELEMENT;
    if root == 0
        || m.ptr(root)? != m.at(classes::LIST_BOX)
        || m.ptr(owner)? != m.at(list_box::ELEMENT_CLASS)
        || m.u8(owner + element::VISIBLE)? == 0
        || m.u8(owner + element::DEAD)? != 0
        || m.ptr(owner + LIST_BAR)? != bar
    {
        return Ok(false);
    }
    let origin = m.vslot(m.ptr(m.ptr(bar + INCREMENT)? + native::BUTTON_NODE)?, NODE_POSITION)?;
    let place = m.vslot(m.ptr(bg + native::ATTACHED_NODE)?, SET_NODE_POSITION)?;
    Ok((origin == m.at(NODE_ORIGIN) || origin == m.at(STRETCHED_ORIGIN))
        && (place == m.at(MOVE_NODE) || place == m.at(MOVE_STRETCHED))
        && layout::safe(m, root)?)
}

/// Layout can hide and reattach the entire bar as well as move its
/// thumb. Check the child types before letting native code do either.
fn ordinary_bar(m: &Memory, bar: usize) -> Result<bool> {
    if m.ptr(bar)? != m.at(native::SCROLLBAR_CLASS)
        || m.ptr(bar + BAR_INTERFACE)? != m.at(BAR_CLASS)
        || m.ptr(bar + native::SCROLLBAR_CONTAINER)? != m.at(classes::CONTAINER)
        || m.ptr(bar + LOWER_LIMIT)? != 0
        || m.ptr(bar + UPPER_LIMIT)? != 0
    {
        return Ok(false);
    }
    let button = m.at(classes::BUTTON);
    for (field, class, graphic) in [
        (THUMB, m.at(classes::BACKGROUND), native::ATTACHED_NODE),
        (TRACK, m.at(TRACK_CLASS), TRACK_NODE),
        (DECREMENT, button, native::BUTTON_NODE),
        (INCREMENT, button, native::BUTTON_NODE),
    ] {
        let child = m.ptr(bar + field)?;
        if child == 0 || m.ptr(child)? != class || !sprite::check(m, m.ptr(child + graphic)?, Operation::Relayout)?.ready() {
            return Ok(false);
        }
        if class == button {
            let extra = m.ptr(child + native::BUTTON_EXTRA)?;
            if m.ptr(child + layout::BUTTON_ATTACHMENT)? != 0 || (extra != 0 && !layout::visual(m, extra)?) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// A control that neither consumes nor changes anything lets dispatch
/// continue to the next hit (e.g. a text box over a list).
enum Route {
    Next,
    World(&'static str),
    Local { bar: usize, handler: GameFunction<2> },
}

fn route(m: &Memory, owner: usize, hit: bool) -> Result<Route> {
    if m.vslot(owner, DISPATCH)? != m.at(ELEMENT_INPUT) {
        return Ok(Route::World("element dispatch"));
    }
    let class = m.ptr(owner)?;
    if class == m.at(list_box::ELEMENT_CLASS) {
        let bar = m.ptr(owner + LIST_BAR)?;
        if bar == 0 {
            return Ok(Route::Next);
        }
        let root = owner.checked_sub(list_box::ELEMENT).ok_or("invalid list element")?;
        if !ordinary_bar(m, bar)? {
            return Ok(Route::World("scrollbar"));
        }
        if !own_listener(m, bar, root, m.at(LIST_CHANGED))? {
            return Ok(Route::World("scrollbar listener"));
        }
        if !layout::safe(m, root)? {
            return Ok(Route::World("row layout"));
        }
        return Ok(Route::Local { bar, handler: LIST_WHEEL });
    }
    if class == m.at(classes::TEXT_BOX) {
        let bar = m.ptr(owner + text_box::SCROLLBAR)?;
        if bar == 0 || m.u8(owner + TEXT_IGNORES_WHEEL)? != 0 {
            return Ok(Route::Next);
        }
        if m.u16(owner + TEXT_MASK)? & 1 != 0 && ordinary_bar(m, bar)? && own_listener(m, bar, owner, m.at(TEXT_CHANGED))? {
            let renderer = m.ptr(owner + text_box::RENDERER)?;
            if renderer != 0 && m.ptr(renderer)? == m.at(classes::TEXT_RENDERER) {
                return Ok(Route::Local { bar, handler: TEXT_WHEEL });
            }
        }
        return Ok(Route::World("text box"));
    }
    Ok(if prefix::passes(m, owner, hit)? { Route::Next } else { Route::World("foreground handler") })
}

/// A mixed camera batch cannot scroll a control ahead of an earlier
/// event. Check the same candidate path without touching rows or glyphs.
pub(super) fn passes_wheel(m: &Memory, owners: &[pointer::Candidate]) -> Result<bool> {
    for owner in owners {
        match resources::probe_only(|| route(m, owner.owner, owner.hit))? {
            Route::Next => continue,
            Route::World(reason) => wheel_deferred(reason),
            Route::Local { .. } => wheel_deferred("other input over a scroller"),
        }
        return Ok(false);
    }
    Ok(true)
}

/// The native manager qualifies the prepared hits once per batch. The
/// accepted wheel paths may hide rows but cannot delete or create them.
/// Discard this batch before rebuilding lists or returning to the game.
pub(super) struct Batch(Vec<pointer::Candidate>);

impl Batch {
    pub(super) fn capture(m: &Memory, scene: &Scene) -> Result<Option<Self>> {
        let candidates = pointer::candidates(m, scene)?;
        if candidates.is_none() {
            wheel_deferred("hit rank");
        }
        Ok(candidates.map(Self))
    }

    pub(super) fn wheel(&self, m: &Memory, event: usize) -> Result<Wheel> {
        for candidate in &self.0 {
            let owner = candidate.owner;
            if !native::visible_owner(m, owner)? {
                continue;
            }
            // A non-hit text box can still consume the wheel. Preserve
            // native dispatch, but do not prepare resources for rows
            // that this candidate cannot expose.
            let check = || route(m, owner, candidate.hit);
            let route = if candidate.hit { check() } else { resources::probe_only(check) }?;
            match route {
                Route::Next => continue,
                Route::World(reason) => {
                    wheel_deferred(reason);
                    return Ok(Wheel::World);
                }
                Route::Local { bar, handler } => {
                    // The native wheel handlers read the rank computed before
                    // event dispatch. Borrow just this bit, leaving full-frame
                    // hover transitions and their notifications untouched.
                    let before = m.u32(bar + BAR_VALUE)?;
                    let hit = owner + native::HIT_STATE;
                    let saved = m.u8(hit)?;
                    m.write(hit, &[u8::from(candidate.hit)])?;
                    let result = handler.call(m, [owner, event]);
                    m.write(hit, &[saved])?;
                    result?;
                    if m.u16(event + native::HANDLED)? & 1 != 0 {
                        return Ok(if m.u32(bar + BAR_VALUE)? == before { Wheel::Handled } else { Wheel::Scrolled });
                    }
                }
            }
        }
        Ok(Wheel::Pass)
    }
}

#[cfg(test)]
mod tests;
