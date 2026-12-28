//! O que as threads de leitura mandam para a tela e como o leitor reage.

use crate::app::App;
use crate::reader::archive;
use crate::reader::open::read_page;
use crate::reader::state::{Container, ContainerSource, Reader, ReaderSource, ReaderStatus};
use crate::ui::images::texture_from;
use eframe::egui::{self};

/// O que as threads do leitor mandam para a tela.
pub(crate) enum ReaderMsg {
    /// `index` é a página em que o leitor começa: a que ficou salva do capítulo, ou a primeira.
    Opened {
        id: u64,
        pages: Vec<String>,
        index: usize,
        image: image::RgbaImage,
        source: ReaderSource,
    },
    /// O arquivo é um contêiner: guarda capítulos, não páginas (o acervo tem `Caps. 101-200.zip`
    /// com 100 `.zip` dentro).
    Chapters { id: u64, chapters: Vec<String> },
    Page {
        id: u64,
        index: usize,
        image: image::RgbaImage,
    },
    /// Quanto do arquivo do capítulo (o `.rar`, ou o contêiner de onde ele sai) já desceu. O
    /// leitor desenha a barra com isto enquanto não tem página nenhuma para mostrar.
    Progress { id: u64, done: u64, total: u64 },
    /// `index` diz de qual página veio a falha: só a página atual derruba o leitor, vizinha
    /// que falhou é ignorada (a virada tenta de novo).
    Failed {
        id: u64,
        index: Option<usize>,
        error: String,
    },
    /// A pasta acabou e o próximo capítulo está na versão seguinte do mesmo título: já resolvido na
    /// thread, é só abrir.
    NextChapter {
        id: u64,
        remote: String,
        title: String,
    },
}

/// Quantas páginas vizinhas ficam decodificadas em memória (a atual não conta: ela é `texture`).
const PAGE_CACHE: usize = 5;

/// Até quantas páginas de distância a pré-busca vai (`atual ± PREFETCH`).
const PREFETCH: usize = 2;

/// O aviso de progresso que a thread de abertura manda para a tela: o canal, o contexto, o `id` da
/// abertura e a última porcentagem já avisada.
pub(crate) struct LoadingNote<'a> {
    pub(crate) tx: &'a std::sync::mpsc::Sender<ReaderMsg>,
    pub(crate) ctx: &'a egui::Context,
    pub(crate) id: u64,
    pub(crate) last: Option<u64>,
}

impl LoadingNote<'_> {
    /// Avisa a tela de quanto do arquivo já desceu. Só quando a porcentagem inteira muda: o canal
    /// não precisa de um recado a cada bloco de 64 KB.
    pub(crate) fn report(&mut self, done: u64, total: u64) {
        let pct = (done * 100).checked_div(total).unwrap_or(0);
        if self.last == Some(pct) {
            return;
        }
        self.last = Some(pct);
        let _ = self.tx.send(ReaderMsg::Progress {
            id: self.id,
            done,
            total,
        });
        self.ctx.request_repaint();
    }
}

fn apply_reader_msg(
    reader: &mut Reader,
    msg: ReaderMsg,
    load_tex: impl FnOnce(&str, &image::RgbaImage) -> Option<egui::TextureHandle>,
) -> bool {
    let id = match &msg {
        ReaderMsg::Opened { id, .. }
        | ReaderMsg::Chapters { id, .. }
        | ReaderMsg::Page { id, .. }
        | ReaderMsg::NextChapter { id, .. }
        | ReaderMsg::Failed { id, .. }
        | ReaderMsg::Progress { id, .. } => *id,
    };
    if id != reader.id {
        return false;
    }
    match msg {
        ReaderMsg::Opened {
            pages,
            index,
            image,
            source,
            ..
        } => {
            reader.source = source;
            reader.loading = None;
            // Antes de guardar a primeira página: no contínuo ela mora no cache.
            reader.cache.clear();
            reader.pending.clear();
            let texture = load_tex(&format!("cbz-{id}"), &image);
            reader
                .ratios
                .insert(index, image.height() as f32 / image.width() as f32);
            if reader.mode.is_webtoon() {
                reader.texture = None;
                if let Some(texture) = texture {
                    reader.cache.insert(index, texture);
                }
            } else {
                reader.texture = texture;
            }
            reader.pages = pages;
            reader.index = index;
            reader.failed.clear();
            reader.status = ReaderStatus::Ready;
        }
        // Tratada por `poll_reader`, que fecha o leitor e lista no acervo.
        ReaderMsg::Chapters { .. } => {}
        ReaderMsg::Page { index, image, .. } => {
            reader.pending.remove(&index);
            reader
                .ratios
                .insert(index, image.height() as f32 / image.width() as f32);
            let Some(texture) = load_tex(&format!("cbz-{id}-{index}"), &image) else {
                return false;
            };
            if reader.mode.is_webtoon() {
                // A coluna mostra várias páginas ao mesmo tempo: todas moram no cache.
                if index.abs_diff(reader.index) <= PREFETCH + 1 {
                    reader.cache.insert(index, texture);
                }
                return false;
            }
            if index == reader.index {
                reader.texture = Some(texture);
                reader.status = ReaderStatus::Ready;
                return true;
            }
            // Vizinha: guarda só o que ainda está perto o bastante para valer a memória.
            if index.abs_diff(reader.index) <= PREFETCH {
                reader.cache.insert(index, texture);
            }
            return false;
        }
        ReaderMsg::Failed { index, error, .. } => {
            if let Some(index) = index {
                reader.pending.remove(&index);
                reader.failed.insert(index);
                if index != reader.index {
                    return false;
                }
            }
            reader.status = ReaderStatus::Failed(error);
            reader.texture = None;
        }
        ReaderMsg::Progress { done, total, .. } => reader.loading = Some((done, total)),
        // Tratada por `poll_reader`, que abre o capítulo da versão seguinte.
        ReaderMsg::NextChapter { .. } => {}
    }
    true
}

/// Solta o que ficou longe: no máximo `PAGE_CACHE` texturas e nunca além de `PREFETCH` páginas, mais
/// uma no contínuo, onde a tela mostra mais de uma página.
pub(crate) fn trim_reader_cache(reader: &mut Reader) {
    let current = reader.index;
    let window = if reader.mode.is_webtoon() {
        PREFETCH + 1
    } else {
        PREFETCH
    };
    let far: Vec<usize> = reader
        .cache
        .keys()
        .copied()
        .filter(|i| i.abs_diff(current) > window)
        .collect();
    for index in far {
        reader.cache.remove(&index);
    }
    while reader.cache.len() > PAGE_CACHE {
        let Some(farthest) = reader
            .cache
            .keys()
            .copied()
            .max_by_key(|i| i.abs_diff(current))
        else {
            break;
        };
        reader.cache.remove(&farthest);
    }
}

impl App {
    /// Recolhe o que as threads do leitor mandaram.
    pub(crate) fn poll_reader(&mut self, ctx: &egui::Context) {
        let mut changed = false;
        while let Ok(msg) = self.reader.rx.try_recv() {
            // Contêiner não é capítulo: o leitor sai de cena e o acervo lista os capítulos de dentro.
            if let ReaderMsg::Chapters { id, chapters } = &msg
                && let Some(reader) = self
                    .reader
                    .current
                    .as_ref()
                    .filter(|reader| reader.id == *id)
            {
                let source = if reader.file.exists() {
                    ContainerSource::File(reader.file.clone())
                } else {
                    ContainerSource::Remote(reader.remote.clone())
                };
                let container = Container {
                    source,
                    title: reader.title.clone(),
                    chapters: chapters.clone(),
                };
                // Antes do `close()`, que poda o cache: o contêiner precisa estar registrado.
                self.reader.container = Some(container);
                self.reader.close();
                self.explorer.scroll = 0.0;
                changed = true;
                continue;
            }
            // A pasta acabou e o próximo capítulo já veio resolvido da outra versão do título.
            if let ReaderMsg::NextChapter { id, remote, title } = &msg
                && self
                    .reader
                    .current
                    .as_ref()
                    .is_some_and(|reader| reader.id == *id)
            {
                self.open_reader(ctx, remote.clone(), title.clone());
                changed = true;
                continue;
            }
            let Some(reader) = &mut self.reader.current else {
                continue;
            };
            changed |=
                apply_reader_msg(reader, msg, |name, img| Some(texture_from(ctx, name, img)));
        }
        if changed {
            ctx.request_repaint();
        }
        if let Some(reader) = &mut self.reader.current {
            trim_reader_cache(reader);
        }
        // Preenche o que faltar (página atual e vizinhas); sem nada faltando, não faz nada.
        self.reader_prefetch(ctx);
        self.reader.save_progress();
    }

    /// Decodifica em segundo plano a página atual e as vizinhas (`atual ± PREFETCH`), para a virada
    /// não pagar decode. Medido nos volumes do acervo: abrir o arquivo custa ~7 ms e decodificar
    /// domina (10–45 ms por página), então vale decodificar adiantado.
    pub(crate) fn reader_prefetch(&mut self, ctx: &egui::Context) {
        let Some(reader) = &mut self.reader.current else {
            return;
        };
        if reader.pages.is_empty() {
            return;
        }
        let current = reader.index;
        let len = reader.pages.len();
        let mut wanted: Vec<usize> = Vec::new();
        if reader.texture.is_none() && !reader.cache.contains_key(&current) {
            wanted.push(current);
        }
        for step in 1..=PREFETCH {
            for index in [current + step, current.saturating_sub(step)] {
                if index < len && index != current && !reader.cache.contains_key(&index) {
                    wanted.push(index);
                }
            }
        }
        wanted.retain(|index| !reader.pending.contains(index) && !reader.failed.contains(index));
        if wanted.is_empty() {
            return;
        }
        let id = reader.id;
        let file = reader.file.clone();
        let source = reader.source.clone();
        let cancel = reader.cancel.clone();
        let tx = self.reader.tx.clone();
        for index in wanted {
            reader.pending.insert(index);
            let name = reader.pages[index].clone();
            let file = file.clone();
            let source = source.clone();
            let cancel = cancel.clone();
            let tx = tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let msg = match read_page(&source, &file, &name, Some(&cancel))
                    .and_then(|bytes| archive::decode(&bytes))
                {
                    Ok(image) => ReaderMsg::Page { id, index, image },
                    Err(error) => ReaderMsg::Failed {
                        id,
                        index: Some(index),
                        error,
                    },
                };
                let _ = tx.send(msg);
                ctx.request_repaint();
            });
        }
    }
}

#[cfg(test)]
mod tests;
