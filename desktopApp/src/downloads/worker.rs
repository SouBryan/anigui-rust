//! Execução dos downloads em threads, com limite de simultâneos.

use crate::app::App;
use crate::cloud;
use crate::cloud::download::ParallelSpec;
use crate::downloads::queue::{apply_job_progress, enqueue_download, find_job_mut, finish_job};
use crate::library::files::Layout;
use crate::session::client::session_client;
use eframe::egui;
use std::sync::{Arc, Condvar, Mutex};

pub type Gate = Arc<(Mutex<usize>, Condvar)>;

pub fn acquire(gate: &Gate, max: usize) {
    let (count, cv) = &**gate;
    let mut active = count.lock().unwrap();
    while *active >= max.max(1) {
        active = cv.wait(active).unwrap();
    }
    *active += 1;
}

pub fn release(gate: &Gate) {
    let (count, cv) = &**gate;
    let mut active = count.lock().unwrap();
    *active = active.saturating_sub(1);
    cv.notify_one();
}

impl App {
    pub(crate) fn start_download(
        &mut self,
        ctx: &egui::Context,
        remote: String,
        name: String,
        size: i64,
    ) {
        let dir = std::path::PathBuf::from(&self.settings.current.download_dir);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.settings.error = Some(format!("destino inválido: {e}"));
            return;
        }
        let added = {
            let mut jobs = self.downloads.jobs.lock().unwrap();
            enqueue_download(
                &mut jobs,
                &dir,
                Layout::parse(&self.settings.current.download_layout),
                remote,
                name,
                size,
            )
        };
        if added {
            self.pump_queue(ctx);
        }
    }

    /// Começa os jobs de cima para baixo, respeitando os downloads simultâneos.
    pub(crate) fn pump_queue(&mut self, ctx: &egui::Context) {
        let limit = self.settings.current.concurrency.max(1) as usize;
        let mut start = Vec::new();
        {
            let Ok(jobs) = self.downloads.jobs.lock() else {
                return;
            };
            let mut running = jobs
                .iter()
                .filter(|j| j.started && !j.finished && !j.cancelled && j.error.is_none())
                .count();
            for job in jobs.iter() {
                if running >= limit {
                    break;
                }
                // `pause` marcado = fila salva em disco esperando o "Retomar".
                if job.started
                    || job.finished
                    || job.cancelled
                    || job.error.is_some()
                    || job.pause.load(std::sync::atomic::Ordering::Relaxed)
                {
                    continue;
                }
                start.push(job.id);
                running += 1;
            }
        }
        for id in start {
            self.start_job(ctx, id);
        }
    }

    /// Inicia (ou retoma) o download do job. A pausa em andamento só alterna o flag.
    pub(crate) fn start_job(&mut self, ctx: &egui::Context, id: u64) {
        let Some(session) = self.session.value.clone() else {
            return;
        };
        let (remote, dest, cancel, pause) = {
            let jobs = self.downloads.jobs.lock().unwrap();
            let Some(job) = jobs.iter().find(|j| j.id == id) else {
                return;
            };
            if job.started {
                return;
            }
            (
                job.remote.clone(),
                job.dest.clone(),
                job.cancel.clone(),
                job.pause.clone(),
            )
        };
        let settings = self.settings.current.clone();
        let gate = self.downloads.gate.clone();
        let jobs = self.downloads.jobs.clone();
        if let Ok(mut jobs) = jobs.lock() {
            if let Some(job) = find_job_mut(&mut jobs, id) {
                job.started = true;
                job.waiting = true;
                job.cancelled = false;
                job.error = None;
                job.reset_speed();
            }
        }
        pause.store(false, std::sync::atomic::Ordering::Relaxed);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            acquire(&gate, settings.concurrency.max(1) as usize);
            // Downloads de pasta gravam em subdiretórios que podem não existir.
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(mut jobs) = jobs.lock() {
                if let Some(job) = find_job_mut(&mut jobs, id) {
                    job.waiting = false;
                }
            }
            ctx.request_repaint();

            let result = (|| -> Result<(), String> {
                let (_, client) = session_client(session)?;
                let mut report = |done: u64, total: u64| {
                    if let Ok(mut jobs) = jobs.lock() {
                        apply_job_progress(&mut jobs, id, done, total);
                    }
                    ctx.request_repaint();
                };
                let mut result;
                if settings.threads > 1 {
                    let cb: &(dyn Fn(u64, u64) + Send + Sync) = &report;
                    result = client.download_parallel(ParallelSpec {
                        path: &remote,
                        dest: &dest,
                        ranges: settings.threads,
                        progress: cb,
                        cancel: &cancel,
                        pause: &pause,
                    });
                    if matches!(result, Err(cloud::Error::RangeIgnored)) {
                        cloud::clear_parallel_parts(&dest);
                        result = client.download(&remote, &dest, &mut report, &cancel, &pause);
                    }
                } else {
                    result = client.download(&remote, &dest, &mut report, &cancel, &pause);
                }
                match result {
                    Ok(_) => Ok(()),
                    Err(cloud::Error::Cancelled) => Err("__cancelled__".to_owned()),
                    Err(e) => Err(e.to_string()),
                }
            })();

            release(&gate);
            if let Ok(mut jobs) = jobs.lock() {
                finish_job(&mut jobs, id, result);
            }
            ctx.request_repaint();
        });
    }
}
