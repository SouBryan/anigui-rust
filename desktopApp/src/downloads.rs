//! Fila de downloads, medição de velocidade, persistência de favoritos e cache LRU de capas.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};

use serde::{Deserialize, Serialize};

use crate::media::{Layout, local_rel, safe_name};
use crate::{anitsu, vault};

static NEXT_JOB_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn next_job_id() -> u64 {
    NEXT_JOB_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone)]
pub struct Job {
    pub id: u64,
    pub name: String,
    pub remote: String,
    pub dest: std::path::PathBuf,
    pub done: u64,
    pub total: u64,
    pub speed_bps: f64,
    pub speed_last_done: Option<u64>,
    pub speed_sample_at: Option<std::time::Instant>,
    pub speed_accum_bytes: u64,
    pub error: Option<String>,
    pub waiting: bool,
    pub cancelled: bool,
    pub started: bool,
    pub finished: bool,
    pub cancel: Arc<std::sync::atomic::AtomicBool>,
    pub pause: Arc<std::sync::atomic::AtomicBool>,
}

impl Job {
    pub fn is_active(&self) -> bool {
        !self.finished && !self.cancelled && self.error.is_none()
    }

    pub fn reset_speed(&mut self) {
        self.speed_bps = 0.0;
        self.speed_last_done = None;
        self.speed_sample_at = None;
        self.speed_accum_bytes = 0;
    }

    /// Calcula velocidade real a partir dos bytes baixados desde a amostra anterior.
    /// A primeira amostra da sessão apenas ancora o offset (evita pico falso ao retomar).
    pub fn record_progress(&mut self, done: u64, total: u64, now: std::time::Instant) {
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

#[derive(Serialize, Deserialize)]
pub struct QueueItem {
    pub name: String,
    pub remote: String,
    pub dest: String,
    pub done: u64,
    pub total: u64,
}

pub type Jobs = Arc<Mutex<Vec<Job>>>;
pub type Gate = Arc<(Mutex<usize>, Condvar)>;

pub const COVER_BUDGET: u64 = 64 * 1024 * 1024;

struct CoverEntry<T> {
    tex: Option<T>,
    weight: u64,
    last: std::cell::Cell<u64>,
}

pub struct CoverCache<T> {
    map: HashMap<i64, CoverEntry<T>>,
    clock: std::cell::Cell<u64>,
    total: u64,
    budget: u64,
}

impl<T> CoverCache<T> {
    pub fn new(budget: u64) -> Self {
        Self {
            map: HashMap::new(),
            clock: std::cell::Cell::new(0),
            total: 0,
            budget,
        }
    }

    fn tick(&self) -> u64 {
        let next = self.clock.get() + 1;
        self.clock.set(next);
        next
    }

    pub fn contains(&self, id: i64) -> bool {
        self.map.contains_key(&id)
    }

    pub fn pending_count(&self) -> usize {
        self.map.values().filter(|e| e.tex.is_none()).count()
    }

    pub fn has_pending(&self) -> bool {
        self.map.values().any(|e| e.tex.is_none())
    }

    pub fn insert_pending(&mut self, id: i64) {
        let now = self.tick();
        if let Some(old) = self.map.insert(
            id,
            CoverEntry {
                tex: None,
                weight: 0,
                last: std::cell::Cell::new(now),
            },
        ) {
            self.total = self.total.saturating_sub(old.weight);
        }
    }

    pub fn insert_loaded(&mut self, id: i64, tex: T, weight: u64) {
        let now = self.tick();
        if let Some(old) = self.map.insert(
            id,
            CoverEntry {
                tex: Some(tex),
                weight,
                last: std::cell::Cell::new(now),
            },
        ) {
            self.total = self.total.saturating_sub(old.weight);
        }
        self.total += weight;
        while self.total > self.budget {
            let victim = self
                .map
                .iter()
                .filter(|(k, e)| **k != id && e.tex.is_some())
                .min_by_key(|(_, e)| e.last.get())
                .map(|(k, _)| *k);
            let Some(victim) = victim else { break };
            if let Some(removed) = self.map.remove(&victim) {
                self.total = self.total.saturating_sub(removed.weight);
            }
        }
    }

    pub fn remove(&mut self, id: i64) {
        if let Some(removed) = self.map.remove(&id) {
            self.total = self.total.saturating_sub(removed.weight);
        }
    }

    pub fn get(&self, id: i64) -> Option<&T> {
        let e = self.map.get(&id)?;
        e.last.set(self.tick());
        e.tex.as_ref()
    }
}

pub fn queue_file() -> std::path::PathBuf {
    vault::data_dir().join("queue.json")
}

pub fn load_queue(dir: &std::path::Path, layout: Layout) -> Vec<Job> {
    let Ok(raw) = std::fs::read_to_string(queue_file()) else {
        return Vec::new();
    };
    let items: Vec<QueueItem> = serde_json::from_str(&raw).unwrap_or_default();
    dedup_loaded_queue(dir, layout, items)
}

pub fn dedup_loaded_queue(
    dir: &std::path::Path,
    layout: Layout,
    items: Vec<QueueItem>,
) -> Vec<Job> {
    let mut out = Vec::new();
    let mut reserved: Vec<std::path::PathBuf> = Vec::new();
    for i in items {
        // Destino já completo não volta para a fila.
        if std::path::Path::new(&i.dest).exists() {
            continue;
        }
        let mut dest = queue_dest(dir, layout, &i);
        if dest.exists() || reserved.iter().any(|p| same_dest(p, &dest)) {
            let parent = dest.parent().unwrap_or(dir);
            let leaf = dest
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("arquivo");
            dest = unique_dest_with(parent, leaf, &reserved, false);
        }
        reserved.push(dest.clone());
        out.push(Job {
            id: next_job_id(),
            name: i.name,
            remote: i.remote,
            dest,
            done: i.done,
            total: i.total,
            speed_bps: 0.0,
            speed_last_done: None,
            speed_sample_at: None,
            speed_accum_bytes: 0,
            error: None,
            waiting: false,
            cancelled: false,
            started: false,
            finished: false,
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            pause: Arc::new(std::sync::atomic::AtomicBool::new(true)),
        });
    }
    out
}

/// Destino de um job salvo em disco: reaproveita se ainda está dentro da pasta de downloads
/// e sem `..`; senão refaz pela regra segura, na pasta do `layout` (fila pode ser editada à mão).
pub fn queue_dest(dir: &std::path::Path, layout: Layout, i: &QueueItem) -> std::path::PathBuf {
    let old = std::path::Path::new(&i.dest);
    let inside = old.starts_with(dir)
        && !old
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
    match old.file_name().and_then(|n| n.to_str()) {
        Some(leaf) if inside && safe_name(leaf) == leaf => old.to_path_buf(),
        _ => dir
            .join(layout.file_dir(&i.remote))
            .join(safe_name(&i.name)),
    }
}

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

pub fn same_dest(a: &std::path::Path, b: &std::path::Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    }
    #[cfg(not(target_os = "windows"))]
    {
        a == b
    }
}

pub fn dest_taken(
    candidate: &std::path::Path,
    reserved: &[std::path::PathBuf],
    check_partials: bool,
) -> bool {
    candidate.exists()
        || (check_partials && anitsu::has_partial_files(candidate))
        || reserved.iter().any(|p| same_dest(p, candidate))
}

pub fn unique_dest_with(
    dir: &std::path::Path,
    name: &str,
    reserved: &[std::path::PathBuf],
    check_partials: bool,
) -> std::path::PathBuf {
    let candidate = dir.join(name);
    if !dest_taken(&candidate, reserved, check_partials) {
        return candidate;
    }
    let path = std::path::Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("arquivo");
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for n in 1..1000 {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !dest_taken(&candidate, reserved, check_partials) {
            return candidate;
        }
    }
    candidate
}

pub fn favorites_file() -> std::path::PathBuf {
    vault::data_dir().join("favorites.json")
}

pub fn load_favorites() -> Vec<String> {
    load_favorites_from(&favorites_file())
}

pub fn load_favorites_from(path: &std::path::Path) -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let list: Vec<String> = serde_json::from_str(&raw).unwrap_or_default();
    let mut out = Vec::new();
    for item in list {
        if !item.is_empty() && !out.iter().any(|existing| existing == &item) {
            out.push(item);
        }
    }
    out
}

pub fn save_favorites(favorites: &[String]) -> Result<(), String> {
    save_favorites_to(&favorites_file(), favorites)
}

pub fn save_favorites_to(path: &std::path::Path, favorites: &[String]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("criar {dir:?}: {e}"))?;
    }
    let text = serde_json::to_string_pretty(favorites).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("gravar favoritos: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("trocar favoritos: {e}"))
}

pub fn format_speed(bytes_per_sec: f64) -> String {
    if !bytes_per_sec.is_finite() || bytes_per_sec <= 0.0 {
        return "0 KB/s (0.0 Mbps)".to_owned();
    }
    let mbps = (bytes_per_sec * 8.0) / 1_000_000.0;
    if bytes_per_sec >= 1_048_576.0 {
        format!("{:.1} MB/s ({mbps:.1} Mbps)", bytes_per_sec / 1_048_576.0)
    } else {
        format!("{:.0} KB/s ({mbps:.1} Mbps)", bytes_per_sec / 1024.0)
    }
}

pub fn new_job(remote: String, name: String, dest: std::path::PathBuf, size: i64) -> Job {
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

/// Estado da fila de downloads: os trabalhos, o portão de concorrência entre eles, a rolagem do
/// painel e o mapeamento de pasta que vira fila em lote.
pub struct DownloadsState {
    pub jobs: Jobs,
    pub gate: Gate,
    /// Rolagem do painel de transferências.
    pub scroll: f32,
    /// Pasta sendo mapeada para baixar em lote, com quantos itens já foram vistos.
    pub plan: Option<String>,
    pub plan_seen: Arc<std::sync::atomic::AtomicUsize>,
    /// Confirmação pendente de "baixar a pasta inteira".
    pub confirm: Option<(String, String)>,
}

impl DownloadsState {
    /// Fila vazia no modo demo, senão a que ficou em disco.
    pub fn new(demo: bool, dir: &std::path::Path, layout: Layout) -> Self {
        Self {
            jobs: Arc::new(Mutex::new(if demo {
                Vec::new()
            } else {
                load_queue(dir, layout)
            })),
            gate: Arc::new((Mutex::new(0), Condvar::new())),
            scroll: 0.0,
            plan: None,
            plan_seen: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            confirm: None,
        }
    }

    /// Cópia da fila para desenhar sem segurar o cadeado.
    pub fn snapshot(&self) -> Vec<Job> {
        self.jobs.lock().map(|j| j.clone()).unwrap_or_default()
    }

    /// A fila está vazia (o painel mostra o convite em vez dos cartões).
    pub fn is_empty(&self) -> bool {
        self.jobs.lock().map(|j| j.is_empty()).unwrap_or(true)
    }

    /// Algum download rodando agora (para habilitar pausar e cancelar).
    pub fn any_active(&self) -> bool {
        self.snapshot().iter().any(|j| j.started && j.is_active())
    }

    /// Algum download da fila está pausado, o que faz o botão virar "Retomar fila". Conta também
    /// quem ainda não começou: a fila restaurada do disco chega toda pausada, esperando o retomar.
    pub fn any_paused(&self) -> bool {
        self.snapshot()
            .iter()
            .any(|j| j.is_active() && j.pause.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Tem alguém concluído ou cancelado na fila, para habilitar o "limpar".
    pub fn has_done(&self) -> bool {
        self.snapshot().iter().any(|j| !j.is_active())
    }

    /// Tira da fila o que já terminou (concluído, cancelado ou com erro).
    pub fn clean_done(&self) {
        if let Ok(mut jobs) = self.jobs.lock() {
            clear_done_jobs(&mut jobs);
        }
    }

    /// Pausa ou retoma tudo o que ainda vai baixar, inclusive quem espera a vez: parar a fila
    /// impede que os próximos comecem, e retomar é o que faz a fila restaurada do disco andar.
    /// Concluído, cancelado e com erro ficam fora, porque não há download para interromper.
    pub fn pause_all(&self, pause: bool) {
        if let Ok(mut jobs) = self.jobs.lock() {
            for job in jobs.iter_mut() {
                if job.is_active() {
                    job.pause.store(pause, std::sync::atomic::Ordering::Relaxed);
                    job.reset_speed();
                }
            }
        }
    }

    /// Cancela tudo o que ainda vai baixar: quem já começou recebe o sinal no meio do download,
    /// quem esperava sai da fila. O que terminou ou falhou fica como está, para o "limpar" tirar.
    pub fn cancel_all(&self) {
        if let Ok(mut jobs) = self.jobs.lock() {
            for job in jobs.iter_mut() {
                if !job.is_active() {
                    continue;
                }
                if job.started {
                    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                } else {
                    job.cancelled = true;
                }
            }
        }
    }

    /// Alterna a pausa de um download que já está rodando.
    pub fn toggle_pause(&self, id: u64, paused: bool) {
        if let Ok(mut jobs) = self.jobs.lock()
            && let Some(job) = find_job_mut(&mut jobs, id)
        {
            job.pause
                .store(!paused, std::sync::atomic::Ordering::Relaxed);
            job.reset_speed();
        }
    }

    /// Cancela um download que já começou.
    pub fn cancel_started(&self, id: u64) {
        if let Ok(mut jobs) = self.jobs.lock()
            && let Some(job) = find_job_mut(&mut jobs, id)
        {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Marca como cancelado o que ainda não começou (não há download para interromper).
    pub fn mark_cancelled(&self, ids: &[u64]) {
        if let Ok(mut jobs) = self.jobs.lock() {
            for id in ids {
                if let Some(job) = find_job_mut(&mut jobs, *id) {
                    job.cancelled = true;
                }
            }
        }
    }

    /// Grava a fila em disco, só com o que ainda vai baixar.
    pub fn save_queue(&self) {
        let items: Vec<QueueItem> = self
            .jobs
            .lock()
            .map(|jobs| {
                jobs.iter()
                    .filter(|j| j.is_active())
                    .map(|j| QueueItem {
                        name: j.name.clone(),
                        remote: j.remote.clone(),
                        dest: j.dest.display().to_string(),
                        done: j.done,
                        total: j.total,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let file = queue_file();
        if items.is_empty() {
            let _ = std::fs::remove_file(file);
            return;
        }
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(&items) {
            let _ = std::fs::write(file, text);
        }
    }
}

pub fn find_job_mut(jobs: &mut [Job], id: u64) -> Option<&mut Job> {
    jobs.iter_mut().find(|j| j.id == id)
}

pub fn clear_done_jobs(jobs: &mut Vec<Job>) {
    jobs.retain(|j| j.is_active());
}

pub fn apply_job_progress(jobs: &mut [Job], id: u64, done: u64, total: u64) {
    if let Some(job) = find_job_mut(jobs, id) {
        job.record_progress(done, total, std::time::Instant::now());
    }
}

pub fn finish_job(jobs: &mut [Job], id: u64, result: Result<(), String>) {
    if let Some(job) = find_job_mut(jobs, id) {
        job.started = false;
        job.reset_speed();
        match result {
            Ok(()) => {
                job.done = job.total;
                job.finished = true;
            }
            Err(e) if e == "__cancelled__" => {
                job.cancelled = true;
                job.pause.store(false, std::sync::atomic::Ordering::Relaxed);
            }
            Err(e) => job.error = Some(e),
        }
    }
}

/// Enfileira na subpasta que o `layout` manda, criada quando o job começa.
/// Reserva destino único considerando disco, fila ativa e parciais órfãos.
/// Ignora se o mesmo `remote` já estiver ativo na fila.
pub fn enqueue_download(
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
        true,
    );
    jobs.push(new_job(remote, name, dest, size));
    true
}

/// O arquivo já foi baixado em `dir`, com o próprio nome ou com o ` (n)` do `unique_dest_with`?
/// Temporadas juntas repetem nome (`01.mkv`), então só o tamanho diz se é o mesmo episódio.
fn already_downloaded(dir: &std::path::Path, name: &str, size: i64) -> bool {
    let path = std::path::Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("arquivo");
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let same = |file: std::path::PathBuf| {
        std::fs::metadata(file).is_ok_and(|m| size <= 0 || m.len() == size as u64)
    };
    same(dir.join(name)) || (1..100).any(|n| same(dir.join(format!("{stem} ({n}){ext}"))))
}

/// Enfileira os arquivos de uma pasta baixada inteira (`root` na nuvem).
pub fn enqueue_plan_files(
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
            let dest = unique_dest_with(&parent, &name, &reserved, true);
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
            unique_dest_with(parent, leaf, &reserved, true)
        } else {
            raw_dest
        };
        reserved.push(dest.clone());
        jobs.push(new_job(remote, leaf, dest, size));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn fila(jobs: Vec<Job>) -> DownloadsState {
        DownloadsState {
            jobs: Arc::new(Mutex::new(jobs)),
            gate: Arc::new((Mutex::new(0), Condvar::new())),
            scroll: 0.0,
            plan: None,
            plan_seen: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            confirm: None,
        }
    }

    fn trabalho(nome: &str) -> Job {
        new_job(
            format!("https://x/{nome}.mkv"),
            nome.to_owned(),
            std::path::PathBuf::from(format!("{nome}.mkv")),
            100,
        )
    }

    fn rodando(nome: &str) -> Job {
        let mut j = trabalho(nome);
        j.started = true;
        j.waiting = false;
        j
    }

    #[test]
    fn a_fila_restaurada_do_disco_chega_pausada_e_o_botao_oferece_retomar() {
        // É como `load_queue` monta: nada começou, tudo com pause ligado, esperando o retomar.
        let mut esperando = trabalho("esperando");
        esperando.pause = Arc::new(AtomicBool::new(true));
        let mut outro = trabalho("outro");
        outro.pause = Arc::new(AtomicBool::new(true));
        let estado = fila(vec![esperando, outro]);

        assert!(
            estado.any_paused(),
            "sem isso o botão ficaria em pausar e não faria nada"
        );
        assert!(!estado.any_active(), "nada está rodando ainda");

        estado.pause_all(false);
        assert!(!estado.any_paused(), "retomar libera a fila toda");
        assert!(
            estado
                .snapshot()
                .iter()
                .all(|j| !j.pause.load(Ordering::Relaxed))
        );
    }

    #[test]
    fn pausar_a_fila_para_so_quem_ainda_vai_baixar() {
        let mut concluido = trabalho("concluido");
        concluido.finished = true;
        let mut cancelado = trabalho("cancelado");
        cancelado.cancelled = true;
        let mut com_erro = trabalho("erro");
        com_erro.started = true;
        com_erro.error = Some("conexão caiu".to_owned());
        let mut pausado = rodando("pausado");
        pausado.pause = Arc::new(AtomicBool::new(true));

        let estado = fila(vec![
            rodando("ativo"),
            concluido,
            cancelado,
            com_erro,
            pausado,
            trabalho("esperando"),
        ]);
        assert!(estado.any_paused(), "um começado já estava pausado");
        assert!(estado.any_active());

        estado.pause_all(true);
        let jobs = estado.snapshot();
        assert!(jobs[0].pause.load(Ordering::Relaxed), "o que baixa pausa");
        assert!(!jobs[1].pause.load(Ordering::Relaxed), "concluído não mexe");
        assert!(!jobs[2].pause.load(Ordering::Relaxed), "cancelado não mexe");
        assert!(
            !jobs[3].pause.load(Ordering::Relaxed),
            "quem falhou não mexe"
        );
        assert!(
            jobs[4].pause.load(Ordering::Relaxed),
            "quem já estava pausado continua"
        );
        assert!(
            jobs[5].pause.load(Ordering::Relaxed),
            "quem espera a vez também pausa"
        );
        assert!(estado.any_paused());

        estado.pause_all(false);
        assert!(!estado.any_paused(), "retomar limpa a pausa de todos");
    }

    #[test]
    fn pausar_zera_a_velocidade_medida() {
        let mut j = rodando("ativo");
        j.speed_bps = 5.0 * 1024.0 * 1024.0;
        j.speed_sample_at = Some(std::time::Instant::now());
        let id = j.id;
        let estado = fila(vec![j]);

        estado.toggle_pause(id, false);
        let job = &estado.snapshot()[0];
        assert!(
            job.pause.load(Ordering::Relaxed),
            "estava baixando, clicar pausa"
        );
        assert_eq!(job.speed_bps, 0.0, "velocidade antiga não vale mais");
        assert!(job.speed_sample_at.is_none());

        estado.toggle_pause(id, true);
        assert!(
            !estado.snapshot()[0].pause.load(Ordering::Relaxed),
            "estava pausado, clicar retoma"
        );
    }

    #[test]
    fn cancelar_a_fila_sinaliza_quem_roda_e_tira_quem_espera() {
        let mut concluido = trabalho("concluido");
        concluido.finished = true;
        let mut com_erro = trabalho("erro");
        com_erro.error = Some("404".to_owned());
        let estado = fila(vec![
            rodando("ativo"),
            trabalho("esperando"),
            concluido,
            com_erro,
        ]);

        estado.cancel_all();
        let jobs = estado.snapshot();
        assert!(
            jobs[0].cancel.load(Ordering::Relaxed),
            "quem baixa recebe o sinal"
        );
        assert!(
            !jobs[0].cancelled,
            "ele sai da lista quando a thread terminar"
        );
        assert!(jobs[1].cancelled, "quem esperava sai na hora");
        assert!(!jobs[2].cancelled, "concluído fica como está");
        assert!(
            !jobs[2].cancel.load(Ordering::Relaxed),
            "sinal de cancelamento é só para quem roda"
        );
        assert!(
            !jobs[3].cancelled,
            "quem falhou mantém o erro para o usuário ver"
        );
        assert!(jobs[3].error.is_some());
    }

    #[test]
    fn cancelar_um_so_nao_mexe_nos_outros() {
        let primeiro = rodando("primeiro");
        let segundo = rodando("segundo");
        let (id1, id2) = (primeiro.id, segundo.id);
        let mut esperando = trabalho("esperando");
        esperando.started = false;
        let id3 = esperando.id;
        let estado = fila(vec![primeiro, segundo, esperando]);

        estado.cancel_started(id1);
        estado.mark_cancelled(&[id3]);

        let jobs = estado.snapshot();
        assert!(
            jobs[0].cancel.load(Ordering::Relaxed),
            "só o pedido recebe o sinal"
        );
        assert!(
            !jobs[1].cancel.load(Ordering::Relaxed),
            "o vizinho segue baixando"
        );
        assert!(jobs[2].cancelled, "quem não começou é marcado direto");
        assert!(jobs.iter().all(|j| j.id != id2 || !j.cancelled));
    }

    #[test]
    fn limpar_deixa_so_o_que_ainda_vai_baixar() {
        let mut pronto = trabalho("pronto");
        pronto.finished = true;
        let mut com_erro = trabalho("erro");
        com_erro.error = Some("404".to_owned());
        let estado = fila(vec![
            pronto,
            rodando("ativo"),
            com_erro,
            trabalho("esperando"),
        ]);
        assert!(estado.has_done());

        estado.clean_done();
        let nomes: Vec<String> = estado.snapshot().iter().map(|j| j.name.clone()).collect();
        assert_eq!(nomes, vec!["ativo".to_owned(), "esperando".to_owned()]);
        assert!(!estado.has_done(), "não sobrou nada terminado");
    }
    #[test]
    fn destino_repetido_ganha_sufixo_e_nao_reusa_o_livre() {
        let dir = std::path::Path::new("AniGUI-testes/downloads");
        let ocupado = vec![dir.join("Bocchi - 01.mkv")];
        // Sem nada no disco, o primeiro pedido fica com o nome limpo.
        assert_eq!(
            unique_dest_with(dir, "Naruto - 01.mkv", &[], false),
            dir.join("Naruto - 01.mkv")
        );
        // O mesmo nome já reservado na fila vira " (1)".
        assert_eq!(
            unique_dest_with(dir, "Bocchi - 01.mkv", &ocupado, false),
            dir.join("Bocchi - 01 (1).mkv")
        );
        // Nome sem extensão também ganha sufixo, sem inventar ponto.
        assert_eq!(
            unique_dest_with(dir, "sem-extensao", &[dir.join("sem-extensao")], false),
            dir.join("sem-extensao (1)")
        );
    }

    #[test]
    fn destino_comparado_com_a_fila_respeita_a_regra_da_plataforma() {
        let alto = std::path::Path::new("AniGUI-testes/BOCCHI - 01.MKV");
        let baixo = std::path::Path::new("anigui-testes/bocchi - 01.mkv");
        #[cfg(windows)]
        assert!(
            same_dest(alto, baixo),
            "no Windows o caminho não diferencia caixa"
        );
        #[cfg(not(windows))]
        assert!(
            !same_dest(alto, baixo),
            "fora do Windows a comparação é exata"
        );
    }

    #[test]
    fn destino_na_fila_conta_como_ocupado() {
        let dir = std::path::Path::new("AniGUI-testes/nao-existe");
        let reservado = dir.join("a.mkv");
        assert!(
            dest_taken(&reservado, &[reservado.clone()], false),
            "a própria fila reserva o nome"
        );
        assert!(
            !dest_taken(&dir.join("b.mkv"), &[reservado], false),
            "nome livre passa"
        );
    }

    #[test]
    fn fila_mantem_o_destino_salvo_quando_ele_esta_na_pasta() {
        let dir = std::path::Path::new("C:/AniGUI-testes/downloads");
        let dentro = QueueItem {
            name: "Bocchi - 01.mkv".to_owned(),
            remote: "Animes/Letra B/Bocchi/Bocchi - 01.mkv".to_owned(),
            dest: "C:/AniGUI-testes/downloads/Bocchi - 01.mkv".to_owned(),
            done: 0,
            total: 0,
        };
        assert_eq!(
            queue_dest(dir, Layout::Flat, &dentro),
            std::path::Path::new("C:/AniGUI-testes/downloads/Bocchi - 01.mkv")
        );

        // Destino fora da pasta (ou com nome inseguro) volta para o nome tratado.
        let fora = QueueItem {
            name: "Bocchi - 01.mkv".to_owned(),
            remote: "Animes/Letra B/Bocchi/Bocchi - 01.mkv".to_owned(),
            dest: "C:/outro/lugar.mkv".to_owned(),
            done: 0,
            total: 0,
        };
        assert_eq!(
            queue_dest(dir, Layout::Flat, &fora),
            dir.join("Bocchi - 01.mkv")
        );
    }
}
