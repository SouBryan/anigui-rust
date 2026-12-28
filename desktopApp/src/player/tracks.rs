//! Capítulos e faixas de áudio e legenda do arquivo que está tocando.

/// Um capítulo do vídeo.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Chapter {
    pub(crate) title: String,
    pub(crate) start: f64,
}

/// Uma faixa de áudio ou de legenda.
#[derive(Clone, PartialEq)]
pub(crate) struct Track {
    pub(crate) id: i64,
    /// `audio` ou `sub`.
    pub(crate) kind: String,
    pub(crate) lang: String,
    pub(crate) title: String,
    pub(crate) selected: bool,
}

impl Track {
    /// Nome da faixa no menu.
    pub(crate) fn label(&self) -> String {
        let mut label = if !self.title.is_empty() {
            self.title.clone()
        } else if !self.lang.is_empty() {
            self.lang.to_uppercase()
        } else if self.kind == "audio" {
            "Áudio".to_owned()
        } else {
            "Legenda".to_owned()
        };
        if !self.lang.is_empty() && label != self.lang.to_uppercase() {
            label.push_str(&format!(" ({})", self.lang.to_uppercase()));
        }
        label
    }
}
