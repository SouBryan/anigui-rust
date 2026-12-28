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

#[test]
fn o_fim_do_job_separa_pronto_cancelado_e_erro() {
    let novo = |nome: &str| {
        let mut job = new_job(nome.to_owned(), nome.to_owned(), nome.into(), 10);
        job.started = true;
        job
    };
    let mut jobs = vec![novo("a"), novo("b"), novo("c")];
    let ids: Vec<u64> = jobs.iter().map(|j| j.id).collect();
    jobs[1]
        .pause
        .store(true, std::sync::atomic::Ordering::Relaxed);

    finish_job(&mut jobs, ids[0], Ok(()));
    finish_job(&mut jobs, ids[1], Err("__cancelled__".to_owned()));
    finish_job(&mut jobs, ids[2], Err("HTTP 500".to_owned()));

    assert!(jobs.iter().all(|j| !j.started && !j.is_active()));
    assert!(jobs[0].finished);
    assert_eq!(jobs[0].done, jobs[0].total);
    assert!(jobs[1].cancelled);
    assert!(jobs[1].error.is_none());
    assert!(!jobs[1].pause.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(jobs[2].error.as_deref(), Some("HTTP 500"));
}

#[test]
fn o_formato_da_fila_em_disco_nao_muda() {
    let texto =
        r#"[{"name":"ep.mkv","remote":"Animes/ep.mkv","dest":"/d/ep.mkv","done":3,"total":9}]"#;
    let itens: Vec<QueueItem> = serde_json::from_str(texto).unwrap();
    assert_eq!(serde_json::to_string(&itens).unwrap(), texto);
}
