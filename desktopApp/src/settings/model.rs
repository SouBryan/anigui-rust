//! Preferências do usuário: campos, padrões, limites e o arquivo delas.

use serde::Deserialize;
use serde::Serialize;

/// Preferências do usuário, como ficam em disco.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Settings {
    #[serde(default = "default_download_dir")]
    pub(crate) download_dir: String,
    /// Organização dos downloads: `anime` (uma pasta por anime), `acervo` (todas as subpastas da
    /// nuvem) ou `flat` (episódio solto no destino).
    #[serde(default = "default_download_layout")]
    pub(crate) download_layout: String,
    #[serde(default = "default_threads")]
    pub(crate) threads: u32,
    #[serde(default = "default_concurrency")]
    pub(crate) concurrency: u32,
    #[serde(default = "default_theme")]
    pub(crate) theme: String,
    /// `embedded` (libmpv), `mpv` ou `vlc` (executáveis externos).
    #[serde(default = "default_player")]
    pub(crate) player: String,
    #[serde(default)]
    pub(crate) mpv_path: String,
    #[serde(default)]
    pub(crate) vlc_path: String,
    #[serde(default)]
    pub(crate) catalog: bool,
    /// Volume do player para vídeo, em % (0-100). Padrão 70.
    #[serde(default = "default_volume")]
    pub(crate) volume_video: u32,
    /// Volume do player para áudio, em % (0-100). Independente do de vídeo.
    #[serde(default = "default_volume")]
    pub(crate) volume_audio: u32,
    /// Exibe atividade atual no Discord Rich Presence. Padrão ligado.
    #[serde(default = "default_discord_presence")]
    pub(crate) discord_presence: bool,
    /// Estilo do presence: `app` mostra o cartão do AniGUI (nome e ícone da Application) e `generico`
    /// mostra só o que está tocando, sem a marca do AniGUI no cartão.
    #[serde(default = "default_presence_style")]
    pub(crate) discord_presence_style: String,
    /// Modo de leitura do mangá: `ltr` (ocidental), `rtl` (mangá japonês) ou `webtoon` (coluna
    /// contínua, sem virada de página).
    #[serde(default = "default_reader_mode")]
    pub(crate) reader_mode: String,
    /// Leitor de mangá ajustado pela largura em vez de caber inteiro na janela.
    #[serde(default)]
    pub(crate) reader_fit_width: bool,
    /// O aviso de estrela no GitHub já foi dispensado (qualquer um dos dois botões) e não volta.
    #[serde(default)]
    pub(crate) star_notice_hidden: bool,
    /// De quanto em quanto tempo o aviso para abrir o acervo volta: `week`, `fortnight` ou `month`.
    #[serde(default = "default_acervo_notice")]
    pub(crate) acervo_notice_period: String,
    /// Quando o aviso do acervo foi dispensado (segundos desde 1970). `0` = nunca dispensado.
    #[serde(default)]
    pub(crate) acervo_notice_last: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            download_dir: default_download_dir(),
            download_layout: default_download_layout(),
            threads: default_threads(),
            concurrency: default_concurrency(),
            theme: default_theme(),
            player: default_player(),
            mpv_path: String::new(),
            vlc_path: String::new(),
            catalog: false,
            volume_video: default_volume(),
            volume_audio: default_volume(),
            discord_presence: default_discord_presence(),
            discord_presence_style: default_presence_style(),
            reader_mode: default_reader_mode(),
            reader_fit_width: false,
            star_notice_hidden: false,
            acervo_notice_period: default_acervo_notice(),
            acervo_notice_last: 0,
        }
    }
}

impl Settings {
    /// As mesmas preferências com os números dentro dos limites.
    pub(crate) fn clamped(mut self) -> Self {
        self.threads = self.threads.clamp(1, 4);
        self.concurrency = self.concurrency.clamp(1, 4);
        if self.download_dir.trim().is_empty() {
            self.download_dir = Settings::default().download_dir;
        }
        if !matches!(self.download_layout.as_str(), "anime" | "acervo" | "flat") {
            self.download_layout = default_download_layout();
        }
        if !matches!(self.player.as_str(), "embedded" | "mpv" | "vlc") {
            self.player = default_player();
        }
        if !matches!(
            self.theme.as_str(),
            "dark" | "light" | "twice" | "twice-dark"
        ) {
            self.theme = default_theme();
        }
        if !matches!(self.reader_mode.as_str(), "ltr" | "rtl" | "webtoon") {
            self.reader_mode = default_reader_mode();
        }
        if !matches!(self.discord_presence_style.as_str(), "app" | "generico") {
            self.discord_presence_style = default_presence_style();
        }
        if !matches!(
            self.acervo_notice_period.as_str(),
            "week" | "fortnight" | "month"
        ) {
            self.acervo_notice_period = default_acervo_notice();
        }
        self.mpv_path = self.mpv_path.trim().to_owned();
        self.vlc_path = self.vlc_path.trim().to_owned();
        self.volume_video = self.volume_video.min(100);
        self.volume_audio = self.volume_audio.min(100);
        self
    }
}

fn default_download_layout() -> String {
    "flat".to_owned()
}

fn default_acervo_notice() -> String {
    "fortnight".to_owned()
}

fn default_reader_mode() -> String {
    "ltr".to_owned()
}

/// O destino de download é o que o `Default` também usa: sem ele no JSON, o parse antigo falhava
/// inteiro e o app voltava a todas as preferências de fábrica.
fn default_download_dir() -> String {
    crate::platform::paths::downloads_dir()
        .display()
        .to_string()
}

fn default_threads() -> u32 {
    1
}

fn default_concurrency() -> u32 {
    2
}

fn default_discord_presence() -> bool {
    true
}

fn default_presence_style() -> String {
    "app".to_owned()
}

fn default_volume() -> u32 {
    70
}

fn default_theme() -> String {
    "dark".to_owned()
}

fn default_player() -> String {
    "embedded".to_owned()
}

/// Lê as preferências salvas, ou as padrão.
pub(crate) fn load() -> Settings {
    let path = file();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default()
        .clamped()
}

/// Grava as preferências.
pub(crate) fn save(settings: &Settings) -> Result<(), String> {
    let path = file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("criar {dir:?}: {e}"))?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    crate::platform::atomic::write(&path, text).map_err(|e| format!("gravar preferências: {e}"))
}

fn file() -> std::path::PathBuf {
    crate::platform::paths::data_dir().join("settings.json")
}

#[cfg(test)]
mod tests;
