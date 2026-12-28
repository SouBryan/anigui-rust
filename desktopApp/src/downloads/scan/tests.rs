use super::*;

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
