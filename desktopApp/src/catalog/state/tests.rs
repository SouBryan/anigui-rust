use super::*;
use crate::test_support::entry;

#[test]
fn catalogo_que_chega_substitui_o_anterior_e_limpa_o_progresso() {
    let mut st = CatalogState::default();
    st.anime.progress = Some((3, 6));
    st.anime.error = Some("rede caiu".to_owned());
    st.anime.apply(LoadMsg::Ready(vec![entry(
        1,
        "Bocchi the Rock",
        "Bocchi the Rock",
    )]));
    assert_eq!(st.anime.entries.as_ref().map(|e| e.len()), Some(1));
    assert!(
        st.anime.progress.is_none(),
        "a barra de progresso sai quando o catalogo chega"
    );
    assert!(
        st.anime.error.is_none(),
        "catalogo novo apaga o erro antigo"
    );
}

#[test]
fn erro_do_catalogo_para_o_progresso_e_fica_na_tela() {
    let mut st = CatalogState::default();
    st.anime.progress = Some((1, 6));
    st.anime.apply(LoadMsg::Failed("caiu".to_owned()));
    assert!(st.anime.progress.is_none());
    assert_eq!(st.anime.error.as_deref(), Some("caiu"));
    assert!(
        st.anime.entries.is_none(),
        "erro nao pode deixar catalogo pela metade"
    );
}

#[test]
fn mangas_que_chegam_invalidam_a_lista_filtrada() {
    let mut st = CatalogState {
        manga_filter_for: Some((String::new(), None, 0)),
        manga_filter: vec![entry(9, "velho", "velho")],
        ..CatalogState::default()
    };
    let (tx, rx) = std::sync::mpsc::channel();
    st.mangas.rx = Some(rx);
    tx.send(LoadMsg::Ready(vec![entry(1, "Toutosugite", "Toutosugite")]))
        .unwrap();
    st.poll_loads();
    assert!(
        st.manga_filter_for.is_none(),
        "filtro velho nao pode sobreviver a lista nova"
    );
    assert_eq!(st.mangas.entries.as_ref().map(|e| e.len()), Some(1));
}

#[test]
fn a_busca_local_usa_o_catalogo_e_para_em_400() {
    let mut st = CatalogState::default();
    assert!(
        st.search_hits_now().is_empty(),
        "sem catalogo nao ha o que buscar"
    );

    st.anime.entries = Some(vec![
        entry(1, "Bocchi the Rock", "Bocchi the Rock"),
        entry(2, "Bocchi the Rock 2", "Bocchi the Rock 2"),
        entry(3, "Naruto", "Naruto"),
    ]);
    st.query = "bocchi".to_owned();
    assert_eq!(st.search_hits_now().len(), 2);

    st.anime.entries = Some(
        (0..450)
            .map(|i| entry(i, &format!("Bocchi {i}"), "Bocchi"))
            .collect(),
    );
    assert_eq!(
        st.search_hits_now().len(),
        400,
        "a pagina de busca nao lista o catalogo inteiro"
    );
}

#[test]
fn a_carga_mostra_o_progresso_e_avisa_quando_a_thread_some() {
    let mut st = CatalogState::default();
    let (tx, rx) = std::sync::mpsc::channel();
    st.anime.rx = Some(rx);
    tx.send(LoadMsg::Progress(1, 6)).unwrap();
    tx.send(LoadMsg::Progress(2, 6)).unwrap();
    st.poll_loads();
    assert_eq!(st.anime.progress, Some((2, 6)), "vale o último aviso");

    drop(tx);
    st.poll_loads();
    assert!(st.anime.progress.is_none());
    assert_eq!(st.anime.error.as_deref(), Some("catálogo interrompido"));
    assert!(!st.anime.settled(), "dá para tentar de novo");
}

/// Servidor que responde uma vez, com o status e o corpo dados.
fn responde_uma_vez(status: &'static str, body: Vec<u8>) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/capa.jpg", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.read(&mut [0u8; 2048]);
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = s.write_all(head.as_bytes());
        let _ = s.write_all(&body);
    });
    url
}

#[test]
fn pagina_de_erro_nao_vira_capa() {
    let dir = std::env::temp_dir().join(format!("anigui-capa-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("1.jpg");
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(2, 2)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    let erro = b"<h1>erro</h1>".to_vec();

    // Erro no status, mesmo com imagem no corpo, e página de erro com status de sucesso.
    let url = responde_uma_vez("503 Service Unavailable", png.clone());
    assert!(load_cover(&url, &file).is_none());
    let url = responde_uma_vez("200 OK", erro.clone());
    assert!(load_cover(&url, &file).is_none());
    assert!(!file.exists(), "nada disso pode ficar gravado");

    // Capa estragada por versão antiga é trocada pela certa.
    std::fs::write(&file, erro).unwrap();
    let url = responde_uma_vez("200 OK", png.clone());
    assert_eq!(load_cover(&url, &file), Some(png.clone()));
    assert_eq!(std::fs::read(&file).unwrap(), png);
    let _ = std::fs::remove_dir_all(dir);
}
