//! Populate the game's two stack temporaries. A spill belongs to us until
//! both arrays are ready, then to the native destructors on the same frame.
use super::{rows::Id, Mode, Output, Refresh, CULTURE};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::mid_hook::MidContext;
use eu4_harmony_core_native::{game_heap, memory::Memory};

pub(super) const INLINE: usize = 12;

#[repr(C)]
#[derive(Default)]
struct Array {
    table: usize,
    data: usize,
    capacity: i32,
    count: i32,
    inline: [usize; INLINE],
}

const _: () = assert!(size_of::<Array>() == 0x78);

struct Pending {
    m: Memory,
    array: Array,
}

impl Pending {
    fn new(m: &Memory, ids: &[Id], objects: &[usize]) -> Result<Self> {
        let count = ids.len();
        let mut capacity = INLINE;
        while capacity < count {
            capacity *= 2;
        }
        let mut array = Array { count: count as i32, capacity: capacity as i32, ..Array::default() };
        for (slot, id) in array.inline.iter_mut().zip(ids) {
            *slot = objects[id.0 as usize];
        }
        if count > INLINE {
            array.data = game_heap::new(m, capacity * size_of::<usize>())?;
            if array.data == 0 {
                return Err("no game memory for government culture rows".into());
            }
            // Growth leaves the first twelve entries in the inline buffer.
            // The native cache assignment also copies that entire buffer.
            for (offset, id) in ids.iter().enumerate() {
                unsafe { (array.data as *mut usize).add(offset).write(objects[id.0 as usize]) };
            }
        }
        Ok(Self { m: *m, array })
    }

    #[cfg(feature = "dev")]
    fn matches(&self, expected: &[usize]) -> bool {
        let a = &self.array;
        if a.count as usize != expected.len() {
            return false;
        }
        if a.data == 0 {
            &a.inline[..expected.len()] == expected
        } else {
            unsafe { std::slice::from_raw_parts(a.data as *const usize, expected.len()) == expected }
        }
    }

    unsafe fn install(&mut self, slot: usize, table: usize) {
        let mut array = std::mem::take(&mut self.array);
        let dest = slot as *mut Array;
        array.table = table;
        if array.data == 0 {
            array.data = unsafe { std::ptr::addr_of_mut!((*dest).inline) as usize };
        }
        unsafe { dest.write(array) };
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.array.data != 0 {
            let _ = game_heap::delete(&self.m, self.array.data, self.array.capacity as usize * size_of::<usize>());
        }
    }
}

/// Only the capture that supplied the input may resolve its ordinals.
/// The cache holds neither the addresses nor the permission to apply them.
pub(super) struct Bindings<'r> {
    refresh: &'r Refresh,
    objects: Vec<usize>,
}

impl<'r> Bindings<'r> {
    pub(super) fn new(refresh: &'r Refresh, objects: Vec<usize>) -> Self {
        Self { refresh, objects }
    }

    pub(super) fn bind(self, m: &Memory, rows: &Output) -> Result<Pair<'r>> {
        Ok(Pair { refresh: self.refresh, cultures: Pending::new(m, &rows.cultures, &self.objects)?, related: Pending::new(m, &rows.related, &self.objects)? })
    }
}

pub(super) struct Pair<'r> {
    refresh: &'r Refresh,
    cultures: Pending,
    related: Pending,
}

impl Pair<'_> {
    pub(super) fn valid(&self) -> bool {
        self.refresh.valid()
    }

    #[cfg(feature = "dev")]
    pub(super) fn matches(&self, cultures: &[usize], related: &[usize]) -> bool {
        self.cultures.matches(cultures) && self.related.matches(related)
    }

    /// Both destinations are unused native stack arrays with their original
    /// vtables. The caller must resume at the original consumer on success.
    pub(super) unsafe fn install(mut self, ctx: &MidContext, mode: Mode) {
        let n = self.cultures.array.count as usize;
        let r = self.related.array.count as usize;
        unsafe {
            let table = *(ctx.rdx as *const usize);
            self.cultures.install(ctx.rdx, table);
            match mode {
                Mode::Ordinary => self.related.install(ctx.stack_addr(super::ACCEPTED as isize), table),
                Mode::Assimilation => {
                    let groups = ctx.stack_addr(super::GROUPS as isize);
                    self.related.install(groups, *(groups as *const usize));
                }
            }
        }
        CULTURE.applied(n + r);
        #[cfg(feature = "dev")]
        match mode {
            Mode::Ordinary => log_once!("drawing: government cultures matched native, ordinary accepted={r} other={n}"),
            Mode::Assimilation => log_once!("drawing: government cultures matched native, assimilation cultures={n} groups={r}"),
        }
    }
}

#[cfg(feature = "dev")]
pub(super) fn reference(m: &Memory, table: usize, country: usize, build: eu4_harmony_core_native::points::GameFunction<2>) -> Result<Vec<usize>> {
    use eu4_harmony_core_native::containers;
    let mut a = Array { table, capacity: INLINE as i32, ..Array::default() };
    let inline = a.inline.as_mut_ptr() as usize;
    a.data = inline;
    let address = std::ptr::addr_of_mut!(a) as usize;
    let result = build.call(m, [country, address]).and_then(|_| containers::array(m, address, containers::MOST));
    if a.data != inline && a.data != 0 {
        game_heap::delete(m, a.data, a.capacity as usize * size_of::<usize>())?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_data_points_into_the_final_stack_slot_and_uses_current_objects() {
        let mut slot = Array::default();
        for n in [0, 1, INLINE] {
            let ids = (0..n as u32).rev().map(Id).collect::<Vec<_>>();
            for first in [100, 400] {
                let objects = (first..first + n).collect::<Vec<_>>();
                let mut rows = Pending::new(&Memory { base: 0 }, &ids, &objects).unwrap();
                unsafe { rows.install(std::ptr::addr_of_mut!(slot) as usize, 12) };
                assert_eq!(slot.data, slot.inline.as_ptr() as usize);
                assert_eq!(slot.table, 12);
                assert_eq!(slot.capacity, INLINE as i32);
                assert_eq!(slot.count, n as i32);
                assert_eq!(slot.inline[..n], objects.into_iter().rev().collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn a_spill_transfers_only_once_and_preserves_the_inline_prefix() {
        let mut spill = [5usize; 2 * INLINE];
        let mut pending = Pending {
            m: Memory { base: 0 },
            array: Array { capacity: spill.len() as i32, count: INLINE as i32 + 1, inline: [5; INLINE], data: spill.as_mut_ptr() as usize, ..Array::default() },
        };
        let mut slot = Array::default();
        unsafe { pending.install(std::ptr::addr_of_mut!(slot) as usize, 88) };
        assert_eq!(pending.array.data, 0);
        assert_eq!(slot.data, spill.as_ptr() as usize);
        assert_eq!(slot.inline, spill[..INLINE]);
        assert_eq!(slot.table, 88);
        assert_eq!(slot.count, 13);
        assert_eq!(slot.capacity, 24);
    }
}
