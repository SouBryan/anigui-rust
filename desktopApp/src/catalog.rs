//! Catálogo e busca local do acervo, e o estado das duas telas (catálogo de anime e de
//! mangá): o que chegou, o que está carregando, a busca do cabeçalho e as capas.
//!
//! Fonte: o worker do catálogo legado (`aniapi.kingvegeta.workers.dev`), que já
//! entrega todos os animes com metadados do Jikan. Uma carga completa custa 6
//! requisições e fica em cache por 4 h; a nuvem Anitsu só é tocada ao abrir uma
//! pasta ou baixar, então não há varredura repetida no acervo.

pub(crate) mod anime_api;
pub(crate) mod covers;
pub(crate) mod entry;
pub(crate) mod grid;
pub(crate) mod links;
pub(crate) mod manga;
pub(crate) mod manga_api;
pub(crate) mod screen;
pub(crate) mod search;
pub(crate) mod state;

pub(crate) use entry::{Entry, normalize};
