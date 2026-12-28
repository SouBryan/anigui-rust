//! URLs do cliente, lidas de `client.config.json` (embutido no binário).

use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientConfig {
    /// Site do acervo: é o endereço que o aviso de inatividade abre no navegador.
    pub site_url: String,
    pub nuvem_url: String,
    pub supabase_url: String,
    /// Application ID do Discord Developer Portal (Rich Presence); vazio desliga.
    #[serde(default)]
    pub discord_client_id: String,
    /// Application usada no estilo genérico do presence para anime (nome e ícone próprios, ex.:
    /// "Animes"). Vazio cai na `discord_client_id`.
    #[serde(default, rename = "discordClientIdGenerico")]
    pub discord_client_id_generic: String,
    /// Application do estilo genérico para mangá ("Mangas"): ler quadrinho não é assistir anime.
    /// Vazio cai na `discordClientIdGenerico`.
    #[serde(default, rename = "discordClientIdGenericoManga")]
    pub discord_client_id_generic_manga: String,
}

static CONFIG: OnceLock<ClientConfig> = OnceLock::new();

fn clean_url(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_owned()
}

pub fn get() -> &'static ClientConfig {
    CONFIG.get_or_init(|| {
        let mut c: ClientConfig = serde_json::from_str(include_str!("../client.config.json"))
            .expect("client.config.json inválido");
        c.site_url = clean_url(&c.site_url);
        c.nuvem_url = clean_url(&c.nuvem_url);
        c.supabase_url = clean_url(&c.supabase_url);
        c
    })
}

pub fn nuvem_url() -> &'static str {
    &get().nuvem_url
}

/// Endereço do acervo no navegador (o mesmo do app, então trocar o domínio na config troca aqui).
pub fn site_url() -> &'static str {
    &get().site_url
}

pub fn supabase_url() -> &'static str {
    &get().supabase_url
}

pub fn discord_client_id() -> &'static str {
    get().discord_client_id.trim()
}

/// Id do estilo genérico; sem um configurado, o cartão continua saindo pela Application do AniGUI
/// (só o ícone muda).
pub fn discord_client_id_generic() -> &'static str {
    let generic = get().discord_client_id_generic.trim();
    if generic.is_empty() {
        discord_client_id()
    } else {
        generic
    }
}

/// Id do estilo genérico para mangá; sem um configurado, usa a de anime.
pub fn discord_client_id_generic_manga() -> &'static str {
    let manga = get().discord_client_id_generic_manga.trim();
    if manga.is_empty() {
        discord_client_id_generic()
    } else {
        manga
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_parses() {
        for raw in [get().site_url.as_str(), nuvem_url(), supabase_url()] {
            assert!(
                raw.starts_with("https://"),
                "URL esperada com https://: {raw}"
            );
            assert!(!raw.ends_with('/'));
            let parsed = url::Url::parse(raw).expect("URL válida na config");
            assert!(parsed.host_str().is_some());
        }
    }
    #[test]
    fn url_sai_sem_espaco_e_sem_barra_no_fim() {
        assert_eq!(clean_url("  https://exemplo.tld/  "), "https://exemplo.tld");
        assert_eq!(
            clean_url("https://exemplo.tld/base/"),
            "https://exemplo.tld/base"
        );
        assert_eq!(clean_url("https://exemplo.tld"), "https://exemplo.tld");
    }
}
