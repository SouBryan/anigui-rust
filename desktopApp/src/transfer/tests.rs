
use super::*;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn job(id: u64, done: u64, total: u64) -> Job {
    Job {
        id,
        name: format!("anime - {id:02}.mkv"),
        remote: "https://x/a.mkv".to_owned(),
        dest: std::path::PathBuf::from("a.mkv"),
        done,
        total,
        speed_bps: 0.0,
        speed_last_done: None,
        speed_sample_at: None,
        speed_accum_bytes: 0,
        error: None,
        waiting: false,
        cancelled: false,
        started: false,
        finished: false,
        cancel: Arc::new(AtomicBool::new(false)),
        pause: Arc::new(AtomicBool::new(false)),
    }
}

#[test]
fn a_porcentagem_nao_divide_por_zero_e_para_no_total() {
    assert_eq!(job_pct(0, 0), 0);
    assert_eq!(job_pct(50, 200), 25);
    assert_eq!(
        job_pct(300, 200),
        100,
        "done maior que total não passa de 100%"
    );
    assert_eq!(job_pct(2, 3), 67);
}

#[test]
fn a_barra_vai_de_zero_a_um() {
    assert_eq!(bar_frac(734003200, 1468006400), 0.5);
    assert_eq!(bar_frac(0, 0), 0.0);
    assert_eq!(bar_frac(900, 900), 1.0);
    assert_eq!(bar_frac(1000, 900), 1.0);
}

#[test]
fn o_estado_do_cartao_vem_na_ordem_que_importa() {
    let mut j = job(1, 10, 100);

    assert_eq!(job_status(&j, false).0, "Pausado", "ainda não começou");

    j.started = true;
    let (label, cor, cor_barra) = job_status(&j, false);
    assert_eq!(label, "10%");
    assert_eq!((cor, cor_barra), (MUTED(), PRIMARY()));

    assert_eq!(
        job_status(&j, true).0,
        "Pausado",
        "pausado ganha do progresso"
    );

    j.waiting = true;
    assert_eq!(job_status(&j, false).0, "Na fila", "esperando vaga");

    j.waiting = false;
    j.finished = true;
    assert_eq!(job_status(&j, false).0, "Concluído");
    assert_eq!(job_status(&j, false).1, SUCCESS());

    j.error = Some("conexão caiu no meio do arquivo".to_owned());
    let (label, cor, _) = job_status(&j, false);
    assert!(label.starts_with("Erro: "), "erro ganha de concluído");
    assert_eq!(cor, DESTRUCTIVE());

    j.cancelled = true;
    assert_eq!(
        job_status(&j, false).0,
        "Cancelado",
        "cancelado ganha de tudo"
    );
}

#[test]
fn o_detalhe_mostra_tamanho_e_so_a_velocidade_quando_baixa() {
    let mut j = job(1, 734003200, 1468006400);
    j.speed_bps = 5.0 * 1024.0 * 1024.0;

    assert_eq!(
        job_detail(&j, true),
        format!("700 MB / 1.4 GB · {}", format_speed(j.speed_bps))
    );
    assert_eq!(
        job_detail(&j, false),
        "700 MB / 1.4 GB",
        "parado não mostra velocidade"
    );

    let mut sem_total = job(2, 1048576, 0);
    sem_total.speed_bps = 1024.0 * 1024.0;
    assert_eq!(
        job_detail(&sem_total, true),
        format!("1.0 MB · {}", format_speed(sem_total.speed_bps))
    );
    assert_eq!(job_detail(&sem_total, false), "");
}

#[test]
fn a_fila_mede_o_que_ocupa_e_quanto_pode_rolar() {
    assert_eq!(list_total_h(4), 4.0 * (CARD_H + GAP) - GAP);
    assert_eq!(list_total_h(1), CARD_H);

    assert_eq!(
        max_scroll(500.0, 700.0),
        0.0,
        "fila menor que a lista não rola"
    );
    assert_eq!(max_scroll(700.0, 500.0), 200.0);

    let lista = Rect::from_min_size(pos2(10.0, 100.0), vec2(300.0, 400.0));
    let primeiro = card_rect(lista, 0, 0.0);
    let segundo = card_rect(lista, 1, 0.0);
    assert_eq!(primeiro.top(), 100.0);
    assert_eq!(
        segundo.top() - primeiro.top(),
        CARD_H + GAP,
        "o respiro entre cartões"
    );
    assert_eq!(
        card_rect(lista, 1, 30.0).top(),
        segundo.top() - 30.0,
        "a rolagem sobe o cartão"
    );
}
