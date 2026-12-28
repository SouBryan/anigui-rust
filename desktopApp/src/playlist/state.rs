//! Estado das playlists na tela: a aberta, os seletores e as capas.

use crate::platform::paths;
use crate::playlist::model::{Item, Store};
use crate::playlist::store::{load, save};
use crate::ui::images::decode_tex;
use eframe::egui;
use eframe::egui::Rect;

/// Estado das playlists: o que está salvo, a playlist aberta, o seletor de destino dos botões de
/// adicionar e o seletor de capa (com a capa local carregada). O desenho fica em `screen`
/// e na seção de playlists da barra lateral.
#[derive(Default)]
pub(crate) struct PlaylistsState {
    pub(crate) store: Store,
    /// Playlist aberta na tela; é também o destino dos botões de adicionar.
    pub(crate) active: Option<u64>,
    /// Destino escolhido no seletor; é o último do menu.
    pub(crate) target: Option<u64>,
    pub(crate) picker: bool,
    pub(crate) picker_anchor: Option<Rect>,
    /// Itens separados para entrar na playlist escolhida.
    pub(crate) pending: Vec<Item>,
    pub(crate) rename: Option<String>,
    /// O campo de renomear acabou de abrir: o foco e o texto ainda estão sendo postos.
    pub(crate) rename_fresh: bool,
    pub(crate) cover_picker: bool,
    pub(crate) cover_anchor: Option<Rect>,
    /// Capa local em uso: nome do arquivo em `covers/` e a textura já carregada.
    pub(crate) custom: Option<(String, Option<egui::TextureHandle>)>,
    pub(crate) cover_error: Option<String>,
}

impl PlaylistsState {
    /// Estado inicial: as playlists salvas em disco entram agora.
    pub(crate) fn new() -> Self {
        Self {
            store: load(),
            ..Default::default()
        }
    }

    /// Grava as playlists em disco.
    pub(crate) fn save(&mut self) {
        if let Err(e) = save(&self.store)
            && cfg!(debug_assertions)
        {
            eprintln!("playlist: {e}");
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
