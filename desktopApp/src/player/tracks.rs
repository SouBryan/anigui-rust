//! Capítulos e faixas de áudio e legenda do arquivo que está tocando.

#[derive(Clone, PartialEq, Debug)]
pub struct Chapter {
    pub title: String,
    pub start: f64,
}

#[derive(Clone, PartialEq)]
pub struct Track {
    pub id: i64,
    /// `audio` ou `sub`.
    pub kind: String,
    pub lang: String,
    pub title: String,
    pub selected: bool,
}

impl Track {
    pub fn label(&self) -> String {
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
