#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Site {
    pub faith_icon: i32,
    pub converted: bool,
    pub controlled: bool,
    pub discovered: bool,
}
