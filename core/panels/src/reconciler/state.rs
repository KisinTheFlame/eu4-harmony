use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableSort<Col> {
    pub by: Col,
    pub descending: bool,
}
impl<Col: Copy + Eq> TableSort<Col> {
    pub const fn new(by: Col, descending: bool) -> Self {
        Self { by, descending }
    }
    pub fn toggle(&mut self, col: Col, default_descending: impl FnOnce(Col) -> bool) {
        self.descending = if self.by == col { !self.descending } else { default_descending(col) };
        self.by = col;
    }
    pub fn compare<T>(&self, a: &T, b: &T, cmp_col: impl FnOnce(Col, &T, &T) -> Ordering) -> Ordering {
        let order = cmp_col(self.by, a, b);
        if self.descending {
            order.reverse()
        } else {
            order
        }
    }
    pub fn sorted<'a, T>(&self, items: &'a [T], cmp_col: impl Fn(Col, &T, &T) -> Ordering, tie_break: impl Fn(&T, &T) -> Ordering) -> Vec<&'a T> {
        let mut rows: Vec<_> = items.iter().collect();
        rows.sort_by(|&a, &b| self.compare(a, b, &cmp_col).then_with(|| tie_break(a, b)));
        rows
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Subpanel<M> {
    #[default]
    Closed,
    Open(M),
}
impl<M: Copy + Eq> Subpanel<M> {
    pub fn toggle(&mut self, menu: M) {
        *self = if self.is_open(menu) { Self::Closed } else { Self::Open(menu) };
    }
    pub fn close(&mut self) {
        *self = Self::Closed;
    }
    pub fn is_open(self, menu: M) -> bool {
        self == Self::Open(menu)
    }
    pub fn is_closed(self) -> bool {
        self == Self::Closed
    }
    pub fn current(self) -> Option<M> {
        match self {
            Self::Closed => None,
            Self::Open(m) => Some(m),
        }
    }
}
