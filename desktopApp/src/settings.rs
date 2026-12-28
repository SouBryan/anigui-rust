//! Preferências não secretas. Ficam ao lado do cofre, em JSON.
//!
//! O estado do modal também mora aqui (`SettingsState`): o que está salvo, o rascunho
//! do formulário, a cópia para o cancelar, o erro do último salvar e a transição
//! de tema. O desenho das telas fica em `modals.rs`.

pub(crate) mod about;
pub(crate) mod form;
pub(crate) mod modals;
pub(crate) mod state;

pub(crate) use model::{Settings, load, save};
pub(crate) mod model;
