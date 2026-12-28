//! Cliente somente leitura da nuvem Anitsu. Sem log de Cookie.

#![allow(dead_code)] // ligado à UI no próximo passo (sessão + listagem)

use crate::cloud::error::status_error;
use crate::config;
pub(crate) mod download;
pub(crate) mod error;
pub(crate) mod types;

pub(crate) use download::{ParallelSpec, clear_parallel_parts, has_partial_files};
pub(crate) use error::Error;
pub(crate) use types::{DirectoryListing, FileInfo, Probe, SearchResponse, SearchResult};

use std::fmt;
use std::time::Duration;

use serde::Deserialize;

pub fn default_base() -> &'static str {
    crate::config::nuvem_url()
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
}

fn read_json<T: for<'de> Deserialize<'de>>(resp: reqwest::blocking::Response) -> Result<T, Error> {
    if !resp.status().is_success() {
        return Err(status_error(resp));
    }
    resp.json::<T>().map_err(|e| Error::Body(e.to_string()))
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

pub(crate) fn remote_url(path: &str) -> String {
    let mut url =
        url::Url::parse(&format!("{}/api/download", config::nuvem_url())).expect("URL da config");
    url.query_pairs_mut().append_pair("path", path);
    url.to_string()
}

#[cfg(test)]
mod tests;
