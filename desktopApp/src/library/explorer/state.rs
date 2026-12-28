//! Pasta aberta, seleção, rolagem e modo de exibição do explorador.

use crate::cloud::types::DirectoryListing;
use crate::library::files::{is_media, join_path, natural_cmp};
use crate::library::history::{History, Spot};
use crate::playlist;
use eframe::egui;
use eframe::egui::Rect;
use std::collections::BTreeSet;

/// Estado do explorador: a pasta aberta, o que ela tem, o histórico de navegação, o que está
/// selecionado e o quanto a lista rolou. Catálogo, mangá e playlist desenham na mesma área,
/// então dividem `scroll` e `content_h` com o acervo.
pub(crate) struct ExplorerState {
    /// Grade de cards ou tabela em lista.
    pub(crate) view: View,
    /// Conteúdo da pasta aberta; `None` enquanto carrega ou quando a tela não é uma pasta.
    pub(crate) listing: Option<DirectoryListing>,
    /// Caminho remoto da pasta aberta (vazio = raiz do acervo).
    pub(crate) path: String,
    pub(crate) history: History,
    pub(crate) scroll: f32,
    pub(crate) content_h: f32,
    /// Larguras [nome, tamanho, modificado] arrastadas no cabeçalho da lista; `None` = padrão proporcional.
    pub(crate) table_cols: Option<[f32; 3]>,
    pub(crate) sidebar_scroll: f32,
    pub(crate) selected: BTreeSet<String>,
}

impl Default for ExplorerState {
    fn default() -> Self {
        Self {
            view: View::Grid,
            listing: None,
            path: String::new(),
            history: History::new(Spot::Folder(String::new())),
            scroll: 0.0,
            content_h: 0.0,
            table_cols: None,
            sidebar_scroll: 0.0,
            selected: BTreeSet::new(),
        }
    }
}

impl ExplorerState {
    pub(crate) fn new(view: View) -> Self {
        Self {
            view,
            ..Default::default()
        }
    }

    /// Pastas, arquivos e bytes da pasta aberta.
    pub(crate) fn counts(&self) -> (usize, usize, i64) {
        match &self.listing {
            Some(l) => {
                let folders = l.files.iter().filter(|f| f.is_directory).count();
                let bytes: i64 = l
                    .files
                    .iter()
                    .filter(|f| !f.is_directory)
                    .map(|f| f.size.max(0))
                    .sum();
                (folders, l.files.len() - folders, bytes)
            }
            None => (0, 0, 0),
        }
    }

    /// Os arquivos marcados, prontos para uma playlist.
    pub(crate) fn selected_items(&self) -> Vec<playlist::Item> {
        let Some(listing) = &self.listing else {
            return Vec::new();
        };
        let mut items: Vec<playlist::Item> = listing
            .files
            .iter()
            .filter(|f| !f.is_directory && self.selected.contains(&f.name))
            .map(|f| playlist::Item {
                path: join_path(&self.path, &f.name),
                name: f.name.clone(),
                size: f.size,
            })
            .collect();
        items.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        items
    }

    /// Os arquivos da pasta que tocam em sequência.
    pub(crate) fn folder_items(&self) -> Vec<playlist::Item> {
        let Some(listing) = &self.listing else {
            return Vec::new();
        };
        let mut items: Vec<playlist::Item> = listing
            .files
            .iter()
            .filter(|f| !f.is_directory && is_media(&f.name))
            .map(|f| playlist::Item {
                path: join_path(&self.path, &f.name),
                name: f.name.clone(),
                size: f.size,
            })
            .collect();
        items.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        items
    }

    /// Rolagem com a roda ou o botão do meio: devolve o valor novo, travado no que cabe, sem gravar.
    /// Quem só desenha usa esta forma e devolve o valor na ação da tela.
    pub(crate) fn scrolled(&self, ui: &egui::Ui, rect: Rect, max_scroll: f32) -> f32 {
        let mut scroll = self.scroll.clamp(0.0, max_scroll);
        if !ui.rect_contains_pointer(rect) {
            return scroll;
        }
        let (wheel, middle, delta) = ui.input(|i| {
            (
                i.smooth_scroll_delta.y,
                i.pointer.middle_down(),
                i.pointer.delta().y,
            )
        });
        if middle && delta != 0.0 {
            scroll = (scroll - delta).clamp(0.0, max_scroll);
        }
        if wheel != 0.0 {
            scroll = (scroll - wheel).clamp(0.0, max_scroll);
        }
        scroll
    }

    /// Roda do mouse e arrasto com o botão do meio (como no navegador).
    pub(crate) fn handle_scroll(&mut self, ui: &egui::Ui, rect: Rect, max_scroll: f32) {
        self.scroll = self.scrolled(ui, rect, max_scroll);
    }
}

/// Como a pasta aparece.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum View {
    Grid,
    List,
}

#[cfg(test)]
mod tests;
