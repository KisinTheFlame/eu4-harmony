//! The two holders which project again after placement size their child
//! sprites from depth. Keep the trade filter's actual decision and repeat
//! the native transforms only for the current binding.
use super::batch::{Batch, Slot, Window};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        gui::{
            classes::ICON,
            functions::{FIND_ICON, ICON_PLACES},
        },
        GuiElement, GuiWindow,
    },
    points::{GameFunction, Point},
};

const PLACE: usize = ICON_PLACES[0];
const SCALE: usize = 0x1586090;
const ALPHA: usize = 0x1572330;
const SCALE_SLOT: usize = 0x2e8;
const ALPHA_SLOT: usize = 0x2d8;
const GOODS: usize = 0x1d773a0;
const CONVERSION: usize = 0x1d773f8;
const START: f32 = 0.976;
const FAR: f32 = 0.995;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x132e9d7,"f3 0f 10 3d 25 2c a9 00 44 0f 28 c7 0f 28 f7 4c 8d 84 24 e8 00 00 00 49 8b d7 48 8b cd e8 17 f8 ff ff","second projection of a matching trade good"),
        Point::mid_hook_after_call(0x132e9f9,"f3 0f 5c 05 eb 2b a9 00","retain the trade filter before applying the depth fade",&TRADE),
        Point::keep(0x132ea01,"41 0f 2f c1 76 32 f3 0f 5e 05 ed 2a a9 00 f3 0f 5c f0 44 0f 28 c6 f3 44 0f 59 05 74 b3 a6 00 f3 44 0f 58 05 6b b3 a6 00 f3 0f 59 35 b7 2b a9 00 f3 0f 58 35 e3 2a a9 00","trade icon scale and alpha curves"),
        Point::keep(0x132ea46,"49 8b 06 48 8d 15 50 89 a4 00 49 8b ce ff 90 c8 00 00 00","trade good window and child lookup").uses(&[GOODS,GuiWindow::FIND_ICON]),
        Point::keep(0x132ea6c,"0f 28 c7 f3 41 0f 5c c0 f3 0f 59 05 ec 2d a9 00 f3 0f 2c c8 44 8b c1 4c 8b 0b 8b d1 48 c1 e2 20 49 0b d0 48 8b cb 41 ff 91 88 02 00 00 48 8b 03 41 0f 28 c8 48 8b cb ff 90 e8 02 00 00 48 8b 03 48 85 f6 75 03 0f 28 fe 0f 28 cf 48 8b cb ff 90 d8 02 00 00","trade child offset, scale and selected good alpha exception in rsi").uses(&[GuiElement::PLACE,SCALE_SLOT,ALPHA_SLOT]),
        Point::keep(0x132f2b6,"e8 55 ef ff ff","reproject the conversion icon"),
        Point::mid_hook_after_call(0x132f2bb,"f3 44 0f 10 05 40 23 a9 00","keep offscreen conversion scale in the accepted depth range",&REFORMATION),
        Point::keep(0x132f2c4,"41 0f 28 f0 f3 0f 5c 05 1c 23 a9 00 0f 2f c7 76 1c f3 0f 5e 05 1f 22 a9 00 f3 0f 5c f0 f3 0f 59 35 ab aa a6 00 f3 0f 58 35 a3 aa a6 00","conversion icon scale curve"),
        Point::keep(0x132f563,"48 8b 07 48 8d 15 8b 7e a4 00 48 8b cf ff 90 c8 00 00 00","conversion window and child lookup").uses(&[CONVERSION,GuiWindow::FIND_ICON]),
        Point::mid_hook_after_call(0x132f590,"48 8b 0b 4c 8b 89 88 02 00 00","only scale conversions which actually filled the icon",&FILLED).uses(&[GuiElement::PLACE]),
        Point::keep(0x132f59a,"f3 44 0f 5c c6 f3 44 0f 59 05 c0 22 a9 00 f3 41 0f 2c c8 44 8b c1 8b d1 48 c1 e2 20 49 0b d0 48 8b cb 41 ff d1 48 8b 03 0f 28 ce 48 8b cb ff 90 e8 02 00 00","conversion child offset and scale").uses(&[SCALE_SLOT]),
        Point::keep(0x1dc1604,"00 00 80 3f","full icon scale"),
        Point::keep(0x1dc15ec,"23 db 79 3f","start of map icon fading"),
        Point::keep(0x1dc14fc,"e0 a5 9b 3c","map icon fade depth interval"),
        Point::keep(0x1dc15e8,"33 33 73 3f","trade good fade range"),
        Point::keep(0x1dc151c,"cd cc 4c 3d","trade good minimum alpha"),
        Point::keep(0x1dc1868,"00 00 00 42","sprite offset per scale change"),
        Point::keep(GOODS,"74 72 61 64 65 5f 67 6f 6f 64 73 5f 69 63 6f 6e 00","trade good sprite name"),
        Point::keep(CONVERSION,"72 65 66 6f 72 6d 61 74 69 6f 6e 5f 63 6f 6e 76 65 72 73 69 6f 6e 5f 69 63 6f 6e 00","conversion sprite name"),
        Point::method(ICON,GuiElement::PLACE,PLACE,"place the map icon sprite"),
        Point::method(ICON,SCALE_SLOT,SCALE,"resize the map icon sprite"),
        Point::method(ICON,ALPHA_SLOT,ALPHA,"fade the map icon sprite"),
    ]
}

fn active() -> bool {
    super::super::on_main() && super::super::recording_icons() && super::state().capture.is_some()
}

mid_hook! {
    TRADE(ctx) -> Native = 0x132ea01 => {
        let mut depth = ctx.xmm_f32(0);
        if active() {
            super::state().frames.building.set_scale(Window(ctx.r14), Scale::Trade { selected: ctx.rsi != 0 });
            depth = depth.min(FAR);
        }
        ctx.set_xmm_f32(0, depth - START);
        Exit::Native
    }
}

mid_hook! {
    REFORMATION(ctx) -> Native = 0x132f2c4 => {
        ctx.xmm[8] = [0; 16];
        ctx.set_xmm_f32(8, 1.);
        if active() {
            ctx.set_xmm_f32(0, ctx.xmm_f32(0).min(FAR));
        }
        Exit::Native
    }
}

mid_hook! {
    FILLED(ctx) -> Native = 0x132f59a => {
        ctx.rcx = unsafe { *(ctx.rbx as *const usize) };
        ctx.r9 = unsafe { *((ctx.rcx + GuiElement::PLACE) as *const usize) };
        if active() {
            super::state().frames.building.set_scale(Window(ctx.rdi), Scale::Conversion);
        }
        Exit::Native
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Scale {
    Fixed,
    Trade { selected: bool },
    Conversion,
}

struct Sprite {
    scale: f32,
    alpha: Option<f32>,
}

impl Scale {
    fn sprite(self, depth: f32) -> Sprite {
        let fade = 1. - (depth - START).max(0.) / (FAR - START);
        let alpha = match self {
            Self::Trade { selected } => Some(if selected { 1. } else { fade * 0.95 + 0.05 }),
            _ => None,
        };
        Sprite { scale: fade * 0.5 + 0.5, alpha }
    }

    pub fn apply(self, m: &Memory, batch: &Batch, slot: Slot, depth: f32) -> Result<()> {
        let name = match self {
            Self::Fixed => return Ok(()),
            Self::Trade { .. } => GOODS,
            Self::Conversion => CONVERSION,
        };
        let Some(Window(root)) = batch.window(slot) else { return Ok(()) };
        if m.vslot(root, GuiWindow::FIND_ICON)? != m.at(FIND_ICON.rva()) {
            return Ok(());
        }
        let icon = FIND_ICON.call(m, [root, m.at(name)])?;
        if batch.window(slot).is_none() || icon == 0 || m.ptr(icon)? != m.at(ICON) {
            return Ok(());
        }
        let sprite = self.sprite(depth);
        let offset = ((1. - sprite.scale) * 32.) as usize;
        GameFunction::<2>::at(PLACE).call(m, [icon, offset | offset << 32])?;
        // Only these two checked sprite methods take the second argument
        // in xmm1 instead of rdx. Neither reads the province or the holder.
        let set = |rva, value| {
            if batch.window(slot).is_some() {
                let method: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(m.at(rva)) };
                unsafe { method(icon, value) };
            }
        };
        set(SCALE, sprite.scale);
        if let Some(alpha) = sprite.alpha {
            set(ALPHA, alpha);
        }
        Ok(())
    }
}

#[test]
fn the_trade_filter_preserves_alpha_without_disabling_the_zoom_curve() {
    let trade = Scale::Trade { selected: false };
    assert_eq!(trade.sprite(START).alpha, Some(1.));
    assert_eq!(trade.sprite(FAR).alpha, Some(0.05));
    let selected = Scale::Trade { selected: true }.sprite(FAR);
    assert_eq!(selected.scale, 0.5);
    assert_eq!(selected.alpha, Some(1.));
    assert_eq!(Scale::Conversion.sprite(FAR).alpha, None);
    assert_eq!(Scale::Conversion.sprite(0.).scale, 1.);
}
