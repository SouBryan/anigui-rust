//! Abrir, alimentar e trocar a capa de playlists.

use crate::app::App;
use crate::library::history::Spot;
use crate::platform::image_picker::pick_image;
use crate::platform::paths;
use crate::playlist;
use eframe::egui;

impl App {
    /// Abre a tela de uma playlist.
    pub(crate) fn open_playlist(&mut self, ctx: &egui::Context, id: u64) {
        let spot = Spot::Playlist(id);
        self.explorer.history.push(spot.clone());
        self.show_spot(ctx, spot);
    }

    /// Destino dos botões de adicionar: playlist escolhida, a única existente ou o menu.
    pub(crate) fn add_to_playlist(&mut self, items: Vec<playlist::Item>) {
        if items.is_empty() {
            return;
        }
        if self
            .playlists
            .target
            .and_then(|id| self.playlists.store.get(id))
            .is_none()
            && self.playlists.store.playlists.len() == 1
        {
            self.playlists.target = Some(self.playlists.store.playlists[0].id);
        }
        if let Some(id) = self.playlists.target {
            if self.playlists.store.add(id, items) > 0 {
                self.playlists.save();
            }
            return;
        }
        self.playlists.pending = items;
        self.playlists.picker = true;
    }

    /// Troca a capa da playlist; `None` volta à do anime.
    pub(crate) fn set_cover(&mut self, id: u64, spec: Option<String>) {
        if let Some(pl) = self.playlists.store.get_mut(id) {
            pl.cover = spec;
        }
        self.playlists.custom = None;
        self.playlists.save();
    }

    /// Copia uma imagem escolhida no disco para `covers/playlist-<id>.png` (reencodada, tamanho de capa).
    pub(crate) fn pick_cover_file(&mut self, id: u64) {
        let Some(path) = pick_image() else { return };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.playlists.cover_error = Some(format!("não abriu a imagem: {e}"));
                return;
            }
        };
        let img = match image::load_from_memory(&bytes) {
            Ok(i) => i,
            Err(_) => {
                self.playlists.cover_error =
                    Some("formato não suportado, use PNG ou JPG".to_owned());
                return;
            }
        };
        let dir = paths::data_dir().join("covers");
        let _ = std::fs::create_dir_all(&dir);
        let name = format!("playlist-{id}.png");
        if let Err(e) = img.thumbnail(720, 1080).save(dir.join(&name)) {
            self.playlists.cover_error = Some(format!("gravar capa: {e}"));
            return;
        }
        self.playlists.cover_error = None;
        self.set_cover(id, Some(format!("file:{name}")));
        self.playlists.cover_picker = false;
    }
}
