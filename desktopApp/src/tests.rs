use super::*;
use crate::downloads::{
    CoverCache, QueueItem, clear_done_jobs, dedup_loaded_queue, format_speed, load_favorites_from,
    new_job, save_favorites_to,
};
use crate::media::{SkipKind, format_date, is_video, safe_name, skip_chapter_at, skip_kind};
use crate::player_ui::{
    VOLUME_HOLD, VOLUME_TAP, VolumeKeys, player_bar_geom, sub_pos_for, volume_after,
    volume_panel_rect,
};
use crate::reader_ui::{clamp_pan, loading_bar_rect, webtoon_layout, webtoon_page_at};

#[test]
fn renovacoes_simultaneas_gastam_um_token_so_e_todas_saem_com_o_novo() {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    let agora = 1_900_000_000i64;
    let inicial = serde_json::json!({
        "access_token": "a1", "refresh_token": "r1", "expires_at": agora + 10
    });
    let renovado = serde_json::json!({
        "access_token": "a2", "refresh_token": "r2", "expires_at": agora + 3600
    });
    let cofre: Mutex<Option<Value>> = Mutex::new(None);
    let chamadas = AtomicU32::new(0);

    std::thread::scope(|escopo| {
        for _ in 0..4 {
            escopo.spawn(|| {
                let fresh = refresh_once(
                    &inicial,
                    |atual| {
                        let guardado = cofre.lock().unwrap().clone()?;
                        is_fresher(atual, &guardado, agora).then_some(guardado)
                    },
                    |_| {
                        chamadas.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(40));
                        *cofre.lock().unwrap() = Some(renovado.clone());
                        Ok(renovado.clone())
                    },
                )
                .unwrap();
                assert_eq!(
                    fresh["access_token"], "a2",
                    "quem esperou sai com o token novo"
                );
            });
        }
    });

    assert_eq!(
        chamadas.load(Ordering::SeqCst),
        1,
        "um POST para o mesmo refresh token"
    );
}

#[test]
fn o_cofre_so_vale_mais_que_a_sessao_atual_se_for_de_outra_geracao_e_estiver_viva() {
    let agora = 1_900_000_000i64;
    let atual = serde_json::json!({
        "access_token": "a1", "refresh_token": "r1", "expires_at": agora + 10
    });

    assert!(
        !is_fresher(&atual, &atual.clone(), agora),
        "mesmo token não é sessão nova"
    );

    let girado = serde_json::json!({
        "access_token": "a2", "refresh_token": "r2", "expires_at": agora + 3600
    });
    assert!(
        is_fresher(&atual, &girado, agora),
        "outra geração e viva vale mais"
    );

    let vencido = serde_json::json!({
        "access_token": "a2", "refresh_token": "r2", "expires_at": agora - 1
    });
    assert!(
        !is_fresher(&atual, &vencido, agora),
        "sessão vencida não salva ninguém"
    );

    let sem_token = serde_json::json!({ "refresh_token": "r2" });
    assert!(
        !is_fresher(&atual, &sem_token, agora),
        "cofre sem access_token não serve"
    );
}

#[test]
fn conta_sem_acesso_sai_do_loop_em_tres_tentativas() {
    let sem_acesso = anitsu::Error::Status {
        status: 403,
        detail: "sem acesso".to_owned(),
    };
    assert_eq!(load_step(&sem_acesso, 1), LoadStep::Retry);
    assert_eq!(load_step(&sem_acesso, 2), LoadStep::Retry);
    assert_eq!(load_step(&sem_acesso, AUTH_ATTEMPTS), LoadStep::Denied);

    let vencido = anitsu::Error::Status {
        status: 401,
        detail: "token".to_owned(),
    };
    assert_eq!(load_step(&vencido, 1), LoadStep::Retry);
    assert_eq!(load_step(&vencido, AUTH_ATTEMPTS), LoadStep::Denied);

    // Servidor fora ou rede caída não podem derrubar a sessão do usuário.
    let fora = anitsu::Error::Status {
        status: 503,
        detail: "fora do ar".to_owned(),
    };
    assert_eq!(load_step(&fora, 1), LoadStep::Fail);
    assert_eq!(load_step(&fora, AUTH_ATTEMPTS), LoadStep::Fail);
    assert_eq!(
        load_step(&anitsu::Error::Cancelled, AUTH_ATTEMPTS),
        LoadStep::Fail
    );
}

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
fn barra_do_player_segue_as_medidas_do_player_de_referencia() {
    // Player de 1889x816: barra de 116 px, margem de 20 px, tempos de 100 px e trilho entre eles.
    let g = player_bar_geom(Rect::from_min_size(pos2(0.0, 0.0), vec2(1889.0, 816.0)));
    assert_eq!(g.bar.top(), 700.0);
    assert_eq!(g.row.top(), 720.0);
    assert_eq!(g.row.left(), 20.0);
    assert_eq!(g.row.width(), 1849.0);
    assert_eq!(g.time_l.left(), 20.0);
    assert_eq!(g.time_l.width(), 100.0);
    assert!((g.track.left() - 130.0).abs() < 0.01);
    assert!((g.track.width() - 1629.0).abs() < 0.01);
    assert!((g.track.center().y - 780.5).abs() < 0.01);
    assert!((g.time_r.right() - 1869.0).abs() < 0.01);
    assert!((g.time_r.left() - 1769.0).abs() < 0.01);
}

#[test]
fn barra_do_player_cabe_em_janela_pequena() {
    let g = player_bar_geom(Rect::from_min_size(pos2(0.0, 0.0), vec2(420.0, 236.0)));
    assert!(g.track.width() > 0.0);
    assert!(g.track.left() >= g.time_l.right());
    assert!(g.track.right() <= g.time_r.left());
    assert!(g.track.top() >= g.bar.top() && g.track.bottom() <= g.bar.bottom());
}

#[test]
fn volume_por_setas_segue_o_spec_e_para_nas_pontas() {
    assert_eq!(VOLUME_TAP, 5.0);
    assert_eq!(VOLUME_HOLD, 10.0);
    assert_eq!(volume_after(50.0, VOLUME_TAP), 55.0);
    assert_eq!(volume_after(100.0, VOLUME_TAP), 100.0);
    assert_eq!(volume_after(3.0, -VOLUME_HOLD), 0.0);
}

#[test]
fn painel_do_volume_fica_inteiro_acima_do_icone() {
    let icon = Rect::from_min_size(pos2(100.0, 500.0), vec2(44.0, 44.0));
    let panel = volume_panel_rect(icon);
    assert_eq!(panel.width(), 44.0);
    assert_eq!(panel.height(), 100.0);
    assert_eq!(panel.bottom(), icon.top() - 8.0);
    assert_eq!(panel.center().x, icon.center().x);
    // O mouse sobre o painel (e não sobre o ícone) mantém o controle aberto.
    assert!(panel.contains(pos2(icon.center().x, panel.center().y)));
}

#[test]
fn setas_de_volume_5_no_toque_e_10_segurando() {
    let mut k = VolumeKeys::default();
    // Toque: 5% e solta.
    assert_eq!(k.step(1.0, true, 10.0, 70.0), Some(75.0));
    assert_eq!(k.step(0.0, false, 10.1, 75.0), None);
    assert_eq!(k.pressed_at, 0.0);
    // Segurando: nada até 1 s; depois 10% a cada 0,25 s.
    let mut k = VolumeKeys::default();
    assert_eq!(k.step(-1.0, true, 20.0, 70.0), Some(65.0));
    assert_eq!(k.step(0.0, true, 20.9, 65.0), None);
    assert_eq!(k.step(0.0, true, 21.0, 65.0), Some(55.0));
    assert_eq!(k.step(0.0, true, 21.2, 55.0), None);
    assert_eq!(k.step(0.0, true, 21.25, 55.0), Some(45.0));
    // Na ponta, o volume para em 0 e em 100.
    let mut k = VolumeKeys::default();
    assert_eq!(k.step(-1.0, true, 30.0, 2.0), Some(0.0));
    let mut k = VolumeKeys::default();
    assert_eq!(k.step(1.0, true, 30.0, 99.0), Some(100.0));
}
#[test]
fn capitulos_de_abertura_e_encerramento_sao_reconhecidos() {
    for t in [
        "Opening",
        "OP 1",
        "Abertura",
        "Intro",
        "opening theme",
        "オープニング",
    ] {
        assert_eq!(skip_kind(t), Some(SkipKind::Opening), "{t}");
    }
    for t in [
        "Ending",
        "ED 2",
        "Encerramento",
        "Créditos",
        "Outro",
        "ending song",
        "エンディング",
    ] {
        assert_eq!(skip_kind(t), Some(SkipKind::Ending), "{t}");
    }
    for t in ["Chapter 01", "Prologo", "Preview", "Next Episode"] {
        assert_eq!(skip_kind(t), None, "{t}");
    }
}

#[test]
fn botao_de_pular_so_aparece_dentro_do_capitulo() {
    let chapters = [
        player::Chapter {
            title: "Abertura".to_owned(),
            start: 60.0,
        },
        player::Chapter {
            title: "Capítulo 1".to_owned(),
            start: 150.0,
        },
        player::Chapter {
            title: "Encerramento".to_owned(),
            start: 1400.0,
        },
    ];
    assert_eq!(skip_chapter_at(&chapters, 1500.0, 30.0), None);
    assert_eq!(
        skip_chapter_at(&chapters, 1500.0, 61.0),
        Some((SkipKind::Opening, 150.0))
    );
    assert_eq!(skip_chapter_at(&chapters, 1500.0, 150.0), None);
    // O encerramento é o último capítulo: pular leva ao fim do arquivo.
    assert_eq!(
        skip_chapter_at(&chapters, 1500.0, 1401.0),
        Some((SkipKind::Ending, 1500.0))
    );
    assert_eq!(skip_chapter_at(&chapters, 1500.0, 1500.0), None);
}

#[test]
fn posicao_das_legendas_acompanha_a_altura_do_video() {
    // 618,8 px de vídeo (o player na janela) pede ~85%; 1080 px pede ~93,5%.
    assert!((84.0..=86.0).contains(&sub_pos_for(618.8)));
    assert!((93.0..=94.5).contains(&sub_pos_for(1080.0)));
    // Vídeo muito baixo não empurra a legenda para fora do topo.
    assert_eq!(sub_pos_for(100.0), 50.0);
}

#[test]
fn table_cols_drag_respects_minimums_and_keeps_total() {
    let cols = [300.0, 150.0, 180.0];
    assert_eq!(drag_col(cols, 0, 50.0), [350.0, 100.0, 180.0]);
    assert_eq!(
        drag_col(cols, 0, -1000.0),
        [COL_MIN[0], 150.0 + 300.0 - COL_MIN[0], 180.0]
    );
    assert_eq!(
        drag_col(cols, 1, 1000.0),
        [300.0, 150.0 + 180.0 - COL_MIN[2], COL_MIN[2]]
    );
    // Sem arrastar vale o proporcional de antes; arrastando, o nome absorve o resize.
    let fit = fit_table_cols(None, 1000.0, 48.0, 72.0);
    assert_eq!(fit.iter().sum::<f32>(), 880.0);
    assert_eq!(
        fit_table_cols(Some(cols), 900.0, 48.0, 72.0),
        [450.0, 150.0, 180.0]
    );
}

#[test]
fn grid_columns_follow_measured_breakpoints() {
    assert_eq!(columns_for_width(600.0), 1);
    assert_eq!(columns_for_width(639.9), 1);
    assert_eq!(columns_for_width(640.0), 2);
    assert_eq!(columns_for_width(1023.9), 2);
    assert_eq!(columns_for_width(1024.0), 3);
}

#[test]
fn joins_remote_paths_without_double_slash() {
    assert_eq!(join_path("", "Animes"), "Animes");
    assert_eq!(join_path("Animes", "Naruto"), "Animes/Naruto");
}

#[test]
fn formats_dates_and_sizes() {
    assert_eq!(format_date("2026-09-15T20:35:28.302036"), "Sep 15, 2026");
    assert_eq!(format_date("lixo"), "lixo");
    assert_eq!(format_size(512), "512 B");
    assert_eq!(format_size(52_921_308), "50 MB");
    assert_eq!(format_size(1_048_576), "1.0 MB");
}

#[test]
fn natural_order_puts_episode_2_before_10() {
    let mut names = vec!["Ep 10.mkv", "Ep 2.mkv", "ep 1.mkv", "Ep 2 (2).mkv"];
    names.sort_by(|a, b| natural_cmp(a, b));
    // O espaço ordena antes do ponto, então a variação "(2)" vem logo depois do episódio 2.
    assert_eq!(names, ["ep 1.mkv", "Ep 2 (2).mkv", "Ep 2.mkv", "Ep 10.mkv"]);
}

#[cfg(target_os = "windows")]
#[test]
fn openfilenamew_matches_win32_layout() {
    // Layout errado aqui faz GetOpenFileNameW falhar na hora (CDERR_STRUCTSIZE).
    assert_eq!(std::mem::size_of::<OpenFileNameW>(), 152);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, custom_data), 112);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, hook), 120);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, template_name), 128);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, reserved), 136);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, reserved2), 144);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, flags_ex), 148);
}

#[test]
fn download_names_cannot_escape_or_break_windows() {
    assert_eq!(safe_name("Anime * 01.mkv"), "Anime _ 01.mkv");
    assert_eq!(safe_name("../../evil.mkv"), "evil.mkv");
    assert_eq!(safe_name("C:\\Users\\x\\video.mkv"), "video.mkv");
    assert_eq!(safe_name("CON"), "_CON");
    assert_eq!(safe_name("nul.mkv"), "_nul.mkv");
    assert_eq!(safe_name("ponto. "), "ponto");
    assert_eq!(safe_name("   "), "arquivo");
    assert_eq!(safe_name(".."), "arquivo");
    assert_eq!(safe_name("a<b>c:d\"e|f?g*h.mkv"), "a_b_c_d_e_f_g_h.mkv");
    let long = safe_name(&format!("{}.mkv", "a".repeat(400)));
    assert!(
        long.ends_with(".mkv") && long.chars().count() <= 150,
        "{long}"
    );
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
fn folder_download_paths_stay_inside_the_download_dir() {
    assert_eq!(
        local_rel("Anime/01.mkv"),
        std::path::PathBuf::from("Anime").join("01.mkv")
    );
    assert_eq!(
        local_rel("Anime eps/01 a.mkv"),
        std::path::PathBuf::from("Anime eps").join("01 a.mkv")
    );
    // `..`, caminhos absolutos e separadores alternativos não escapam da pasta.
    for evil in [
        "../../etc/passwd",
        "..\\..\\x.mkv",
        "C:/Windows/x.mkv",
        "a/../../b.mkv",
        "//servidor/share",
    ] {
        let rel = local_rel(evil);
        assert!(
            rel.components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
            "{evil} virou {rel:?}"
        );
        assert!(!rel.is_absolute(), "{evil} virou {rel:?}");
    }
    assert_eq!(
        local_rel("Anime/*:?.mkv"),
        std::path::PathBuf::from("Anime").join("___.mkv")
    );
}

#[test]
fn downloads_follow_the_chosen_layout() {
    let path = |parts: &[&str]| parts.iter().collect::<std::path::PathBuf>();
    let file = "Animes/Letra N/Naruto/Temporada 1/[Grupo] Naruto/01.mkv";
    let season = "Animes/Letra N/Naruto/Temporada 1";
    assert_eq!(Layout::Anime.file_dir(file), path(&["Naruto"]));
    assert_eq!(Layout::Anime.folder_dir(season), path(&["Naruto"]));
    assert_eq!(
        Layout::Acervo.file_dir(file),
        path(&["Naruto", "Temporada 1", "[Grupo] Naruto"])
    );
    assert_eq!(
        Layout::Acervo.folder_dir(season),
        path(&["Naruto", "Temporada 1"])
    );
    assert_eq!(Layout::Flat.file_dir(file), path(&[]));
    assert_eq!(Layout::Flat.folder_dir(season), path(&["Temporada 1"]));
    // Fora do índice por letra vale a última pasta; na raiz não há subpasta.
    assert_eq!(
        Layout::Anime.file_dir("Filmes/Akira/Akira.mkv"),
        path(&["Akira"])
    );
    assert_eq!(
        Layout::Anime.folder_dir("Animes/Letra N"),
        path(&["Letra N"])
    );
    assert_eq!(Layout::Anime.file_dir("solto.mkv"), path(&[]));
    // Nome inválido no Windows é limpo e `..` não escapa.
    assert_eq!(
        Layout::Anime.folder_dir("Animes/Letra R/Re:Zero"),
        path(&["Re_Zero"])
    );
    assert_eq!(
        Layout::Acervo.folder_dir("Animes/Letra R/../../x"),
        path(&["x"])
    );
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
fn only_video_extensions_enter_a_playlist_folder() {
    assert!(is_video("01.mkv"));
    assert!(is_video("02.MP4"));
    assert!(!is_video("legenda.srt"));
    assert!(!is_video("sem-extensao"));
    assert_eq!(
        anime_of("Animes/B/Naruto/01.mkv").as_deref(),
        Some("Animes/B/Naruto")
    );
    assert_eq!(anime_of("solto.mkv"), None);
}

#[test]
fn player_only_takes_video_and_audio() {
    assert!(is_media("01 - Dive.mp3"));
    assert!(is_media("ost.flac"));
    assert!(is_media("ep.mkv"));
    // Mangá não tem leitor: não pode cair no mpv (que abria lixo de dentro do zip).
    assert!(!is_media("Vol. 11 Ch. 106.cbz"));
    assert!(!is_media("capitulo.pdf"));
    assert!(!is_media("volume.epub"));
    assert_eq!(ext_of("Ep 01.MKV"), "mkv");
    assert_eq!(ext_of("sem-extensao"), "sem-extensao");
}

#[test]
fn folder_download_takes_media_and_chapters_only() {
    assert!(is_downloadable("01.mkv"));
    assert!(is_downloadable("01 - Dive.mp3"));
    assert!(is_downloadable("Vol. 11 Ch. 106.cbz"));
    // O acervo de mangá é quase todo .rar: sem isto "Baixar a pasta" baixava zero.
    assert!(is_downloadable("[Chrono] Abara - Volume 01.rar"));
    assert!(is_downloadable("Sakura CardCaptor - Volume 01.cbr"));
    assert!(!is_downloadable("legenda.srt"));
    assert!(!is_downloadable("capa.jpg"));
    assert!(!is_downloadable("ANIMAX037.pdf"));
}

#[test]
fn sessao_salva_sem_refresh_token_pede_login() {
    // Sem isso o app ficava no "Tentar de novo" para sempre com um vault quebrado.
    match session_client(serde_json::json!({ "access_token": "a" })) {
        Err(Failure::Session(_)) => {}
        Err(Failure::Other(e)) => panic!("deveria pedir login, veio erro de rede: {e}"),
        Ok(_) => panic!("sessão sem refresh_token não deveria montar cliente"),
    }
}

#[test]
fn server_noise_goes_after_the_hits_that_match() {
    let mk = |name: &str, path: &str| anitsu::SearchResult {
        name: name.to_owned(),
        path: path.to_owned(),
        kind: "anime".to_owned(),
    };
    let results = vec![
        mk("Radiant", "Animes/Letra R/Radiant"),
        mk("Re-Zero kara Hajimeru", "Animes/Letra R/Re-Zero"),
        mk("Ragnastrike Angels", "Animes/Letra R/Ragnastrike Angels"),
    ];
    let (matched, others) = split_hits(&results, "re:zero");
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].name, "Re-Zero kara Hajimeru");
    assert_eq!(others.len(), 2);
    assert_eq!(others[0].name, "Radiant", "ordem do servidor é mantida");
}

#[test]
fn historico_volta_e_avanca_entre_pastas_playlist_e_catalogo() {
    let root = Spot::Folder(String::new());
    let mut h = History::new(root.clone());
    assert!(!h.can_back(), "tela inicial não tem para onde voltar");
    assert!(!h.can_forward());

    h.push(root.clone());
    assert!(!h.can_back(), "entrar de novo na mesma tela não cria passo");

    h.push(Spot::Playlist(7));
    h.push(Spot::Catalog);
    assert!(h.can_back());
    assert_eq!(h.back(), Some(Spot::Playlist(7)));
    assert_eq!(h.back(), Some(root.clone()));
    assert_eq!(h.back(), None, "não passa do começo");

    assert!(h.can_forward());
    assert_eq!(h.forward(), Some(Spot::Playlist(7)));
    assert_eq!(h.forward(), Some(Spot::Catalog));
    assert_eq!(h.forward(), None, "não passa do fim");
}

#[test]
fn historico_corta_o_futuro_ao_abrir_outra_tela() {
    let mut h = History::new(Spot::Folder("Animes".to_owned()));
    h.push(Spot::Playlist(1));
    h.push(Spot::Search("naruto".to_owned()));
    h.back();
    h.back();
    assert!(h.can_forward());

    h.push(Spot::Catalog);
    assert!(!h.can_forward(), "navegar descarta o que estava à frente");
    assert_eq!(h.back(), Some(Spot::Folder("Animes".to_owned())));
    assert_eq!(h.forward(), Some(Spot::Catalog));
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
fn reader_keys_and_click_halves_follow_the_reading_mode() {
    use egui::Key;
    // LTR: seta direita avança, esquerda volta.
    assert_eq!(
        reader_nav_for_key(ReaderMode::Ltr, Key::ArrowRight),
        Some(ReaderNav::Next)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Ltr, Key::ArrowLeft),
        Some(ReaderNav::Prev)
    );
    // RTL: espelhado.
    assert_eq!(
        reader_nav_for_key(ReaderMode::Rtl, Key::ArrowRight),
        Some(ReaderNav::Prev)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Rtl, Key::ArrowLeft),
        Some(ReaderNav::Next)
    );
    for mode in [ReaderMode::Ltr, ReaderMode::Rtl] {
        // O que não é seta não muda com o modo.
        assert_eq!(reader_nav_for_key(mode, Key::Space), Some(ReaderNav::Next));
        assert_eq!(
            reader_nav_for_key(mode, Key::PageDown),
            Some(ReaderNav::Next)
        );
        assert_eq!(reader_nav_for_key(mode, Key::PageUp), Some(ReaderNav::Prev));
        assert_eq!(reader_nav_for_key(mode, Key::Home), Some(ReaderNav::First));
        assert_eq!(reader_nav_for_key(mode, Key::End), Some(ReaderNav::Last));
        assert_eq!(reader_nav_for_key(mode, Key::F), None);
    }
    // Contínuo: leitura vertical, nada de espelhar; as quatro setas navegam.
    assert_eq!(
        reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowDown),
        Some(ReaderNav::Next)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowUp),
        Some(ReaderNav::Prev)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowRight),
        Some(ReaderNav::Next)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowLeft),
        Some(ReaderNav::Prev)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Webtoon, Key::Space),
        Some(ReaderNav::Next)
    );
    // Clique: em RTL a metade esquerda avança.
    assert_eq!(reader_half_nav(ReaderMode::Ltr, true), ReaderNav::Prev);
    assert_eq!(reader_half_nav(ReaderMode::Ltr, false), ReaderNav::Next);
    assert_eq!(reader_half_nav(ReaderMode::Rtl, true), ReaderNav::Next);
    assert_eq!(reader_half_nav(ReaderMode::Rtl, false), ReaderNav::Prev);
}

#[test]
fn zoom_steps_are_rounded_and_clamped() {
    assert_eq!(reader_zoom_step(1.0, ZOOM_STEP), 1.15);
    assert_eq!(reader_zoom_step(1.15, ZOOM_STEP), 1.3);
    assert_eq!(reader_zoom_step(ZOOM_MAX, ZOOM_STEP), ZOOM_MAX);
    assert_eq!(reader_zoom_step(ZOOM_MIN, -ZOOM_STEP), ZOOM_MIN);
    assert_eq!(reader_zoom_mul(1.0, 1.1), 1.1);
    assert_eq!(reader_zoom_mul(3.9, 2.0), ZOOM_MAX);
    assert_eq!(reader_zoom_mul(1.0, 0.1), ZOOM_MIN);
}

#[test]
fn drag_stays_inside_the_image() {
    let body = egui::vec2(1000.0, 800.0);
    // Imagem maior que a janela: o arrasto para na borda.
    let image = egui::vec2(1600.0, 1200.0);
    assert_eq!(
        clamp_pan(egui::vec2(5000.0, -5000.0), image, body),
        egui::vec2(300.0, -200.0)
    );
    // Imagem menor ou igual: não desloca nada.
    assert_eq!(
        clamp_pan(egui::vec2(50.0, 50.0), egui::vec2(600.0, 400.0), body),
        egui::Vec2::ZERO
    );
}

#[test]
fn reader_mode_cycles_through_three_modules_and_invalid_values_fall_back_to_ltr() {
    assert_eq!(ReaderMode::Ltr.next().as_str(), "rtl");
    assert_eq!(ReaderMode::Rtl.next().as_str(), "webtoon");
    assert_eq!(ReaderMode::Webtoon.next().as_str(), "ltr");
    assert_eq!(ReaderMode::Webtoon.label(), "WEB");
    let prefs = settings::Settings {
        reader_mode: "rtl".into(),
        ..settings::Settings::default()
    };
    assert_eq!(ReaderMode::of(&prefs), ReaderMode::Rtl);
    let prefs = settings::Settings {
        reader_mode: "webtoon".into(),
        ..settings::Settings::default()
    };
    assert_eq!(ReaderMode::of(&prefs), ReaderMode::Webtoon);
    let prefs = settings::Settings {
        reader_mode: "vertical".into(),
        ..settings::Settings::default()
    };
    assert_eq!(
        ReaderMode::of(&prefs),
        ReaderMode::Ltr,
        "valor inválido cai em LTR"
    );
}

#[test]
fn webtoon_stacks_pages_by_known_and_estimated_heights() {
    let mut ratios = std::collections::HashMap::new();
    ratios.insert(0, 2.0);
    ratios.insert(1, 1.0);
    // Largura 100: páginas de 200 e 100; a terceira ainda não chegou e herda a proporção da 0.
    let (tops, heights) = webtoon_layout(3, 100.0, &ratios);
    assert_eq!(heights, vec![200.0, 100.0, 200.0]);
    assert_eq!(tops, vec![0.0, 200.0, 300.0]);
    // Sem nenhuma página decodificada, o layout assume a proporção padrão.
    let (_, heights) = webtoon_layout(2, 100.0, &std::collections::HashMap::new());
    assert_eq!(heights, vec![140.0, 140.0]);
}

#[test]
fn webtoon_current_page_follows_the_viewport_center() {
    let tops = [0.0, 200.0, 300.0, 500.0];
    assert_eq!(webtoon_page_at(&tops, -50.0), 0);
    assert_eq!(webtoon_page_at(&tops, 50.0), 0);
    assert_eq!(webtoon_page_at(&tops, 199.0), 0);
    assert_eq!(webtoon_page_at(&tops, 200.0), 1);
    assert_eq!(webtoon_page_at(&tops, 350.0), 2);
    assert_eq!(
        webtoon_page_at(&tops, 99_999.0),
        3,
        "rolagem presa no fim fica na última"
    );
    assert_eq!(webtoon_page_at(&[], 10.0), 0);
}

#[test]
fn webtoon_pages_land_in_the_cache_instead_of_the_current_slot() {
    let ctx = egui::Context::default();
    let img = image::RgbaImage::from_pixel(4, 8, image::Rgba([7, 7, 7, 255]));
    let mut reader = reader_for_test(3, 6);
    reader.mode = ReaderMode::Webtoon;
    reader.index = 1;
    // Página central: no contínuo não há "página atual" única, todas moram no cache.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 3,
            index: 1,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(
        reader.texture.is_none(),
        "o contínuo não usa a textura única"
    );
    assert!(reader.cache.contains_key(&1));
    // Proporção guardada para empilhar o layout: 8 de altura por 4 de largura.
    assert_eq!(reader.ratios.get(&1), Some(&2.0));
    // Duas páginas adiante ainda entram (a coluna mostra mais de uma); quatro, não.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 3,
            index: 3,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(reader.cache.contains_key(&3));
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 3,
            index: 5,
            image: img
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(!reader.cache.contains_key(&5));
}

/// Servidor mínimo que honra `Range`, para exercitar o leitor remoto sem acervo. Devolve a base
/// e quantos bytes entregou, que é o que prova que o arquivo inteiro não desceu.
fn serve_ranges(
    body: Vec<u8>,
    throttle: usize,
) -> (String, std::sync::Arc<std::sync::Mutex<Vec<(u64, u64)>>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let served = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut left = throttle;
    let counter = served.clone();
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
            if left > 0 {
                left -= 1;
                let head = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = s.write_all(head.as_bytes());
                continue;
            }
            let text = String::from_utf8_lossy(&req).to_lowercase();
            let range = text
                .lines()
                .find_map(|l| l.strip_prefix("range:"))
                .map(|v| v.trim().to_owned());
            let total = body.len() as u64;
            let (start, end) = match range.as_deref().and_then(|r| r.strip_prefix("bytes=")) {
                Some(spec) => {
                    let (a, b) = spec.split_once('-').unwrap_or((spec, ""));
                    let start: u64 = a.parse().unwrap_or(0);
                    let end = if b.is_empty() {
                        total - 1
                    } else {
                        b.parse().unwrap_or(total - 1)
                    };
                    (start.min(total - 1), end.min(total - 1))
                }
                None => (0, total - 1),
            };
            let slice = &body[start as usize..=end as usize];
            counter.lock().unwrap().push((start, end));
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                slice.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(slice);
        }
    });
    (format!("http://{addr}"), served)
}

#[test]
fn cache_pruning_removes_the_oldest_first_and_spares_what_is_in_use() {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, UNIX_EPOCH};
    let at = |secs| UNIX_EPOCH + Duration::from_secs(secs);
    let entries = vec![
        CacheEntry {
            path: PathBuf::from("/leitor/a.zip"),
            size: 40,
            used: at(1),
        },
        CacheEntry {
            path: PathBuf::from("/leitor/b.zip"),
            size: 40,
            used: at(3),
        },
        CacheEntry {
            path: PathBuf::from("/leitor/c.zip"),
            size: 40,
            used: at(2),
        },
    ];
    let old = Path::new("/capitulo-aberto.zip");

    // 120 no total com teto 50: saem os dois mais antigos (a e c), sobra o mais novo.
    assert_eq!(
        cache_victims(&entries, 50, &[old.to_path_buf()]),
        vec![
            PathBuf::from("/leitor/a.zip"),
            PathBuf::from("/leitor/c.zip")
        ]
    );
    // O capítulo aberto nunca sai, mesmo sendo o mais antigo.
    assert_eq!(
        cache_victims(&entries, 50, &[PathBuf::from("/leitor/a.zip")]),
        vec![
            PathBuf::from("/leitor/c.zip"),
            PathBuf::from("/leitor/b.zip")
        ]
    );
    // Dentro do teto nada sai.
    assert!(cache_victims(&entries, 500, &[old.to_path_buf()]).is_empty());
    // `.part` é download em andamento: fica, mesmo sendo o mais antigo e o maior.
    let downloading = vec![
        CacheEntry {
            path: PathBuf::from("/leitor/x.zip.part"),
            size: 999,
            used: at(0),
        },
        CacheEntry {
            path: PathBuf::from("/leitor/y.zip"),
            size: 40,
            used: at(5),
        },
    ];
    assert_eq!(
        cache_victims(&downloading, 10, &[old.to_path_buf()]),
        vec![PathBuf::from("/leitor/y.zip")]
    );
}

#[test]
fn a_page_that_failed_is_not_asked_again() {
    let mut reader = reader_for_test(9, 4);
    reader.index = 2;
    // Vizinha quebrada: não derruba o leitor e não volta para a fila.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Failed {
            id: 9,
            index: Some(1),
            error: "página 1: bytes inválidos".into()
        },
        |_, _| None,
    ));
    assert!(reader.failed.contains(&1));
    assert!(
        matches!(reader.status, ReaderStatus::Loading),
        "vizinha não muda a tela"
    );

    // A página que está na tela é outra história: aí o leitor mostra o erro.
    assert!(apply_reader_msg(
        &mut reader,
        ReaderMsg::Failed {
            id: 9,
            index: Some(2),
            error: "página 2: bytes inválidos".into()
        },
        |_, _| None,
    ));
    assert!(matches!(reader.status, ReaderStatus::Failed(_)));
    assert!(reader.failed.contains(&2));
}

#[test]
fn progress_roundtrips_and_a_corrupt_file_means_empty() {
    let dir = std::env::temp_dir().join(format!("anigui-progresso-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("progresso-manga.json");

    let mut store = progress::Store::new();
    store.insert("Mangás/Série/Vol 01.cbz".to_owned(), 12);
    store.insert("Mangás/Série/Caps 1-100.zip/Cap. 3.zip".to_owned(), 4);
    progress::save_to(&path, &store).unwrap();
    assert_eq!(progress::load_from(&path).unwrap(), store);

    // JSON quebrado ou arquivo ausente vira vazio: perder progresso não pode derrubar o app.
    std::fs::write(&path, "{ isso não é json").unwrap();
    assert!(progress::load_from(&path).is_none());
    assert!(progress::load_from(&dir.join("nao-existe.json")).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nome_no_cabecalho_e_o_de_exibicao_nao_o_arroba() {
    // Sessão real de Discord: `full_name`/`name` trazem o @ e o `#0000` aposentado.
    let session = serde_json::json!({
        "user": {
            "email": "pessoa@exemplo.com",
            "user_metadata": {
                "full_name": "soubryan",
                "name": "soubryan#0",
                "custom_claims": { "global_name": "Bryan_" }
            }
        }
    });
    assert_eq!(display_name(&session), "Bryan_");

    // Sessão sem `global_name` (conta antiga): cai no @, já sem o discriminador.
    let velha = serde_json::json!({
        "user": { "user_metadata": { "full_name": "soubryan", "name": "soubryan#0000" } }
    });
    assert_eq!(display_name(&velha), "soubryan");

    // Sem nada de nome, nem o e-mail vazio viram um cartão em branco.
    assert_eq!(display_name(&serde_json::json!({})), "Conta");
}

#[test]
fn lista_de_manga_filtra_por_letra_e_por_busca() {
    let e = |name: &str| catalog::Entry {
        name: name.to_owned(),
        title: name.to_owned(),
        ..catalog::Entry::default()
    };
    let entries = vec![
        e("Berserk (1989)"),
        e("Blue Lock (2018)"),
        e("Abara (2005)"),
    ];

    // Sem letra e sem busca: tudo.
    assert_eq!(filter_mangas(&entries, "", None).len(), 3);
    // Letra recorta pela inicial do nome da pasta.
    let b: Vec<String> = filter_mangas(&entries, "", Some('B'))
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(b, vec!["Berserk (1989)", "Blue Lock (2018)"]);
    // Busca do topo e letra se combinam.
    let hits: Vec<String> = filter_mangas(&entries, "blue", Some('B'))
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(hits, vec!["Blue Lock (2018)"]);
    // Busca que só casa fora da letra escolhida não volta.
    assert!(filter_mangas(&entries, "abara", Some('B')).is_empty());
}

#[test]
fn so_volume_de_verdade_conta_para_o_selo_de_incompleto() {
    // Pasta `5-toubun no Hanayome (2017)` real: dois contêineres com os capítulos 1–123.
    assert!(!is_volume("Caps. 1-100.zip"));
    assert!(!is_volume("Caps 101-123.zip"));
    // `cover.jpg` nunca foi volume, e as imagens soltas continuam de fora.
    assert!(!is_volume("cover.jpg"));
    // Volume mesmo: os três formatos que o leitor abre como capítulo único.
    assert!(is_volume("Sabaku no Harem Vol 01.rar"));
    assert!(
        is_volume("Abara v01 (2009).CBZ"),
        "extensão em maiúsculas conta"
    );
    assert!(is_volume("Cardcaptor Sakura Vol 01.cbr"));
}

#[test]
fn mal_url_points_at_the_right_section_of_the_site() {
    assert_eq!(mal_url(false, 1519), "https://myanimelist.net/anime/1519");
    assert_eq!(mal_url(true, 37755), "https://myanimelist.net/manga/37755");
}

#[test]
fn next_chapter_follows_natural_order_and_skips_what_does_not_open() {
    let names = [
        "Vol 10.cbz",
        "Vol 2.cbz",
        "cover.jpg",
        "Vol 1.cbz",
        "leia.txt",
    ];
    let list = || names.iter().copied();
    assert_eq!(
        next_chapter(list(), "Vol 1.cbz"),
        Some("Vol 2.cbz".to_owned())
    );
    assert_eq!(
        next_chapter(list(), "Vol 2.cbz"),
        Some("Vol 10.cbz".to_owned()),
        "ordem natural"
    );
    assert_eq!(
        next_chapter(list(), "Vol 10.cbz"),
        None,
        "o último não tem próximo"
    );
    assert_eq!(
        next_chapter(list(), "leia.txt"),
        None,
        "o que não abre no leitor não conta"
    );
    // `cover.jpg` é capítulo de uma página, então serve de ponto de partida.
    assert_eq!(
        next_chapter(list(), "cover.jpg"),
        Some("Vol 1.cbz".to_owned())
    );
    assert_eq!(next_chapter(list(), "nao-existe.cbz"), None);

    // Contêiner esgotado continua no arquivo seguinte da pasta (caso do Blue Lock no acervo).
    let pasta = ["Caps. 1-100.zip", "Caps. 101-200.zip", "Caps. 201-300.zip"];
    assert_eq!(
        next_chapter(pasta.iter().copied(), "Caps. 1-100.zip"),
        Some("Caps. 101-200.zip".to_owned())
    );
}

#[test]
fn only_a_title_folder_lets_the_reader_go_on_to_the_next_version() {
    assert!(is_title_folder("Abara (2005)"));
    assert!(is_title_folder("Saiki Kusuo no psi-nan (2012)"));
    assert!(!is_title_folder("Versão Chrono"), "versão não é título");
    assert!(!is_title_folder("Letra A"));
    assert!(!is_title_folder("Titulo (sem ano)"));
    assert!(!is_title_folder("Titulo (05)"));
}

#[test]
fn the_next_version_of_the_title_starts_at_its_first_chapter() {
    let pastas: std::collections::HashMap<&str, (Vec<String>, Vec<String>)> = [
        (
            "Mangás/Séries Mangás/Letra A/Abara (2005)",
            (
                vec!["Versão Panini".to_owned(), "Versão Chrono".to_owned()],
                Vec::new(),
            ),
        ),
        (
            "Mangás/Séries Mangás/Letra A/Abara (2005)/Versão Chrono",
            (
                Vec::new(),
                vec![
                    "[Chrono] Abara - Volume 02.rar".to_owned(),
                    "[Chrono] Abara - Volume 01.rar".to_owned(),
                ],
            ),
        ),
        (
            "Mangás/Séries Mangás/Letra A/Abara (2005)/Versão Panini",
            (
                Vec::new(),
                vec![
                    "capa.jpg".to_owned(),
                    "Abara v02 (2009).cbz".to_owned(),
                    "Abara v01 (2009).cbz".to_owned(),
                ],
            ),
        ),
    ]
    .into_iter()
    .collect();
    let list = |path: &str| -> Result<(Vec<String>, Vec<String>), String> {
        pastas
            .get(path)
            .cloned()
            .ok_or_else(|| format!("sem pasta {path}"))
    };
    let pasta = "Mangás/Séries Mangás/Letra A/Abara (2005)";

    // Chrono esgotada continua na Panini, no volume 1 dela (e `capa.jpg` não é capítulo).
    assert_eq!(
        sibling_chapter(pasta, "Versão Chrono", &list).unwrap(),
        Some((
            "Mangás/Séries Mangás/Letra A/Abara (2005)/Versão Panini/Abara v01 (2009).cbz"
                .to_owned(),
            "Abara v01 (2009).cbz".to_owned()
        ))
    );
    // Última versão: acaba ali, sem inventar capítulo.
    assert_eq!(
        sibling_chapter(pasta, "Versão Panini", &list).unwrap(),
        None
    );
    // Pasta que não está na listagem (sumiu do acervo) não vira salto para o começo da lista.
    assert_eq!(
        sibling_chapter(pasta, "Versão Fantasma", &list).unwrap(),
        None
    );
}

#[test]
fn reopening_a_chapter_starts_at_the_saved_page() {
    use std::io::Write as _;
    let dir = std::env::temp_dir().join(format!("anigui-retoma-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("volume.cbz");

    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 9, 9, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for name in ["1.png", "2.png", "3.png"] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(&png).unwrap();
    }
    zip.finish().unwrap();

    match open_contents(1, &path, 2).unwrap() {
        ReaderMsg::Opened { pages, index, .. } => {
            assert_eq!(pages.len(), 3);
            assert_eq!(index, 2, "reabre na página em que parou");
        }
        _ => panic!("esperava páginas"),
    }
    // Índice salvo além do fim (arquivo trocado no acervo) é preso na última página.
    match open_contents(1, &path, 99).unwrap() {
        ReaderMsg::Opened { index, .. } => assert_eq!(index, 2),
        _ => panic!("esperava páginas"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remote_zip_waits_out_a_429_instead_of_giving_up() {
    use std::io::Write as _;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("Cap. 1.zip", opts).unwrap();
    zip.write_all(b"zip de mentira").unwrap();
    let body = zip.finish().unwrap().into_inner();

    // A primeira resposta é `429` com `retry-after: 0`: desistir ali faria o app baixar o arquivo
    // inteiro em vez de listar o contêiner, que é justamente o que o retry evita.
    let (base, _served) = serve_ranges(body, 1);
    let client = anitsu::Client::new(&base, "a=1").unwrap();
    let mut source = RemoteZip::open(&client, "Mangás/x/Caps.zip".to_owned(), None, None).unwrap();
    assert_eq!(
        chapter::contents_from(&mut source).unwrap(),
        chapter::Contents::Chapters(vec!["Cap. 1.zip".to_owned()])
    );
}

#[test]
fn remote_zip_lists_and_extracts_without_downloading_the_whole_file() {
    use std::io::Write as _;
    // Contêiner grande o bastante para os blocos de 256 KB valerem: 1.000 capítulos de ~4 KB.
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for cap in 1..=1000 {
        zip.start_file(format!("Cap. {cap}.zip"), opts).unwrap();
        let mut inner = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        inner.start_file(format!("{cap}.png"), opts).unwrap();
        // Ruído: bytes repetidos o deflate encolheria a quase nada e o teste não valeria.
        let mut noise = vec![0u8; 4096];
        let mut seed = (cap as u32).wrapping_mul(2_654_435_761).wrapping_add(1);
        for byte in noise.iter_mut() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = (seed >> 16) as u8;
        }
        inner.write_all(&noise).unwrap();
        zip.write_all(&inner.finish().unwrap().into_inner())
            .unwrap();
    }
    let body = zip.finish().unwrap().into_inner();
    let total = body.len();
    assert!(
        total > 4_000_000,
        "contêiner pequeno demais para o teste valer: {total}"
    );

    let (base, served) = serve_ranges(body, 0);
    let client = anitsu::Client::new(&base, "a=1").unwrap();
    let mut source = RemoteZip::open(
        &client,
        "Mangás/Serie/Caps. 1-1000.zip".to_owned(),
        None,
        None,
    )
    .unwrap();
    match chapter::contents_from(&mut source).unwrap() {
        chapter::Contents::Chapters(chapters) => {
            assert_eq!(chapters.len(), 1000);
            assert_eq!(chapters[0], "Cap. 1.zip");
            assert_eq!(
                chapters[999], "Cap. 1000.zip",
                "ordem natural, não alfabética"
            );
        }
        other => panic!("esperava capítulos, veio {other:?}"),
    }

    let dir = std::env::temp_dir().join(format!("anigui-range-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("Cap. 999.zip");
    chapter::extract_from(&mut source, "Cap. 999.zip", &out).unwrap();
    assert_eq!(chapter::pages(&out).unwrap(), vec!["999.png".to_owned()]);

    // O ponto do exercício: listar e extrair custa uma fração do arquivo.
    let ranges = served.lock().unwrap().clone();
    let baixado: usize = ranges.iter().map(|(a, b)| (b - a + 1) as usize).sum();
    assert!(
        baixado < total / 6,
        "baixou {baixado} de {total} bytes em {} pedidos: {:?}",
        ranges.len(),
        &ranges[..ranges.len().min(24)]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remote_cbz_single_chapter_reads_the_page_range_by_range() {
    use std::io::Write as _;
    // Capítulo único (um `.cbz` com as páginas dentro), grande o bastante para os blocos de
    // 256 KB não cobrirem o arquivo: 60 páginas de ruído em PNG, que o deflate não encolhe.
    let page_png = |page: u32| {
        let mut img = image::RgbaImage::new(100, 100);
        let mut seed = page.wrapping_mul(2_654_435_761).wrapping_add(1);
        for pixel in img.pixels_mut() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *pixel = image::Rgba([
                (seed >> 24) as u8,
                (seed >> 16) as u8,
                (seed >> 8) as u8,
                255,
            ]);
        }
        let mut bytes = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    };
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for page in 1..=60 {
        zip.start_file(format!("{page}.png"), opts).unwrap();
        zip.write_all(&page_png(page)).unwrap();
    }
    let body = zip.finish().unwrap().into_inner();
    let total = body.len();
    assert!(
        total > 1_000_000,
        "arquivo pequeno demais para o teste valer: {total}"
    );

    let (base, served) = serve_ranges(body, 0);
    let client = anitsu::Client::new(&base, "a=1").unwrap();

    // Abertura: a lista de páginas e a página salva, sem baixar o capítulo.
    let tail = std::sync::Arc::new(RemoteTail::new());
    let (pages, index, len) =
        match open_remote_contents(&client, "Mangás/x/Cap 01.cbz", 4, None, &tail).unwrap() {
            RemoteContents::Pages {
                pages, index, len, ..
            } => (pages, index, len),
            RemoteContents::Chapters(_) => panic!("capítulo único tem páginas, não capítulos"),
        };
    assert_eq!(pages.len(), 60);
    assert_eq!(pages[0], "1.png");
    assert_eq!(index, 4, "começa na página que ficou salva");
    assert_eq!(len as usize, total);

    // A virada usa a mesma fonte: a página vem do zip remoto, não de um arquivo em disco.
    let source = ReaderSource::Remote {
        client,
        session: Value::Null,
        remote: "Mangás/x/Cap 01.cbz".to_owned(),
        len,
        tail,
    };
    // O bloco do fim veio na abertura e ficou guardado: a página seguinte custa um pedido só.
    let antes = served.lock().unwrap().len();
    let bytes = read_page(
        &source,
        std::path::Path::new("nao-existe.cbz"),
        "6.png",
        None,
    )
    .unwrap();
    assert_eq!(
        bytes,
        page_png(6),
        "a página que veio por Range é a do zip, byte a byte"
    );
    assert_eq!(
        served.lock().unwrap().len(),
        antes + 1,
        "a página seguinte não relê o diretório central"
    );

    // O ponto do exercício: abrir e virar uma página custa uma fração do arquivo.
    let ranges = served.lock().unwrap().clone();
    let baixado: usize = ranges.iter().map(|(a, b)| (b - a + 1) as usize).sum();
    assert!(
        baixado < total / 2,
        "baixou {baixado} de {total} bytes em {} pedidos",
        ranges.len()
    );
}

#[test]
fn a_remote_page_with_the_reader_closed_does_not_download() {
    use std::io::Write as _;
    // Uma página só, para o teste ser sobre o cancelamento e não sobre o tamanho.
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba([7, 7, 7, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("1.png", opts).unwrap();
    zip.write_all(&png.into_inner()).unwrap();
    let body = zip.finish().unwrap().into_inner();

    let remote = "Mangás/x/Cap 01.cbz";
    let (base, served) = serve_ranges(body, 0);
    let client = anitsu::Client::new(&base, "a=1").unwrap();
    // O `probe` da abertura já foi feito quando o capítulo abriu; aqui ele só dá o tamanho.
    let len = client.probe(remote).unwrap().total;
    let pedidos = served.lock().unwrap().len();
    let source = ReaderSource::Remote {
        client,
        session: Value::Null,
        remote: remote.to_owned(),
        len,
        tail: std::sync::Arc::new(RemoteTail::new()),
    };
    // O leitor fechou: a thread da página que estava na fila não pede mais nada.
    let cancel = std::sync::atomic::AtomicBool::new(true);
    let erro = read_page(
        &source,
        std::path::Path::new("x.cbz"),
        "1.png",
        Some(&cancel),
    )
    .unwrap_err();
    assert!(erro.contains("cancelada"), "veio: {erro}");
    assert_eq!(
        served.lock().unwrap().len(),
        pedidos,
        "cancelado não deveria pedir bloco nenhum"
    );
}

#[test]
fn um_cbr_que_e_zip_vai_por_range_sem_baixar_o_arquivo() {
    use std::io::Write as _;
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba([9, 9, 9, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("1.png", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&png.into_inner()).unwrap();
    let body = zip.finish().unwrap().into_inner();

    let (base, served) = serve_ranges(body, 0);
    let client = anitsu::Client::new(&base, "a=1").unwrap();
    // `.cbr` que é zip: quem responde é o cabeçalho, e o preço é um pedido de 8 bytes.
    assert!(remote_is_zip(&client, "Mangás/x/Cap 01.cbr", "Cap 01.cbr"));
    assert_eq!(served.lock().unwrap().len(), 1, "só o cabeçalho");

    // `.cbz` já sabe pelo nome e não pergunta nada.
    assert!(remote_is_zip(&client, "Mangás/x/Cap 02.cbz", "Cap 02.cbz"));
    assert_eq!(served.lock().unwrap().len(), 1, "nenhum pedido a mais");

    // RAR de verdade: um pedido de cabeçalho e o caminho volta a ser o download.
    let (base2, served2) = serve_ranges(b"Rar!\x1a\x07\x01\x00nao importa".to_vec(), 0);
    let client2 = anitsu::Client::new(&base2, "a=1").unwrap();
    assert!(!remote_is_zip(
        &client2,
        "Mangás/x/Cap 03.cbr",
        "Cap 03.cbr"
    ));
    assert_eq!(served2.lock().unwrap().len(), 1, "um pedido e desiste");
}

#[test]
fn a_barra_do_abrindo_fica_centrada_e_respeita_piso_e_teto() {
    let body = Rect::from_min_size(pos2(0.0, 46.0), vec2(1000.0, 800.0));
    let bar = loading_bar_rect(body);
    assert_eq!(
        bar.center(),
        body.center(),
        "centralizada na área do leitor"
    );
    assert_eq!(bar.height(), 8.0);

    let estreita = Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 600.0));
    assert_eq!(
        loading_bar_rect(estreita).width(),
        180.0,
        "janela estreita encosta no piso"
    );
    let larga = Rect::from_min_size(pos2(0.0, 0.0), vec2(2000.0, 600.0));
    assert_eq!(
        loading_bar_rect(larga).width(),
        380.0,
        "janela larga encosta no teto"
    );
}

#[test]
fn o_progresso_do_arquivo_chega_ao_leitor_e_sai_quando_a_pagina_abre() {
    let mut reader = reader_for_test(1, 0);
    let aplicado = apply_reader_msg(
        &mut reader,
        ReaderMsg::Progress {
            id: 1,
            done: 30,
            total: 100,
        },
        |_, _| None,
    );
    assert!(aplicado);
    assert_eq!(
        reader.loading,
        Some((30, 100)),
        "a tela desenha a barra com isto"
    );

    let img = image::RgbaImage::new(2, 2);
    apply_reader_msg(
        &mut reader,
        ReaderMsg::Opened {
            id: 1,
            pages: vec!["1.png".into()],
            index: 0,
            image: img,
            source: ReaderSource::File,
        },
        |_, _| None,
    );
    assert_eq!(
        reader.loading, None,
        "com a página na mão, a barra sai de cena"
    );
}

#[test]
fn o_progresso_do_arquivo_avisa_uma_vez_por_porcentagem() {
    let (tx, rx) = std::sync::mpsc::channel();
    let ctx = egui::Context::default();
    let mut note = LoadingNote {
        tx: &tx,
        ctx: &ctx,
        id: 9,
        last: None,
    };
    // Três blocos de 64 KB dentro do mesmo 1%: um recado só.
    for done in [0, 20, 60] {
        note.report(done, 10_000);
    }
    note.report(120, 10_000);

    let mut avisos = Vec::new();
    while let Ok(msg) = rx.try_recv() {
        if let ReaderMsg::Progress { id, done, total } = msg {
            avisos.push((id, done, total));
        }
    }
    assert_eq!(avisos, [(9, 0, 10_000), (9, 120, 10_000)]);
}

#[test]
fn reader_cache_separates_same_title_from_different_folders() {
    let a = reader_cache_file("Mangás/Mangá A/Capítulo 01.cbz", "Capítulo 01.cbz");
    let b = reader_cache_file("Mangás/Mangá B/Capítulo 01.cbz", "Capítulo 01.cbz");
    let a2 = reader_cache_file("Mangás/Mangá A/Capítulo 01.cbz", "Capítulo 01.cbz");
    assert_ne!(a, b);
    assert_eq!(a, a2);
    assert!(
        a.file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("Capítulo 01.cbz")
    );
}

fn reader_for_test(id: u64, pages: usize) -> Reader {
    Reader {
        id,
        title: "teste".into(),
        remote: "Mangás/teste.cbz".into(),
        file: "teste.cbz".into(),
        source: ReaderSource::File,
        loading: None,
        pages: (0..pages).map(|i| format!("{i}.png")).collect(),
        index: 0,
        status: ReaderStatus::Loading,
        texture: None,
        cache: std::collections::HashMap::new(),
        pending: std::collections::HashSet::new(),
        failed: std::collections::HashSet::new(),
        zoom: 1.0,
        pan: egui::Vec2::ZERO,
        fit_width: false,
        mode: ReaderMode::Ltr,
        webtoon_scroll: 0.0,
        webtoon_step: 0.0,
        webtoon_anchor: None,
        ratios: std::collections::HashMap::new(),
        started: 1_700_000_000,
        cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    }
}

fn tex(ctx: &egui::Context, name: &str, image: &image::RgbaImage) -> Option<egui::TextureHandle> {
    Some(texture_from(ctx, name, image))
}

#[test]
fn stale_reader_messages_are_ignored_across_opened_page_and_failed() {
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    let mut reader = reader_for_test(2, 0);

    assert!(apply_reader_msg(
        &mut reader,
        ReaderMsg::Opened {
            id: 2,
            pages: vec!["b1.png".into(), "b2.png".into()],
            index: 0,
            image: img.clone(),
            source: ReaderSource::File
        },
        |_, _| None,
    ));
    assert!(matches!(reader.status, ReaderStatus::Ready));
    assert_eq!(reader.pages, vec!["b1.png", "b2.png"]);

    // Respostas atrasadas do capítulo 1 (Opened, Page e Failed) não afetam o capítulo 2.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Opened {
            id: 1,
            pages: vec!["a1.png".into()],
            index: 0,
            image: img.clone(),
            source: ReaderSource::File
        },
        |_, _| None,
    ));
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 1,
            index: 0,
            image: img.clone()
        },
        |_, _| None,
    ));
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Failed {
            id: 1,
            index: None,
            error: "download cancelado".into()
        },
        |_, _| None,
    ));
    assert!(matches!(reader.status, ReaderStatus::Ready));
    assert_eq!(reader.pages, vec!["b1.png", "b2.png"]);

    // Página do capítulo atual fora do índice corrente não troca a tela (vai para a
    // pré-busca); quando o índice chega nela, aí sim aparece.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 2,
            index: 1,
            image: img.clone()
        },
        |_, _| None,
    ));
    reader.index = 1;
    let ctx = egui::Context::default();
    assert!(apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 2,
            index: 1,
            image: img
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(matches!(reader.status, ReaderStatus::Ready));
    assert!(
        reader.texture.is_some(),
        "página atual precisa aparecer na tela"
    );
}

#[test]
fn prefetched_pages_are_cached_and_turn_instantly() {
    let ctx = egui::Context::default();
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([9, 9, 9, 255]));
    let mut reader = reader_for_test(1, 6);

    // Página atual: aparece.
    assert!(apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 1,
            index: 0,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(matches!(reader.status, ReaderStatus::Ready));
    assert!(reader.texture.is_some());

    // Vizinha: entra no cache e não mexe na tela.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 1,
            index: 1,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(
        reader.cache.contains_key(&1),
        "vizinha deveria ficar pronta em memória"
    );

    // Longe demais para valer memória: descartada.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 1,
            index: 5,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(!reader.cache.contains_key(&5));

    // Chegou a página: sai da lista de pendentes (senão nunca seria pedida de novo).
    reader.pending.insert(2);
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 1,
            index: 2,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(!reader.pending.contains(&2));

    // Falha de vizinha não derruba a página atual.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Failed {
            id: 1,
            index: Some(3),
            error: "sem página".into()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(matches!(reader.status, ReaderStatus::Ready));
}

#[test]
fn cache_keeps_only_five_pages_near_the_current_one() {
    let ctx = egui::Context::default();
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    let mut reader = reader_for_test(1, 20);
    reader.index = 10;
    for index in 0..20usize {
        reader
            .cache
            .insert(index, texture_from(&ctx, &format!("t{index}"), &img));
    }
    trim_reader_cache(&mut reader);
    assert!(
        reader.cache.len() <= PAGE_CACHE,
        "cache ficou com {}",
        reader.cache.len()
    );
    assert!(
        reader.cache.keys().all(|i| i.abs_diff(10) <= PREFETCH),
        "sobrou página longe: {:?}",
        reader.cache.keys().collect::<Vec<_>>()
    );
}

#[test]
fn favorites_roundtrip_and_corrupt_file_is_empty() {
    let dir = std::env::temp_dir().join(format!("anigui-fav-test-{}", rand::random::<u64>()));
    let file = dir.join("favorites.json");
    let list = vec!["Animes/A".to_owned(), "Animes/B".to_owned()];
    save_favorites_to(&file, &list).unwrap();
    assert_eq!(load_favorites_from(&file), list);

    std::fs::write(&file, "{json quebrado").unwrap();
    assert!(load_favorites_from(&file).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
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
fn cover_cache_evicts_lru_above_budget() {
    let mut cache = CoverCache::new(100);
    cache.insert_loaded(1, "a", 40);
    cache.insert_loaded(2, "b", 40);
    assert_eq!(cache.get(1), Some(&"a"));
    // Inserir 40 passa de 100 -> deve evictar id 2 (menos recentemente usado), mantendo 1 e 3.
    cache.insert_loaded(3, "c", 40);
    assert_eq!(cache.get(1), Some(&"a"));
    assert_eq!(cache.get(2), None);
    assert_eq!(cache.get(3), Some(&"c"));
}

/// `App` sem janela e sem rede: no modo demo, que pula o disco, com as preferências no padrão.
fn app_de_teste() -> App {
    App::base(None, View::Grid, true, settings::Settings::default())
}

/// Entrada de catálogo com o mínimo que a busca local olha.
fn entrada_do_catalogo(nome: &str) -> catalog::Entry {
    catalog::Entry {
        id: 1,
        name: nome.to_owned(),
        path: format!("Animes/{nome}"),
        title: nome.to_owned(),
        year: None,
        score: None,
        episodes: None,
        image: String::new(),
        mal_id: None,
        source: String::new(),
    }
}

#[test]
fn login_concluido_adota_a_listagem_e_reseta_a_tela() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.phase = Phase::Loading;
    app.explorer.scroll = 120.0;
    app.explorer.selected.insert("Animes/antigo.mkv".to_owned());
    app.session.note = Some("nota velha".to_owned());
    app.session.url = Some("http://login".to_owned());

    app.apply_loaded(
        &ctx,
        Loaded {
            session: serde_json::json!({"user": {"id": "u1"}}),
            listing: demo_listing(),
            path: "Animes".to_owned(),
            avatar: None,
            discord_name: Some("Bryan_".to_owned()),
        },
    );

    assert!(
        matches!(&app.phase, Phase::Ready),
        "o login concluído libera a tela"
    );
    assert_eq!(app.explorer.path, "Animes");
    assert!(app.explorer.listing.is_some());
    assert_eq!(app.explorer.scroll, 0.0, "a tela volta ao topo");
    assert!(
        app.explorer.selected.is_empty(),
        "a seleção da sessão anterior não sobrevive"
    );
    assert!(
        app.session.note.is_none(),
        "nota do login anterior sai de cena"
    );
    assert!(app.session.url.is_none());
    assert!(app.session.value.is_some());
    assert_eq!(app.session.discord_name.as_deref(), Some("Bryan_"));
}

#[test]
fn token_recusado_sem_cofre_mais_novo_pede_login() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.explorer.listing = Some(demo_listing());
    app.rx = Some(std::sync::mpsc::channel().1);

    app.apply_session_expired(&ctx, "token vencido".to_owned());

    assert!(app.rx.is_none(), "o canal da carga antiga é descartado");
    assert!(app.explorer.listing.is_none());
    assert_eq!(app.session.note.as_deref(), Some("token vencido"));
    assert!(matches!(&app.phase, Phase::LoggedOut));
}

#[test]
fn falha_401_pede_login_e_o_resto_vira_erro_na_tela() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.explorer.listing = Some(demo_listing());

    app.apply_failed(&ctx, "HTTP 401 Unauthorized".to_owned());

    assert!(
        matches!(&app.phase, Phase::LoggedOut),
        "401 é token vencido: volta para o login"
    );
    assert!(app.explorer.listing.is_none());

    let sessao = serde_json::json!({"access_token": "a"});
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.session.value = Some(sessao.clone());

    app.apply_failed(&ctx, "HTTP 500".to_owned());

    match &app.phase {
        Phase::Error(e) => assert_eq!(e, "HTTP 500"),
        _ => panic!("500 é falha de carga, não logout"),
    }
    assert_eq!(app.session.value, Some(sessao), "só o 401 derruba a sessão");
}

#[test]
fn busca_sem_resultado_cai_no_catalogo_local() {
    let mut app = app_de_teste();
    app.catalog.query = "naru".to_owned();
    app.catalog.entries = Some(vec![entrada_do_catalogo("Naruto")]);
    app.catalog.search_loading = true;

    app.apply_searched(Err("fora do ar".to_owned()));

    assert!(!app.catalog.search_loading, "a busca terminou");
    assert!(app.rx.is_none());
    assert_eq!(
        app.catalog.hits,
        vec![entrada_do_catalogo("Naruto")],
        "o catálogo local cobre a consulta"
    );
    let guardado = app
        .catalog
        .search
        .as_ref()
        .expect("a tela precisa saber que não houve resultado");
    assert!(guardado.results.is_empty());
    assert_eq!(guardado.query, "naru");
}

#[test]
fn busca_do_servidor_manda_sobre_o_catalogo_local() {
    let mut app = app_de_teste();
    app.catalog.query = "naru".to_owned();
    app.catalog.entries = Some(vec![entrada_do_catalogo("Naruto")]);
    app.catalog.hits = vec![entrada_do_catalogo("Naruto")];
    app.catalog.search_loading = true;

    app.apply_searched(Ok(SearchResponse {
        query: "naru".to_owned(),
        results: vec![anitsu::SearchResult {
            name: "Naruto Shippuden".to_owned(),
            path: "Animes/Naruto Shippuden".to_owned(),
            kind: "anime".to_owned(),
        }],
    }));

    assert!(!app.catalog.search_loading);
    assert!(
        app.catalog.hits.is_empty(),
        "com resposta do servidor a busca local sai de cena"
    );
    assert_eq!(
        app.catalog.search.as_ref().map(|s| s.results.len()),
        Some(1)
    );
}

#[test]
fn mensagem_de_outra_abertura_nao_mexe_no_leitor() {
    let mut reader = reader_for_test(7, 3);

    let mudou = apply_reader_msg(
        &mut reader,
        ReaderMsg::Progress {
            id: 8,
            done: 5,
            total: 10,
        },
        |_, _| None,
    );

    assert!(!mudou);
    assert!(
        reader.loading.is_none(),
        "abertura antiga não escreve no leitor de agora"
    );
}

/// Playlist com itens que não abrem em player nenhum: a fila anda sem tocar nada de verdade.
fn playlist_de_teste(id: u64, nomes: &[&str]) -> playlist::Playlist {
    playlist::Playlist {
        id,
        name: format!("Lista {id}"),
        items: nomes
            .iter()
            .map(|nome| playlist::Item {
                path: format!("Animes/Serie/{nome}"),
                name: (*nome).to_owned(),
                size: 1,
            })
            .collect(),
        cover: None,
    }
}

#[test]
fn a_fila_da_playlist_anda_e_para_nas_pontas() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.playlists.store.playlists = vec![playlist_de_teste(9, &["1.txt", "2.txt", "3.txt"])];

    app.play_playlist(&ctx, 9, 1, false);
    assert_eq!(app.queue.len(), 3);
    assert_eq!(app.queue_pos, 1);
    assert_eq!(
        app.player.error.as_deref(),
        Some("não abre: só vídeo, áudio e mangá .cbz/.cbr/.rar")
    );

    app.queue_step(&ctx, 1);
    assert_eq!(app.queue_pos, 2);
    app.queue_step(&ctx, 1);
    assert_eq!(app.queue_pos, 2, "a última não passa do fim");
    app.queue_step(&ctx, -5);
    assert_eq!(app.queue_pos, 0, "voltar demais para na primeira");

    app.play_playlist(&ctx, 9, 99, false);
    assert_eq!(app.queue_pos, 2, "começo fora da lista vira a última");
}

#[test]
fn embaralhar_comeca_pelo_escolhido_e_mantem_todos() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.playlists.store.playlists =
        vec![playlist_de_teste(9, &["1.txt", "2.txt", "3.txt", "4.txt"])];

    app.play_playlist(&ctx, 9, 2, true);

    assert_eq!(app.queue_pos, 0);
    assert_eq!(app.queue[0].name, "3.txt");
    let mut nomes: Vec<&str> = app.queue.iter().map(|i| i.name.as_str()).collect();
    nomes.sort_unstable();
    assert_eq!(nomes, ["1.txt", "2.txt", "3.txt", "4.txt"]);
}

#[test]
fn playlist_vazia_ou_inexistente_nao_mexe_na_fila() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.playlists.store.playlists = vec![playlist_de_teste(9, &[])];
    app.play_playlist(&ctx, 9, 0, false);
    app.play_playlist(&ctx, 77, 0, false);
    assert!(app.queue.is_empty());
    assert!(app.player.error.is_none());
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

#[test]
fn favorito_liga_e_desliga_pelo_caminho() {
    let mut app = app_de_teste();
    app.favorites.clear();
    app.toggle_favorite("Animes/A");
    app.toggle_favorite("Animes/B");
    assert!(app.is_favorite("Animes/A"));
    app.toggle_favorite("Animes/A");
    assert_eq!(app.favorites, ["Animes/B"]);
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
    let client = anitsu::Client::new(&base, "a=b").unwrap();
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
