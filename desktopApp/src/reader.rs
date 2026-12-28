//! Estado do leitor de mangá: o capítulo aberto, a fila de mensagens de carregamento, o contêiner
//! de onde ele veio e a página em que cada capítulo parou. O desenho mora em `reader_ui.rs`.

use crate::{Container, ContainerSource, Reader, ReaderMsg, progress, prune_reader_cache};
pub struct ReaderState {
    /// Capítulo aberto, se houver.
    pub current: Option<Reader>,
    /// Muda a cada abertura: mensagem de uma sessão antiga é descartada pelo número.
    pub seq: u64,
    pub tx: std::sync::mpsc::Sender<ReaderMsg>,
    pub rx: std::sync::mpsc::Receiver<ReaderMsg>,
    /// Página em que cada capítulo parou, por caminho remoto.
    pub progress: progress::Store,
    /// Contêiner aberto no acervo: capítulos guardados dentro de um zip/rar.
    pub container: Option<Container>,
}

/// Página que vale a pena guardar: a atual, limitada ao que o capítulo tem. Sem páginas, não há o
/// que guardar.
fn saved_index(index: usize, pages: usize) -> Option<usize> {
    if pages == 0 {
        None
    } else {
        Some(index.min(pages - 1))
    }
}

impl ReaderState {
    pub fn new(demo: bool) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            current: None,
            seq: 0,
            tx,
            rx,
            progress: if demo {
                progress::Store::new()
            } else {
                progress::load()
            },
            container: None,
        }
    }

    /// Fecha o capítulo: guarda a página, avisa a thread para parar e limpa o cache que sobra.
    pub fn close(&mut self) {
        self.save_progress();
        if let Some(reader) = self.current.take() {
            reader
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        prune_reader_cache(&self.protected_files());
    }

    /// Arquivos que a poda não pode tirar: o capítulo aberto e o contêiner listado, de onde os
    /// outros capítulos ainda vão ser extraídos.
    pub fn protected_files(&self) -> Vec<std::path::PathBuf> {
        let chapter = self.current.as_ref().map(|reader| reader.file.clone());
        let container = match self.container.as_ref().map(|container| &container.source) {
            Some(ContainerSource::File(path)) => Some(path.clone()),
            _ => None,
        };
        chapter.into_iter().chain(container).collect()
    }

    /// Página inicial de um capítulo: onde ele parou, ou o começo.
    pub fn start_page(&self, remote: &str) -> usize {
        self.progress.get(remote).copied().unwrap_or(0)
    }

    /// Guarda a página atual, sem reescrever o arquivo quando nada mudou.
    pub fn save_progress(&mut self) {
        let (remote, index) = {
            let Some(reader) = &self.current else { return };
            let Some(index) = saved_index(reader.index, reader.pages.len()) else {
                return;
            };
            (reader.remote.clone(), index)
        };
        if self.progress.get(&remote) == Some(&index) {
            return;
        }
        self.progress.insert(remote, index);
        if let Err(e) = progress::save(&self.progress)
            && cfg!(debug_assertions)
        {
            eprintln!("progresso: {e}");
        }
    }

    /// Número da abertura: quem carrega recebe o número atual e mensagem de outra sessão é ignorada.
    pub fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }
}

#[cfg(test)]
mod tests;
