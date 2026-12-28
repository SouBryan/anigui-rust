//! Histórico de telas visitadas (navegação estilo navegador).

/// Uma tela que o histórico sabe restaurar. A playlist, o catálogo e a busca não são pastas, então
/// precisam entrar no histórico com a própria identidade: guardar só o caminho fazia o voltar/
/// avançar cair na pasta errada (ou trocar de tela por trás do usuário).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Folder(String),
    Playlist(u64),
    Catalog,
    /// Catálogo de mangá (API própria), separado do catálogo de anime.
    Mangas,
    /// Guarda a consulta daquela busca, para restaurar a mesma página.
    Search(String),
}

/// Pilha de telas visitadas, no formato de navegador: voltar/avançar andam no índice e uma
/// navegação nova descarta o que estava à frente.
pub(crate) struct History {
    spots: Vec<Spot>,
    idx: usize,
}

impl History {
    pub(crate) fn new(spot: Spot) -> Self {
        Self {
            spots: vec![spot],
            idx: 0,
        }
    }

    /// Entra numa tela nova; o que havia adiante é descartado.
    pub(crate) fn push(&mut self, spot: Spot) {
        if self.spots.get(self.idx) == Some(&spot) {
            return;
        }
        self.spots.truncate(self.idx + 1);
        self.spots.push(spot);
        self.idx = self.spots.len() - 1;
    }

    /// Volta uma tela.
    pub(crate) fn back(&mut self) -> Option<Spot> {
        if self.idx == 0 {
            return None;
        }
        self.idx -= 1;
        self.spots.get(self.idx).cloned()
    }

    /// Avança uma tela.
    pub(crate) fn forward(&mut self) -> Option<Spot> {
        if self.idx + 1 >= self.spots.len() {
            return None;
        }
        self.idx += 1;
        self.spots.get(self.idx).cloned()
    }

    pub(crate) fn can_back(&self) -> bool {
        self.idx > 0
    }

    pub(crate) fn can_forward(&self) -> bool {
        self.idx + 1 < self.spots.len()
    }
}

#[cfg(test)]
mod tests;
