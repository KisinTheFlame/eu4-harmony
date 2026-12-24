//! The constructor and all six callers of the shield setter can run
//! without a country table during presentation. Leave writes, virtual
//! dispatch, texture loading (including a null node) and all draws native.
use super::{draw_values as active, native_manager};
use eu4_harmony_core_native::objects::campaign::{globals::COUNTRY_MANAGER, Tag};
use eu4_harmony_core_native::points::Point;

const INITIAL: usize = 0x40;
const SAVED_RBP: usize = 0x50;
const ALLOW_SPECIAL: usize = 0x70;
const SUPPRESS_GOVERNMENT: usize = 0x78;

pub(super) fn points() -> Vec<Point> {
    let points = vec![
        Point::mid_hook(0x13a8e3e, "48 8b 3d 8b 4a f9 00", "default shield tag during construction", &CONSTRUCT).uses(&[COUNTRY_MANAGER]),
        Point::keep(0x13a8e45, "48 85 ff 75 26", "native default shield country manager"),
        Point::keep(0x13a8e76, "48 63 af 0c 07 00 00", "default shield tag bucket count"),
        Point::keep(
            0x13a8e90,
            "48 8b 87 00 07 00 00 48 8b 0c d8 48 89 4c 24 40 41 b8 03 00 00 00 48 8d 15 8b 59 9d 00",
            "default shield tag uses three bytes of k_sweden",
        )
        .uses(&[INITIAL, 3]),
        Point::keep(0x13a8ed8, "48 8b 44 24 40 48 89 44 24 40 0f bf 44 24 44 89 86 28 02 00 00", "assign the signed default shield index").uses(&[INITIAL]),
        Point::mid_hook(0x13a9459, "48 8b 05 70 44 f9 00", "country count for a negative shield index", &NEGATIVE_INDEX).uses(&[COUNTRY_MANAGER]),
        Point::keep(0x13a9460, "48 85 c0 75 19", "native negative shield country manager"),
        Point::keep(0x10b4f9b, "41 ff 92 30 01 00 00", "set the original country index"),
        Point::mid_hook_after_call(0x10b4fa2, "48 8b 05 27 89 28 01", "select the related shield tag", &RELATED).uses(&[COUNTRY_MANAGER]),
        Point::keep(0x10b4fa9, "49 8b 0e 48 c1 e9 20", "native initial shield tag"),
        Point::keep(0x10b5008, "48 8b ce 4c 8b 06 48 8b c3 48 c1 e8 20 0f bf d0 41 ff 90 30 01 00 00", "set the related country index"),
        Point::mid_hook_after_call(0x10b501f, "49 8b 06 48 c1 e8 20", "select the shield's original colonial color", &FOURTH),
        Point::keep(0x10b5026, "48 0f bf d0 48 8b 05 9f 88 28 01", "native colonial capital lookup"),
        Point::keep(0x10b504e, "48 85 ff 0f 84 a6 00 00 00", "check the shield type before applying a colonial tint"),
        Point::keep(0x10b5080, "48 8d 56 28 48 8b cf ff 90 b8 02 00 00", "apply the fourth shield color").uses(&[0x28]),
        Point::keep(0x10b50bf, "48 85 ff 74 39", "use the default fourth shield color"),
        Point::mid_hook_after_call(0x10b50fd, "48 8b 05 cc 87 28 01", "select the shield's pattern and colors", &STYLE).uses(&[COUNTRY_MANAGER]),
        Point::keep(0x10b5104, "48 c1 eb 20 48 0f bf d3 48 89 6c 24 50 48 8b 88 18 01 00 00 48 8b 1c d1", "save rbp before using the second color")
            .uses(&[SAVED_RBP]),
        Point::keep(
            0x10b512a,
            "80 7c 24 78 00 75 10 48 8b cb e8 97 3a 31 ff 84 c0 0f 85 09 01 00 00 48 8b cb e8 07 1b 33 ff 84 c0 74 0b 80 7c 24 70 00 0f 85 f2 00 00 00",
            "shield flag mode arguments",
        )
        .uses(&[ALLOW_SPECIAL, SUPPRESS_GOVERNMENT]),
        Point::keep(0x10b5165, "48 85 ff 0f 84 57 02 00 00", "standard atlas shield"),
        Point::keep(0x10b5291, "48 85 ff 75 19 8b 53 14 4c 8d 44 24 20 48 8b 0d 63 86 28 01 e8 46 df 39 ff", "load a custom texture even without a node")
            .uses(&[0x14]),
        Point::keep(0x10b5350, "8b 53 14 e8 98 de 39 ff 48 8b 07 48 8b cf 8b 5b 18", "custom shield texture and emblem selection").uses(&[0x14, 0x18]),
        Point::keep(0x10b53ad, "0f 10 44 24 20 0f 10 4c 24 30 0f 11 87 00 03 00 00 0f 11 8f 10 03 00 00", "retain native texture and coordinates on a shield"),
    ];
    #[cfg(feature = "dev")]
    let points = {
        let mut points = points;
        points.push(Point::replace_hook(0x13a9090, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 57", "count native masked shield draws", &DRAWS));
        points
    };
    points
}

#[cfg(feature = "dev")]
replace_hook! {
    DRAWS(_ctx) => {
        super::note(super::Use::Shield);
        Replace::Original
    }
}

mid_hook! {
    CONSTRUCT(ctx) -> Native = 0x13a8e45, Assign = 0x13a8ed8 => {
        if let Some(frame) = active() {
            // k_sweden is compared for only three bytes in bucket 61.
            let tag = frame.lookup(*b"k_s");
            unsafe { (ctx.stack_addr(INITIAL as isize) as *mut u64).write_unaligned(tag.0); }
            ctx.r15 = 0;
            Exit::Assign
        } else {
            ctx.rdi = native_manager();
            Exit::Native
        }
    }
}

mid_hook! {
    NEGATIVE_INDEX(ctx) -> Native = 0x13a9460, Published = 0x13a9484 => {
        if let Some(frame) = active() {
            ctx.set_eax(frame.tag_count() as u32);
            Exit::Published
        } else {
            ctx.rax = native_manager();
            Exit::Native
        }
    }
}

mid_hook! {
    RELATED(ctx) -> Native = 0x10b4fa9, Parent = 0x10b5008, Ordinary = 0x10b50bf => {
        // The original assignment and first virtual index change precede
        // this hook. Only the second index uses the related country.
        if let Some(frame) = active() {
            #[cfg(feature="dev")]
            super::note(super::Use::Assignment);
            let tag = Tag(unsafe { (ctx.r14 as *const u64).read_unaligned() });
            if let Some(parent) = frame.related(tag) {
                ctx.rbx = parent.0 as usize;
                Exit::Parent
            } else {
                Exit::Ordinary
            }
        } else {
            ctx.rax = native_manager();
            Exit::Native
        }
    }
}

mid_hook! {
    FOURTH(ctx) -> Native = 0x10b5026, Color = 0x10b504e, Ordinary = 0x10b50bf => {
        let original = unsafe { (ctx.r14 as *const u64).read_unaligned() };
        if let Some(frame) = active() {
            if let Some(tint) = frame.tint(Tag(original)) {
                // The only use of RSI is lea rdx, [rsi+0x28]. The active
                // frame owns this color through the native copy.
                ctx.rsi = std::ptr::from_ref(tint) as usize - 0x28;
                Exit::Color
            } else {
                Exit::Ordinary
            }
        } else {
            ctx.rax = (original >> 32) as usize;
            Exit::Native
        }
    }
}

mid_hook! {
    STYLE(ctx) -> Native = 0x10b5104, Atlas = 0x10b5165, Custom = 0x10b5291 => {
        if let Some(frame) = active() {
            // All paths past 0x10b510c restore RBP from this slot.
            let (allow, suppress) = unsafe {
                (ctx.stack_addr(SAVED_RBP as isize) as *mut usize).write_unaligned(ctx.rbp);
                (*(ctx.stack_addr(ALLOW_SPECIAL as isize) as *const u8) != 0,
                 *(ctx.stack_addr(SUPPRESS_GOVERNMENT as isize) as *const u8) != 0)
            };
            if let Some(pattern) = frame.pattern(Tag(ctx.rbx as u64),allow,suppress) {
                ctx.rbx = std::ptr::from_ref(pattern) as usize;
                ctx.r14 = std::ptr::from_ref(&pattern.colors[0]) as usize;
                ctx.rbp = std::ptr::from_ref(&pattern.colors[1]) as usize;
                ctx.rsi = std::ptr::from_ref(&pattern.colors[2]) as usize;
                Exit::Custom
            } else {
                Exit::Atlas
            }
        } else {
            ctx.rax = native_manager();
            Exit::Native
        }
    }
}
