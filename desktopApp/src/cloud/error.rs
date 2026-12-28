//! Erros da API da nuvem.

use serde::Deserialize;
use std::fmt;

/// Formatos que a API usa para explicar um erro.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum ErrorDetail {
    Text { detail: String },
    Validation { detail: Vec<ValidationItem> },
    Other(serde_json::Value),
}

/// Um erro de validação da API.
#[derive(Debug, Clone, Deserialize)]
// `kind` e `loc` não são lidos, mas são obrigatórios: é por eles que o serde separa este formato dos
// outros de `ErrorDetail`. Sem os campos, outra resposta passaria a cair aqui.
#[allow(dead_code)]
pub(crate) struct ValidationItem {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) loc: Vec<serde_json::Value>,
    pub(crate) msg: String,
}

/// Falha ao falar com a nuvem ou ao gravar o que ela mandou.
#[derive(Debug)]
pub(crate) enum Error {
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

/// Transforma uma resposta de erro em [`Error::Status`], com o detalhe que a API der.
pub(crate) fn status_error(resp: reqwest::blocking::Response) -> Error {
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
