//! An isolated test game's standard, unscaled HUD. Each stop sends the
//! ordinary remote input plan through the window procedure one frame at a
//! time. Only full frames normally service the queue, and none run here.
use crate::{
    d3d9,
    input::{self, Action, Button, Direction, FrameSize, Taken},
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{memory::Memory, objects::Camera};

fn actions(index: usize, frame: FrameSize) -> Result<Vec<Action>> {
    let FrameSize { width, height } = frame;
    if width < 1280 || height < 720 {
        return Err(format!("camera input: unexpected frame size {frame:?}"));
    }
    let center = (width / 2, height / 2);
    let minimap = |from_right| Action::Click { at: (width - from_right, height - 119), button: Button::Left, count: 1, modifiers: vec![] };
    let wheel = |at, direction, amount| Action::Scroll { at, direction, amount, modifiers: vec![] };
    let pan = |from, to| Action::Drag { from, to, button: Button::Middle, modifiers: vec![] };
    Ok(match index {
        1 => vec![minimap(58)], // East Asia
        2 => vec![pan(center, (center.0 + 320, center.1 - 114))],
        3 => vec![wheel(center, Direction::Down, 6)],
        4 => vec![wheel(center, Direction::Up, 2)],
        5 => vec![wheel((51, 53), Direction::Down, 3)], // country shield
        6 => vec![minimap(12)],                         // immediately west of the seam
        7 => vec![pan((width * 3 / 4, center.1), (width / 4, center.1))],
        8 => vec![pan((width / 4, center.1), (width * 3 / 4, center.1))],
        9 => vec![minimap(142), wheel(center, Direction::Up, 4), pan(center, (center.0 + 90, center.1 + 50))],
        _ => return Err(format!("camera input: no gesture for stop {index}")),
    })
}

#[derive(Default)]
pub(super) struct Playback {
    last: Option<Taken>,
}

impl Playback {
    pub(super) fn advance(&mut self, index: usize, m: &Memory, camera: usize) -> Result<bool> {
        // Same logical viewport as complete_prepared_full_frame, under the
        // presentation lock on the main thread.
        let device = d3d9::producer(d3d9::last_device());
        let (w, h) = unsafe { d3d9::screen(device) };
        let size = FrameSize::new(w as u32, h as u32);
        if self.last.is_none() {
            for action in actions(index, size)? {
                log!("camera input: stop {index} {size:?} {action:?}");
                self.last = Some(input::take(true, action, 100).map_err(|e| e.message)?);
            }
        }
        input::presenting(size);
        if !self.last.is_some_and(input::handled) {
            return Ok(false);
        }
        // Observe the game's glide without changing its target or clock.
        for (current, goal) in [(Camera::LOOK_AT, Camera::GOAL_LOOK_AT), (Camera::POSITION, Camera::GOAL_POSITION)] {
            for offset in [0, 4, 8] {
                let actual = f32::from_bits(m.u32(camera + current + offset)?);
                let target = f32::from_bits(m.u32(camera + goal + offset)?);
                if (actual - target).abs() > 0.25 {
                    return Ok(false);
                }
            }
        }
        self.last = None;
        Ok(true)
    }
}
