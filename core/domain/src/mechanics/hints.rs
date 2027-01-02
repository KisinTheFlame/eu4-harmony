#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Suppressed,
    Idle,
    Matched { index: u32, show: bool },
}
