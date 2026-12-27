//! Test images share the process-wide append slot. Use the same allocation
//! layout for every image, including strings longer than the inline buffer.
use eu4_harmony_core_native::{game_string, test_image::Image};
use std::sync::atomic::Ordering;

pub fn install(image: &Image) {
    game_string::APPEND.slot().store(append as *const () as usize, Ordering::SeqCst);
    image.function(game_string::DESTROY_AT.rva(), destroy as *const ());
}

pub extern "C" fn append(s: usize, bytes: *const u8, count: usize) -> usize {
    let mut text = unsafe { game_string::text(s as *const u8) }.to_vec();
    text.extend_from_slice(unsafe { std::slice::from_raw_parts(bytes, count) });
    destroy(s);
    if text.len() <= game_string::INLINE {
        unsafe { game_string::set_inline(s as *mut u8, &text) };
    } else {
        let len = text.len();
        text.push(0);
        unsafe {
            *(s as *mut *mut u8) = Box::into_raw(text.into_boxed_slice()) as *mut u8;
            *((s + game_string::SIZE) as *mut usize) = len;
            *((s + game_string::CAPACITY) as *mut usize) = len;
        }
    }
    s
}

pub extern "C" fn destroy(s: usize) -> usize {
    unsafe {
        let cap = *((s + game_string::CAPACITY) as *const usize);
        if cap > game_string::INLINE {
            let ptr = *(s as *const *mut u8);
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, cap + 1)));
        }
        *((s + game_string::CAPACITY) as *mut usize) = game_string::INLINE;
        game_string::truncate(s as *mut u8, 0);
    }
    0
}
