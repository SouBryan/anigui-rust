//! Discord Rich Presence: thread própria, sem travar a UI. Discord fechado = tenta de novo depois.

pub(crate) mod discord;
pub(crate) mod resolve;
pub(crate) mod update;

pub(crate) use discord::{IdleArea, Presence, State};
