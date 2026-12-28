
use super::*;

#[test]
fn parses_range_header() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.write_all(b"GET /abc HTTP/1.1\r\nHost: x\r\nRange: bytes=0-99\r\n\r\n")
            .unwrap();
        let req = read_request(&mut s).unwrap();
        assert_eq!(req.method, "GET");
        assert_eq!(req.path, "/abc");
        assert_eq!(req.range.as_deref(), Some("bytes=0-99"));
    });
    let mut client = TcpStream::connect(addr).unwrap();
    client
        .write_all(b"GET /abc HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    std::thread::sleep(Duration::from_millis(50));
}

#[test]
fn proxy_forwards_cookie_and_range() {
    use std::io::{Read, Write};

    let body: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let payload = body.clone();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let n = s.read(&mut buf).unwrap();
        let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
        assert!(req.contains("cookie: a=1"), "{req}");
        assert!(req.contains("range: bytes=10-19"), "{req}");
        let slice = &payload[10..20];
        let head = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes 10-19/{}\r\nContent-Type: video/mp4\r\nConnection: close\r\n\r\n",
            slice.len(),
            payload.len()
        );
        s.write_all(head.as_bytes()).unwrap();
        s.write_all(slice).unwrap();
    });

    let upstream = format!("http://{addr}/api/download");
    let (url, _stream) = start_proxy_with("Ani/File.mkv", "a=1", &upstream).unwrap();
    let token = url.rsplit('/').next().unwrap();
    let host = url.trim_start_matches("http://").split('/').next().unwrap();
    let mut client = TcpStream::connect(host).unwrap();
    write!(
            client,
            "GET /{token}/stream HTTP/1.1\r\nHost: local\r\nRange: bytes=10-19\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
    let mut resp = Vec::new();
    client.read_to_end(&mut resp).unwrap();
    let text = String::from_utf8_lossy(&resp);
    assert!(text.contains("206 Partial Content"), "{text}");
    assert!(resp.ends_with(&body[10..20]));
    server.join().unwrap();
}

#[test]
fn proxy_espera_o_pedido_que_demora_a_chegar() {
    // Token errado de propósito: a resposta 403 não precisa de nuvem.
    let (url, _stream) = start_proxy_with("Ani/File.mkv", "a=1", "http://127.0.0.1:1/x").unwrap();
    let host = url.trim_start_matches("http://").split('/').next().unwrap();
    let mut client = TcpStream::connect(host).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    client.write_all(b"GET /errado HTTP/1.1\r\n\r\n").unwrap();
    let mut resp = String::new();
    client.read_to_string(&mut resp).unwrap();
    assert!(resp.contains("403 Forbidden"), "{resp}");
}

#[test]
fn proxy_repete_com_o_cookie_novo_quando_a_nuvem_recusa() {
    use std::io::{Read, Write};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        // Enquanto o Cookie for o velho, a nuvem recusa; com o novo, manda o pedaço.
        for _ in 0..4 {
            let Ok((mut s, _)) = listener.accept() else {
                return;
            };
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
            if req.contains("cookie: sessao=velha") {
                let _ = s.write_all(
                    b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                continue;
            }
            let body = b"quadro";
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Type: video/mp4\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(body);
            return;
        }
    });

    let upstream = format!("http://{addr}/api/download");
    let (url, handle) = start_proxy_with("Mangas/Ep 1.mkv", "sessao=velha", &upstream).unwrap();
    // É o que o app faz ao ver `denied`: renova a sessão e troca o Cookie do proxy.
    let cell = handle.cookie.clone();
    let renew = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        *cell.lock().unwrap() = "sessao=nova".to_owned();
    });

    let token = url.rsplit('/').next().unwrap();
    let host = url.trim_start_matches("http://").split('/').next().unwrap();
    let mut client = TcpStream::connect(host).unwrap();
    write!(
        client,
        "GET /{token}/stream HTTP/1.1\r\nHost: local\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut resp = Vec::new();
    client.read_to_end(&mut resp).unwrap();
    let text = String::from_utf8_lossy(&resp);
    assert!(text.contains("206 Partial Content"), "{text}");
    assert!(resp.ends_with(b"quadro"));
    assert!(
        handle.denied.load(Ordering::Relaxed),
        "o proxy avisa o app para renovar"
    );
    renew.join().unwrap();
    server.join().unwrap();
}

#[test]
fn kind_parse_rejects_embedded() {
    assert!(matches!(Kind::parse("mpv"), Some(Kind::Mpv)));
    assert!(matches!(Kind::parse("vlc"), Some(Kind::Vlc)));
    assert!(Kind::parse("embedded").is_none());
}

#[test]
fn multi_proxy_routes_each_item_and_rejects_oob() {
    assert_eq!(parse_route("/abc/0", "abc", 3), Some(0));
    assert_eq!(parse_route("/abc/2", "abc", 3), Some(2));
    assert_eq!(parse_route("/abc/3", "abc", 3), None);
    assert_eq!(parse_route("/abc/stream", "abc", 1), Some(0));
    assert_eq!(parse_route("/other/0", "abc", 3), None);
}

#[test]
fn build_m3u8_respects_player_start_behavior() {
    let titles = ["Ep 01", "Ep 02", "Ep 03"];
    let urls = vec![
        "http://127.0.0.1:1/t/0".to_owned(),
        "http://127.0.0.1:1/t/1".to_owned(),
        "http://127.0.0.1:1/t/2".to_owned(),
    ];
    let mpv = build_m3u8(Kind::Mpv, &titles, &urls, 1);
    assert!(mpv.contains("Ep 01") && mpv.contains("Ep 02") && mpv.contains("Ep 03"));
    let vlc = build_m3u8(Kind::Vlc, &titles, &urls, 1);
    assert!(!vlc.contains("Ep 01") && vlc.contains("Ep 02") && vlc.contains("Ep 03"));
}
