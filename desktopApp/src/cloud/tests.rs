use super::*;
use crate::cloud::error::ErrorDetail;

/// Servidor local que responde `429` (com `retry-after: 0`) nas `fail` primeiras requisições e
/// depois entrega `body`. Devolve a URL base e quantas requisições chegaram.
fn serve_429_then_body(
    fail: usize,
    body: &'static str,
) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = hits.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { return };
            let mut req = Vec::new();
            let mut buf = [0u8; 1024];
            while !req.windows(4).any(|w| w == b"\x0d\x0a\x0d\x0a") {
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
            }
            let seen = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let response = if seen < fail {
                format!(
                    "HTTP/1.1 429 Too Many Requests\x0d\x0aRetry-After: 0\x0d\x0aContent-Length: 0\x0d\x0aConnection: close\x0d\x0a\x0d\x0a"
                )
            } else {
                format!(
                    "HTTP/1.1 200 OK\x0d\x0aContent-Type: application/json\x0d\x0aContent-Length: {}\x0d\x0aConnection: close\x0d\x0a\x0d\x0a{body}",
                    body.len()
                )
            };
            let _ = s.write_all(response.as_bytes());
        }
    });
    (format!("http://{addr}"), hits)
}
#[test]
fn listagem_espera_o_429_em_vez_de_entregar_erro_na_tela() {
    // Antes, um `429` ao listar virava beco sem saída: o usuário tinha de clicar em "Tentar de novo".
    let (base, hits) = serve_429_then_body(
        1,
        r#"{"path": "Mangás", "parent": null, "files": [
                {"name": "Séries Mangás", "is_directory": true, "size": 4096,
                 "modified": "2026-12-20T10:00:00", "extension": null}]}"#,
    );
    let client = Client::new(&base, "a=1").unwrap();
    let listing = client
        .list("Mangás")
        .expect("a segunda tentativa devia passar");
    assert_eq!(listing.files.len(), 1);
    assert_eq!(
        hits.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "uma tentativa a mais"
    );
}

#[test]
fn parses_listing() {
    let listing: DirectoryListing = serde_json::from_str(
        r#"{
              "path": "Animes/Letra N/Naruto",
              "parent": "Animes",
              "files": [
                {"name": "Naruto - 01.mkv", "is_directory": false, "size": 52921308,
                 "modified": "2026-10-12T12:57:38", "extension": ".mkv"},
                {"name": "Instruções AniGUI.mp4", "is_directory": false, "size": 40381334,
                 "modified": "2026-10-03T20:09:42", "extension": ".mp4"}
              ]
            }"#,
    )
    .unwrap();
    assert_eq!(listing.parent.as_deref(), Some("Animes"));
    assert_eq!(listing.files.len(), 2);
    assert_eq!(listing.files[0].size, 52_921_308);
    assert_eq!(listing.files[0].modified, "2026-10-12T12:57:38");
    assert_eq!(listing.files[1].name, "Instruções AniGUI.mp4");
    assert_eq!(listing.files[1].extension.as_deref(), Some(".mp4"));
}

#[test]
fn parses_search_and_preserves_trailing_space() {
    let search: SearchResponse = serde_json::from_str(
            r#"{
              "query": "Naruto",
              "results": [
                {"name": "Naruto", "path": "Animes/Letra N/Naruto", "kind": "anime"},
                {"name": "Narue no Sekai ", "path": "Animes/Letra N/Narue no Sekai ", "kind": "anime"}
              ]
            }"#,
        )
        .unwrap();
    assert_eq!(search.results.len(), 2);
    assert!(search.results[1].name.ends_with(' '));
    assert_eq!(search.results[1].path, "Animes/Letra N/Narue no Sekai ");
}

#[test]
fn parses_error_details() {
    let unauth: ErrorDetail =
        serde_json::from_str(r#"{"detail": "Not authenticated. Please log in."}"#).unwrap();
    match unauth {
        ErrorDetail::Text { detail } => assert_eq!(detail, "Not authenticated. Please log in."),
        _ => panic!("esperava detail string"),
    }
    let validation: ErrorDetail = serde_json::from_str(
        r#"{"detail": [{"type": "missing", "loc": ["query", "path"],
                            "msg": "Field required", "input": null}]}"#,
    )
    .unwrap();
    match validation {
        ErrorDetail::Validation { detail } => {
            assert_eq!(detail[0].kind, "missing");
            assert_eq!(detail[0].msg, "Field required");
        }
        _ => panic!("esperava validation"),
    }
}

#[test]
fn retry_waits_follow_the_server_and_the_ceiling() {
    assert_eq!(
        retry_wait(Some("30"), 1),
        30,
        "obedece o retry-after do servidor"
    );
    assert_eq!(retry_wait(Some("600"), 1), MAX_RETRY_WAIT, "presa no teto");
    assert_eq!(
        retry_wait(Some("0"), 1),
        0,
        "zero é zero (usado nos testes)"
    );
    assert_eq!(
        retry_wait(Some("lixo"), 2),
        2,
        "cabeçalho inválido cai no crescimento"
    );
    assert_eq!(retry_wait(None, 3), 4);
}

#[test]
fn parses_content_range() {
    assert_eq!(parse_content_range("bytes 0-0/52921308"), Some(52_921_308));
    assert_eq!(
        parse_content_range("bytes 52921307-52921307/52921308"),
        Some(52_921_308)
    );
    assert_eq!(parse_content_range("bytes 0-0/*"), None);
    assert_eq!(parse_content_range("lixo"), None);
}

#[test]
fn rejects_cookie_injection_and_empty() {
    assert!(Client::new(default_base(), "").is_err());
    assert!(Client::new(default_base(), "a=1\r\nX: y").is_err());
    assert!(Client::new(default_base(), "a=1").is_ok());
}

#[test]
fn builds_without_double_slash() {
    let c = Client::new(&format!("{}/", default_base()), "a=1").unwrap();
    assert_eq!(c.base, default_base());
}

#[test]
fn content_range_start_diz_de_onde_retomar() {
    assert_eq!(
        parse_content_range_start("bytes 1024-2047/4096"),
        Some(1024)
    );
    assert_eq!(parse_content_range_start("bytes 0-0/1000"), Some(0));
    // `bytes */1234` é resposta de erro sobre o tamanho: não diz onde retomar.
    assert_eq!(parse_content_range_start("bytes */1234"), None);
    assert_eq!(parse_content_range_start("bytes abc-def/1000"), None);
    assert_eq!(parse_content_range_start("linhas 10-20"), None);
    assert_eq!(parse_content_range_start(""), None);
}
