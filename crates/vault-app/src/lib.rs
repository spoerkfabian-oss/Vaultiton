//! The Vaultiton window and the threads behind it.
//!
//! The window never waits: [`workers`] does everything that takes time, [`state`]
//! keeps what it reports, [`view`] draws that and returns [`Action`]s.

mod action;
mod app;
mod state;
mod view;
mod workers;

pub use action::Action;
pub use app::{Picker, VaultApp};
