
use super::*;

fn item(path: &str, size: i64) -> playlist::Item {
    playlist::Item {
        path: path.to_owned(),
        name: path.rsplit('/').next().unwrap_or(path).to_owned(),
        size,
    }
}

#[test]
fn a_altura_da_playlist_cresce_uma_linha_por_episodio() {
    let vazia = playlist_height(0);
    assert_eq!(vazia, PL_HEADER_H + 20.0 + PL_ROWS_TOP + 8.0);
    assert_eq!(playlist_height(1) - vazia, PL_ROW_H);
    assert_eq!(playlist_height(12) - vazia, 12.0 * PL_ROW_H);
}

#[test]
fn as_linhas_comecam_abaixo_da_faixa_de_titulos() {
    let outer = Rect::from_min_size(pos2(20.0, 80.0), vec2(900.0, playlist_height(3)));
    let head_y = outer.top() + PL_HEADER_H + 20.0;

    let primeira = playlist_row_rect(outer, head_y, 0);
    assert_eq!(primeira.top(), head_y + PL_ROWS_TOP);
    assert_eq!(primeira.left(), outer.left());
    assert_eq!(primeira.width(), outer.width());
    assert_eq!(primeira.height(), PL_ROW_H);
    assert_eq!(
        playlist_row_rect(outer, head_y, 1).top() - primeira.top(),
        PL_ROW_H
    );
}

#[test]
fn a_especificacao_da_capa_diz_de_onde_vem_a_imagem() {
    assert_eq!(cover_anime_id(Some("anime:4242")), Some(4242));
    assert_eq!(
        cover_anime_id(Some("file:minha.png")),
        None,
        "capa de arquivo não é do catálogo"
    );
    assert_eq!(cover_anime_id(None), None);
    assert_eq!(cover_anime_id(Some("anime:xx")), None);

    assert_eq!(
        cover_local_file(Some("file:minha.png")).as_deref(),
        Some("minha.png")
    );
    assert_eq!(cover_local_file(Some("anime:1")), None);
    assert_eq!(cover_local_file(None), None);
}

#[test]
fn a_linha_de_numeros_conta_episodios_animes_e_o_tamanho() {
    assert_eq!(
        playlist_meta(&[]),
        format!("0 episódios • 0 animes • {}", format_size(0))
    );

    let itens = vec![
        item("Animes/Re Zero/01.mkv", 1_000),
        item("Animes/Re Zero/02.mkv", 2_000),
        item("Animes/Bocchi/01.mkv", 3_000),
    ];
    assert_eq!(
        playlist_meta(&itens),
        format!("3 episódios • 2 animes • {}", format_size(6_000))
    );
}
