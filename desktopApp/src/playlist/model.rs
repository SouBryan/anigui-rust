//! Playlists e as regras de adicionar, remover e embaralhar.

use serde::Deserialize;
use serde::Serialize;

/// Um episódio dentro de uma playlist.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Item {
    pub(crate) path: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) size: i64,
}

/// Uma lista de episódios com nome e capa.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Playlist {
    pub(crate) id: u64,
    pub(crate) name: String,
    /// `anime:<id>` (capa do catálogo) ou `file:<nome>` dentro de `covers/`. Ausente = capa do primeiro anime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cover: Option<String>,
    #[serde(default)]
    pub(crate) items: Vec<Item>,
}

/// Todas as playlists.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Store {
    #[serde(default)]
    pub(crate) playlists: Vec<Playlist>,
}

impl Store {
    pub(crate) fn get(&self, id: u64) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub(crate) fn get_mut(&mut self, id: u64) -> Option<&mut Playlist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }

    /// Cria uma playlist vazia e devolve o id dela.
    pub(crate) fn create(&mut self, name: &str) -> u64 {
        let id = self.playlists.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let name = name.trim();
        self.playlists.push(Playlist {
            id,
            name: if name.is_empty() {
                format!("Playlist {id}")
            } else {
                name.to_owned()
            },
            cover: None,
            items: Vec::new(),
        });
        id
    }

    /// Junta os itens novos no fim, ignorando caminho repetido. Devolve quantos entraram.
    pub(crate) fn add(&mut self, id: u64, items: Vec<Item>) -> usize {
        let Some(playlist) = self.get_mut(id) else {
            return 0;
        };
        let mut added = 0;
        for item in items {
            if item.path.trim().is_empty() || playlist.items.iter().any(|i| i.path == item.path) {
                continue;
            }
            playlist.items.push(item);
            added += 1;
        }
        added
    }

    /// Tira um item da playlist.
    pub(crate) fn remove_item(&mut self, id: u64, index: usize) {
        if let Some(playlist) = self.get_mut(id)
            && index < playlist.items.len()
        {
            playlist.items.remove(index);
        }
    }

    /// Apaga a playlist inteira; nenhum arquivo baixado é tocado.
    pub(crate) fn remove(&mut self, id: u64) {
        self.playlists.retain(|p| p.id != id);
    }
}

/// Fisher-Yates com xorshift: ordem aleatória sem dependência nova.
pub(crate) fn shuffled(items: &[Item], seed: u64) -> Vec<Item> {
    let mut out = items.to_vec();
    let mut state = seed | 1;
    for i in (1..out.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state % (i as u64 + 1)) as usize;
        out.swap(i, j);
    }
    out
}

#[cfg(test)]
mod tests;
