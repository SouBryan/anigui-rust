//! Estado da sessão em uso e da renovação em segundo plano.

use crate::app::messages::Msg;
use eframe::egui;
use serde_json::Value;
use std::sync::mpsc::Receiver;
/// Sessão do provedor: o JSON que vira o Cookie da nuvem, o perfil que o cabeçalho mostra e a
/// renovação em segundo plano. As telas (login e o chip do perfil) ficam em `main.rs` e
/// `header.rs`.
pub struct SessionState {
    /// JSON devolvido pelo Supabase: tokens, validade e o perfil.
    pub value: Option<Value>,
    /// Renovação em andamento.
    pub rx: Option<Receiver<Msg>>,
    /// Antes disso não vale a pena tentar renovar de novo (evita laço quando a rede caiu).
    pub retry_at: f64,
    /// Por que a sessão salva caiu, mostrado na tela de login.
    pub note: Option<String>,
    /// URL de autorização em andamento, para copiar se o navegador não abrir.
    pub url: Option<String>,
    /// Nome do perfil (o `global_name` do Discord, do `/users/@me`).
    pub discord_name: Option<String>,
    /// Avatar do perfil, já decodificado.
    pub avatar: Option<egui::TextureHandle>,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            value: None,
            rx: None,
            retry_at: 0.0,
            note: None,
            url: None,
            discord_name: None,
            avatar: None,
        }
    }
}

impl SessionState {
    /// Renova a sessão em segundo plano. Quem pega o resultado e põe o Cookie novo no proxy
    /// do player é o `poll_session` do app.
    /// Quem decide é o servidor (401 no proxy) e não o relógio local: máquina com a hora
    /// errada nunca acharia que o token venceu.
    pub(crate) fn refresh(&mut self, ctx: &egui::Context) {
        if self.rx.is_some() {
            return;
        }
        let now = ctx.input(|i| i.time);
        if now < self.retry_at {
            return;
        }
        let Some(session) = self.value.clone() else {
            return;
        };
        self.retry_at = now + 30.0;
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let msg = match crate::session::client::refresh_shared(&session) {
                Ok(fresh) => Msg::Refreshed(Ok(fresh)),
                Err(e) => Msg::Refreshed(Err(e.to_string())),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests;
