use super::*;
use crate::downloads::queue::new_job;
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
fn sair_da_conta_interrompe_os_downloads_e_os_deixa_pausados() {
    let mut baixando = rodando("baixando");
    baixando.done = 40;
    let thread = (baixando.id, baixando.cancel.clone());
    let cancelando = rodando("cancelando");
    cancelando.cancel.store(true, Ordering::Relaxed);
    let mut concluido = trabalho("concluido");
    concluido.finished = true;
    let estado = fila(vec![baixando, trabalho("espera"), cancelando, concluido]);

    estado.stop_all();

    assert!(thread.1.load(Ordering::Relaxed), "a thread recebe o sinal");
    let fila = estado.snapshot();
    for job in &fila[..2] {
        assert!(job.is_active() && !job.started && !job.waiting);
        assert!(job.pause.load(Ordering::Relaxed), "espera o retomar");
        assert!(!job.cancel.load(Ordering::Relaxed), "e consegue retomar");
    }
    assert_eq!(fila[0].done, 40, "retoma de onde parou");
    assert_ne!(
        fila[0].id, thread.0,
        "a thread antiga não mexe no download que ficou"
    );
    assert!(fila[2].cancelled, "o que já ia ser cancelado não volta");
    assert!(fila[3].finished);
}

#[test]
fn download_cancelado_sai_da_fila_gravada_antes_de_a_thread_parar() {
    let cancelado = rodando("cancelado");
    let id = cancelado.id;
    let estado = fila(vec![cancelado, rodando("segue")]);

    estado.cancel_started(id);

    // A thread ainda não parou, mas fechar o app agora não pode trazer o download de volta.
    let nomes: Vec<String> = estado.items_to_save().into_iter().map(|i| i.name).collect();
    assert_eq!(nomes, ["segue"]);

    estado.cancel_all();
    assert!(estado.items_to_save().is_empty());
}
