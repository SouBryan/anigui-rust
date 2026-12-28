use super::*;
use crate::cloud;
use crate::downloads::{QueueItem, clear_done_jobs, dedup_loaded_queue, new_job};
use crate::reader::screen::{clamp_pan, loading_bar_rect, webtoon_layout, webtoon_page_at};
use crate::reader::state::Container;
use crate::reader::{archive, progress};
use crate::test_support::{app_de_teste, playlist_de_teste, serve_ranges};
use crate::ui::format::format_speed;

#[test]
fn aviso_de_estrela_cabe_no_canto_do_explorador() {
    let panel = Rect::from_min_size(pos2(16.0, 16.0), vec2(1000.0, 560.0));
    let card = notice_rect(panel, notice_top(panel), STAR_NOTICE_H);
    assert_eq!(
        card.top(),
        panel.top() + 60.0 + 44.0 + 12.0,
        "abaixo do cabeçalho e da fileira de títulos"
    );
    assert_eq!(card.right(), panel.right() - 16.0);
    assert_eq!(card.width(), STAR_NOTICE_W);

    let (close, star) = star_notice_buttons(card);
    assert!(close.left() >= card.left() && star.right() <= card.right());
    assert!(star.left() >= close.right(), "os botões não se sobrepõem");
    assert!(
        close.bottom() <= card.bottom(),
        "os botões ficam dentro do card"
    );
    assert!(close.top() > card.top() + 46.0, "abaixo do texto");

    // Janela estreita: o cabeçalho dobra para 100 e o card acompanha, sem sair do painel.
    let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 400.0));
    assert_eq!(notice_top(narrow), 100.0 + 44.0 + 12.0);
    let card = notice_rect(narrow, notice_top(narrow), STAR_NOTICE_H);
    assert_eq!(card.right(), narrow.right() - 16.0);
    assert!(card.width() >= 220.0 && card.width() < STAR_NOTICE_W);
}

#[test]
fn aviso_do_acervo_cabe_abaixo_do_da_estrela() {
    let panel = Rect::from_min_size(pos2(16.0, 16.0), vec2(1000.0, 560.0));
    let star = notice_rect(panel, notice_top(panel), STAR_NOTICE_H);
    let top = star.bottom() + NOTICE_GAP;
    let card = notice_rect(panel, top, ACERVO_NOTICE_H);
    assert_eq!(card.left(), star.left(), "mesma coluna");
    assert!(
        card.top() >= star.bottom(),
        "um embaixo do outro, sem encostar"
    );

    let button = acervo_notice_button(card);
    assert!(button.left() >= card.left() && button.right() <= card.right());
    assert!(button.bottom() <= card.bottom());
    // Duas linhas de texto com 14 px cada caem acima do botão.
    assert!(
        card.top() + 30.0 + 14.0 + 14.0 <= button.top(),
        "texto não encosta no botão"
    );
}

#[test]
fn aviso_do_acervo_volta_depois_do_periodo() {
    let now = 1_000_000_000_i64; // data fixa: 14 dias em segundos é o que importa
    let day = 86_400;
    // Nunca dispensado: aparece na primeira abertura.
    assert!(acervo_notice_due(0, "fortnight", now));
    // Uma semana depois do clique, com o período de uma semana, volta; um segundo antes, não.
    assert!(!acervo_notice_due(now - 7 * day + 1, "week", now));
    assert!(acervo_notice_due(now - 7 * day, "week", now));
    // Duas semanas (padrão).
    assert!(!acervo_notice_due(now - 14 * day + 1, "fortnight", now));
    assert!(acervo_notice_due(now - 14 * day, "fortnight", now));
    // Um mês.
    assert!(!acervo_notice_due(now - 30 * day + 1, "month", now));
    assert!(acervo_notice_due(now - 30 * day, "month", now));
    // Valor estranho cai no padrão de duas semanas.
    assert_eq!(acervo_notice_period_secs("nada"), 14 * day);
}

#[test]
fn janela_estreita_empilha_a_fila_embaixo_do_explorador() {
    let (browser, transfer) = layout_rects(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 800.0)));
    assert_eq!((browser.left(), browser.right()), (16.0, 884.0));
    assert_eq!(
        transfer.top(),
        browser.bottom() + 16.0,
        "a fila entra logo abaixo"
    );
    assert_eq!(transfer.bottom(), 784.0);
    assert_eq!((transfer.left(), transfer.right()), (16.0, 884.0));
}

#[test]
fn janela_larga_poe_a_fila_a_direita_com_a_largura_do_painel() {
    let (browser, transfer) =
        layout_rects(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 800.0)));
    assert_eq!(transfer.width(), TRANSFER_PANEL_WIDTH);
    assert_eq!(
        browser.right(),
        transfer.left() - 16.0,
        "16 px entre os dois"
    );
    assert_eq!(
        browser.bottom(),
        784.0,
        "lado a lado, os dois vão até embaixo"
    );
    assert_eq!(transfer.bottom(), 784.0);
}

#[test]
fn entre_960_e_1120_a_fila_encolhe_para_280() {
    let (_, transfer) = layout_rects(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0)));
    assert_eq!(transfer.width(), 280.0);
}

#[test]
fn seasons_sharing_the_anime_folder_do_not_skip_same_name_episodes() {
    let dir = std::env::temp_dir().join(format!("anigui-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let anime = dir.join("Naruto");
    std::fs::create_dir_all(&anime).unwrap();
    // Temporada 1 já baixada, com 3 bytes.
    std::fs::write(anime.join("01.mkv"), b"abc").unwrap();

    let root = "Animes/Letra N/Naruto";
    let plan = || {
        vec![
            (format!("{root}/T1/01.mkv"), "T1/01.mkv".to_owned(), 3),
            (format!("{root}/T2/01.mkv"), "T2/01.mkv".to_owned(), 5),
        ]
    };
    let mut jobs = Vec::new();
    enqueue_plan_files(&mut jobs, &dir, Layout::Anime, root, plan());
    assert_eq!(jobs.len(), 1, "só o que falta");
    assert_eq!(jobs[0].remote, format!("{root}/T2/01.mkv"));
    assert_eq!(jobs[0].dest, anime.join("01 (1).mkv"));

    // Com as duas no disco, baixar de novo não repete nada.
    std::fs::write(anime.join("01 (1).mkv"), b"abcde").unwrap();
    let mut jobs = Vec::new();
    enqueue_plan_files(&mut jobs, &dir, Layout::Anime, root, plan());
    assert!(jobs.is_empty());

    // No modo do acervo cada temporada tem a própria pasta.
    enqueue_plan_files(&mut jobs, &dir, Layout::Acervo, root, plan());
    assert_eq!(jobs[0].dest, anime.join("T1").join("01.mkv"));
    assert_eq!(jobs[1].dest, anime.join("T2").join("01.mkv"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn second_click_right_after_opening_a_folder_asks_to_download_it() {
    assert!(is_folder_double(0.16, true));
    assert!(!is_folder_double(0.16, false));
    // O clique que abriu a pasta chega junto: não pode virar confirmação.
    assert!(!is_folder_double(0.0, true));
    assert!(
        !is_folder_double(0.5, true),
        "fora da janela do duplo clique"
    );
}

#[test]
fn simultaneous_same_name_downloads_get_distinct_dests_and_skip_active_duplicate() {
    let dir = std::env::temp_dir().join(format!("anigui-dest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut jobs = Vec::new();
    assert!(enqueue_download(
        &mut jobs,
        &dir,
        Layout::Anime,
        "A/OVA/01.mkv".into(),
        "01.mkv".into(),
        100
    ));
    assert!(enqueue_download(
        &mut jobs,
        &dir,
        Layout::Anime,
        "B/OVA/01.mkv".into(),
        "01.mkv".into(),
        100
    ));
    // Duplicata exata ativa do mesmo remote é ignorada.
    assert!(!enqueue_download(
        &mut jobs,
        &dir,
        Layout::Anime,
        "A/OVA/01.mkv".into(),
        "01.mkv".into(),
        100
    ));
    assert_eq!(jobs.len(), 2);
    let ova = dir.join("OVA");
    assert_eq!(jobs[0].dest, ova.join("01.mkv"));
    assert_eq!(jobs[1].dest, ova.join("01 (1).mkv"));

    // Parcial órfão no disco também reserva o destino para não misturar bytes.
    std::fs::create_dir_all(&ova).unwrap();
    std::fs::write(ova.join("01 (2).mkv.part"), b"orphan").unwrap();
    assert!(enqueue_download(
        &mut jobs,
        &dir,
        Layout::Anime,
        "C/OVA/01.mkv".into(),
        "01.mkv".into(),
        100
    ));
    assert_eq!(jobs[2].dest, ova.join("01 (3).mkv"));

    #[cfg(target_os = "windows")]
    {
        assert!(enqueue_download(
            &mut jobs,
            &dir,
            Layout::Anime,
            "D/OVA/01.MKV".into(),
            "01.MKV".into(),
            100
        ));
        assert_eq!(jobs[3].dest, ova.join("01 (4).MKV"));
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn folder_plan_and_loaded_queue_avoid_destination_collisions() {
    let dir = std::env::temp_dir().join(format!("anigui-plan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let base = dir.join("OVA");
    std::fs::create_dir_all(&base).unwrap();

    let mut jobs = Vec::new();
    enqueue_plan_files(
        &mut jobs,
        &dir,
        Layout::Flat,
        "Animes/OVA",
        vec![("Animes/OVA/01.mkv".into(), "01.mkv".into(), 100)],
    );
    enqueue_plan_files(
        &mut jobs,
        &dir,
        Layout::Flat,
        "Animes/OVA",
        vec![
            ("Animes/OVA/01.mkv".into(), "01.mkv".into(), 100),
            ("Desenhos/OVA/01.mkv".into(), "01.mkv".into(), 100),
        ],
    );
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0].dest, base.join("01.mkv"));
    assert_eq!(jobs[1].dest, base.join("01 (1).mkv"));

    let loaded = dedup_loaded_queue(
        &dir,
        Layout::Anime,
        vec![
            QueueItem {
                name: "01.mkv".into(),
                remote: "A/OVA/01.mkv".into(),
                dest: "/outro/01.mkv".into(),
                done: 0,
                total: 10,
            },
            QueueItem {
                name: "01.mkv".into(),
                remote: "B/OVA/01.mkv".into(),
                dest: "/outro/01.mkv".into(),
                done: 0,
                total: 10,
            },
        ],
    );
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].dest, base.join("01.mkv"));
    assert_eq!(loaded[1].dest, base.join("01 (1).mkv"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clearing_done_jobs_preserves_progress_and_completion_by_job_id() {
    let mut jobs = vec![
        new_job("A".into(), "A.mkv".into(), "A.mkv".into(), 10),
        new_job("B".into(), "B.mkv".into(), "B.mkv".into(), 100),
        new_job("C".into(), "C.mkv".into(), "C.mkv".into(), 100),
    ];
    jobs[0].finished = true;
    jobs[1].started = true;
    jobs[1].waiting = false;
    let b_id = jobs[1].id;
    let c_id = jobs[2].id;

    clear_done_jobs(&mut jobs);
    assert_eq!(jobs.len(), 2);

    apply_job_progress(&mut jobs, b_id, 26, 100);
    assert_eq!(jobs[0].id, b_id);
    assert_eq!(jobs[0].done, 26);
    assert_eq!(jobs[1].id, c_id);
    assert_eq!(jobs[1].done, 0);

    finish_job(&mut jobs, b_id, Ok(()));
    assert!(jobs[0].finished);
    assert!(!jobs[0].started);
    assert_eq!(jobs[0].done, 100);
    assert!(!jobs[1].finished);
    assert_eq!(jobs[1].done, 0);
}

#[test]
fn download_speed_ignores_resume_offset_and_measures_real_rate() {
    let mut job = new_job(
        "a.mkv".into(),
        "a.mkv".into(),
        std::path::PathBuf::from("a.mkv"),
        500_000_000,
    );
    let t0 = std::time::Instant::now();
    // Retomada de 200 MB já em disco não deve inflar velocidade.
    job.record_progress(200_000_000, 500_000_000, t0);
    assert_eq!(job.speed_bps, 0.0);

    // 10 MB baixados em 1 segundo real -> ~10 MB/s (80 Mbps).
    let t1 = t0 + std::time::Duration::from_secs(1);
    job.record_progress(210_000_000, 500_000_000, t1);
    assert!(
        (job.speed_bps - 10_000_000.0).abs() < 1.0,
        "got {}",
        job.speed_bps
    );
    assert_eq!(format_speed(10_485_760.0), "10.0 MB/s (83.9 Mbps)");
}

#[test]
fn voltar_pula_a_playlist_que_nao_existe_mais() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.explorer.listing = Some(demo_listing());
    app.explorer.history = History::new(Spot::Folder(String::new()));
    app.playlists.store.playlists = vec![playlist_de_teste(1, &["1.txt"])];

    app.open_playlist(&ctx, 1);
    assert_eq!(app.playlists.active, Some(1));
    app.explorer.history.push(Spot::Playlist(404));
    app.explorer.history.push(Spot::Search("x".to_owned()));

    app.go_back(&ctx);
    assert_eq!(app.playlists.active, Some(1), "a 404 é pulada");

    app.go_back(&ctx);
    assert_eq!(app.playlists.active, None);
    assert!(
        matches!(&app.phase, Phase::Ready),
        "a pasta na tela não recarrega"
    );

    app.go_forward(&ctx);
    assert_eq!(app.playlists.active, Some(1));
}

#[test]
fn sair_do_conteiner_fica_na_pasta_dele() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.explorer.path = "Mangás/Serie".to_owned();
    app.explorer.scroll = 50.0;
    app.reader.container = Some(Container {
        title: "Caps.zip".to_owned(),
        source: ContainerSource::Remote("Mangás/Serie/Caps.zip".to_owned()),
        chapters: vec!["1.cbz".to_owned()],
    });

    app.go_up(&ctx);

    assert!(app.reader.container.is_none());
    assert_eq!(app.explorer.path, "Mangás/Serie");
    assert_eq!(app.explorer.scroll, 0.0);
}

/// Responde cada requisição com o corpo cujo trecho aparece na primeira linha dela.
fn serve_listagens(rotas: Vec<(&'static str, &'static str)>) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { return };
            let mut req = Vec::new();
            let mut buf = [0u8; 1024];
            while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
            }
            let text = String::from_utf8_lossy(&req).into_owned();
            let linha = text.lines().next().unwrap_or("");
            let (status, corpo) = rotas
                .iter()
                .find(|(trecho, _)| linha.contains(trecho))
                .map_or(("404 Not Found", "{}"), |(_, corpo)| ("200 OK", *corpo));
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
                corpo.len()
            );
            let _ = s.write_all(head.as_bytes());
        }
    });
    format!("http://{addr}")
}

#[test]
fn varrer_a_pasta_desce_nas_subpastas_e_ordena_os_arquivos() {
    let base = serve_listagens(vec![
        (
            "Sub",
            r#"{"path":"Raiz/Sub","files":[
                {"name":"b.mkv","size":3,"modified":"","is_directory":false}]}"#,
        ),
        (
            "Raiz",
            r#"{"path":"Raiz","files":[
                {"name":"ep 10.mkv","size":2,"modified":"","is_directory":false},
                {"name":"Sub","size":0,"modified":"","is_directory":true},
                {"name":"leia.txt","size":9,"modified":"","is_directory":false},
                {"name":"ep 2.mkv","size":1,"modified":"","is_directory":false}]}"#,
        ),
    ]);
    let client = cloud::Client::new(&base, "a=b").unwrap();
    let seen = std::sync::atomic::AtomicUsize::new(0);

    let (dirs, files) = scan_folder(&client, "Raiz", &seen).unwrap();

    assert_eq!(dirs, ["Sub"]);
    let esperado = [
        ("Raiz/ep 2.mkv", "ep 2.mkv", 1),
        ("Raiz/ep 10.mkv", "ep 10.mkv", 2),
        ("Raiz/Sub/b.mkv", "Sub/b.mkv", 3),
    ]
    .map(|(a, b, n)| (a.to_owned(), b.to_owned(), n));
    assert_eq!(files, esperado, "o .txt fica de fora");
    assert_eq!(
        seen.load(std::sync::atomic::Ordering::Relaxed),
        5,
        "conta tudo o que viu"
    );
}
