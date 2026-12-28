//! Preferências não secretas. Ficam ao lado do cofre, em JSON.
//!
//! O estado do modal também mora aqui (`SettingsState`): o que está salvo, o rascunho
//! do formulário, a cópia para o cancelar, o erro do último salvar e a transição
//! de tema. O desenho das telas fica em `modals.rs`.

use eframe::egui::{self, Pos2};
use serde::{Deserialize, Serialize};

use crate::Modal;
use crate::theme;
use crate::theme_transition;

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_download_dir")]
    pub download_dir: String,
    /// Organização dos downloads: `anime` (uma pasta por anime), `acervo` (todas as subpastas da
    /// nuvem) ou `flat` (episódio solto no destino).
    #[serde(default = "default_download_layout")]
    pub download_layout: String,
    #[serde(default = "default_threads")]
    pub threads: u32,
    #[serde(default = "default_concurrency")]
    pub concurrency: u32,
    #[serde(default = "default_theme")]
    pub theme: String,
    /// `embedded` (libmpv), `mpv` ou `vlc` (executáveis externos).
    #[serde(default = "default_player")]
    pub player: String,
    #[serde(default)]
    pub mpv_path: String,
    #[serde(default)]
    pub vlc_path: String,
    #[serde(default)]
    pub catalog: bool,
    /// Volume do player para vídeo, em % (0-100). Padrão 70.
    #[serde(default = "default_volume")]
    pub volume_video: u32,
    /// Volume do player para áudio, em % (0-100). Independente do de vídeo.
    #[serde(default = "default_volume")]
    pub volume_audio: u32,
    /// Exibe atividade atual no Discord Rich Presence. Padrão ligado.
    #[serde(default = "default_discord_presence")]
    pub discord_presence: bool,
    /// Estilo do presence: `app` mostra o cartão do AniGUI (nome e ícone da Application) e `generico`
    /// mostra só o que está tocando, sem a marca do AniGUI no cartão.
    #[serde(default = "default_presence_style")]
    pub discord_presence_style: String,
    /// Modo de leitura do mangá: `ltr` (ocidental), `rtl` (mangá japonês) ou `webtoon` (coluna
    /// contínua, sem virada de página).
    #[serde(default = "default_reader_mode")]
    pub reader_mode: String,
    /// Leitor de mangá ajustado pela largura em vez de caber inteiro na janela.
    #[serde(default)]
    pub reader_fit_width: bool,
    /// O aviso de estrela no GitHub já foi dispensado (qualquer um dos dois botões) e não volta.
    #[serde(default)]
    pub star_notice_hidden: bool,
    /// De quanto em quanto tempo o aviso para abrir o acervo volta: `week`, `fortnight` ou `month`.
    #[serde(default = "default_acervo_notice")]
    pub acervo_notice_period: String,
    /// Quando o aviso do acervo foi dispensado (segundos desde 1970). `0` = nunca dispensado.
    #[serde(default)]
    pub acervo_notice_last: i64,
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
    crate::downloads_dir().display().to_string()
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

/// Estado das preferências: o que está salvo, o que o formulário está editando, o modal aberto
/// (configurações ou sobre) e a transição de tema que o modal dispara na hora.
pub struct SettingsState {
    pub current: Settings,
    /// Cópia do salvo quando o modal abriu: é para ela que o cancelar volta.
    pub backup: Option<Settings>,
    pub transition: theme_transition::Transition,
    pub error: Option<String>,
    pub modal: Option<Modal>,
}

impl SettingsState {
    pub(crate) fn new(current: Settings) -> Self {
        Self {
            current,
            backup: None,
            transition: Default::default(),
            error: None,
            modal: None,
        }
    }

    pub(crate) fn save(&mut self, ctx: &egui::Context) {
        let clamped = self.current.clone().clamped();
        if let Err(e) = std::fs::create_dir_all(&clamped.download_dir) {
            self.error = Some(format!("destino inválido: {e}"));
            return;
        }
        match save(&clamped) {
            Ok(()) => {
                theme::set_mode(theme::Mode::parse(&clamped.theme));
                ctx.set_visuals(theme::visuals());
                self.current = clamped;
                self.backup = None;
                self.error = None;
                self.modal = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Cancelar: volta tudo o que estava salvo, tema incluído, e fecha o modal.
    pub(crate) fn cancel(&mut self, ctx: &egui::Context) {
        if let Some(backup) = self.backup.take() {
            let trocou_tema = backup.theme != self.current.theme;
            self.current = backup;
            if trocou_tema {
                theme::set_mode(theme::Mode::parse(&self.current.theme));
                ctx.set_visuals(theme::visuals());
            }
        }
        self.error = None;
        self.modal = None;
    }

    /// O tema é o único campo que se aplica na hora; os outros continuam rascunho até o salvar.
    /// Nada é gravado aqui: quem grava é o `save`, então o cancelar desfaz a troca.
    pub(crate) fn select_theme(&mut self, ctx: &egui::Context, value: &str, origin: Pos2) {
        if self.current.theme == value {
            return;
        }
        self.current.theme = value.to_owned();
        self.transition
            .start(ctx, origin, theme::Mode::parse(value));
    }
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
    pub fn clamped(mut self) -> Self {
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

pub fn load() -> Settings {
    let path = file();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default()
        .clamped()
}

pub fn save(settings: &Settings) -> Result<(), String> {
    let path = file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("criar {dir:?}: {e}"))?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("gravar preferências: {e}"))
}

fn file() -> std::path::PathBuf {
    crate::vault::data_dir().join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_limits_and_restores_default_dir() {
        let s = Settings {
            download_dir: "  ".into(),
            threads: 99,
            concurrency: 0,
            ..Settings::default()
        }
        .clamped();
        assert_eq!(s.threads, 4);
        assert_eq!(s.concurrency, 1);
        assert_eq!(s.download_dir, Settings::default().download_dir);
    }

    #[test]
    fn old_settings_get_new_defaults() {
        let s: Settings =
            serde_json::from_str(r#"{"download_dir":"D","threads":2,"concurrency":3}"#).unwrap();
        assert_eq!(s.theme, "dark");
        assert_eq!(s.download_layout, "flat");
        assert_eq!(s.player, "embedded");
        assert!(!s.catalog);
        assert!(s.discord_presence);
        assert_eq!(s.reader_mode, "ltr");
        assert!(!s.reader_fit_width);
        assert!(!s.star_notice_hidden);
        assert_eq!(s.acervo_notice_period, "fortnight");
        assert_eq!(s.acervo_notice_last, 0);
    }

    #[test]
    fn download_layout_keeps_valid_values_only() {
        for (value, expected) in [
            ("anime", "anime"),
            ("acervo", "acervo"),
            ("flat", "flat"),
            ("xis", "flat"),
        ] {
            let s = Settings {
                download_layout: value.into(),
                ..Settings::default()
            }
            .clamped();
            assert_eq!(s.download_layout, expected);
        }
    }

    #[test]
    fn reader_mode_falls_back_to_ltr() {
        let s: Settings = serde_json::from_str(
            r#"{"download_dir":"D","threads":1,"concurrency":1,"reader_mode":"vertical"}"#,
        )
        .unwrap();
        assert_eq!(s.clamped().reader_mode, "ltr");
        let s: Settings = serde_json::from_str(r#"{"download_dir":"D","threads":1,"concurrency":1,"reader_mode":"rtl","reader_fit_width":true}"#).unwrap();
        assert_eq!(s.clone().clamped().reader_mode, "rtl");
        assert!(s.clamped().reader_fit_width);
    }

    #[test]
    fn volume_defaults_to_70_and_clamps() {
        let s: Settings =
            serde_json::from_str(r#"{"download_dir":"D","threads":2,"concurrency":3}"#).unwrap();
        assert_eq!(s.volume_video, 70);
        assert_eq!(s.volume_audio, 70);
        let s = Settings {
            volume_video: 130,
            volume_audio: 0,
            ..Settings::default()
        }
        .clamped();
        assert_eq!(s.volume_video, 100);
        assert_eq!(s.volume_audio, 0);
    }
    #[test]
    fn cancelar_o_modal_volta_para_o_que_estava_salvo() {
        let mut st = SettingsState::new(Settings::default());
        st.backup = Some(Settings {
            threads: 8,
            ..Settings::default()
        });
        st.current.threads = 3;
        st.error = Some("destino inválido".to_owned());
        st.modal = Some(Modal::Settings);
        st.cancel(&egui::Context::default());
        assert_eq!(st.current.threads, 8, "cancelar devolve o que estava salvo");
        assert!(st.backup.is_none());
        assert!(st.error.is_none(), "o aviso de erro some junto com o modal");
        assert!(st.modal.is_none());
    }

    #[test]
    fn cancelar_sem_copia_deixa_o_que_esta_na_tela() {
        let mut st = SettingsState::new(Settings::default());
        st.current.threads = 3;
        st.modal = Some(Modal::About);
        st.cancel(&egui::Context::default());
        assert!(st.modal.is_none());
        assert!(st.error.is_none());
        assert_eq!(st.current.threads, 3, "sem cópia não há para onde voltar");
    }
    #[test]
    fn cancelar_desfaz_a_troca_de_tema() {
        let ctx = egui::Context::default();
        let mut st = SettingsState::new(Settings {
            theme: "dark".to_owned(),
            ..Settings::default()
        });
        st.backup = Some(st.current.clone());
        st.current.theme = "light".to_owned();
        st.cancel(&ctx);
        assert_eq!(
            st.current.theme, "dark",
            "o tema aplicado na hora volta no cancelar"
        );
    }
    #[test]
    fn json_antigo_recebe_os_padroes_que_faltam() {
        let s: Settings =
            serde_json::from_str(r#"{"download_dir":"D:/AniGUI","threads":2,"concurrency":1}"#)
                .unwrap();
        let padrao = Settings::default();
        assert_eq!(s.theme, padrao.theme);
        assert_eq!(s.player, padrao.player);
        assert_eq!(s.volume_video, 70);
        assert_eq!(s.volume_audio, 70);
        assert_eq!(s.reader_mode, "ltr");
        assert_eq!(s.acervo_notice_period, "fortnight");
    }

    #[test]
    fn json_sem_os_tres_campos_antigos_nao_perde_o_resto() {
        // Sem default, faltar um destes fazia o parse falhar e o app voltava ao de fábrica todo.
        let s: Settings =
            serde_json::from_str(r#"{"theme":"twice","volume_video":40,"reader_mode":"rtl"}"#)
                .unwrap();
        assert_eq!(s.theme, "twice", "o que estava no JSON sobrevive");
        assert_eq!(s.volume_video, 40);
        assert_eq!(s.reader_mode, "rtl");
        assert_eq!(s.download_dir, Settings::default().download_dir);
        assert_eq!((s.threads, s.concurrency), (1, 2));
    }
}
