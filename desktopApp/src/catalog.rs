//! Catálogo e busca local do acervo, e o estado das duas telas (catálogo de anime e de
//! mangá): o que chegou, o que está carregando, a busca do cabeçalho e as capas.
//!
//! Fonte: o worker do catálogo legado (`aniapi.kingvegeta.workers.dev`), que já
//! entrega todos os animes com metadados do Jikan. Uma carga completa custa 6
//! requisições e fica em cache por 4 h; a nuvem Anitsu só é tocada ao abrir uma
//! pasta ou baixar, então não há varredura repetida no acervo.

use std::collections::HashSet;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::anitsu::SearchResponse;
use crate::downloads::CoverCache;
use crate::{COVER_BUDGET, Msg, decode_cover, manga, vault};

pub const WORKER: &str = "https://aniapi.kingvegeta.workers.dev";
pub const CACHE_SECS: i64 = 4 * 3600;

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Entry {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub title: String,
    pub year: Option<i64>,
    pub score: Option<f64>,
    pub episodes: Option<i64>,
    pub image: String,
    /// Id no MyAnimeList (vem dentro do blob `jikan` do worker). Serve ao botão "abrir no
    /// MyAnimeList"; série sem par no MAL fica com `None`.
    #[serde(default)]
    pub mal_id: Option<i64>,
    /// Fonte do registro no catálogo de mangá: `anilist`, `mal` ou vazio (catálogo de anime, que não
    /// manda este campo). Com `anilist`, o `id` é o do AniList, e é para lá que vai o botão quando a
    /// série não tem par no MAL.
    #[serde(default)]
    pub source: String,
}

impl Entry {
    /// Caminho completo na nuvem: `path` + `/` + `name`.
    pub fn folder(&self) -> String {
        if self.path.is_empty() {
            self.name.clone()
        } else {
            format!("{}/{}", self.path, self.name)
        }
    }
}

/// Sobe quando o `Entry` ganha campo que só o servidor fornece (foi o caso do `mal_id`).
const CACHE_VERSION: u32 = 2;

fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent("AniGUI/0.3")
        .build()
        .map_err(|e| e.to_string())
}

/// Estado do catálogo: a busca do cabeçalho, o catálogo de anime, o de mangá e o cache de capas.
/// As duas telas são o mesmo desenho em cima de catálogos diferentes, por isso o prefixo `manga_`
/// marca tudo que é do segundo.
pub struct CatalogState {
    /// Texto da busca do cabeçalho e a última consulta que chegou a rodar.
    pub query: String,
    pub last_query: String,
    /// Quando a busca pode rodar: o cabeçalho espera o usuário parar de digitar.
    pub search_at: f64,
    /// Resultado da busca feita na nuvem.
    pub search: Option<SearchResponse>,
    /// Resultado da busca local dentro do catálogo (a página de busca).
    pub hits: Vec<Entry>,
    pub search_page: bool,
    pub search_loading: bool,
    /// O painel do acervo está mostrando o catálogo, não uma pasta.
    pub catalog_mode: bool,
    pub entries: Option<Vec<Entry>>,
    pub progress: Option<(usize, usize)>,
    pub error: Option<String>,
    pub rx: Option<Receiver<Msg>>,
    /// Letra escolhida na barra de letras do catálogo.
    pub letter: Option<char>,
    pub mangas_mode: bool,
    pub manga_entries: Option<Vec<Entry>>,
    pub manga_progress: Option<(usize, usize)>,
    pub manga_error: Option<String>,
    pub manga_rx: Option<Receiver<Msg>>,
    pub manga_letter: Option<char>,
    /// Lista já filtrada da tela de mangá e a chave (busca, letra, tamanho do catálogo) que a gerou.
    /// Sem isso a grade refiltrava e clonava as 1.016 entradas a cada quadro.
    pub manga_filter: Vec<Entry>,
    pub manga_filter_for: Option<(String, Option<char>, usize)>,
    /// Capas baixadas, com orçamento de memória.
    pub covers: CoverCache<egui::TextureHandle>,
    pub cover_failed: HashSet<i64>,
    pub cover_tx: Sender<(i64, Option<Vec<u8>>)>,
    pub cover_rx: Receiver<(i64, Option<Vec<u8>>)>,
}

impl Default for CatalogState {
    fn default() -> Self {
        let (cover_tx, cover_rx) = std::sync::mpsc::channel();
        Self {
            query: String::new(),
            last_query: String::new(),
            search_at: 0.0,
            search: None,
            hits: Vec::new(),
            search_page: false,
            search_loading: false,
            catalog_mode: false,
            entries: None,
            progress: None,
            error: None,
            rx: None,
            letter: None,
            mangas_mode: false,
            manga_entries: None,
            manga_progress: None,
            manga_error: None,
            manga_rx: None,
            manga_letter: None,
            manga_filter: Vec::new(),
            manga_filter_for: None,
            covers: CoverCache::new(COVER_BUDGET),
            cover_failed: HashSet::new(),
            cover_tx,
            cover_rx,
        }
    }
}

impl CatalogState {
    /// Estado inicial: os caches em disco entram agora; `demo` pula o disco (capturas do README).
    pub(crate) fn new(demo: bool, catalog_mode: bool) -> Self {
        Self {
            catalog_mode,
            entries: if demo { None } else { load_cache(CACHE_SECS) },
            manga_entries: if demo {
                None
            } else {
                manga::load_cache(manga::CACHE_SECS)
            },
            ..Default::default()
        }
    }
}

impl CatalogState {
    pub(crate) fn load_catalog(&mut self, ctx: &egui::Context) {
        if self.entries.is_some() || self.rx.is_some() {
            return;
        }
        if let Some(entries) = load_cache(CACHE_SECS) {
            self.entries = Some(entries);
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        self.progress = Some((0, 0));
        self.error = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut report = |done: usize, total: usize| {
                let _ = tx.send(Msg::CatalogProgress(done, total));
                ctx.request_repaint();
            };
            let msg = match fetch(&mut report) {
                Ok(entries) => Msg::CatalogReady(entries),
                Err(e) => Msg::CatalogFailed(e),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    pub(crate) fn apply_catalog(&mut self, msg: Msg) {
        match msg {
            Msg::CatalogReady(entries) => {
                self.entries = Some(entries);
                self.progress = None;
                self.error = None;
            }
            Msg::CatalogFailed(e) => {
                self.progress = None;
                self.error = Some(e);
            }
            _ => {}
        }
    }

    /// Carrega o catálogo de mangá da API própria. O cache já foi tentado no `new`.
    pub(crate) fn load_mangas(&mut self, ctx: &egui::Context) {
        if self.manga_entries.is_some() || self.manga_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.manga_rx = Some(rx);
        self.manga_progress = Some((0, 0));
        self.manga_error = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut report = |done: usize, total: usize| {
                let _ = tx.send(Msg::MangaProgress(done, total));
                ctx.request_repaint();
            };
            let msg = match manga::fetch(&mut report) {
                Ok(entries) => Msg::MangaReady(entries),
                Err(e) => Msg::MangaFailed(e),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    pub(crate) fn apply_mangas(&mut self, msg: Msg) {
        match msg {
            Msg::MangaReady(entries) => {
                self.manga_entries = Some(entries);
                self.manga_filter_for = None;
                self.manga_progress = None;
                self.manga_error = None;
            }
            Msg::MangaFailed(e) => {
                self.manga_progress = None;
                self.manga_error = Some(e);
            }
            _ => {}
        }
    }

    /// Cobre a busca: com catálogo em memória a filtragem é exata e local.
    pub(crate) fn search_hits_now(&self) -> Vec<Entry> {
        let Some(entries) = &self.entries else {
            return Vec::new();
        };
        search(entries, &self.query)
            .into_iter()
            .take(400)
            .cloned()
            .collect()
    }

    pub(crate) fn ensure_cover(&mut self, entry: &Entry) {
        if entry.image.is_empty()
            || self.covers.contains(entry.id)
            || self.cover_failed.contains(&entry.id)
        {
            return;
        }
        if self.covers.pending_count() >= 4 {
            return;
        }
        self.covers.insert_pending(entry.id);
        let tx = self.cover_tx.clone();
        let id = entry.id;
        let url = entry.image.clone();
        std::thread::spawn(move || {
            let file = vault::data_dir().join("covers").join(format!("{id}.jpg"));
            let bytes = std::fs::read(&file).ok().or_else(|| {
                let http = reqwest::blocking::Client::builder()
                    .timeout(std::time::Duration::from_secs(12))
                    .user_agent("AniGUI/0.3")
                    .build()
                    .ok()?;
                let bytes = http.get(&url).send().ok()?.bytes().ok()?.to_vec();
                if let Some(dir) = file.parent() {
                    let _ = std::fs::create_dir_all(dir);
                    let _ = std::fs::write(&file, &bytes);
                }
                Some(bytes)
            });
            let _ = tx.send((id, bytes));
        });
    }

    pub(crate) fn poll_covers(&mut self, ctx: &egui::Context) {
        while let Ok((id, bytes)) = self.cover_rx.try_recv() {
            match bytes.and_then(|b| decode_cover(ctx, &b, id)) {
                Some(tex) => {
                    let [w, h] = tex.size();
                    let weight = (w as u64) * (h as u64) * 4;
                    self.covers.insert_loaded(id, tex, weight);
                }
                None => {
                    self.covers.remove(id);
                    self.cover_failed.insert(id);
                }
            }
        }
        if self.covers.has_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(240));
        }
    }
}

/// Lê o cache se ainda estiver dentro da validade e na versão do formato atual.
pub fn load_cache(max_age: i64) -> Option<Vec<Entry>> {
    crate::cache::load(&file(), CACHE_VERSION, max_age)
}

fn save_cache(entries: &[Entry]) -> Result<(), String> {
    crate::cache::save(&file(), CACHE_VERSION, entries)
}

fn file() -> std::path::PathBuf {
    crate::vault::data_dir().join("catalog.json")
}

/// Busca o catálogo inteiro no worker, paginando de 1000 em 1000.
pub fn fetch(report: &mut dyn FnMut(usize, usize)) -> Result<Vec<Entry>, String> {
    let http = http()?;
    let mut out: Vec<Entry> = Vec::new();
    let mut total;
    let mut page = 1u32;
    loop {
        let resp = http
            .get(format!("{WORKER}/api/catalog"))
            .query(&[("page", page.to_string()), ("limit", "1000".to_owned())])
            .send()
            .map_err(|e| format!("catálogo: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("catálogo: HTTP {}", resp.status().as_u16()));
        }
        let body: serde_json::Value = resp.json().map_err(|e| format!("catálogo: {e}"))?;
        total = body["total"].as_u64().unwrap_or(0) as usize;
        let Some(items) = body["animes"].as_array() else {
            break;
        };
        if items.is_empty() {
            break;
        }
        for item in items {
            let Some(id) = item["id"].as_i64() else {
                continue;
            };
            let Some(name) = item["name"].as_str() else {
                continue;
            };
            if name.trim().is_empty() {
                continue;
            }
            let jikan = match &item["jikan"] {
                serde_json::Value::String(s) => {
                    serde_json::from_str::<serde_json::Value>(s).unwrap_or_default()
                }
                v => v.clone(),
            };
            let title = jikan["title_english"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| jikan["title"].as_str())
                .unwrap_or(name)
                .to_owned();
            let image = jikan["images"]["jpg"]["image_url"]
                .as_str()
                .or_else(|| jikan["images"]["jpg"]["small_image_url"].as_str())
                .unwrap_or_default()
                .to_owned();
            let year = jikan["year"]
                .as_i64()
                .or_else(|| jikan["aired"]["prop"]["from"]["year"].as_i64());
            out.push(Entry {
                id,
                name: name.to_owned(),
                path: item["path"].as_str().unwrap_or("").to_owned(),
                title,
                year,
                score: jikan["score"].as_f64(),
                episodes: jikan["episodes"].as_i64(),
                image,
                mal_id: jikan["mal_id"].as_i64(),
                source: String::new(),
            });
        }
        report(out.len(), total.max(out.len()));
        // `total` ausente (0) não pode encerrar a paginação: encerraria com uma página só, calado.
        if total > 0 && out.len() >= total {
            break;
        }
        page += 1;
        if page > 12 {
            break;
        }
    }
    if out.is_empty() {
        return Err("catálogo vazio".to_owned());
    }
    let _ = save_cache(&out);
    Ok(out)
}

/// `true` se o texto contém a consulta normalizada ou todas as palavras dela.
pub fn matches(text: &str, query: &str) -> bool {
    let n = normalize(text);
    let q = normalize(query);
    if q.is_empty() {
        return true;
    }
    if n.contains(&q) {
        return true;
    }
    let words: Vec<String> = query
        .split_whitespace()
        .map(normalize)
        .filter(|w| !w.is_empty())
        .collect();
    words.len() > 1 && words.iter().all(|w| n.contains(w))
}

/// Minúsculas sem acentos latinos nem pontuação: `Re:Zero` → `rezero`, `Pokémon` → `pokemon`.
/// Dobra só caracteres latinos para não alterar kanas japoneses (ex.: `が` ≠ `か`).
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.to_lowercase().chars().filter(|c| c.is_alphanumeric()) {
        match c {
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ß' => out.push_str("ss"),
            'ĳ' => out.push_str("ij"),
            _ => out.push(fold_latin(c)),
        }
    }
    out
}

/// Primeira letra/dígito para o índice A–Z do catálogo, dobrando acentos latinos (`É` → `E`).
pub fn initial_letter(s: &str) -> Option<char> {
    let ch = s.chars().find(|c| c.is_alphanumeric())?;
    let lower = ch.to_lowercase().next()?;
    let ascii = match lower {
        'æ' => 'a',
        'œ' => 'o',
        'ß' => 's',
        'ĳ' => 'i',
        other => fold_latin(other),
    };
    Some(ascii.to_ascii_uppercase())
}

fn fold_latin(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŋ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

/// Busca local: exata > prefixo > contém > todas as palavras. Nada de aproximate
/// do servidor, que devolvia `Radiant` para `re:zero`.
pub fn search<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let qn = normalize(query);
    if qn.is_empty() {
        return Vec::new();
    }
    let words: Vec<String> = query
        .split_whitespace()
        .map(normalize)
        .filter(|w| !w.is_empty())
        .collect();
    let mut hits: Vec<(i32, &Entry)> = Vec::new();
    for entry in entries {
        let mut best = 0;
        for field in [&entry.name, &entry.title] {
            let n = normalize(field);
            if n.is_empty() {
                continue;
            }
            let score = if n == qn {
                1000
            } else if n.starts_with(&qn) {
                800 - (n.len() as i32 - qn.len() as i32).min(100)
            } else if qn.starts_with(&n) && n.len() >= 3 {
                700 - (qn.len() as i32 - n.len() as i32).min(100)
            } else if let Some(pos) = n.find(&qn) {
                600 - (pos as i32).min(100)
            } else if words.len() > 1 && words.iter().all(|w| n.contains(w)) {
                400
            } else {
                0
            };
            best = best.max(score);
        }
        if best > 0 {
            hits.push((best, entry));
        }
    }
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase()))
    });
    hits.into_iter().map(|(_, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: i64, name: &str, title: &str) -> Entry {
        Entry {
            id,
            name: name.to_owned(),
            title: title.to_owned(),
            ..Entry::default()
        }
    }

    #[test]
    fn normalize_ignores_punctuation_and_case() {
        assert_eq!(normalize("Re:Zero"), "rezero");
        assert_eq!(normalize("re zero"), "rezero");
        assert_eq!(normalize("Re-Zero kara Hajimeru"), "rezerokarahajimeru");
    }

    #[test]
    fn search_prefers_exact_over_fuzzy_noise() {
        let entries = vec![
            entry(1, "Radiant", "Radiant"),
            entry(2, "Re-Kan", "Re-Kan"),
            entry(
                3,
                "Re-Zero kara Hajimeru Isekai Seikatsu",
                "Re:Zero kara Hajimeru Isekai Seikatsu",
            ),
            entry(4, "Naruto", "Naruto"),
        ];
        let hits = search(&entries, "re:zero");
        assert_eq!(hits.first().map(|e| e.id), Some(3));
        assert!(
            hits.iter().all(|e| e.id == 3),
            "Ruído do servidor não deve voltar: {hits:?}"
        );
        assert_eq!(search(&entries, "naruto").first().map(|e| e.id), Some(4));
        assert!(search(&entries, "zero").iter().any(|e| e.id == 3));
    }

    #[test]
    fn matches_filters_server_noise() {
        assert!(matches("Re-Zero kara Hajimeru", "re:zero"));
        assert!(matches("Re:ZERO -Starting Life", "re:zero"));
        assert!(!matches("Radiant", "re:zero"));
        assert!(!matches("Ragnastrike Angels", "re zero"));
        assert!(matches("Naruto Shippuuden", "naruto shipp"));
    }

    #[test]
    fn normalize_folds_latin_accents_and_preserves_kana() {
        assert_eq!(normalize("Pokémon"), "pokemon");
        assert_eq!(normalize("Tōkyō Ghoul"), "tokyoghoul");
        assert_eq!(normalize("Coração"), "coracao");
        assert_ne!(normalize("が"), normalize("か"));
        assert_eq!(initial_letter("Éclair"), Some('E'));
        assert_eq!(initial_letter("Ōkami-san"), Some('O'));

        let entries = vec![entry(10, "Pokémon", "Pokémon")];
        assert_eq!(search(&entries, "Pokemon").first().map(|e| e.id), Some(10));
        assert!(matches("Tōkyō Ghoul", "tokyo"));
    }

    #[test]
    fn folder_joins_path_name() {
        let e = Entry {
            path: "Animes/Letra R".into(),
            name: "Re-Zero".into(),
            ..Entry::default()
        };
        assert_eq!(e.folder(), "Animes/Letra R/Re-Zero");
    }
    #[test]
    fn catalogo_que_chega_substitui_o_anterior_e_limpa_o_progresso() {
        let mut st = CatalogState::default();
        st.progress = Some((3, 6));
        st.error = Some("rede caiu".to_owned());
        st.apply_catalog(Msg::CatalogReady(vec![entry(
            1,
            "Bocchi the Rock",
            "Bocchi the Rock",
        )]));
        assert_eq!(st.entries.as_ref().map(|e| e.len()), Some(1));
        assert!(
            st.progress.is_none(),
            "a barra de progresso sai quando o catalogo chega"
        );
        assert!(st.error.is_none(), "catalogo novo apaga o erro antigo");
    }

    #[test]
    fn erro_do_catalogo_para_o_progresso_e_fica_na_tela() {
        let mut st = CatalogState::default();
        st.progress = Some((1, 6));
        st.apply_catalog(Msg::CatalogFailed("caiu".to_owned()));
        assert!(st.progress.is_none());
        assert_eq!(st.error.as_deref(), Some("caiu"));
        assert!(
            st.entries.is_none(),
            "erro nao pode deixar catalogo pela metade"
        );
    }

    #[test]
    fn mangas_que_chegam_invalidam_a_lista_filtrada() {
        let mut st = CatalogState::default();
        st.manga_filter_for = Some((String::new(), None, 0));
        st.manga_filter = vec![entry(9, "velho", "velho")];
        st.apply_mangas(Msg::MangaReady(vec![entry(
            1,
            "Toutosugite",
            "Toutosugite",
        )]));
        assert!(
            st.manga_filter_for.is_none(),
            "filtro velho nao pode sobreviver a lista nova"
        );
        assert_eq!(st.manga_entries.as_ref().map(|e| e.len()), Some(1));
    }

    #[test]
    fn a_busca_local_usa_o_catalogo_e_para_em_400() {
        let mut st = CatalogState::default();
        assert!(
            st.search_hits_now().is_empty(),
            "sem catalogo nao ha o que buscar"
        );

        st.entries = Some(vec![
            entry(1, "Bocchi the Rock", "Bocchi the Rock"),
            entry(2, "Bocchi the Rock 2", "Bocchi the Rock 2"),
            entry(3, "Naruto", "Naruto"),
        ]);
        st.query = "bocchi".to_owned();
        assert_eq!(st.search_hits_now().len(), 2);

        st.entries = Some(
            (0..450)
                .map(|i| entry(i, &format!("Bocchi {i}"), "Bocchi"))
                .collect(),
        );
        assert_eq!(
            st.search_hits_now().len(),
            400,
            "a pagina de busca nao lista o catalogo inteiro"
        );
    }
}
