use super::*;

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

fn temp_dest(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("anigui-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("file.bin")
}

/// Servidor local mínimo: probe 0-0 sempre 206; download honra ou ignora o Range.
fn serve(body: Vec<u8>, honor_range: bool) -> (String, std::thread::JoinHandle<()>) {
    serve_n(body, honor_range, 2)
}

fn serve_n(
    body: Vec<u8>,
    honor_range: bool,
    requests: usize,
) -> (String, std::thread::JoinHandle<()>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        for _ in 0..requests {
            let Ok((mut s, _)) = listener.accept() else {
                return;
            };
            let mut req = Vec::new();
            let mut buf = [0u8; 1024];
            loop {
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                if req.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let text = String::from_utf8_lossy(&req).to_lowercase();
            let range = text
                .lines()
                .find_map(|l| l.strip_prefix("range:"))
                .map(|v| v.trim().to_owned());
            let total = body.len() as u64;
            let (start, end, status) = match range.as_deref() {
                Some(r) if r.starts_with("bytes=") => {
                    let spec = &r[6..];
                    let (a, b) = spec.split_once('-').unwrap_or((spec, ""));
                    let start: u64 = a.parse().unwrap_or(0);
                    if start == 0 && b == "0" {
                        (0, 0, 206u16)
                    } else if honor_range {
                        let end = if b.is_empty() {
                            total - 1
                        } else {
                            b.parse().unwrap_or(total - 1)
                        };
                        (start, end, 206)
                    } else {
                        (0, total - 1, 200)
                    }
                }
                _ => (0, total - 1, 200),
            };
            let slice = &body[start as usize..=end as usize];
            let extra = if status == 206 {
                format!("Content-Range: bytes {start}-{end}/{total}\r\n")
            } else {
                String::new()
            };
            let head = format!(
                "HTTP/1.1 {status} {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n{extra}Connection: close\r\n\r\n",
                if status == 206 {
                    "Partial Content"
                } else {
                    "OK"
                },
                slice.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(slice);
        }
    });
    (format!("http://{addr}"), handle)
}

fn body() -> Vec<u8> {
    (0..200_000u32).map(|i| (i % 251) as u8).collect()
}

#[test]
fn downloads_fresh_file_sequentially() {
    let data = body();
    let (base, server) = serve(data.clone(), true);
    let client = Client::new(&base, "a=1").unwrap();
    let dest = temp_dest("fresh");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let pause = std::sync::atomic::AtomicBool::new(false);
    let mut last = 0;
    client
        .download("x", &dest, &mut |d, _| last = d, &cancel, &pause)
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), data);
    assert_eq!(last, data.len() as u64);
    server.join().unwrap();
}

#[test]
fn resumes_from_part_with_range() {
    let data = body();
    let (base, server) = serve(data.clone(), true);
    let client = Client::new(&base, "a=1").unwrap();
    let dest = temp_dest("resume");
    let part = std::path::PathBuf::from(format!("{}.part", dest.display()));
    std::fs::write(&part, &data[..5]).unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let pause = std::sync::atomic::AtomicBool::new(false);
    client
        .download("x", &dest, &mut |_, _| {}, &cancel, &pause)
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), data);
    server.join().unwrap();
}

#[test]
fn restarts_when_server_ignores_range() {
    let data = body();
    let (base, server) = serve(data.clone(), false);
    let client = Client::new(&base, "a=1").unwrap();
    let dest = temp_dest("ignored");
    let part = std::path::PathBuf::from(format!("{}.part", dest.display()));
    std::fs::write(&part, &data[..5]).unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let pause = std::sync::atomic::AtomicBool::new(false);
    client
        .download("x", &dest, &mut |_, _| {}, &cancel, &pause)
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), data);
    server.join().unwrap();
}

fn big_body() -> Vec<u8> {
    (0..10 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect()
}

#[test]
fn parallel_download_concatenates_and_cleans_parts() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let data = big_body();
    let (base, server) = serve_n(data.clone(), true, 3);
    let client = Client::new(&base, "a=1").unwrap();
    let dest = temp_dest("parallel");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let pause = std::sync::atomic::AtomicBool::new(false);
    let last = AtomicU64::new(0);
    let progress = |d, _| {
        last.store(d, Ordering::Relaxed);
    };
    client
        .download_parallel(ParallelSpec {
            path: "x",
            dest: &dest,
            ranges: 2,
            progress: &progress,
            cancel: &cancel,
            pause: &pause,
        })
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), data);
    assert_eq!(last.load(Ordering::Relaxed), data.len() as u64);
    assert!(!std::path::PathBuf::from(format!("{}.part.0", dest.display())).exists());
    assert!(!std::path::PathBuf::from(format!("{}.part.1", dest.display())).exists());
    server.join().unwrap();
}

#[test]
fn pause_holds_stream_until_released() {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    let data = body();
    let (base, server) = serve(data.clone(), true);
    let client = Client::new(&base, "a=1").unwrap();
    let dest = temp_dest("paused");
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let pause = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (d, c, p) = (dest.clone(), cancel.clone(), pause.clone());
    let worker = std::thread::spawn(move || client.download("x", &d, &mut |_, _| {}, &c, &p));
    std::thread::sleep(Duration::from_millis(250));
    assert!(!dest.exists(), "pausado não pode concluir");
    pause.store(false, Ordering::Relaxed);
    worker.join().unwrap().unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), data);
    server.join().unwrap();
}

#[test]
fn parallel_resumes_each_part() {
    let data = big_body();
    let (base, server) = serve_n(data.clone(), true, 3);
    let client = Client::new(&base, "a=1").unwrap();
    let dest = temp_dest("parallel-resume");
    let total = data.len() as u64;
    let half = (total + 1) / 2;
    let meta = PartMeta {
        path: "x".to_owned(),
        total,
        chunks: vec![(0, half - 1), (half, total - 1)],
    };
    std::fs::write(
        suffix_path(&dest, ".part.meta"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();
    std::fs::write(part_path(&dest, 0), &data[..100_000]).unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let pause = std::sync::atomic::AtomicBool::new(false);
    client
        .download_parallel(ParallelSpec {
            path: "x",
            dest: &dest,
            ranges: 2,
            progress: &|_, _| {},
            cancel: &cancel,
            pause: &pause,
        })
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), data);
    assert!(!suffix_path(&dest, ".part.meta").exists());
    server.join().unwrap();
}

fn big_body_14m() -> Vec<u8> {
    (0..14 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect()
}

#[test]
fn parallel_resume_discards_mismatched_parts_when_threads_decrease() {
    let data = big_body_14m();
    let total = data.len() as u64;
    let chunk3 = (total + 2) / 3;
    let c3 = vec![
        (0, chunk3 - 1),
        (chunk3, chunk3 * 2 - 1),
        (chunk3 * 2, total - 1),
    ];
    let dest = temp_dest("threads-3-to-2");
    std::fs::write(
        suffix_path(&dest, ".part.meta"),
        serde_json::to_string(&PartMeta {
            path: "x".into(),
            total,
            chunks: c3.clone(),
        })
        .unwrap(),
    )
    .unwrap();
    std::fs::write(part_path(&dest, 0), &data[..100_000]).unwrap();
    std::fs::write(
        part_path(&dest, 1),
        &data[c3[1].0 as usize..c3[1].0 as usize + 100_000],
    )
    .unwrap();
    std::fs::write(
        part_path(&dest, 2),
        &data[c3[2].0 as usize..c3[2].0 as usize + 50_000],
    )
    .unwrap();

    let (base, server) = serve_n(data.clone(), true, 3);
    let client = Client::new(&base, "a=1").unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let pause = std::sync::atomic::AtomicBool::new(false);
    client
        .download_parallel(ParallelSpec {
            path: "x",
            dest: &dest,
            ranges: 2,
            progress: &|_, _| {},
            cancel: &cancel,
            pause: &pause,
        })
        .unwrap();

    assert_eq!(std::fs::read(&dest).unwrap(), data);
    for i in 0..3 {
        assert!(!part_path(&dest, i).exists());
    }
    assert!(!suffix_path(&dest, ".part.meta").exists());
    server.join().unwrap();
}

#[test]
fn parallel_resume_truncates_part0_when_threads_increase() {
    let data = big_body_14m();
    let total = data.len() as u64;
    let half = total / 2;
    let c2 = vec![(0, half - 1), (half, total - 1)];
    let dest = temp_dest("threads-2-to-3");
    std::fs::write(
        suffix_path(&dest, ".part.meta"),
        serde_json::to_string(&PartMeta {
            path: "x".into(),
            total,
            chunks: c2,
        })
        .unwrap(),
    )
    .unwrap();
    // Maior que o novo chunk 0 (~4,89 MiB) para verificar truncamento seguro.
    std::fs::write(part_path(&dest, 0), &data[..6_000_000]).unwrap();
    std::fs::write(
        part_path(&dest, 1),
        &data[half as usize..half as usize + 100_000],
    )
    .unwrap();

    // chunk 0 já fecha após truncar, então só partes 1 e 2 pedem Range (1 probe + 2 GET = 3).
    let (base, server) = serve_n(data.clone(), true, 3);
    let client = Client::new(&base, "a=1").unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let pause = std::sync::atomic::AtomicBool::new(false);
    client
        .download_parallel(ParallelSpec {
            path: "x",
            dest: &dest,
            ranges: 3,
            progress: &|_, _| {},
            cancel: &cancel,
            pause: &pause,
        })
        .unwrap();

    assert_eq!(std::fs::read(&dest).unwrap(), data);
    assert!(!suffix_path(&dest, ".part.meta").exists());
    server.join().unwrap();
}

#[test]
fn sequential_download_reuses_part0_and_cleans_parallel_parts() {
    let data = big_body();
    let total = data.len() as u64;
    let half = total / 2;
    let dest = temp_dest("parallel-to-seq");
    std::fs::write(
        suffix_path(&dest, ".part.meta"),
        serde_json::to_string(&PartMeta {
            path: "x".into(),
            total,
            chunks: vec![(0, half - 1), (half, total - 1)],
        })
        .unwrap(),
    )
    .unwrap();
    std::fs::write(part_path(&dest, 0), &data[..100_000]).unwrap();
    std::fs::write(
        part_path(&dest, 1),
        &data[half as usize..half as usize + 50_000],
    )
    .unwrap();

    let (base, server) = serve(data.clone(), true);
    let client = Client::new(&base, "a=1").unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let pause = std::sync::atomic::AtomicBool::new(false);
    client
        .download("x", &dest, &mut |_, _| {}, &cancel, &pause)
        .unwrap();

    assert_eq!(std::fs::read(&dest).unwrap(), data);
    assert!(!suffix_path(&dest, ".part").exists());
    assert!(!part_path(&dest, 0).exists());
    assert!(!part_path(&dest, 1).exists());
    assert!(!suffix_path(&dest, ".part.meta").exists());
    server.join().unwrap();
}

#[test]
fn parallel_reports_ignored_range() {
    let data = big_body();
    let (base, server) = serve_n(data, false, 3);
    let client = Client::new(&base, "a=1").unwrap();
    let dest = temp_dest("parallel-ignored");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let pause = std::sync::atomic::AtomicBool::new(false);
    let result = client.download_parallel(ParallelSpec {
        path: "x",
        dest: &dest,
        ranges: 2,
        progress: &|_, _| {},
        cancel: &cancel,
        pause: &pause,
    });
    assert!(matches!(result, Err(Error::RangeIgnored)));
    server.join().unwrap();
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

#[test]
fn as_fatias_cobrem_o_arquivo_inteiro_sem_buraco() {
    let total = 40 * 1024 * 1024;
    let chunks = chunks_for(total, 4);
    assert_eq!(chunks.first().unwrap().0, 0, "começa no byte 0");
    assert_eq!(
        chunks.last().unwrap().1,
        total - 1,
        "termina no último byte"
    );
    for par in chunks.windows(2) {
        assert_eq!(par[0].1 + 1, par[1].0, "uma fatia encosta na seguinte");
    }
}

#[test]
fn arquivo_menor_que_o_minimo_vira_uma_parte_so() {
    // Cada parte pede pelo menos 4 MB, então 2 MB não se divide.
    assert_eq!(
        chunks_for(2 * 1024 * 1024, 8),
        vec![(0, 2 * 1024 * 1024 - 1)]
    );
}

#[test]
fn o_numero_de_partes_para_no_maximo_que_o_servidor_aguenta() {
    let chunks = chunks_for(100 * 1024 * 1024, 99);
    assert_eq!(chunks.len(), MAX_PARALLEL_PARTS);
    assert!(
        chunks.iter().all(|&(s, e)| e - s + 1 >= 4 * 1024 * 1024),
        "nenhuma fatia fica abaixo do mínimo"
    );
}
