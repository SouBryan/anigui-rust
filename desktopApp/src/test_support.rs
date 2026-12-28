//! Montagem comum aos testes: o `App` sem janela e os servidores locais.

use crate::app::App;
use crate::catalog::entry::Entry;
use crate::cloud::types::FileInfo;
use crate::library::explorer::state::View;
use crate::playlist::model::Item;
use crate::{catalog, playlist, settings};
use eframe::egui::Pos2;
use eframe::egui::{Rect, pos2, vec2};

/// `App` sem janela e sem rede: no modo demo, que pula o disco, com as preferências no padrão.
pub(crate) fn app_de_teste() -> App {
    App::base(None, View::Grid, true, settings::Settings::default())
}

/// Entrada de catálogo com o mínimo que a busca local olha.
pub(crate) fn entrada_do_catalogo(nome: &str) -> catalog::Entry {
    catalog::Entry {
        id: 1,
        name: nome.to_owned(),
        path: format!("Animes/{nome}"),
        title: nome.to_owned(),
        year: None,
        score: None,
        episodes: None,
        image: String::new(),
        mal_id: None,
        source: String::new(),
    }
}

/// Trechos (início, fim) que o servidor de teste recebeu por `Range`.
pub(crate) type Ranges = std::sync::Arc<std::sync::Mutex<Vec<(u64, u64)>>>;

/// Servidor mínimo que honra `Range`, para exercitar o leitor remoto sem acervo. Devolve a base
/// e quantos bytes entregou, que é o que prova que o arquivo inteiro não desceu.
pub(crate) fn serve_ranges(body: Vec<u8>, throttle: usize) -> (String, Ranges) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let served = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut left = throttle;
    let counter = served.clone();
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
            if left > 0 {
                left -= 1;
                let head = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = s.write_all(head.as_bytes());
                continue;
            }
            let text = String::from_utf8_lossy(&req).to_lowercase();
            let range = text
                .lines()
                .find_map(|l| l.strip_prefix("range:"))
                .map(|v| v.trim().to_owned());
            let total = body.len() as u64;
            let (start, end) = match range.as_deref().and_then(|r| r.strip_prefix("bytes=")) {
                Some(spec) => {
                    let (a, b) = spec.split_once('-').unwrap_or((spec, ""));
                    let start: u64 = a.parse().unwrap_or(0);
                    let end = if b.is_empty() {
                        total - 1
                    } else {
                        b.parse().unwrap_or(total - 1)
                    };
                    (start.min(total - 1), end.min(total - 1))
                }
                None => (0, total - 1),
            };
            let slice = &body[start as usize..=end as usize];
            counter.lock().unwrap().push((start, end));
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                slice.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(slice);
        }
    });
    (format!("http://{addr}"), served)
}

/// Playlist com itens que não abrem em player nenhum: a fila anda sem tocar nada de verdade.
pub(crate) fn playlist_de_teste(id: u64, nomes: &[&str]) -> playlist::Playlist {
    playlist::Playlist {
        id,
        name: format!("Lista {id}"),
        items: nomes
            .iter()
            .map(|nome| playlist::Item {
                path: format!("Animes/Serie/{nome}"),
                name: (*nome).to_owned(),
                size: 1,
            })
            .collect(),
        cover: None,
    }
}

pub(crate) fn entry(id: i64, name: &str, title: &str) -> Entry {
    Entry {
        id,
        name: name.to_owned(),
        title: title.to_owned(),
        ..Entry::default()
    }
}

pub(crate) fn pagina_de_mangas() -> serde_json::Value {
    serde_json::json!({
        "total": 2,
        "mangas": [
            {
                "id": 85829, "name": "Sabaku no Harem (2014)", "path": "Mangás/Séries Mangás/Letra S",
                "title": "Sabaku no Harem", "title_english": null, "year": 2014, "score": 7.2,
                "volumes": 10, "chapters": 41, "image": "https://s4.anilist.co/x.jpg", "mal_id": 37755
            },
            {
                "id": 13, "name": "One Piece (1997)", "path": "Mangás/Séries Mangás/Letra O",
                "title": "ONE PIECE", "title_english": "One Piece", "year": 1997, "score": 9.2,
                "volumes": null, "chapters": null, "image": null
            }
        ]
    })
}

pub(crate) fn item_de_playlist(path: &str) -> Item {
    Item {
        path: path.to_owned(),
        name: path.rsplit('/').next().unwrap().to_owned(),
        size: 1,
    }
}

pub(crate) fn janela(largura: f32, altura: f32) -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), vec2(largura, altura))
}

/// Medida calculada em f32 nunca fecha igual no último bit; para geometria, um centésimo basta.
pub(crate) fn perto(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

pub(crate) fn arquivo(nome: &str, size: i64) -> FileInfo {
    FileInfo {
        name: nome.to_owned(),
        is_directory: false,
        size,
        modified: "2026-12-16T03:00:00Z".to_owned(),
        extension: Some("mkv".to_owned()),
    }
}

pub(crate) fn pasta(nome: &str) -> FileInfo {
    FileInfo {
        name: nome.to_owned(),
        is_directory: true,
        size: 0,
        modified: "2026-11-04T03:00:00Z".to_owned(),
        extension: None,
    }
}

pub(crate) fn tela(w: f32, h: f32) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(w, h))
}
