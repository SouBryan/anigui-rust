//! A fila compartilhada entre a tela e as threads de download.

use crate::downloads::queue::{Job, Jobs, clear_done_jobs, find_job_mut, paused_job};
use crate::downloads::store::{QueueItem, load_queue, queue_file};
use crate::downloads::worker::Gate;
use crate::library::files::Layout;
use std::sync::{Arc, Condvar, Mutex};

/// Estado da fila de downloads: os trabalhos, o portão de concorrência entre eles, a rolagem do
/// painel e o mapeamento de pasta que vira fila em lote.
pub(crate) struct DownloadsState {
    pub(crate) jobs: Jobs,
    pub(crate) gate: Gate,
    /// Rolagem do painel de transferências.
    pub(crate) scroll: f32,
    /// Pasta sendo mapeada para baixar em lote, com quantos itens já foram vistos.
    pub(crate) plan: Option<String>,
    pub(crate) plan_seen: Arc<std::sync::atomic::AtomicUsize>,
    /// Confirmação pendente de "baixar a pasta inteira".
    pub(crate) confirm: Option<(String, String)>,
}

impl DownloadsState {
    /// Fila vazia no modo demo, senão a que ficou em disco.
    pub(crate) fn new(demo: bool, dir: &std::path::Path, layout: Layout) -> Self {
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
    pub(crate) fn snapshot(&self) -> Vec<Job> {
        self.jobs.lock().map(|j| j.clone()).unwrap_or_default()
    }

    /// A fila está vazia (o painel mostra o convite em vez dos cartões).
    pub(crate) fn is_empty(&self) -> bool {
        self.jobs.lock().map(|j| j.is_empty()).unwrap_or(true)
    }

    /// Algum download rodando agora (para habilitar pausar e cancelar).
    pub(crate) fn any_active(&self) -> bool {
        self.snapshot().iter().any(|j| j.started && j.is_active())
    }

    /// Algum download da fila está pausado, o que faz o botão virar "Retomar fila". Conta também
    /// quem ainda não começou: a fila restaurada do disco chega toda pausada, esperando o retomar.
    pub(crate) fn any_paused(&self) -> bool {
        self.snapshot()
            .iter()
            .any(|j| j.is_active() && j.pause.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Tem alguém concluído ou cancelado na fila, para habilitar o "limpar".
    pub(crate) fn has_done(&self) -> bool {
        self.snapshot().iter().any(|j| !j.is_active())
    }

    /// Tira da fila o que já terminou (concluído, cancelado ou com erro).
    pub(crate) fn clean_done(&self) {
        if let Ok(mut jobs) = self.jobs.lock() {
            clear_done_jobs(&mut jobs);
        }
    }

    /// Pausa ou retoma tudo o que ainda vai baixar, inclusive quem espera a vez: parar a fila
    /// impede que os próximos comecem, e retomar é o que faz a fila restaurada do disco andar.
    /// Concluído, cancelado e com erro ficam fora, porque não há download para interromper.
    pub(crate) fn pause_all(&self, pause: bool) {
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
    pub(crate) fn cancel_all(&self) {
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

    /// Para tudo ao sair da conta: interrompe quem está baixando, porque a thread segue com a sessão
    /// antiga, e deixa um download novo e pausado no lugar, que retoma do mesmo ponto.
    pub(crate) fn stop_all(&self) {
        let Ok(mut jobs) = self.jobs.lock() else {
            return;
        };
        for job in jobs.iter_mut().filter(|j| j.is_active()) {
            // Já ia ser cancelado: não volta para a fila.
            if job.cancel.swap(true, std::sync::atomic::Ordering::Relaxed) {
                job.cancelled = true;
                continue;
            }
            *job = paused_job(
                job.remote.clone(),
                job.name.clone(),
                job.dest.clone(),
                job.done,
                job.total,
            );
        }
    }

    /// Alterna a pausa de um download que já está rodando.
    pub(crate) fn toggle_pause(&self, id: u64, paused: bool) {
        if let Ok(mut jobs) = self.jobs.lock()
            && let Some(job) = find_job_mut(&mut jobs, id)
        {
            job.pause
                .store(!paused, std::sync::atomic::Ordering::Relaxed);
            job.reset_speed();
        }
    }

    /// Cancela um download que já começou.
    pub(crate) fn cancel_started(&self, id: u64) {
        if let Ok(mut jobs) = self.jobs.lock()
            && let Some(job) = find_job_mut(&mut jobs, id)
        {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Marca como cancelado o que ainda não começou (não há download para interromper).
    pub(crate) fn mark_cancelled(&self, ids: &[u64]) {
        if let Ok(mut jobs) = self.jobs.lock() {
            for id in ids {
                if let Some(job) = find_job_mut(&mut jobs, *id) {
                    job.cancelled = true;
                }
            }
        }
    }

    /// O que ainda vai baixar, como fica gravado. Quem já recebeu o cancelar fica fora mesmo com a
    /// thread ainda parando: se o app fechar nesse meio-tempo, ele não pode voltar.
    fn items_to_save(&self) -> Vec<QueueItem> {
        self.jobs
            .lock()
            .map(|jobs| {
                jobs.iter()
                    .filter(|j| {
                        j.is_active() && !j.cancel.load(std::sync::atomic::Ordering::Relaxed)
                    })
                    .map(|j| QueueItem {
                        name: j.name.clone(),
                        remote: j.remote.clone(),
                        dest: j.dest.display().to_string(),
                        done: j.done,
                        total: j.total,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Grava a fila em disco, só com o que ainda vai baixar.
    pub(crate) fn save_queue(&self) {
        let items = self.items_to_save();
        let file = queue_file();
        if items.is_empty() {
            let _ = std::fs::remove_file(file);
            return;
        }
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(&items) {
            let _ = crate::platform::atomic::write(&file, text);
        }
    }
}

#[cfg(test)]
mod tests;
