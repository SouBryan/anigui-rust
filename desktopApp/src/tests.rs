use super::*;
use crate::reader::state::Container;
use crate::test_support::{app_de_teste, playlist_de_teste};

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
