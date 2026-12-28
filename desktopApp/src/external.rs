//! Players externos (MPV e VLC). Para arquivos remotos, um proxy local injeta o
//! Cookie da sessão e repassa Range, então o player nunca recebe o Cookie.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy)]
pub enum Kind {
    Mpv,
    Vlc,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "mpv" => Some(Kind::Mpv),
            "vlc" => Some(Kind::Vlc),
            _ => None,
        }
    }
}

/// Enquanto existir, o proxy continua aceitando conexões do player.
pub struct Stream {
    stop: Arc<AtomicBool>,
    addr: std::net::SocketAddr,
}

/// Processo do player externo + proxy local (quando o arquivo é remoto).
pub struct Launch {
    pub stream: Option<Stream>,
    pub child: std::process::Child,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Acorda o accept bloqueante para a thread sair.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
    }
}

/// Cookie da sessão, compartilhado com o app: o proxy relê o valor a cada pedido, então
/// renovar a sessão no meio de um filme já vale para o próximo Range do player.
pub type CookieCell = Arc<Mutex<String>>;

/// Proxy vivo. `denied` avisa o app que o servidor recusou o Cookie (`401`) e que a sessão
/// precisa ser renovada; a resposta ao player fica esperando o Cookie novo.
pub struct ProxyHandle {
    pub cookie: CookieCell,
    pub denied: Arc<AtomicBool>,
    pub stream: Stream,
}

/// Quantas vezes o pedido é repetido enquanto o app troca o Cookie recusado.
const UNAUTHORIZED_RETRIES: u32 = 4;

fn exe_path(kind: &Kind, configured: &str) -> String {
    if !configured.is_empty() {
        return configured.to_owned();
    }
    match kind {
        Kind::Mpv => "mpv".to_owned(),
        Kind::Vlc => {
            #[cfg(target_os = "windows")]
            {
                for base in ["ProgramFiles", "ProgramFiles(x86)"] {
                    if let Some(root) = std::env::var_os(base) {
                        let path = std::path::PathBuf::from(root).join("VideoLAN/VLC/vlc.exe");
                        if path.exists() {
                            return path.display().to_string();
                        }
                    }
                }
            }
            "vlc".to_owned()
        }
    }
}

/// Abre o player. `remote` é o path na nuvem; `local` é um arquivo já baixado.
/// Devolve o proxy (se houver) que precisa viver enquanto o player toca.
pub fn launch(
    kind: Kind,
    title: &str,
    local: Option<&str>,
    remote: Option<(&str, &str)>,
    configured: &str,
) -> Result<Launch, String> {
    let mut stream = None;
    let url = if let Some(file) = local {
        file.to_owned()
    } else if let Some((path, cookie)) = remote {
        let (url, handle) = start_proxy(path, cookie)?;
        stream = Some(handle.stream);
        url
    } else {
        return Err("sem mídia para abrir".to_owned());
    };

    let exe = exe_path(&kind, configured);
    let mut cmd = std::process::Command::new(&exe);
    match kind {
        Kind::Mpv => {
            cmd.arg(format!("--title={title}"));
            cmd.arg("--force-window=yes");
            cmd.arg(&url);
        }
        Kind::Vlc => {
            cmd.arg(&url);
        }
    }
    let child = cmd.spawn().map_err(|e| format!("não abriu {exe}: {e}"))?;
    Ok(Launch { stream, child })
}

/// Abre o player com uma fila inteira de episódios remotos (playlist ou pasta).
pub fn launch_queue(
    kind: Kind,
    items: &[(&str, &str)],
    start: usize,
    cookie: &str,
    configured: &str,
) -> Result<Launch, String> {
    if items.is_empty() {
        return Err("sem mídia para abrir".to_owned());
    }
    if items.len() == 1 {
        return launch(
            kind,
            items[0].0,
            None,
            Some((items[0].1, cookie)),
            configured,
        );
    }

    let start = start.min(items.len() - 1);
    let remotes: Vec<String> = items
        .iter()
        .map(|(_, remote)| (*remote).to_owned())
        .collect();
    let (urls, handle) = start_multi_proxy(&remotes, cookie)?;
    let titles: Vec<&str> = items.iter().map(|(title, _)| *title).collect();
    let m3u = build_m3u8(kind, &titles, &urls, start);
    let playlist_path =
        std::env::temp_dir().join(format!("anigui-playlist-{}.m3u8", std::process::id()));
    std::fs::write(&playlist_path, m3u).map_err(|e| format!("gravar playlist temporária: {e}"))?;

    let exe = exe_path(&kind, configured);
    let mut cmd = std::process::Command::new(&exe);
    match kind {
        Kind::Mpv => {
            cmd.arg("--force-window=yes");
            cmd.arg(format!("--playlist-start={start}"));
            cmd.arg(format!("--playlist={}", playlist_path.display()));
        }
        Kind::Vlc => {
            cmd.arg(&playlist_path);
        }
    }
    let child = cmd.spawn().map_err(|e| format!("não abriu {exe}: {e}"))?;
    Ok(Launch {
        stream: Some(handle.stream),
        child,
    })
}

fn build_m3u8(kind: Kind, titles: &[&str], urls: &[String], start: usize) -> String {
    let from = match kind {
        // MPV recebe `--playlist-start=<start>`, então mantém os anteriores para voltar.
        Kind::Mpv => 0,
        // VLC não tem `--playlist-start` portável na CLI, então inicia da posição escolhida.
        Kind::Vlc => start.min(titles.len().saturating_sub(1)),
    };
    let mut out = String::from("#EXTM3U\n");
    for (title, url) in titles.iter().zip(urls.iter()).skip(from) {
        let clean = title.replace(['\r', '\n'], " ");
        out.push_str(&format!("#EXTINF:-1,{clean}\n{url}\n"));
    }
    out
}

/// Sobe um HTTP local que repassa GET/HEAD com Cookie e Range para a nuvem.
pub fn start_proxy(remote: &str, cookie: &str) -> Result<(String, ProxyHandle), String> {
    start_proxy_with(
        remote,
        cookie,
        &format!("{}/api/download", crate::config::nuvem_url()),
    )
}

/// Sobe um proxy local para múltiplos itens (`/<token>/<indice>`).
pub fn start_multi_proxy(
    remotes: &[String],
    cookie: &str,
) -> Result<(Vec<String>, ProxyHandle), String> {
    let upstream = format!("{}/api/download", crate::config::nuvem_url());
    start_multi_proxy_with(remotes, cookie, &upstream)
}

fn start_proxy_with(
    remote: &str,
    cookie: &str,
    upstream: &str,
) -> Result<(String, ProxyHandle), String> {
    let (mut urls, stream) = start_multi_proxy_with(&[remote.to_owned()], cookie, upstream)?;
    let base = urls.pop().unwrap_or_default();
    let url = base
        .rsplit_once('/')
        .map(|(prefix, _)| prefix.to_owned())
        .unwrap_or(base);
    Ok((url, stream))
}

fn start_multi_proxy_with(
    remotes: &[String],
    cookie: &str,
    upstream: &str,
) -> Result<(Vec<String>, ProxyHandle), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("proxy: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("proxy: {e}"))?;
    let addr = listener.local_addr().map_err(|e| format!("proxy: {e}"))?;
    let token = format!("{:016x}", rand::random::<u64>());
    let stop = Arc::new(AtomicBool::new(false));

    let urls = (0..remotes.len())
        .map(|i| format!("http://127.0.0.1:{}/{}/{}", addr.port(), token, i))
        .collect();
    let stop_thread = stop.clone();
    let cookie: CookieCell = Arc::new(Mutex::new(cookie.to_owned()));
    let denied = Arc::new(AtomicBool::new(false));
    let accept_cookie = cookie.clone();
    let accept_denied = denied.clone();
    let inner_token = token.clone();
    let remotes = Arc::new(remotes.to_vec());
    let upstream = upstream.to_owned();
    std::thread::spawn(move || {
        while !stop_thread.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((socket, _)) => {
                    // No macOS e no Windows a conexão herda o modo não bloqueante da escuta, e um
                    // pedido que demorasse um instante derrubava o player.
                    if socket.set_nonblocking(false).is_err() {
                        continue;
                    }
                    let cookie = accept_cookie.clone();
                    let denied = accept_denied.clone();
                    let token = inner_token.clone();
                    let remotes = remotes.clone();
                    let upstream = upstream.clone();
                    std::thread::spawn(move || {
                        let relay = Relay {
                            token: &token,
                            remotes: &remotes,
                            cookie: &cookie,
                            upstream: &upstream,
                            denied: &denied,
                        };
                        let _ = relay.serve(socket);
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(_) => break,
            }
        }
    });

    Ok((
        urls,
        ProxyHandle {
            cookie,
            denied,
            stream: Stream { stop, addr },
        },
    ))
}

struct Request {
    method: String,
    path: String,
    range: Option<String>,
}

fn read_request(socket: &mut TcpStream) -> Option<Request> {
    let _ = socket.set_read_timeout(Some(Duration::from_secs(10)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 32 * 1024 {
        let n = socket.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let head = String::from_utf8_lossy(&buf);
    let mut lines = head.lines();
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_owned();
    let path = first.next()?.to_owned();
    let range = lines.find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case("range").then(|| v.trim().to_owned())
    });
    Some(Request {
        method,
        path,
        range,
    })
}

fn parse_route(req_path: &str, token: &str, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let trimmed = req_path.trim_start_matches('/');
    let rest = trimmed.strip_prefix(token)?;
    if rest.is_empty() {
        return Some(0);
    }
    let after_slash = rest.strip_prefix('/')?;
    if after_slash.is_empty() {
        return Some(0);
    }
    let seg = after_slash.split('/').next().unwrap_or("");
    if let Ok(idx) = seg.parse::<usize>() {
        return (idx < count).then_some(idx);
    }
    // Compatibilidade com URL única `/<token>/stream`.
    Some(0)
}

/// O que toda conexão do proxy precisa saber: o token da URL, os itens servidos, o Cookie
/// compartilhado, o endereço da nuvem e a bandeira de "a nuvem recusou o Cookie".
struct Relay<'a> {
    token: &'a str,
    remotes: &'a [String],
    cookie: &'a CookieCell,
    upstream: &'a str,
    denied: &'a AtomicBool,
}

impl Relay<'_> {
    /// Pede o arquivo à nuvem. Se o servidor recusar o Cookie (`401`), avisa o app e espera ele
    /// renovar a sessão antes de repetir: um token vencendo não pode matar o filme no meio.
    fn fetch(
        &self,
        path: &str,
        range: Option<&str>,
    ) -> Result<reqwest::blocking::Response, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(3600))
            .user_agent("AniGUI/0.3")
            .build()
            .map_err(|e| e.to_string())?;
        for tentativa in 1..=UNAUTHORIZED_RETRIES {
            let value = self.cookie.lock().map(|c| c.clone()).unwrap_or_default();
            let mut request = client
                .get(self.upstream)
                .query(&[("path", path)])
                .header(reqwest::header::COOKIE, value);
            if let Some(range) = range {
                request = request.header(reqwest::header::RANGE, range);
            }
            let resp = request.send().map_err(|e| e.to_string())?;
            if resp.status().as_u16() != 401 || tentativa == UNAUTHORIZED_RETRIES {
                return Ok(resp);
            }
            self.denied.store(true, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(250));
        }
        Err("proxy: sem resposta da nuvem".to_owned())
    }

    fn serve(&self, mut socket: TcpStream) -> Result<(), String> {
        let Some(req) = read_request(&mut socket) else {
            return Ok(());
        };
        let Some(idx) = parse_route(&req.path, self.token, self.remotes.len()) else {
            let _ = socket.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            return Ok(());
        };
        let path = &self.remotes[idx];
        let mut resp = self.fetch(path, req.range.as_deref())?;
        let status = resp.status();
        let code = format!(
            "{} {}",
            status.as_u16(),
            status.canonical_reason().unwrap_or("OK")
        );
        let length = resp
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let content_range = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("video/mp4")
            .to_owned();

        let mut head = format!(
            "HTTP/1.1 {code}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n"
        );
        if let Some(len) = &length {
            head.push_str(&format!("Content-Length: {len}\r\n"));
        } else if req.method == "HEAD" {
            head.push_str("Content-Length: 0\r\n");
        }
        if let Some(range) = &content_range {
            head.push_str(&format!("Content-Range: {range}\r\n"));
        }
        head.push_str("\r\n");
        socket
            .write_all(head.as_bytes())
            .map_err(|e| e.to_string())?;
        if req.method == "HEAD" {
            return Ok(());
        }

        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = resp.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            socket.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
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
        let (url, _stream) =
            start_proxy_with("Ani/File.mkv", "a=1", "http://127.0.0.1:1/x").unwrap();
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
}
