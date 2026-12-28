use super::*;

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
    let half = total.div_ceil(2);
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
    let chunk3 = total.div_ceil(3);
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

#[test]
fn sem_range_o_download_em_partes_cai_no_sequencial() {
    let data = big_body();
    let (base, _server) = serve_n(data.clone(), false, 5);
    let client = Client::new(&base, "a=1").unwrap();
    let dest = temp_dest("ranges-fallback");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let pause = std::sync::atomic::AtomicBool::new(false);
    let bytes = client
        .download_ranges(ParallelSpec {
            path: "x",
            dest: &dest,
            ranges: 2,
            progress: &|_, _| {},
            cancel: &cancel,
            pause: &pause,
        })
        .unwrap();
    assert_eq!(bytes, data.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), data);
    assert!(!has_partial_files(&dest), "as partes não sobram no disco");
    let _ = std::fs::remove_file(&dest);
}
