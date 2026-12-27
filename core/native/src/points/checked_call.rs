use super::{hex, GameFunction, Point};
#[derive(Clone, Copy)]
pub struct Rva(pub usize);

// Follow calls to functions whose entries the capability crate already checks.
// Derive each target once from the checked E8 instruction.
pub struct CheckedCall<const N: usize> {
    site: Rva,
    bytes: &'static str,
    pub what: &'static str,
    target: std::sync::OnceLock<[usize; 1]>,
}

impl<const N: usize> CheckedCall<N> {
    pub const fn new(site: Rva, bytes: &'static str, what: &'static str) -> Self {
        Self { site, bytes, what, target: std::sync::OnceLock::new() }
    }

    /// The entry can be registered in a different crate. Keep the direct
    /// call and derive its target from the same checked displacement.
    pub const fn direct(site: usize, bytes: &'static str, what: &'static str) -> Self {
        Self::new(Rva(site), bytes, what)
    }

    fn target_slot(&self) -> &[usize; 1] {
        self.target.get_or_init(|| {
            let bytes = hex(self.bytes).expect("direct call bytes");
            let [0xe8, a, b, c, d] = bytes[..] else { panic!("expected a direct call") };
            let delta = i32::from_le_bytes([a, b, c, d]);
            [(self.site.0 + 5).wrapping_add_signed(delta as isize)]
        })
    }

    pub fn point(&'static self) -> Point {
        Point::keep(self.site.0, self.bytes, self.what).uses(self.target_slot())
    }

    pub fn target(&self) -> GameFunction<N> {
        GameFunction::at(self.target_slot()[0])
    }
}
