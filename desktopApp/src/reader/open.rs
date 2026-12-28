//! Abre capítulos do acervo e de dentro de contêineres, e pula para o seguinte.

use crate::app::App;
use crate::cloud;
use crate::library::files::join_path;
use crate::platform::clock;
use crate::reader::archive;
use crate::reader::cache::{prune_reader_cache, reader_cache_dir, reader_cache_file};
use crate::reader::messages::{LoadingNote, ReaderMsg};
use crate::reader::modes::ReaderMode;
use crate::reader::order::{is_title_folder, next_chapter, sibling_chapter};
use crate::reader::remote_zip::{RemoteTail, RemoteZip};
use crate::reader::state::{ContainerSource, Reader, ReaderSource, ReaderStatus};
use crate::session::client::session_client;
use eframe::egui::{self};
use std::sync::Arc;

/// Bytes de uma página, da fonte que o capítulo usa. A página remota custa o trecho dela mais o bloco
/// que o guarda; o bloco do fim (o do diretório central) vem da semente do capítulo, não da rede.
pub(crate) fn read_page(
    source: &ReaderSource,
    file: &std::path::Path,
    name: &str,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Vec<u8>, String> {
    match source {
        ReaderSource::File => archive::page(file, name),
        ReaderSource::Remote {
            client,
            session,
            remote,
            len,
            tail,
        } => {
            let mut zip = RemoteZip::with_len(client, remote.clone(), *len, cancel, Some(tail));
            match archive::page_from(&mut zip, name) {
                // O token vale uma hora: aberto o capítulo, ele pode vencer antes da última página.
                // Aqui o cliente é refeito pela sessão (que se renova se precisar) e a página é
                // pedida de novo; sem isto ela ficaria quebrada até reabrir o capítulo.
                Err(e) if e.contains("HTTP 401") => {
                    let (_, novo) = session_client(session.clone()).map_err(|e| e.to_string())?;
                    archive::page_from(
                        &mut RemoteZip::with_len(&novo, remote.clone(), *len, cancel, Some(tail)),
                        name,
                    )
                }
                outro => outro,
            }
        }
    }
}

/// O arquivo remoto é zip? O nome responde quando já é `.cbz`; quando é `.cbr`/`.rar`, o cabeçalho
/// responde com um pedido de 8 bytes — o acervo tem `.cbr` que é zip por dentro, e baixar 200 MB só
/// para descobrir isso é o que o caminho `Range` existe para evitar.
fn remote_is_zip(client: &cloud::Client, remote: &str, name: &str) -> bool {
    match archive::kind_of(name) {
        archive::Kind::Zip => true,
        archive::Kind::Rar => {
            client
                .range(remote, 0, 7)
                .ok()
                .and_then(|head| archive::kind_of_head(&head))
                == Some(archive::Kind::Zip)
        }
        archive::Kind::Image | archive::Kind::Unsupported => false,
    }
}

/// O que um zip remoto entrega sem baixar o arquivo.
enum RemoteContents {
    /// As páginas do capítulo, com a página inicial já decodificada e o tamanho do arquivo.
    Pages {
        pages: Vec<String>,
        index: usize,
        image: image::RgbaImage,
        len: u64,
    },
    /// O arquivo guarda capítulos, não páginas.
    Chapters(Vec<String>),
}

/// Abre o zip remoto pelo diretório central e lê só o que é preciso: a lista de páginas (ou de
/// capítulos) e a página pedida.
fn open_remote_contents(
    client: &cloud::Client,
    remote: &str,
    start: usize,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    tail: &RemoteTail,
) -> Result<RemoteContents, String> {
    let mut zip = RemoteZip::open(client, remote.to_owned(), cancel, Some(tail))?;
    let len = zip.len;
    let pages = match archive::contents_from(&mut zip)? {
        archive::Contents::Pages(pages) => pages,
        archive::Contents::Chapters(chapters) => return Ok(RemoteContents::Chapters(chapters)),
    };
    let Some(last) = pages.len().checked_sub(1) else {
        return Err("capítulo sem imagens dentro".to_owned());
    };
    let index = start.min(last);
    let image = archive::decode(&archive::page_from(&mut zip, &pages[index])?)?;
    Ok(RemoteContents::Pages {
        pages,
        index,
        image,
        len,
    })
}

/// Abre um arquivo local e devolve o que ele tem: páginas decodificadas ou lista de capítulos.
pub(crate) fn open_contents(
    id: u64,
    file: &std::path::Path,
    start: usize,
) -> Result<ReaderMsg, String> {
    match archive::contents(file)? {
        archive::Contents::Pages(pages) => {
            // `contents` só devolve páginas quando há pelo menos uma; o guarda é para o dia em que
            // alguém mexer lá e o `- 1` virar pânico na thread da UI.
            let Some(last) = pages.len().checked_sub(1) else {
                return Err("capítulo sem imagens dentro".to_owned());
            };
            let index = start.min(last);
            let image = archive::decode(&archive::page(file, &pages[index])?)?;
            Ok(ReaderMsg::Opened {
                id,
                pages,
                index,
                image,
                source: ReaderSource::File,
            })
        }
        archive::Contents::Chapters(chapters) => Ok(ReaderMsg::Chapters { id, chapters }),
    }
}

impl App {
    /// Abre um capítulo do acervo (`cbz`/`cbr`/`rar`). Zip tem as páginas lidas por `Range` e o
    /// arquivo nunca desce inteiro; rar e servidor sem `Range` baixam uma vez para o cache. Em
    /// ambos os casos a primeira página aparece na abertura.
    pub(crate) fn open_reader(&mut self, ctx: &egui::Context, remote: String, title: String) {
        let Some(session) = self.session.value.clone() else {
            self.player.error =
                Some("sessão expirada: entre de novo para abrir o mangá".to_owned());
            return;
        };
        // Playlist e `--cbz` abrem o capítulo sem passar pela pasta dele: sem o catálogo de mangá a
        // série fica sem nome e sem o botão do site, como o player abrindo direto.
        if remote.starts_with("Mangás") && self.catalog.manga_entries.is_none() {
            self.catalog.load_mangas(ctx);
        }
        self.player.mpv = None;
        self.player.proxy = None;
        self.reader.close();
        let id = self.reader.next_seq();
        // shortcut: o cache guarda o arquivo inteiro do capítulo e nunca é limpo; limpar quando começar a incomodar.
        let file = reader_cache_file(&remote, &title);
        let start = self.reader.start_page(&remote);
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.reader.current = Some(Reader {
            id,
            title: title.clone(),
            remote: remote.clone(),
            file: file.clone(),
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
            fit_width: self.settings.current.reader_fit_width,
            mode: ReaderMode::of(&self.settings.current),
            webtoon_scroll: 0.0,
            webtoon_step: 0.0,
            webtoon_anchor: None,
            ratios: std::collections::HashMap::new(),
            started: clock::now(),
            cancel: cancel.clone(),
        });
        prune_reader_cache(&self.reader.protected_files());
        let tx = self.reader.tx.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let msg = (|| -> Result<ReaderMsg, String> {
                std::fs::create_dir_all(reader_cache_dir())
                    .map_err(|e| format!("pasta do leitor: {e}"))?;
                let (session, client) = session_client(session)?;
                // Zip: o diretório central remoto dá a lista e o `Range` dá a página pedida, sem
                // baixar o capítulo inteiro. Com o arquivo já no cache, o caminho local sai mais
                // barato que alguns blocos de rede.
                if !file.exists() && remote_is_zip(&client, &remote, &title) {
                    let tail = std::sync::Arc::new(RemoteTail::new());
                    match open_remote_contents(&client, &remote, start, Some(&cancel), &tail) {
                        Ok(RemoteContents::Chapters(chapters)) => {
                            return Ok(ReaderMsg::Chapters { id, chapters });
                        }
                        Ok(RemoteContents::Pages {
                            pages,
                            index,
                            image,
                            len,
                        }) => {
                            return Ok(ReaderMsg::Opened {
                                id,
                                pages,
                                index,
                                image,
                                source: ReaderSource::Remote {
                                    client,
                                    session,
                                    remote,
                                    len,
                                    tail,
                                },
                            });
                        }
                        // Servidor sem `Range`, zip estranho ou rede fora: baixar e abrir como antes.
                        Err(_) => {}
                    }
                }
                if !file.exists() {
                    let pause = std::sync::atomic::AtomicBool::new(false);
                    let mut note = LoadingNote {
                        tx: &tx,
                        ctx: &ctx2,
                        id,
                        last: None,
                    };
                    client
                        .download(
                            &remote,
                            &file,
                            &mut |done, total| note.report(done, total),
                            &cancel,
                            &pause,
                        )
                        .map_err(|e| e.to_string())?;
                }
                open_contents(id, &file, start)
            })();
            let _ = tx.send(msg.unwrap_or_else(|error| ReaderMsg::Failed {
                id,
                index: None,
                error,
            }));
            ctx2.request_repaint();
        });
    }

    /// Abre um capítulo guardado dentro de um contêiner: extrai para o cache (uma vez) e segue como
    /// qualquer outro arquivo local.
    pub(crate) fn reader_open_inner(
        &mut self,
        ctx: &egui::Context,
        source: ContainerSource,
        name: String,
    ) {
        let Some(session) = self.session.value.clone() else {
            self.player.error =
                Some("sessão expirada: entre de novo para abrir o capítulo".to_owned());
            return;
        };
        let remote = match &source {
            ContainerSource::Remote(remote) => format!("{remote}/{name}"),
            ContainerSource::File(path) => format!("{}/{name}", path.display()),
        };
        let start = self.reader.start_page(&remote);
        let file = reader_cache_file(&remote, &name);
        self.reader.close();
        let id = self.reader.next_seq();
        self.reader.current = Some(Reader {
            id,
            title: name.clone(),
            remote,
            file: file.clone(),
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
            fit_width: self.settings.current.reader_fit_width,
            mode: ReaderMode::of(&self.settings.current),
            webtoon_scroll: 0.0,
            webtoon_step: 0.0,
            webtoon_anchor: None,
            ratios: std::collections::HashMap::new(),
            started: clock::now(),
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        });
        prune_reader_cache(&self.reader.protected_files());
        let tx = self.reader.tx.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let msg = (|| -> Result<ReaderMsg, String> {
                if !file.exists() {
                    // Sem a pasta do cache, extrair de um contêiner falha com "caminho não encontrado".
                    std::fs::create_dir_all(reader_cache_dir())
                        .map_err(|e| format!("pasta do leitor: {e}"))?;
                    match &source {
                        ContainerSource::File(container) => {
                            archive::extract(container, &name, &file)?
                        }
                        ContainerSource::Remote(container) => {
                            let (_, client) = session_client(session)?;
                            // Zip se lê pelo diretório central, sem baixar o contêiner. Rar não tem
                            // índice remoto, então baixa uma vez para o cache e extrai dali, que é o
                            // mesmo caminho de quando o contêiner já estava em disco.
                            if archive::kind_of(&container) == archive::Kind::Zip {
                                let mut source =
                                    RemoteZip::open(&client, container.clone(), None, None)?;
                                archive::extract_from(&mut source, &name, &file)?;
                            } else {
                                let nome = std::path::Path::new(&container)
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("container")
                                    .to_owned();
                                let baixado = reader_cache_file(&container, &nome);
                                if !baixado.exists() {
                                    let parar = std::sync::atomic::AtomicBool::new(false);
                                    let pausa = std::sync::atomic::AtomicBool::new(false);
                                    let mut note = LoadingNote {
                                        tx: &tx,
                                        ctx: &ctx2,
                                        id,
                                        last: None,
                                    };
                                    client
                                        .download(
                                            &container,
                                            &baixado,
                                            &mut |done, total| note.report(done, total),
                                            &parar,
                                            &pausa,
                                        )
                                        .map_err(|e| e.to_string())?;
                                }
                                archive::extract(&baixado, &name, &file)?;
                            }
                        }
                    }
                }
                open_contents(id, &file, start)
            })();
            let _ = tx.send(msg.unwrap_or_else(|error| ReaderMsg::Failed {
                id,
                index: None,
                error,
            }));
            ctx2.request_repaint();
        });
    }

    /// Guarda em que página o capítulo aberto está. Só escreve quando muda de verdade: no contínuo o
    /// índice anda enquanto rola, e regravar a cada quadro seria I/O à toa.

    /// Última página pediu a próxima: abre o capítulo seguinte da mesma pasta, ou o próximo capítulo
    /// guardado no contêiner aberto.
    pub(crate) fn reader_next_chapter(&mut self, ctx: &egui::Context) {
        let Some(reader) = &self.reader.current else {
            return;
        };
        if reader.pages.is_empty() {
            return;
        }
        let name = reader
            .remote
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_owned();
        // Dentro de um contêiner o próximo é o próximo capítulo da lista dele; no fim da lista,
        // continua no arquivo seguinte da pasta (o acervo põe `Caps. 1-100.zip` e `Caps. 101-200.zip`
        // lado a lado) em vez de parar no fim do primeiro.
        let mut from = name.clone();
        if let Some(container) = self.reader.container.clone()
            && container.chapters.iter().any(|chapter| *chapter == name)
        {
            if let Some(next) = next_chapter(container.chapters.iter().map(String::as_str), &name) {
                self.reader_open_inner(ctx, container.source.clone(), next);
                return;
            }
            from = container.title.clone();
        }
        let Some(listing) = &self.explorer.listing else {
            return;
        };
        if let Some(next) = next_chapter(listing.files.iter().map(|file| file.name.as_str()), &from)
        {
            let remote = join_path(&self.explorer.path, &next);
            self.open_reader(ctx, remote, next);
            return;
        }
        self.reader_next_folder(ctx);
    }

    /// Fim da pasta: se ela é uma versão dentro de um título (`Abara (2005)/Versão Chrono`), segue para
    /// o primeiro capítulo da versão seguinte em vez de parar no fim do primeiro volume.
    fn reader_next_folder(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.value.clone() else {
            return;
        };
        let Some((parent, folder)) = self.explorer.path.rsplit_once('/') else {
            return;
        };
        // Fora de uma pasta de título o vizinho é outro mangá: emendar ali seria ler o título errado.
        if !is_title_folder(parent.rsplit('/').next().unwrap_or_default()) {
            return;
        }
        let Some(reader) = self
            .reader
            .current
            .as_ref()
            .filter(|reader| !reader.pages.is_empty())
        else {
            return;
        };
        let id = reader.id;
        let (parent, folder) = (parent.to_owned(), folder.to_owned());
        let tx = self.reader.tx.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let found = (|| -> Result<Option<(String, String)>, String> {
                let (_, client) = session_client(session)?;
                let list = |path: &str| -> Result<(Vec<String>, Vec<String>), String> {
                    let listing = client.list(path).map_err(|e| e.to_string())?;
                    let mut dirs = Vec::new();
                    let mut files = Vec::new();
                    for info in listing.files {
                        if info.is_directory {
                            dirs.push(info.name);
                        } else {
                            files.push(info.name);
                        }
                    }
                    Ok((dirs, files))
                };
                sibling_chapter(&parent, &folder, &list)
            })();
            // Nada adiante (última versão do título): o leitor fica onde está, sem erro na tela.
            if let Ok(Some((remote, title))) = found {
                let _ = tx.send(ReaderMsg::NextChapter { id, remote, title });
            }
            ctx2.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests;
