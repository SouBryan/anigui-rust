//! Cliente somente leitura da nuvem Anitsu. Sem log de Cookie.

#![allow(dead_code)] // ligado à UI no próximo passo (sessão + listagem)

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub fn default_base() -> &'static str {
    crate::config::nuvem_url()
}

const MAX_PARALLEL_PARTS: usize = 8;

#[derive(Serialize, Deserialize)]
struct PartMeta {
    path: String,
    total: u64,
    chunks: Vec<(u64, u64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileInfo {
    pub name: String,
    pub is_directory: bool,
    pub size: i64,
    pub modified: String,
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DirectoryListing {
    pub path: String,
    pub parent: Option<String>,
    pub files: Vec<FileInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchResult {
    pub name: String,
    pub path: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchResponse {
    pub query: String,
    pub results: Vec<SearchResult>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ErrorDetail {
    Text { detail: String },
    Validation { detail: Vec<ValidationItem> },
    Other(serde_json::Value),
}

#[derive(Debug, Clone, Deserialize)]
pub struct ValidationItem {
    #[serde(rename = "type")]
    pub kind: String,
    pub loc: Vec<serde_json::Value>,
    pub msg: String,
}

#[derive(Debug)]
pub enum Error {
    InvalidCookie,
    Http(reqwest::Error),
    Status { status: u16, detail: String },
    Body(String),
    Cancelled,
    RangeIgnored,
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidCookie => write!(f, "cookie de sessão inválido"),
            Error::Http(e) => write!(f, "falha de rede: {e}"),
            Error::Status { status, detail } => write!(f, "HTTP {status}: {detail}"),
            Error::Body(e) => write!(f, "resposta inesperada: {e}"),
            Error::Cancelled => write!(f, "download cancelado"),
            Error::RangeIgnored => write!(f, "servidor ignorou Range; use download sequencial"),
            Error::Io(e) => write!(f, "falha de arquivo: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Error::Http(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

/// Tentativas de um `GET` antes de desistir. Desistir custa caro: no download, quem chamou cai no
/// arquivo inteiro; na listagem, o usuário fica sem a pasta.
const GET_ATTEMPTS: u32 = 3;

/// Teto de espera por `retry-after` (o servidor pede 30–47 s quando se acelera).
const MAX_RETRY_WAIT: u64 = 45;

/// Espera antes de repetir um `GET` que levou `429`/`5xx`: o `retry-after` manda, preso no teto; sem
/// cabeçalho, espera crescente (1 s, 2 s, 4 s…).
fn retry_wait(header: Option<&str>, attempt: u32) -> u64 {
    let asked = header.and_then(|value| value.trim().parse::<u64>().ok());
    asked
        .unwrap_or(1u64 << (attempt.saturating_sub(1)).min(5))
        .min(MAX_RETRY_WAIT)
}

/// Resultado de um probe de tamanho via `GET Range: bytes=0-0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Probe {
    pub total: u64,
    pub partial: bool,
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::blocking::Client,
    base: String,
    cookie: String,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Nunca imprimir o Cookie.
        f.debug_struct("Client")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

impl Client {
    pub fn new(base: &str, cookie: &str) -> Result<Self, Error> {
        if cookie.contains('\r') || cookie.contains('\n') || cookie.is_empty() {
            return Err(Error::InvalidCookie);
        }
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent("AniGUI/0.1")
            .build()?;
        Ok(Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
            cookie: cookie.to_owned(),
        })
    }

    pub fn list(&self, path: &str) -> Result<DirectoryListing, Error> {
        let url = format!("{}/api/files", self.base);
        read_json(self.get_with_retry(&url, &[("path", path)], None)?)
    }

    pub fn search(&self, q: &str) -> Result<SearchResponse, Error> {
        let url = format!("{}/api/search", self.base);
        read_json(self.get_with_retry(&url, &[("q", q)], None)?)
    }

    /// Tamanho sem baixar o arquivo. `HEAD` não funciona; usa `Range: bytes=0-0`.
    pub fn probe(&self, path: &str) -> Result<Probe, Error> {
        let resp = self.range_get(path, "0-0")?;
        let status = resp.status();
        if !status.is_success() {
            return Err(status_error(resp));
        }
        let partial = status.as_u16() == 206;
        let total = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range)
            .ok_or_else(|| Error::Body("sem Content-Range válido".to_owned()))?;
        Ok(Probe { total, partial })
    }

    /// Bytes de `start..=end` do arquivo remoto. É o que permite listar e extrair um capítulo de
    /// dentro de um contêiner de centenas de MB sem baixar o arquivo inteiro.
    pub fn range(&self, path: &str, start: u64, end: u64) -> Result<Vec<u8>, Error> {
        let resp = self.range_get(path, &format!("{start}-{end}"))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(status_error(resp));
        }
        if status.as_u16() != 206 {
            return Err(Error::RangeIgnored);
        }
        Ok(resp.bytes()?.to_vec())
    }

    /// `GET` no endpoint de download com `Range`.
    fn range_get(&self, path: &str, spec: &str) -> Result<reqwest::blocking::Response, Error> {
        let url = format!("{}/api/download", self.base);
        self.get_with_retry(&url, &[("path", path)], Some(spec))
    }

    /// `GET` repetindo quando o servidor pede (`429`/`5xx`) e respeitando o `retry-after`. No download
    /// desistir custa baixar o arquivo inteiro; na listagem custa um beco sem saída na tela (429 some
    /// depois de 30–47 s), então a espera vale nos dois. `spec` só existe no caminho com `Range`.
    fn get_with_retry(
        &self,
        url: &str,
        query: &[(&str, &str)],
        spec: Option<&str>,
    ) -> Result<reqwest::blocking::Response, Error> {
        for attempt in 1..=GET_ATTEMPTS {
            let mut req = self
                .http
                .get(url)
                .query(query)
                .header(reqwest::header::COOKIE, &self.cookie);
            req = match spec {
                Some(spec) => req.header(reqwest::header::RANGE, format!("bytes={spec}")),
                None => req.header(reqwest::header::ACCEPT, "application/json"),
            };
            let resp = req.send()?;
            let status = resp.status();
            if status.as_u16() != 429 && !status.is_server_error() {
                return Ok(resp);
            }
            if attempt == GET_ATTEMPTS {
                return Err(status_error(resp));
            }
            let asked = resp
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok());
            std::thread::sleep(Duration::from_secs(retry_wait(asked, attempt)));
        }
        Err(Error::Body("GET sem resposta".to_owned()))
    }

    /// Baixa para `dest` com `.part` e retomada sequencial. Sem hash: só tamanho.
    pub fn download(
        &self,
        path: &str,
        dest: &std::path::Path,
        progress: &mut dyn FnMut(u64, u64),
        cancel: &std::sync::atomic::AtomicBool,
        pause: &std::sync::atomic::AtomicBool,
    ) -> Result<u64, Error> {
        use std::io::{Read, Write};
        use std::sync::atomic::Ordering;

        let total = self.probe(path)?.total;
        let part = suffix_path(dest, ".part");
        // Ao trocar de threads > 1 para 1, aproveita `.part.0` se for do mesmo arquivo e limpa sobras.
        if !part.exists() {
            if let Some(meta) = read_part_meta(dest) {
                if meta.path == path && meta.total == total {
                    let p0 = part_path(dest, 0);
                    if std::fs::metadata(&p0)
                        .map(|m| m.len() <= total)
                        .unwrap_or(false)
                    {
                        let _ = std::fs::rename(&p0, &part);
                    }
                }
            }
        }
        clear_parallel_parts(dest);
        let existing = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if existing == total && total > 0 {
            std::fs::rename(&part, dest)?;
            progress(total, total);
            return Ok(total);
        }
        let start = existing.min(total);

        let url = format!("{}/api/download", self.base);
        let mut req = self
            .http
            .get(url)
            .query(&[("path", path)])
            .header(reqwest::header::COOKIE, &self.cookie)
            // Streaming: o timeout padrão de 30 s mataria arquivos grandes ou pausas longas.
            .timeout(Duration::from_secs(3600));
        if start > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={start}-"));
        }
        let mut resp = req.send()?;
        if !resp.status().is_success() {
            return Err(status_error(resp));
        }

        let (mut done, mut file) = if resp.status().as_u16() == 206 {
            let from = resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_start)
                .ok_or_else(|| Error::Body("206 sem Content-Range inicial".to_owned()))?;
            if from != start {
                return Err(Error::Body(format!(
                    "range começou em {from}, esperado {start}"
                )));
            }
            let f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&part)?;
            (start, f)
        } else {
            // Servidor ignorou o Range: recomeça do zero para não misturar bytes.
            (0, std::fs::File::create(&part)?)
        };

        let mut buf = [0u8; 64 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            wait_pause(cancel, pause)?;
            let n = resp.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            done += n as u64;
            progress(done, total);
        }
        file.flush()?;
        drop(file);
        if done != total {
            return Err(Error::Body(format!("tamanho final {done} != {total}")));
        }
        std::fs::rename(&part, dest)?;
        Ok(done)
    }

    /// Baixa em `ranges` partes paralelas, cada uma em `.part.N`, concatenando no fim.
    /// Retoma pelo tamanho de cada parte; cancelar deixa as partes para a próxima execução.
    pub fn download_parallel(&self, job: ParallelSpec) -> Result<u64, Error> {
        use std::sync::atomic::{AtomicU64, Ordering};

        let ParallelSpec {
            path,
            dest,
            ranges,
            progress,
            cancel,
            pause,
        } = job;

        let total = self.probe(path)?.total;
        if total == 0 {
            return Err(Error::Body("arquivo vazio".to_owned()));
        }
        let chunks = chunks_for(total, ranges);
        prepare_parallel_parts(dest, path, total, &chunks)?;

        // O progresso começa no que já estava no disco, senão a barra volta para zero ao retomar.
        let done = AtomicU64::new(bytes_on_disk(dest, &chunks));
        progress(done.load(Ordering::Relaxed), total);

        let job = PartsJob {
            url: &format!("{}/api/download", self.base),
            cookie: self.cookie.as_str(),
            path,
            dest,
            chunks: &chunks,
            total,
            done: &done,
            progress,
            cancel,
            pause,
        };
        fetch_parts(&job)?;
        join_parts(dest, &chunks, total)
    }
}

/// O pedido de download em partes paralelas: o caminho no servidor, onde gravar, em quantas partes,
/// quem acompanha o progresso e as duas bandeiras do trabalho.
pub struct ParallelSpec<'a> {
    pub path: &'a str,
    pub dest: &'a std::path::Path,
    pub ranges: u32,
    pub progress: &'a (dyn Fn(u64, u64) + Send + Sync),
    pub cancel: &'a std::sync::atomic::AtomicBool,
    pub pause: &'a std::sync::atomic::AtomicBool,
}

/// O que uma parte precisa para baixar: endereço, fatia, o contador do progresso e o que a thread
/// deve gravar. Montada uma vez e compartilhada entre as threads.
struct PartsJob<'a> {
    url: &'a str,
    cookie: &'a str,
    path: &'a str,
    dest: &'a std::path::Path,
    chunks: &'a [(u64, u64)],
    total: u64,
    done: &'a std::sync::atomic::AtomicU64,
    progress: &'a (dyn Fn(u64, u64) + Send + Sync),
    cancel: &'a std::sync::atomic::AtomicBool,
    pause: &'a std::sync::atomic::AtomicBool,
}

/// Fatias do arquivo, uma por parte: no máximo `MAX_PARALLEL_PARTS`, cada uma com pelo menos 4 MB
/// e a última cortada no total.
fn chunks_for(total: u64, ranges: u32) -> Vec<(u64, u64)> {
    let n = ranges.clamp(1, MAX_PARALLEL_PARTS as u32) as u64;
    let chunk = ((total + n - 1) / n).max(4 * 1024 * 1024);
    let mut chunks = Vec::new();
    let mut start = 0u64;
    while start < total {
        let end = (start + chunk).min(total) - 1;
        chunks.push((start, end));
        start = end + 1;
    }
    chunks
}

/// Bytes já gravados nas partes de uma execução anterior, para o progresso começar certo.
fn bytes_on_disk(dest: &std::path::Path, chunks: &[(u64, u64)]) -> u64 {
    let mut have = 0u64;
    for (i, &(s, e)) in chunks.iter().enumerate() {
        let len = std::fs::metadata(part_path(dest, i))
            .map(|m| m.len())
            .unwrap_or(0);
        have += len.min(e - s + 1);
    }
    have
}

/// Baixa todas as fatias em paralelo, uma thread por parte. O primeiro erro é o que volta.
fn fetch_parts(job: &PartsJob) -> Result<(), Error> {
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for (i, &(s, e)) in job.chunks.iter().enumerate() {
            handles.push(scope.spawn(move || fetch_part(job, i, s, e)));
        }
        let mut first: Option<Error> = None;
        for handle in handles {
            match handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    first.get_or_insert(e);
                }
                Err(_) => {
                    first.get_or_insert(Error::Body("thread de download falhou".to_owned()));
                }
            }
        }
        match first {
            Some(e) => Err(e),
            None => Ok(()),
        }
    })
}

/// Uma parte: retoma do que já está no `.part`, pede o intervalo por Range, grava até fechar e
/// confere o tamanho. A thread nunca toca no destino final.
fn fetch_part(job: &PartsJob, index: usize, start: u64, end: u64) -> Result<(), Error> {
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;

    let part = part_path(job.dest, index);
    let len = end - start + 1;
    let have = std::fs::metadata(&part)
        .map(|m| m.len())
        .unwrap_or(0)
        .min(len);
    if have == len {
        return Ok(());
    }
    let from = start + have;
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(3600))
        .user_agent("AniGUI/0.1")
        .build()?;
    let mut resp = http
        .get(job.url)
        .query(&[("path", job.path)])
        .header(reqwest::header::COOKIE, job.cookie)
        .header(reqwest::header::RANGE, format!("bytes={from}-{end}"))
        .send()?;
    let status = resp.status();
    if status.as_u16() == 200 {
        return Err(Error::RangeIgnored);
    }
    if status.as_u16() != 206 {
        return Err(status_error(resp));
    }
    let cr = resp
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_range_start)
        .ok_or_else(|| Error::Body("206 sem Content-Range".to_owned()))?;
    if cr != from {
        return Err(Error::Body(format!(
            "range começou em {cr}, esperado {from}"
        )));
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&part)?;
    let mut buf = [0u8; 64 * 1024];
    let mut got = have;
    loop {
        if job.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        wait_pause(job.cancel, job.pause)?;
        let k = resp.read(&mut buf)?;
        if k == 0 {
            break;
        }
        file.write_all(&buf[..k])?;
        got += k as u64;
        job.done.fetch_add(k as u64, Ordering::Relaxed);
        (job.progress)(job.done.load(Ordering::Relaxed), job.total);
    }
    file.flush()?;
    if got != len {
        return Err(Error::Body(format!(
            "parte {index} com {got} de {len} bytes"
        )));
    }
    Ok(())
}

/// Junta as partes num `.part.final`, confere o tamanho e troca pelo destino. Só aqui o arquivo
/// final aparece, e as partes somem no caminho.
fn join_parts(dest: &std::path::Path, chunks: &[(u64, u64)], total: u64) -> Result<u64, Error> {
    use std::io::Write;

    let joined = suffix_path(dest, ".part.final");
    {
        let mut out = std::fs::File::create(&joined)?;
        for (i, &(s, e)) in chunks.iter().enumerate() {
            let part = part_path(dest, i);
            let len = std::fs::metadata(&part)?.len();
            if len != e - s + 1 {
                return Err(Error::Body(format!("parte {i} incompleta")));
            }
            let mut input = std::fs::File::open(&part)?;
            std::io::copy(&mut input, &mut out)?;
            let _ = std::fs::remove_file(&part);
        }
        out.flush()?;
    }
    if std::fs::metadata(&joined)?.len() != total {
        return Err(Error::Body(
            "arquivo concatenado com tamanho errado".to_owned(),
        ));
    }
    if dest.exists() {
        std::fs::remove_file(dest)?;
    }
    std::fs::rename(&joined, dest)?;
    let _ = std::fs::remove_file(suffix_path(dest, ".part.meta"));
    Ok(total)
}

fn suffix_path(dest: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let mut os = dest.as_os_str().to_owned();
    os.push(suffix);
    std::path::PathBuf::from(os)
}

fn part_path(dest: &std::path::Path, index: usize) -> std::path::PathBuf {
    suffix_path(dest, &format!(".part.{index}"))
}

fn read_part_meta(dest: &std::path::Path) -> Option<PartMeta> {
    let raw = std::fs::read_to_string(suffix_path(dest, ".part.meta")).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Remove parciais incompatíveis ao retomar após mudar `threads` ou trocar de modo.
/// A parte 0 começa sempre no byte 0, então é aproveitada (e truncada se encolheu) quando
/// `path` e `total` batem; partes `1+` só ficam se o intervalo `(start, end)` for idêntico.
fn prepare_parallel_parts(
    dest: &std::path::Path,
    path: &str,
    total: u64,
    chunks: &[(u64, u64)],
) -> Result<(), Error> {
    let _ = std::fs::remove_file(suffix_path(dest, ".part"));
    let _ = std::fs::remove_file(suffix_path(dest, ".part.final"));

    let valid_meta = read_part_meta(dest).filter(|m| m.path == path && m.total == total);
    for (i, &(s, e)) in chunks.iter().enumerate() {
        let part = part_path(dest, i);
        if !part.exists() {
            continue;
        }
        let max_len = e - s + 1;
        let matches = match &valid_meta {
            Some(meta) if i == 0 => {
                if let Ok(m) = std::fs::metadata(&part) {
                    if m.len() > max_len {
                        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&part) {
                            f.set_len(max_len).is_ok()
                        } else {
                            false
                        }
                    } else {
                        true
                    }
                } else {
                    false
                }
            }
            Some(meta) => {
                meta.chunks.get(i) == Some(&(s, e))
                    && std::fs::metadata(&part)
                        .map(|m| m.len() <= max_len)
                        .unwrap_or(false)
            }
            None => false,
        };
        if !matches {
            let _ = std::fs::remove_file(&part);
        }
    }
    for i in chunks.len()..MAX_PARALLEL_PARTS {
        let _ = std::fs::remove_file(part_path(dest, i));
    }

    let meta = PartMeta {
        path: path.to_owned(),
        total,
        chunks: chunks.to_vec(),
    };
    let text = serde_json::to_string(&meta).map_err(|e| Error::Body(e.to_string()))?;
    std::fs::write(suffix_path(dest, ".part.meta"), text)?;
    Ok(())
}

pub fn clear_parallel_parts(dest: &std::path::Path) {
    for i in 0..MAX_PARALLEL_PARTS {
        let _ = std::fs::remove_file(part_path(dest, i));
    }
    let _ = std::fs::remove_file(suffix_path(dest, ".part.final"));
    let _ = std::fs::remove_file(suffix_path(dest, ".part.meta"));
}

pub fn has_partial_files(dest: &std::path::Path) -> bool {
    if suffix_path(dest, ".part").exists()
        || suffix_path(dest, ".part.final").exists()
        || suffix_path(dest, ".part.meta").exists()
    {
        return true;
    }
    (0..MAX_PARALLEL_PARTS).any(|i| part_path(dest, i).exists())
}

/// Pausa mantendo a conexão aberta; se o servidor derrubar, a próxima tentativa
/// retoma pelo `.part`. `shortcut`: pausa longa pode custar a conexão, aceitável.
fn wait_pause(
    cancel: &std::sync::atomic::AtomicBool,
    pause: &std::sync::atomic::AtomicBool,
) -> Result<(), Error> {
    use std::sync::atomic::Ordering;
    while pause.load(Ordering::Relaxed) {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    Ok(())
}

fn read_json<T: for<'de> Deserialize<'de>>(resp: reqwest::blocking::Response) -> Result<T, Error> {
    if !resp.status().is_success() {
        return Err(status_error(resp));
    }
    resp.json::<T>().map_err(|e| Error::Body(e.to_string()))
}

fn status_error(resp: reqwest::blocking::Response) -> Error {
    let status = resp.status().as_u16();
    let body = resp.text().unwrap_or_default();
    let detail = serde_json::from_str::<ErrorDetail>(&body)
        .map(|d| match d {
            ErrorDetail::Text { detail } => detail,
            ErrorDetail::Validation { detail } => detail
                .first()
                .map(|v| v.msg.clone())
                .unwrap_or_else(|| "validação".to_owned()),
            ErrorDetail::Other(v) => v.to_string(),
        })
        .unwrap_or_else(|_| body.chars().take(200).collect());
    Error::Status { status, detail }
}

/// `Content-Range: bytes 0-0/52921308` -> 52921308. O 416 devolve o formato
/// não convencional (`bytes 0-0/TOTAL`), então quem chama decide pelo status.
pub fn parse_content_range(value: &str) -> Option<u64> {
    let total = value.rsplit('/').next()?.trim();
    if total == "*" {
        return None;
    }
    total.parse().ok()
}

/// `Content-Range: bytes 1048576-.../TOTAL` -> 1048576.
pub fn parse_content_range_start(value: &str) -> Option<u64> {
    let rest = value.strip_prefix("bytes ")?;
    rest.split('-').next()?.trim().parse().ok()
}

#[cfg(test)]
mod tests;
