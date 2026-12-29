//! Proxy local que põe o Cookie da sessão nos pedidos dos players.

use crate::player::external::Stream;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Cookie da sessão, compartilhado com o app: o proxy relê o valor a cada pedido, então
/// renovar a sessão no meio de um filme já vale para o próximo Range do player.
type CookieCell = Arc<Mutex<String>>;

/// Proxy vivo. `denied` avisa o app que o servidor recusou o Cookie (`401`) e que a sessão
/// precisa ser renovada; a resposta ao player fica esperando o Cookie novo.
pub(crate) struct ProxyHandle {
    pub(crate) cookie: CookieCell,
    pub(crate) denied: Arc<AtomicBool>,
    pub(crate) stream: Stream,
}

/// Quantas vezes o pedido é repetido enquanto o app troca o Cookie recusado.
const UNAUTHORIZED_RETRIES: u32 = 4;

/// Sobe um HTTP local que repassa GET/HEAD com Cookie e Range para a nuvem.
pub(crate) fn start_proxy(remote: &str, cookie: &str) -> Result<(String, ProxyHandle), String> {
    start_proxy_with(
        remote,
        cookie,
        &format!("{}/api/download", crate::config::nuvem_url()),
    )
}

/// Sobe um proxy local para múltiplos itens (`/<token>/<indice>`).
pub(crate) fn start_multi_proxy(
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
            stream: Stream {
                stop,
                addr,
                playlist: None,
            },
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
mod tests;
