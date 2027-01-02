//! Only the OS main thread applies orders to the live camera. Simulation
//! reads the result of all accepted orders, including an in-flight batch.
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        camera::{
            functions::{LOOK_AT_POSITION, LOOK_FROM, SETTLE},
            CameraOrder, CameraSnapshot,
        },
        Camera, InGameIdler,
    },
};
use std::{collections::VecDeque, sync::Mutex};

const MAX_CAMERA_ORDERS: usize = 64;
const UNAVAILABLE: &str = "camera state unavailable";
const FULL: &str = "camera command queue full";

struct CameraSync {
    generation: u64,
    snapshot_seq: u64,
    next_order_seq: u64,
    applied_order_seq: u64,
    snapshot: Option<CameraSnapshot>,
    orders: VecDeque<(u64, CameraOrder)>,
}

struct Batch {
    generation: u64,
    orders: Vec<(u64, CameraOrder)>,
}

struct Prediction {
    generation: u64,
    snapshot_seq: u64,
    snapshot: CameraSnapshot,
}

impl CameraSync {
    const fn new() -> Self {
        Self { generation: 0, snapshot_seq: 0, next_order_seq: 0, applied_order_seq: 0, snapshot: None, orders: VecDeque::new() }
    }

    fn clear(&mut self) {
        self.generation += 1;
        self.snapshot_seq += 1;
        self.next_order_seq = 0;
        self.applied_order_seq = 0;
        self.snapshot = None;
        self.orders.clear();
    }

    fn pending(&self) -> bool {
        self.next_order_seq != self.applied_order_seq || !self.orders.is_empty()
    }

    fn batch(&self) -> Batch {
        // Screenshots must keep waiting until the native calls finish.
        Batch { generation: self.generation, orders: self.orders.iter().copied().collect() }
    }

    fn finish(&mut self, batch: &Batch, fresh: Option<CameraSnapshot>) {
        if self.generation != batch.generation {
            return;
        }
        if let Some(&(last, _)) = batch.orders.last() {
            self.applied_order_seq = self.applied_order_seq.max(last);
            while self.orders.front().is_some_and(|&(seq, _)| seq <= last) {
                self.orders.pop_front();
            }
        }
        // A later order already predicted past the camera we just sampled.
        if self.next_order_seq == self.applied_order_seq && fresh.is_some() && self.snapshot != fresh {
            self.snapshot = fresh;
            self.snapshot_seq += 1;
        }
    }

    fn predict(&self) -> Result<Prediction, String> {
        if self.orders.len() >= MAX_CAMERA_ORDERS {
            return Err(FULL.into());
        }
        Ok(Prediction { generation: self.generation, snapshot_seq: self.snapshot_seq, snapshot: self.snapshot.ok_or(UNAVAILABLE)? })
    }

    fn commit(&mut self, prediction: &Prediction, order: CameraOrder) -> Result<bool, String> {
        if self.generation != prediction.generation {
            return Err(UNAVAILABLE.into());
        }
        if self.snapshot_seq != prediction.snapshot_seq {
            return Ok(false);
        }
        if self.orders.len() >= MAX_CAMERA_ORDERS {
            return Err(FULL.into());
        }
        self.next_order_seq += 1;
        self.snapshot = Some(prediction.snapshot);
        self.snapshot_seq += 1;
        self.orders.push_back((self.next_order_seq, order));
        Ok(true)
    }
}

static SYNC: Mutex<CameraSync> = Mutex::new(CameraSync::new());

pub(super) fn clear() {
    SYNC.lock().unwrap().clear();
}

pub(crate) fn has_pending_orders() -> bool {
    SYNC.lock().unwrap().pending()
}

pub fn staged_camera() -> Option<CameraSnapshot> {
    SYNC.lock().unwrap().snapshot
}

pub fn submit_camera_order(m: &Memory, order: CameraOrder) -> Result<CameraSnapshot, String> {
    let mut prediction = SYNC.lock().unwrap().predict()?;
    loop {
        prediction.snapshot.apply_order(m, order)?;
        let mut sync = SYNC.lock().unwrap();
        if sync.commit(&prediction, order)? {
            drop(sync);
            super::wake_main_loop();
            return Ok(prediction.snapshot);
        }
        // Rebase under the same generation check, before releasing the lock.
        prediction = sync.predict()?;
    }
}

pub(super) fn sync_from_main(m: &Memory, idler: usize) {
    if !super::on_main() || idler == 0 {
        return;
    }
    let batch = SYNC.lock().unwrap().batch();
    let fresh = apply_and_read(m, idler, &batch);
    SYNC.lock().unwrap().finish(&batch, fresh);
}

fn apply_and_read(m: &Memory, idler: usize, batch: &Batch) -> Option<CameraSnapshot> {
    let camera = InGameIdler::from_addr(idler)?.camera(m).ok()??;
    if !camera.is_class(m, Camera::CLASS).ok()? {
        return None;
    }
    if !batch.orders.is_empty() && camera.locked(m) == Ok(false) {
        for &(_, order) in &batch.orders {
            match order {
                CameraOrder::LookAt { x, y, settle } => {
                    let _ = LOOK_AT_POSITION.call(m, [idler, x as usize, y as usize]);
                    if settle {
                        let _ = SETTLE.call(m, [camera.addr()]);
                    }
                }
                CameraOrder::Zoom { height } => {
                    let at = camera.addr() + Camera::GOAL_LOOK_AT;
                    if let (Ok(x), Ok(z)) = (m.u32(at), m.u32(at + 8)) {
                        let goal = [f32::from_bits(x), height, f32::from_bits(z)];
                        let _ = LOOK_FROM.call(m, [camera.addr(), goal.as_ptr() as usize]);
                        let _ = SETTLE.call(m, [camera.addr()]);
                    }
                }
            }
        }
    }
    camera.snapshot(m).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(height: f32) -> CameraSnapshot {
        CameraSnapshot {
            position: [0.0, height, 0.0],
            look_at: [0.0; 3],
            goal_position: [0.0, height, 0.0],
            goal_look_at: [0.0; 3],
            min_height: 20,
            max_height: 500,
            locked: false,
            wraps: false,
        }
    }

    fn zoom(sync: &mut CameraSync, height: f32) {
        let mut next = sync.predict().unwrap();
        next.snapshot = snapshot(height);
        assert!(sync.commit(&next, CameraOrder::Zoom { height }).unwrap());
    }

    #[test]
    fn a_batch_cannot_overwrite_newer_orders_even_if_it_started_empty() {
        let mut sync = CameraSync::new();
        sync.finish(&sync.batch(), Some(snapshot(100.0)));
        let empty = sync.batch();
        zoom(&mut sync, 110.0);
        sync.finish(&empty, Some(snapshot(101.0)));
        assert_eq!(sync.snapshot, Some(snapshot(110.0)));
        let first = sync.batch();
        assert!(sync.pending());
        zoom(&mut sync, 120.0);
        zoom(&mut sync, 130.0);
        sync.finish(&first, Some(snapshot(110.0)));
        assert_eq!(sync.snapshot, Some(snapshot(130.0)));
        let rest = sync.batch();
        assert_eq!(rest.orders, [(2, CameraOrder::Zoom { height: 120.0 }), (3, CameraOrder::Zoom { height: 130.0 })]);
        sync.finish(&rest, Some(snapshot(131.0)));
        assert!(!sync.pending());
        assert_eq!(sync.snapshot, Some(snapshot(131.0)));
    }

    #[test]
    fn a_new_sample_requires_recalculation_and_a_reset_rejects_old_work() {
        let mut sync = CameraSync::new();
        sync.finish(&sync.batch(), Some(snapshot(100.0)));
        let old = sync.predict().unwrap();
        sync.finish(&sync.batch(), Some(snapshot(150.0)));
        let order = CameraOrder::LookAt { x: 1, y: 2, settle: false };
        assert!(!sync.commit(&old, order).unwrap());
        assert_eq!(sync.predict().unwrap().snapshot, snapshot(150.0));
        assert!(!sync.pending());
        zoom(&mut sync, 160.0);
        let old_batch = sync.batch();
        sync.clear();
        assert!(sync.snapshot.is_none());
        assert!(!sync.pending());
        sync.finish(&sync.batch(), Some(snapshot(200.0)));
        zoom(&mut sync, 210.0);
        sync.finish(&old_batch, Some(snapshot(160.0)));
        assert_eq!(sync.commit(&old, order).unwrap_err(), UNAVAILABLE);
        assert_eq!(sync.snapshot, Some(snapshot(210.0)));
        assert!(sync.pending());
    }

    #[test]
    fn an_invalid_camera_still_releases_the_entire_batch() {
        let mut sync = CameraSync::new();
        sync.finish(&sync.batch(), Some(snapshot(100.0)));
        for _ in 0..MAX_CAMERA_ORDERS {
            zoom(&mut sync, 110.0);
        }
        assert_eq!(sync.predict().err().unwrap(), FULL);
        sync.finish(&sync.batch(), None);
        assert!(!sync.pending());
        assert!(sync.predict().is_ok());
    }
}
