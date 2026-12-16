//! Checked DX9 vertex transfers for prepared frames. The native update
//! (0x16d6640) returns void even if Lock supplied no destination. Use its
//! wrapper layout and lock flags, but report failures to the frame owner.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;

const STRIDE: usize = 8;
const COUNT: usize = 0xc;
const USAGE: usize = 0x10;
const DYNAMIC: u32 = 0x200;
const NO_OVERWRITE: u32 = 0x1000;
const DISCARD: u32 = 0x2000;
const LOCK: usize = 0x58;
const UNLOCK: usize = 0x60;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x16d6653, "4c 8b 12 49 8b f0 48 8b fa 4d 85 d2 0f 84 80 00 00 00 48 89 5c 24 40 8b 5a 0c 45 85 c9 78 07 41 3b d9 41 0f 47 d9", "device vertex buffer and element count").uses(&[COUNT]),
        Point::keep(0x16d6679, "33 c9 f7 42 10 00 02 00 00 48 89 4c 24 48 74 17 8b 4c 24 68 85 c9 74 0a 83 f9 01 b9 00 10 00 00 74 05 b9 00 20 00 00", "vertex buffer usage and dynamic lock modes").uses(&[USAGE, DYNAMIC as usize, NO_OVERWRITE as usize, DISCARD as usize]),
        Point::keep(0x16d66a0, "49 8b 02 4c 8d 4c 24 48 44 8b c3 89 4c 24 20 44 0f af 42 08 49 8b ca 8b 54 24 60 ff 50 58 48 8b 4c 24 48 48 85 c9 74 0f 0f af 5f 08 48 8b d6 44 8b c3 e8 79 f0 35 00 48 8b 0f 48 8b 01 ff 50 60", "vertex upload byte offset, stride, Lock and Unlock").uses(&[STRIDE, LOCK, UNLOCK]),
    ]
}

fn flags(usage: u32, mode: u32) -> u32 {
    if usage & DYNAMIC == 0 {
        0
    } else if mode == 1 {
        NO_OVERWRITE
    } else {
        DISCARD
    }
}

pub(super) fn capacity(m: &Memory, handle: usize, stride: usize) -> Result<usize> {
    if handle == 0 || m.ptr(handle)? == 0 || stride == 0 || m.u32(handle + STRIDE)? as usize != stride {
        return Err("missing or incompatible vertex buffer".into());
    }
    let count = m.u32(handle + COUNT)?;
    count.checked_mul(stride as u32).map(|size| size as usize).ok_or_else(|| "vertex buffer size overflow".into())
}

pub(super) fn upload(m: &Memory, handle: usize, first_byte: usize, stride: usize, bytes: &[u8], mode: u32) -> Result<()> {
    let size = capacity(m, handle, stride)?;
    if bytes.is_empty() || !bytes.len().is_multiple_of(stride) || first_byte.checked_add(bytes.len()).is_none_or(|end| end > size) {
        return Err("vertex upload outside device buffer".into());
    }
    let device = m.ptr(handle)?;
    let lock = m.vslot(device, LOCK)?;
    let unlock = m.vslot(device, UNLOCK)?;
    let options = flags(m.u32(handle + USAGE)?, mode);
    let mut destination = 0usize;
    let result = m.call(lock, &[device, first_byte, bytes.len(), (&raw mut destination) as usize, options as usize])? as i32;
    if result < 0 {
        return Err(format!("vertex buffer Lock failed ({result:#x})"));
    }
    // Pair every successful Lock even when copying fails.
    let copied = m.write_in_process(destination, bytes);
    let result = m.call(unlock, &[device])? as i32;
    copied?;
    if result < 0 {
        return Err(format!("vertex buffer Unlock failed ({result:#x})"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    struct Buffer {
        vtable: *const usize,
        data: [u8; 16],
        locks: u32,
        unlocks: u32,
        options: u32,
        fail: i32,
    }

    unsafe extern "system" fn lock(device: *mut Buffer, offset: usize, _len: usize, destination: *mut usize, options: u32) -> i32 {
        let buffer = unsafe { &mut *device };
        buffer.locks += 1;
        buffer.options = options;
        if buffer.fail == 1 {
            return -1;
        }
        if buffer.fail != 2 {
            unsafe { *destination = buffer.data.as_mut_ptr().add(offset) as usize };
        }
        0
    }

    unsafe extern "system" fn unlock(device: *mut Buffer) -> i32 {
        let buffer = unsafe { &mut *device };
        buffer.unlocks += 1;
        -i32::from(buffer.fail == 3)
    }

    #[test]
    fn original_flags_and_checked_partial_transfers() {
        assert_eq!(flags(0, 1), 0);
        assert_eq!(flags(DYNAMIC, 0), DISCARD);
        assert_eq!(flags(DYNAMIC, 2), DISCARD);
        let mut table = [0usize; UNLOCK / 8 + 1];
        table[LOCK / 8] = lock as *const () as usize;
        table[UNLOCK / 8] = unlock as *const () as usize;
        let mut device = Buffer { vtable: table.as_ptr(), data: [0; 16], locks: 0, unlocks: 0, options: 0, fail: 0 };
        let wrapper = [(&raw mut device) as usize, 4 | (4 << 32), DYNAMIC as usize];
        let handle = wrapper.as_ptr() as usize;
        let m = Memory { base: 0 };
        let write = || upload(&m, handle, 12, 4, &[8; 4], 1);
        write().unwrap();
        assert_eq!(device.options, NO_OVERWRITE);
        assert_eq!(&device.data[..12], &[0; 12]);
        assert_eq!(&device.data[12..], &[8; 4]);
        for (offset, stride) in [(13, 4), (usize::MAX, 4), (0, 8), (0, 0)] {
            assert!(upload(&m, handle, offset, stride, &[0; 4], 0).is_err());
        }
        assert_eq!(device.locks, 1);
        for failure in 1..=3 {
            device.fail = failure;
            assert!(write().is_err());
        }
        assert_eq!(device.locks, 4);
        assert_eq!(device.unlocks, 3);
    }
}
