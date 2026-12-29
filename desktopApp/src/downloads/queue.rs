//! Os downloads da fila e as regras que mudam o estado deles.

use crate::cloud;
use crate::downloads::destination::{already_downloaded, same_dest, unique_dest_with};
use crate::library::files::{Layout, local_rel, safe_name};
use std::sync::{Arc, Mutex};

static NEXT_JOB_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Número de um download novo, único enquanto o app roda.
fn next_job_id() -> u64 {
    NEXT_JOB_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Um download da fila, com o progresso e as bandeiras de pausar e cancelar.
#[derive(Clone)]
pub(crate) struct Job {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) remote: String,
    pub(crate) dest: std::path::PathBuf,
    pub(crate) done: u64,
    pub(crate) total: u64,
    pub(crate) speed_bps: f64,
    pub(crate) speed_last_done: Option<u64>,
    pub(crate) speed_sample_at: Option<std::time::Instant>,
    pub(crate) speed_accum_bytes: u64,
    pub(crate) error: Option<String>,
    pub(crate) waiting: bool,
    pub(crate) cancelled: bool,
    pub(crate) started: bool,
    pub(crate) finished: bool,
    pub(crate) cancel: Arc<std::sync::atomic::AtomicBool>,
    pub(crate) pause: Arc<std::sync::atomic::AtomicBool>,
}

impl Job {
    /// Ainda não terminou, não foi cancelado e não falhou.
    pub(crate) fn is_active(&self) -> bool {
        !self.finished && !self.cancelled && self.error.is_none()
    }

    /// Zera a medida de velocidade.
    pub(crate) fn reset_speed(&mut self) {
        self.speed_bps = 0.0;
        self.speed_last_done = None;
        self.speed_sample_at = None;
        self.speed_accum_bytes = 0;
    }

    /// Calcula velocidade real a partir dos bytes baixados desde a amostra anterior.
    /// A primeira amostra da sessão apenas ancora o offset (evita pico falso ao retomar).
    fn record_progress(&mut self, done: u64, total: u64, now: std::time::Instant) {
        self.done = done;
        self.total = total;
        let Some(prev) = self.speed_last_done else {
            self.speed_last_done = Some(done);
            self.speed_sample_at = Some(now);
            self.speed_accum_bytes = 0;
            return;
        };
        let delta = done.saturating_sub(prev);
        self.speed_last_done = Some(done);
        self.speed_accum_bytes += delta;
        let Some(since) = self.speed_sample_at else {
            self.speed_sample_at = Some(now);
            return;
        };
        let dt = now.saturating_duration_since(since).as_secs_f64();
        if dt >= 0.4 {
            let instant = self.speed_accum_bytes as f64 / dt;
            self.speed_bps = if self.speed_bps <= 0.0 {
                instant
            } else {
                self.speed_bps * 0.65 + instant * 0.35
            };
            self.speed_sample_at = Some(now);
            self.speed_accum_bytes = 0;
        }
    }
}

/// Por que um download parou antes do fim.
#[derive(Debug)]
pub(crate) enum JobError {
    /// Cancelado pelo usuário: sai da fila sem mostrar erro.
    Cancelled,
    Failed(String),
}

impl From<cloud::Error> for JobError {
    fn from(e: cloud::Error) -> Self {
        match e {
            cloud::Error::Cancelled => JobError::Cancelled,
            e => JobError::Failed(e.to_string()),
        }
    }
}

/// A fila, dividida entre a tela e as threads.
pub(crate) type Jobs = Arc<Mutex<Vec<Job>>>;

/// Download novo, esperando a vez.
pub(crate) fn new_job(remote: String, name: String, dest: std::path::PathBuf, size: i64) -> Job {
    Job {
        id: next_job_id(),
        name,
        remote,
        dest,
        done: 0,
        total: size.max(0) as u64,
        speed_bps: 0.0,
        speed_last_done: None,
        speed_sample_at: None,
        speed_accum_bytes: 0,
        error: None,
        waiting: true,
        cancelled: false,
        started: false,
        finished: false,
        cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        pause: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    }
}

/// Download que já existia, pausado e fora da espera: só roda quando alguém manda retomar.
pub(crate) fn paused_job(
    remote: String,
    name: String,
    dest: std::path::PathBuf,
    done: u64,
    total: u64,
) -> Job {
    Job {
        done,
        total,
        waiting: false,
        pause: Arc::new(std::sync::atomic::AtomicBool::new(true)),
        ..new_job(remote, name, dest, 0)
    }
}

pub(crate) fn find_job_mut(jobs: &mut [Job], id: u64) -> Option<&mut Job> {
    jobs.iter_mut().find(|j| j.id == id)
}

/// Tira da fila o que terminou, foi cancelado ou falhou.
pub(crate) fn clear_done_jobs(jobs: &mut Vec<Job>) {
    jobs.retain(|j| j.is_active());
}

/// Anota o progresso de um download.
pub(crate) fn apply_job_progress(jobs: &mut [Job], id: u64, done: u64, total: u64) {
    if let Some(job) = find_job_mut(jobs, id) {
        job.record_progress(done, total, std::time::Instant::now());
    }
}

/// Marca como um download acabou: pronto, cancelado ou com erro.
pub(crate) fn finish_job(jobs: &mut [Job], id: u64, result: Result<(), JobError>) {
    if let Some(job) = find_job_mut(jobs, id) {
        job.started = false;
        job.reset_speed();
        match result {
            Ok(()) => {
                job.done = job.total;
                job.finished = true;
            }
            Err(JobError::Cancelled) => {
                job.cancelled = true;
                job.pause.store(false, std::sync::atomic::Ordering::Relaxed);
            }
            Err(JobError::Failed(e)) => job.error = Some(e),
        }
    }
}

/// Enfileira na subpasta que o `layout` manda, criada quando o job começa.
/// Reserva destino único considerando disco, fila ativa e parciais órfãos.
/// Ignora se o mesmo `remote` já estiver ativo na fila.
pub(crate) fn enqueue_download(
    jobs: &mut Vec<Job>,
    dir: &std::path::Path,
    layout: Layout,
    remote: String,
    name: String,
    size: i64,
) -> bool {
    if jobs.iter().any(|j| j.is_active() && j.remote == remote) {
        return false;
    }
    let reserved: Vec<std::path::PathBuf> = jobs
        .iter()
        .filter(|j| j.is_active())
        .map(|j| j.dest.clone())
        .collect();
    let dest = unique_dest_with(
        &dir.join(layout.file_dir(&remote)),
        &safe_name(&name),
        &reserved,
        Some(&remote),
    );
    jobs.push(new_job(remote, name, dest, size));
    true
}

/// Enfileira os arquivos de uma pasta baixada inteira (`root` na nuvem).
pub(crate) fn enqueue_plan_files(
    jobs: &mut Vec<Job>,
    dir: &std::path::Path,
    layout: Layout,
    root: &str,
    files: Vec<(String, String, i64)>,
) {
    let base = dir.join(layout.folder_dir(root));
    let mut reserved: Vec<std::path::PathBuf> = jobs
        .iter()
        .filter(|j| j.is_active())
        .map(|j| j.dest.clone())
        .collect();
    for (remote, rel, size) in files {
        if jobs.iter().any(|j| j.is_active() && j.remote == remote) {
            continue;
        }
        let leaf = rel.rsplit('/').next().unwrap_or(&rel).to_owned();
        if layout == Layout::Anime {
            // Baixar uma letra inteira ainda separa por anime; fora do índice vale a pasta baixada.
            let indexed = remote.split('/').any(|p| p.starts_with("Letra "));
            let parent = if indexed {
                dir.join(layout.file_dir(&remote))
            } else {
                base.clone()
            };
            let name = safe_name(&leaf);
            if already_downloaded(&parent, &name, size) {
                continue;
            }
            let dest = unique_dest_with(&parent, &name, &reserved, Some(&remote));
            reserved.push(dest.clone());
            jobs.push(new_job(remote, leaf, dest, size));
            continue;
        }
        let raw_dest = base.join(local_rel(&rel));
        if raw_dest.exists() {
            continue;
        }
        let dest = if reserved.iter().any(|p| same_dest(p, &raw_dest)) {
            let parent = raw_dest.parent().unwrap_or(&base);
            let leaf = raw_dest
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("arquivo");
            unique_dest_with(parent, leaf, &reserved, Some(&remote))
        } else {
            raw_dest
        };
        reserved.push(dest.clone());
        jobs.push(new_job(remote, leaf, dest, size));
    }
}

#[cfg(test)]
mod tests;
