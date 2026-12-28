//! URLs do cliente, lidas de `client.config.json` (embutido no binário).

use serde::Deserialize;
use std::sync::OnceLock;

/// Endereços e ids do `client.config.json`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClientConfig {
    /// Site do acervo: é o endereço que o aviso de inatividade abre no navegador.
    pub(crate) site_url: String,
    pub(crate) nuvem_url: String,
    pub(crate) supabase_url: String,
    /// Application ID do Discord Developer Portal (Rich Presence); vazio desliga.
    #[serde(default)]
    pub(crate) discord_client_id: String,
    /// Application usada no estilo genérico do presence para anime (nome e ícone próprios, ex.:
    /// "Animes"). Vazio cai na `discord_client_id`.
    #[serde(default, rename = "discordClientIdGenerico")]
    pub(crate) discord_client_id_generic: String,
    /// Application do estilo genérico para mangá ("Mangas"): ler quadrinho não é assistir anime.
    /// Vazio cai na `discordClientIdGenerico`.
    #[serde(default, rename = "discordClientIdGenericoManga")]
    pub(crate) discord_client_id_generic_manga: String,
}

static CONFIG: OnceLock<ClientConfig> = OnceLock::new();

fn clean_url(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_owned()
}

/// Configuração embutida no binário, lida uma vez.
pub(crate) fn get() -> &'static ClientConfig {
    CONFIG.get_or_init(|| {
        let mut c: ClientConfig = serde_json::from_str(include_str!("../client.config.json"))
            .expect("client.config.json inválido");
        c.site_url = clean_url(&c.site_url);
        c.nuvem_url = clean_url(&c.nuvem_url);
        c.supabase_url = clean_url(&c.supabase_url);
        c
    })
}

/// Endereço da nuvem (o acervo).
pub(crate) fn nuvem_url() -> &'static str {
    &get().nuvem_url
}

/// Endereço do acervo no navegador (o mesmo do app, então trocar o domínio na config troca aqui).
pub(crate) fn site_url() -> &'static str {
    &get().site_url
}

/// Endereço do provedor de login.
pub(crate) fn supabase_url() -> &'static str {
    &get().supabase_url
}

/// Id da Application do Discord usada no Rich Presence.
pub(crate) fn discord_client_id() -> &'static str {
    get().discord_client_id.trim()
}

/// Id do estilo genérico; sem um configurado, o cartão continua saindo pela Application do AniGUI
/// (só o ícone muda).
pub(crate) fn discord_client_id_generic() -> &'static str {
    let generic = get().discord_client_id_generic.trim();
    if generic.is_empty() {
        discord_client_id()
    } else {
        generic
    }
}

/// Id do estilo genérico para mangá; sem um configurado, usa a de anime.
pub(crate) fn discord_client_id_generic_manga() -> &'static str {
    let manga = get().discord_client_id_generic_manga.trim();
    if manga.is_empty() {
        discord_client_id_generic()
    } else {
        manga
    }
}

#[cfg(test)]
mod tests;
