pub use crate::Tip;
use std::ffi::CStr;
pub fn tip_bytes(tips: &[(&CStr, Tip)]) -> usize {
    size_of_val(tips) + tips.iter().map(|(_, t)| t.bytes()).sum::<usize>()
}
