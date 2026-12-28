//! Playlists: listas de episódios remotos, salvas em JSON ao lado das preferências.
//!
//! O item guarda só o caminho na nuvem; nada é baixado ao adicionar.

mod actions;
pub(crate) mod model;
mod pickers;
pub(crate) mod screen;
pub(crate) mod state;
pub(crate) mod store;

pub(crate) use model::{Item, Playlist, shuffled};
