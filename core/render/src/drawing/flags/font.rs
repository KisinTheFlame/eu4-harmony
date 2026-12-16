//! Both direct text and text composed into a texture reach 0x109a330.
//! Keep the font's lazy initialization, layout, atlas access, D3D9 calls,
//! emblem pass and state restoration. RSI holds the original packed tag
//! instead of a country pointer until the last shader decision. A retained
//! button texture keeps its old pixels until the game itself recomposes it.
use super::{active, capture::Pattern};
#[cfg(feature = "dev")]
use super::{note, Use};
use eu4_harmony_core_native::mid_hook::MidContext;
use eu4_harmony_core_native::objects::{
    campaign::{globals::COUNTRY_MANAGER, Tag},
    CountryManager,
};
use eu4_harmony_core_native::points::Point;

const TAG: usize = 0x50;
const TEXTURE: usize = 0x74;
const EMBLEM: usize = 0x78;
const COLORS: usize = 0x60;
const GRAPHICS: usize = 0x48;
const COMPOSED_RETURN: usize = 0x1598082;
const DIRECT_RETURN: usize = 0x159a38e;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(COMPOSED_RETURN, "48 8b 07", "return from a composed text flag"),
        Point::keep(DIRECT_RETURN, "49 8b 46 48", "return from a direct text flag"),
        Point::mid_hook(0x109a3b7, "48 8b 05 12 35 2a 01", "resolve three-byte inline flag after font initialization", &LOOKUP).uses(&[COUNTRY_MANAGER]),
        Point::keep(0x109a3be, "48 85 c0 75 19", "native country manager check"),
        Point::keep(
            0x109a3e2,
            "48 8d 54 24 50 48 8b c8 e8 31 bd 1e ff 48 8b 15 da 34 2a 01 48 8b 44 24 50 48 c1 e8 20 48 0f bf c8 48 8b 82 18 01 00 00 48 8b 34 c8",
            "inline country tag and slot",
        )
        .uses(&[TAG, CountryManager::LIST]),
        Point::keep(0x109a50b, "66 0f 6f 05 2d 83 d2 00 f3 0f 7f 45 b0", "initialize the font's flag texture information"),
        Point::mid_hook(0x109a56d, "45 84 f6 0f 84 66 01 00 00", "use the prepared custom flag colors", &COLORS_FOR_TEXT),
        Point::keep(0x109a576, "45 84 ff 74 1f", "native custom inline flag"),
        Point::keep(0x109a66f, "0f 10 40 10 0f 11 44 24 40 0f 11 45 60", "first flag color").uses(&[COLORS]),
        Point::keep(0x109a694, "0f 11 45 70 ba 02 00 00 00 48 8d 4c 24 60", "second flag color").uses(&[COLORS + 16]),
        Point::keep(0x109a6b7, "0f 11 85 80 00 00 00 0f 11 54 24 40", "third flag color").uses(&[COLORS + 32]),
        Point::keep(0x109a6c3, "4c 8d 45 a8 8b 54 24 74 48 8b 0d 36 32 2a 01 e8 19 8b 3b ff", "resolve the custom flag texture at draw time").uses(&[TEXTURE]),
        Point::keep(0x109ac9c, "8b 44 24 78 89 44 24 28", "select the emblem for the extra pass").uses(&[EMBLEM]),
        Point::keep(0x109a6dc, "49 8b 9c 24 50 3d 00 00 48 8b 83 40 26 03 00 46 8b 14 a8", "resolve the ordinary flag in the font atlas"),
        Point::mid_hook(0x109a9b6, "4d 8b 54 24 48", "choose the custom inline flag shader", &SHADER).uses(&[GRAPHICS]),
        Point::keep(0x109a9bb, "48 8b ce e8 cd b3 2d ff", "native inline flag shader predicate"),
        Point::keep(0x109a9c3, "84 c0 48 63 05 98 56 2a 01 75 07", "select the original shader index"),
        Point::mid_hook_after_call(0x109aa09, "80 7c 24 56 00 74 40", "use the original tag kind for the last flag color", &TINT).uses(&[TAG + 6]),
        Point::keep(0x109aa10, "48 8b ce e8 78 b3 2d ff 84 c0 74 59", "native colonial flag predicate"),
        Point::keep(0x109aa50, "45 84 f6 75 20", "native ordinary flag color"),
        Point::keep(0x109aa75, "41 b9 ff ff ff ff 48 8b b5 e8 01 00 00", "upload the flag constants"),
    ]
}

mid_hook! {
    LOOKUP(ctx) -> Native = 0x109a3be, Captured = 0x109a50b => {
        if let Some(frame) = active() {
            // The native length check before this hook requires three bytes.
            let letters = unsafe { *(ctx.rbx as *const [u8;3]) };
            let flag = frame.inline(frame.lookup(letters));
            unsafe { (ctx.stack_addr(TAG as isize) as *mut u64).write_unaligned(flag.tag.0) };
            ctx.rsi = flag.tag.0 as usize;
            ctx.r13 = flag.atlas;
            ctx.r14 = usize::from(flag.pattern.is_some());
            #[cfg(feature="dev")]
            {
                let caller = unsafe { *(ctx.frame_addr(0x1b8) as *const usize) };
                let m = eu4_harmony_core_native::hooked_memory();
                if caller == m.at(COMPOSED_RETURN) { note(Use::Composed); }
                else if caller == m.at(DIRECT_RETURN) { note(Use::Direct); }
                if flag.colonial { note(Use::Colonial); }
                if flag.pattern.is_some() { note(Use::Custom); }
            }
            Exit::Captured
        } else {
            ctx.rax = super::native_manager();
            Exit::Native
        }
    }
}

fn fill(ctx: &MidContext, pattern: &Pattern) {
    // Local vector initialization and destruction still run in the game.
    // The values actually read later are these two indices and three RGBA
    // vectors. Each copied float preserves its original bit pattern.
    unsafe {
        (ctx.stack_addr(TEXTURE as isize) as *mut u32).write_unaligned(pattern.texture);
        (ctx.stack_addr(EMBLEM as isize) as *mut u32).write_unaligned(pattern.emblem);
        for (index, color) in pattern.colors.iter().enumerate() {
            (ctx.frame_addr((COLORS + index * 16) as isize) as *mut [u32; 4]).write_unaligned(color.rgba);
        }
    }
}

mid_hook! {
    COLORS_FOR_TEXT(ctx) -> Native = 0x109a576, Atlas = 0x109a6dc, Custom = 0x109a6c3 => {
        if ctx.r14 as u8 == 0 {
            Exit::Atlas
        } else if let Some(frame) = active() {
            if let Some(pattern) = frame.inline(Tag(ctx.rsi as u64)).pattern {
                fill(ctx,pattern);
                Exit::Custom
            } else {
                ctx.r14 = 0;
                Exit::Atlas
            }
        } else {
            Exit::Native
        }
    }
}

mid_hook! {
    SHADER(ctx) -> Native = 0x109a9bb, Captured = 0x109a9c3 => {
        ctx.r10 = unsafe { *((ctx.r12 + GRAPHICS) as *const usize) };
        if let Some(frame) = active() {
            ctx.rax = usize::from(frame.inline(Tag(ctx.rsi as u64)).colonial);
            Exit::Captured
        } else {
            Exit::Native
        }
    }
}

mid_hook! {
    TINT(ctx) -> Native = 0x109aa10, Ordinary = 0x109aa50, Done = 0x109aa75 => {
        if unsafe { *(ctx.stack_addr((TAG+6) as isize) as *const u8) } == 0 {
            Exit::Ordinary
        } else if let Some(frame) = active() {
            if let Some(tint) = frame.inline(Tag(ctx.rsi as u64)).tint {
                unsafe {
                    (ctx.frame_addr(0x90) as *mut [u32;4]).write_unaligned(tint.rgba);
                    (ctx.frame_addr(0xa0) as *mut f32).write_unaligned(0.5);
                }
            }
            Exit::Done
        } else {
            Exit::Native
        }
    }
}
