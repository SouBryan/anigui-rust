//! Estado do leitor de mangá: o capítulo aberto, a fila de mensagens de carregamento, o contêiner
//! de onde ele veio e a página em que cada capítulo parou. O desenho mora em `reader_ui.rs`.

use super::*;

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
mod tests {
    use super::*;

    #[test]
    fn sem_paginas_nao_ha_pagina_para_guardar() {
        assert_eq!(saved_index(0, 0), None);
        assert_eq!(
            saved_index(7, 0),
            None,
            "capítulo que ainda não abriu não salva nada"
        );
    }

    #[test]
    fn a_pagina_guardada_nao_passa_da_ultima() {
        assert_eq!(saved_index(0, 43), Some(0));
        assert_eq!(saved_index(42, 43), Some(42));
        assert_eq!(
            saved_index(99, 43),
            Some(42),
            "índice antigo maior que o capítulo atual encosta no fim"
        );
    }

    #[test]
    fn o_capitulo_novo_comeca_na_pagina_salva() {
        let mut estado = ReaderState::new(true);
        assert_eq!(
            estado.start_page("Animes/x/01.zip"),
            0,
            "capítulo nunca lido começa do começo"
        );

        estado.progress.insert("Animes/x/01.zip".to_owned(), 12);
        assert_eq!(estado.start_page("Animes/x/01.zip"), 12);
        assert_eq!(
            estado.start_page("Animes/x/02.zip"),
            0,
            "a página é por capítulo"
        );
    }

    #[test]
    fn conteiner_listado_sobrevive_a_poda() {
        let mut estado = ReaderState::new(true);
        let pai = std::path::PathBuf::from("/leitor/Caps. 1-100.rar");
        estado.container = Some(Container {
            source: ContainerSource::File(pai.clone()),
            title: "Caps. 1-100.rar".to_owned(),
            chapters: vec!["001.zip".to_owned()],
        });
        // Sozinho já passa do teto e é o mais antigo: seria o primeiro a sair.
        let entries = [CacheEntry {
            path: pai,
            size: 3 * READER_CACHE_CEILING / 2,
            used: std::time::UNIX_EPOCH,
        }];
        assert!(
            cache_victims(&entries, READER_CACHE_CEILING, &estado.protected_files()).is_empty()
        );

        estado.container = None;
        assert_eq!(
            cache_victims(&entries, READER_CACHE_CEILING, &estado.protected_files()).len(),
            1,
            "fora do contêiner ele volta a ser podável"
        );
    }

    #[test]
    fn cada_abertura_recebe_um_numero_maior() {
        let mut estado = ReaderState::new(true);
        assert_eq!(estado.next_seq(), 1);
        assert_eq!(
            estado.next_seq(),
            2,
            "mensagem da abertura anterior deixa de valer"
        );
    }
}
