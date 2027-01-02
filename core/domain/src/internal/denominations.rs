/// One of the country's religious reforms.
pub struct Reform {
    pub key: String,
    pub group: usize,
    /// Its index in the reforms' database, which the spending names it by.
    pub index: i32,
    pub passed: bool,
}
