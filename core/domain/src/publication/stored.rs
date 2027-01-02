use super::{SessionId, WorldIncarnation};
use std::sync::{Arc, Mutex};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ActionOwner {
    pub session: SessionId,
    pub incarnation: WorldIncarnation,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ActionKey {
    pub owner: ActionOwner,
    pub serial: u64,
}
#[derive(Debug, PartialEq, Eq)]
struct Lease {
    key: ActionKey,
}
impl Drop for Lease {
    fn drop(&mut self) {
        RETIRED.lock().unwrap().push(self.key);
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredActionId(Arc<Lease>);
static RETIRED: Mutex<Vec<ActionKey>> = Mutex::new(Vec::new());

impl StoredActionId {
    pub fn new(key: ActionKey) -> Self {
        Self(Arc::new(Lease { key }))
    }
    pub fn key(&self) -> ActionKey {
        self.0.key
    }
    pub fn take_retired() -> Vec<ActionKey> {
        std::mem::take(&mut *RETIRED.lock().unwrap())
    }
}
