//! What the lock screen and the sign-in screen share: how they look, how they
//! listen to the keyboard and how they keep what is typed.
#![cfg(target_os = "linux")]

pub mod asking;
mod brush;
pub mod face;
pub mod ground;
pub mod news;
pub mod person;
pub mod screen;
pub mod secret;
