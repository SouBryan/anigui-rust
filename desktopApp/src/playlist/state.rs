//! Estado das playlists na tela: a aberta, os seletores e as capas.

use crate::platform::paths;
use crate::playlist::model::{Item, Store};
use crate::playlist::store::{load, save};
use crate::ui::images::decode_tex;
use eframe::egui;
use eframe::egui::Rect;
/// Estado das playlists: o que está salvo, a playlist aberta, o seletor de destino dos botões de
/// adicionar e o seletor de capa (com a capa local carregada). O desenho fica em `playlist_ui.rs`
/// e na seção de playlists da barra lateral.
pub struct PlaylistsState {
    pub store: Store,
    /// Playlist aberta na tela; é também o destino dos botões de adicionar.
    pub active: Option<u64>,
    /// Destino escolhido no seletor; é o último do menu.
    pub target: Option<u64>,
    pub picker: bool,
    pub picker_anchor: Option<Rect>,
    /// Itens separados para entrar na playlist escolhida.
    pub pending: Vec<Item>,
    pub rename: Option<String>,
    /// O campo de renomear acabou de abrir: o foco e o texto ainda estão sendo postos.
    pub rename_fresh: bool,
    pub cover_picker: bool,
    pub cover_anchor: Option<Rect>,
    /// Capa local em uso: nome do arquivo em `covers/` e a textura já carregada.
    pub custom: Option<(String, Option<egui::TextureHandle>)>,
    pub cover_error: Option<String>,
}

impl Default for PlaylistsState {
    fn default() -> Self {
        Self {
            store: Store::default(),
            active: None,
            target: None,
            picker: false,
            picker_anchor: None,
            pending: Vec::new(),
            rename: None,
            rename_fresh: false,
            cover_picker: false,
            cover_anchor: None,
            custom: None,
            cover_error: None,
        }
    }
}

impl PlaylistsState {
    /// Estado inicial: as playlists salvas em disco entram agora.
    pub(crate) fn new() -> Self {
        Self {
            store: load(),
            ..Default::default()
        }
    }

    pub(crate) fn save(&mut self) {
        if let Err(e) = save(&self.store) {
            if cfg!(debug_assertions) {
                eprintln!("playlist: {e}");
            }
        }
    }

    /// Capa local da playlist: lê `covers/<nome>` uma vez e guarda a textura.
    pub(crate) fn ensure_cover(&mut self, ctx: &egui::Context, name: &str) {
        if self.custom.as_ref().is_some_and(|(k, _)| k == name) {
            return;
        }
        let file = paths::data_dir().join("covers").join(name);
        let tex = std::fs::read(&file)
            .ok()
            .and_then(|b| decode_tex(ctx, &b, &format!("pl-{name}")));
        self.custom = Some((name.to_owned(), tex));
    }
}
