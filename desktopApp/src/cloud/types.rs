//! O que a API da nuvem devolve.

use serde::Deserialize;
use serde::Serialize;

/// Arquivo ou pasta numa listagem.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct FileInfo {
    pub(crate) name: String,
    pub(crate) is_directory: bool,
    pub(crate) size: i64,
    pub(crate) modified: String,
    pub(crate) extension: Option<String>,
}

/// Conteúdo de uma pasta do acervo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct DirectoryListing {
    pub(crate) path: String,
    pub(crate) parent: Option<String>,
    pub(crate) files: Vec<FileInfo>,
}

/// Um resultado da busca do servidor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct SearchResult {
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) kind: String,
}

/// Resposta da busca do servidor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct SearchResponse {
    pub(crate) query: String,
    pub(crate) results: Vec<SearchResult>,
}

/// Resultado de um probe de tamanho via `GET Range: bytes=0-0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Probe {
    pub(crate) total: u64,
    pub(crate) partial: bool,
}
