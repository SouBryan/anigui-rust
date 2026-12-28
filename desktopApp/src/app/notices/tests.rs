use super::*;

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
