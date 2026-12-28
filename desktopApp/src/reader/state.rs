//! O capítulo aberto e o que o leitor sabe dele.

use crate::cloud;
use crate::platform::clock;
use crate::reader::cache::prune_reader_cache;
use crate::reader::messages::ReaderMsg;
use crate::reader::modes::ReaderMode;
use crate::reader::progress;
use crate::reader::remote_zip::RemoteTail;
use crate::settings::model::Settings;
use eframe::egui::{self};
use serde_json::Value;
use std::sync::Arc;

/// Estado do leitor: o capítulo aberto, o progresso e o contêiner.
pub(crate) struct ReaderState {
    /// Capítulo aberto, se houver.
    pub(crate) current: Option<Reader>,
    /// Muda a cada abertura: mensagem de uma sessão antiga é descartada pelo número.
    pub(crate) seq: u64,
    pub(crate) tx: std::sync::mpsc::Sender<ReaderMsg>,
    pub(crate) rx: std::sync::mpsc::Receiver<ReaderMsg>,
    /// Página em que cada capítulo parou, por caminho remoto.
    pub(crate) progress: progress::Store,
    /// Contêiner aberto no acervo: capítulos guardados dentro de um zip/rar.
    pub(crate) container: Option<Container>,
}

impl ReaderState {
    pub(crate) fn new(demo: bool) -> Self {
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
    pub(crate) fn close(&mut self) {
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
    pub(crate) fn protected_files(&self) -> Vec<std::path::PathBuf> {
        let chapter = self.current.as_ref().map(|reader| reader.file.clone());
        let container = match self.container.as_ref().map(|container| &container.source) {
            Some(ContainerSource::File(path)) => Some(path.clone()),
            _ => None,
        };
        chapter.into_iter().chain(container).collect()
    }

    /// Página inicial de um capítulo: onde ele parou, ou o começo.
    pub(crate) fn start_page(&self, remote: &str) -> usize {
        self.progress.get(remote).copied().unwrap_or(0)
    }

    /// Guarda a página atual. Só escreve quando muda de verdade: no contínuo o índice anda enquanto
    /// rola, e regravar a cada quadro seria I/O à toa.
    pub(crate) fn save_progress(&mut self) {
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
    pub(crate) fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }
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

/// Um capítulo aberto.
pub(crate) struct Reader {
    pub(crate) id: u64,
    pub(crate) title: String,
    pub(crate) remote: String,
    pub(crate) file: std::path::PathBuf,
    /// De onde saem as páginas que ainda não estão decodificadas.
    pub(crate) source: ReaderSource,
    /// Arquivo do capítulo descendo: (baixado, total). Só existe enquanto não há páginas.
    pub(crate) loading: Option<(u64, u64)>,
    pub(crate) pages: Vec<String>,
    pub(crate) index: usize,
    pub(crate) status: ReaderStatus,
    pub(crate) texture: Option<egui::TextureHandle>,
    /// Páginas vizinhas já decodificadas: a virada de página não paga decode.
    pub(crate) cache: std::collections::HashMap<usize, egui::TextureHandle>,
    /// Páginas com decode em andamento, para não pedir a mesma duas vezes.
    pub(crate) pending: std::collections::HashSet<usize>,
    /// Páginas que já falharam: sem isto a pré-busca pediria a mesma página quebrada a cada quadro.
    pub(crate) failed: std::collections::HashSet<usize>,
    /// Ampliação sobre o encaixe (1.0 = encaixada), entre 0,5× e 4×.
    pub(crate) zoom: f32,
    /// Deslocamento do arrasto quando a página está maior que a janela.
    pub(crate) pan: egui::Vec2,
    /// Encaixe pela largura (a altura passa a exigir arrasto) em vez de caber inteira.
    pub(crate) fit_width: bool,
    /// Modo em uso neste capítulo: o botão do cabeçalho troca sem reabrir o arquivo.
    pub(crate) mode: ReaderMode,
    /// Rolagem da coluna contínua, em pixels a partir do topo da primeira página.
    pub(crate) webtoon_scroll: f32,
    /// Altura da janela no último quadro: as teclas andam uma tela sem conhecer o layout.
    pub(crate) webtoon_step: f32,
    /// Página para onde a rolagem salta no próximo quadro (troca para contínuo). O layout só existe
    /// dentro do desenho, onde a largura é conhecida.
    pub(crate) webtoon_anchor: Option<usize>,
    /// Proporção (altura / largura) de cada página já decodificada: a coluna precisa dela para
    /// empilhar páginas que ainda não chegaram.
    pub(crate) ratios: std::collections::HashMap<usize, f32>,
    /// Quando o capítulo abriu (epoch): é o "há quanto tempo" do Rich Presence.
    pub(crate) started: i64,
    pub(crate) cancel: Arc<std::sync::atomic::AtomicBool>,
}

/// O que muda de uma abertura de capítulo para outra.
pub(crate) struct Opening {
    pub(crate) id: u64,
    pub(crate) title: String,
    pub(crate) remote: String,
    pub(crate) file: std::path::PathBuf,
    pub(crate) cancel: Arc<std::sync::atomic::AtomicBool>,
}

impl Reader {
    /// Capítulo recém-aberto, ainda sem páginas, no modo e no encaixe das preferências.
    pub(crate) fn opening(opening: Opening, prefs: &Settings) -> Self {
        Self {
            id: opening.id,
            title: opening.title,
            remote: opening.remote,
            file: opening.file,
            source: ReaderSource::File,
            loading: None,
            pages: Vec::new(),
            index: 0,
            status: ReaderStatus::Loading,
            texture: None,
            cache: std::collections::HashMap::new(),
            pending: std::collections::HashSet::new(),
            failed: std::collections::HashSet::new(),
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            fit_width: prefs.reader_fit_width,
            mode: ReaderMode::of(prefs),
            webtoon_scroll: 0.0,
            webtoon_step: 0.0,
            webtoon_anchor: None,
            ratios: std::collections::HashMap::new(),
            started: clock::now(),
            cancel: opening.cancel,
        }
    }
}

/// Situação da página atual.
pub(crate) enum ReaderStatus {
    Loading,
    Ready,
    Failed(String),
}

/// De onde saem as páginas de um capítulo: do arquivo em cache (o caso de sempre) ou do zip remoto,
/// uma página por `Range` — é o que evita baixar um `.cbz` de capítulo único inteiro para ver a
/// primeira página.
#[derive(Clone)]
pub(crate) enum ReaderSource {
    File,
    /// Zip remoto: cliente da sessão, caminho, tamanho, a sessão, que serve para refazer o cliente
    /// quando o token vence no meio do capítulo, e o bloco do fim já lido.
    Remote {
        client: cloud::Client,
        session: Value,
        remote: String,
        len: u64,
        tail: std::sync::Arc<RemoteTail>,
    },
}

/// Capítulos guardados em um arquivo do acervo (`Caps. 101-200.zip` com 100 `.zip` dentro). Listar
/// sai do diretório central; extrair um capítulo lê só o trecho dele.
#[derive(Clone)]
pub(crate) struct Container {
    pub(crate) source: ContainerSource,
    pub(crate) title: String,
    pub(crate) chapters: Vec<String>,
}

/// De onde vêm os capítulos: do remoto, lido por `Range` (o caso bom, sem baixar o contêiner), ou do
/// arquivo já baixado (RAR, ou servidor que não aceita `Range`).
#[derive(Clone)]
pub(crate) enum ContainerSource {
    Remote(String),
    File(std::path::PathBuf),
}

#[cfg(test)]
mod tests;
