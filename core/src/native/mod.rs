//! Thin core-side re-export shim over [`eu4_harmony_core_native`], keeping
//! `crate::native::*` paths unchanged across the core while `core/native`
//! compiles as an independent workspace crate.

#[cfg(feature = "dev")]
pub(crate) use eu4_harmony_core_native::probes;
pub(crate) use eu4_harmony_core_native::{
    baseline, containers, crash, game_heap, game_string, game_text, hooked_memory, hooks, memory, objects, physfs, points, set_memory, speed_up, splice,
};

#[cfg(test)]
mod tests {
    use super::containers::{array, chain, items, map, pointers, ARRAY_COUNT, ARRAY_DATA, MOST};
    use super::memory::Memory;
    use super::objects::list;
    use crate::fake_game::buffers::Object;

    #[test]
    fn a_list_leaves_out_removed_nodes_and_refuses_a_loop() {
        let m = Memory { base: 0 };
        let (a, b, c) = (Object::new(8), Object::new(8), Object::new(8));
        let (a_at, c_at) = (a.at(), c.at());
        let header = Object::new(list::SIZE).list(0, vec![(a, false), (b, true), (c, false)]);
        assert_eq!(items(&m, header.at(), MOST).unwrap(), [a_at, c_at]);
        assert!(items(&m, header.at(), 2).is_err(), "three nodes are more than two");
        // The last node leading back to the first.
        let first = m.ptr(header.at() + list::HEAD).unwrap();
        let last = m.ptr(header.at() + list::TAIL).unwrap();
        m.write(last + list::NEXT, &(first as u64).to_le_bytes()).unwrap();
        assert!(items(&m, header.at(), MOST).unwrap_err().contains("loops"));
    }

    #[test]
    fn a_vector_and_an_array_are_bounded() {
        let m = Memory { base: 0 };
        let vector = Object::new(16).vector(0, &[1, 2, 3]);
        assert_eq!(pointers(&m, vector.at(), MOST).unwrap(), [1, 2, 3]);
        assert!(pointers(&m, vector.at(), 2).is_err());
        let array_obj = Object::new(0x18).vector(ARRAY_DATA, &[7, 8]).i32(ARRAY_COUNT, 2);
        assert_eq!(array(&m, array_obj.at(), MOST).unwrap(), [7, 8]);
    }

    #[test]
    fn a_map_holds_its_values() {
        let m = Memory { base: 0 };
        let head = Object::map(&[3, 1, 2]);
        let mut values: Vec<u64> =
            map(&m, head.at(), MOST).unwrap().into_iter().map(|node| m.u64(node + crate::native::objects::map::VALUE).unwrap()).collect();
        values.sort();
        assert_eq!(values, [1, 2, 3]);
        assert!(map(&m, head.at(), 2).is_err());
        assert!(map(&m, Object::map(&[]).at(), MOST).unwrap().is_empty());
    }

    #[test]
    fn a_chain_is_followed_and_a_loop_refused() {
        let m = Memory { base: 0 };
        let second = Object::new(16);
        let second_at = second.at();
        let first = Object::new(16).points_to(8, second);
        assert_eq!(chain(&m, first.at(), 8, MOST).unwrap(), [first.at(), second_at]);
        m.write(second_at + 8, &(first.at() as u64).to_le_bytes()).unwrap();
        assert!(chain(&m, first.at(), 8, MOST).is_err());
    }
}
