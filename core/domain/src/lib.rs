//! Owned game values shared by simulation and presentation.
//! Readers and command construction stay with the game objects in world.
//! The renderer supplies its scene types through [`publication::Visuals`].
#![forbid(unsafe_code)]

mod campaign;
pub mod commands;
mod contracts;
pub mod economy;
pub mod flags;
pub mod game_text;
pub mod input;
pub mod publication;
pub mod scripted_gui;
pub mod scripted_name;

pub use campaign::*;
pub use contracts::*;
pub use economy::*;
pub use flags::*;
pub use input::*;
pub use scripted_name::*;

pub mod alerts;
pub mod bar;
pub mod builders;
pub mod development;
pub mod dialogs;
pub mod foreign;
pub mod governance;
pub mod internal;
pub mod mechanics;
pub mod outliner;
pub mod provinces;
pub mod units;
pub use bar::{EnvoySlotTarget, IntDefine, GOLDEN_ERA_YEARS, MAX_LIBERTY_DESIRE, MIN_LIBERTY_DESIRE};
