//! Download de pasta inteira: varredura, confirmação e entrada na fila.

use crate::app::{App, Phase};
use crate::cloud;
use crate::downloads::queue::enqueue_plan_files;
use crate::library::files::{Layout, is_downloadable, join_path, local_rel, natural_cmp};
use crate::platform::sync::lock;
use crate::player::playback::PLAY_CLICK_DELAY;
use crate::session::client::session_client;
use crate::ui::kit::confirm_card;
use eframe::egui::{self, Rect};
use std::sync::mpsc::TryRecvError;

/// Arquivo mapeado: caminho remoto, caminho relativo à raiz e tamanho.
type PlanFile = (String, String, i64);

/// Pasta da nuvem mapeada, pronta para virar árvore local e fila.
pub(crate) struct FolderPlan {
    root: String,
    /// Só cria as pastas, sem baixar os arquivos.
    dirs_only: bool,
    dirs: Vec<String>,
    files: Vec<PlanFile>,
}

/// Segundo clique do duplo clique numa pasta: a pasta já abriu no primeiro, então o
/// segundo cai na tela de carregamento e só o relógio diz que era duplo clique.
fn is_folder_double(elapsed: f64, any_click: bool) -> bool {
    any_click && elapsed > 0.02 && elapsed <= PLAY_CLICK_DELAY
}

/// Percorre a pasta na nuvem e devolve (subpastas, vídeos) relativo à raiz.
fn scan_folder(
    client: &cloud::Client,
    root: &str,
    seen: &std::sync::atomic::AtomicUsize,
) -> Result<(Vec<String>, Vec<PlanFile>), String> {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let mut pending = vec![(root.to_owned(), String::new())];
    while let Some((path, rel)) = pending.pop() {
        let listing = client.list(&path).map_err(|e| e.to_string())?;
        for f in listing.files {
            let child_rel = if rel.is_empty() {
                f.name.clone()
            } else {
                format!("{rel}/{}", f.name)
            };
            let child = join_path(&path, &f.name);
            if f.is_directory {
                dirs.push(child_rel.clone());
                pending.push((child, child_rel));
            } else if is_downloadable(&f.name) {
                files.push((child, child_rel, f.size));
            }
            seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    // De cima para baixo, como a pasta aparece no AniGUI.
    files.sort_by(|a, b| natural_cmp(&a.1, &b.1));
    Ok((dirs, files))
}

impl App {
    /// A pasta já abriu no primeiro clique, então o segundo clique cai na tela de carregamento:
    /// qualquer clique logo depois de abrir a pasta conta como duplo clique nela.
    pub(crate) fn check_folder_double(&mut self, ctx: &egui::Context) {
        let Some((at, path, name)) = self.folder_click.clone() else {
            return;
        };
        if self.downloads.confirm.is_some() {
            self.folder_click = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        if now - at > PLAY_CLICK_DELAY {
            self.folder_click = None;
            return;
        }
        // Só conta enquanto a pasta ainda está abrindo; depois disso um clique é um clique.
        if matches!(self.phase, Phase::Loading)
            && is_folder_double(now - at, ctx.input(|i| i.pointer.any_click()))
        {
            self.folder_click = None;
            self.downloads.confirm = Some((path, name));
        }
    }

    /// Lê a árvore da pasta na nuvem em thread própria (uma request por subpasta).
    pub(crate) fn start_folder_scan(
        &mut self,
        ctx: &egui::Context,
        root: String,
        name: String,
        dirs_only: bool,
    ) {
        let Some(session) = self.session.value.clone() else {
            return;
        };
        self.downloads
            .plan_seen
            .store(0, std::sync::atomic::Ordering::Relaxed);
        self.downloads.plan = Some(name.clone());
        let seen = self.downloads.plan_seen.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.scan_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let plan = session_client(session)
                .map_err(String::from)
                .and_then(|(_, client)| scan_folder(&client, &root, &seen))
                .map(|(dirs, files)| FolderPlan {
                    root,
                    dirs_only,
                    dirs,
                    files,
                });
            let _ = tx.send(plan);
            ctx.request_repaint();
        });
    }

    /// Recolhe a pasta mapeada e a põe na fila.
    pub(crate) fn poll_scan(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.scan_rx else { return };
        match rx.try_recv() {
            Ok(Err(e)) => {
                self.scan_rx = None;
                self.downloads.plan = None;
                // O aviso do rodapé é o único lugar do app que mostra erro fora de modal.
                self.player.error = Some(format!("não mapeou a pasta: {e}"));
            }
            Ok(Ok(plan)) => {
                self.scan_rx = None;
                self.downloads.plan = None;
                self.queue_plan(ctx, plan);
                ctx.request_repaint();
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.scan_rx = None;
                self.downloads.plan = None;
            }
        }
    }

    /// Cria a árvore local e enfileira os vídeos mapeados, na ordem da nuvem.
    fn queue_plan(&mut self, ctx: &egui::Context, plan: FolderPlan) {
        let FolderPlan {
            root,
            dirs_only,
            dirs,
            files,
        } = plan;
        let dir = std::path::PathBuf::from(&self.settings.current.download_dir);
        let layout = Layout::parse(&self.settings.current.download_layout);
        // "Baixar somente pastas" existe para criar a árvore, então ignora a pasta única por anime.
        let tree = if dirs_only && layout == Layout::Anime {
            Layout::Acervo
        } else {
            layout
        };
        let base = dir.join(tree.folder_dir(&root));
        if let Err(e) = std::fs::create_dir_all(&base) {
            self.settings.error = Some(format!("destino inválido: {e}"));
            return;
        }
        if tree != Layout::Anime {
            for sub in &dirs {
                let _ = std::fs::create_dir_all(base.join(local_rel(sub)));
            }
        }
        if dirs_only {
            return;
        }
        {
            let mut jobs = lock(&self.downloads.jobs);
            enqueue_plan_files(&mut jobs, &dir, layout, &root, files);
        }
        self.pump_queue(ctx);
    }

    /// Confirmações: baixar pasta por duplo clique e excluir playlist.
    pub(crate) fn pending_confirm(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        if let Some((path, name)) = self.downloads.confirm.clone() {
            let body = format!(
                "«{name}» e todas as subpastas dentro dela. Só vídeos, áudios e mangás; o que já existe é pulado."
            );
            if let Some(ok) = confirm_card(ui, p, full, "Baixar a pasta?", &body, "Baixar") {
                self.downloads.confirm = None;
                if ok {
                    self.start_folder_scan(ui.ctx(), path, name, false);
                }
            }
            return;
        }
        let Some(id) = self.pl_delete else { return };
        let Some(pl) = self.playlists.store.get(id) else {
            self.pl_delete = None;
            return;
        };
        let body = format!(
            "«{}» some com os {} episódios da lista. Nenhum arquivo baixado é apagado.",
            pl.name,
            pl.items.len()
        );
        if let Some(ok) = confirm_card(ui, p, full, "Excluir a playlist?", &body, "Excluir") {
            self.pl_delete = None;
            if ok {
                self.playlists.store.remove(id);
                if self.playlists.active == Some(id) {
                    self.playlists.active = None;
                }
                if self.playlists.target == Some(id) {
                    self.playlists.target = None;
                }
                self.playlists.save();
            }
        }
    }
}

#[cfg(test)]
mod tests;
