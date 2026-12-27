#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Revolution {
    pub center: bool,
    pub present: bool,
    pub progress: Option<i32>,
}
