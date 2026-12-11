//! URLs do cliente, lidas de `client.config.json` (embutido no binário) como padrão.
//! [`set_overrides`] troca site/nuvem/supabase em runtime (override manual do usuário nas
//! configurações); vazio ou inválido volta ao padrão embutido daquele campo.

use std::sync::{OnceLock, RwLock};

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientConfig {
    #[allow(dead_code)] // siteUrl fica carregado na config para uso futuro
    pub site_url: String,
    pub nuvem_url: String,
    pub supabase_url: String,
    /// Application ID do Discord Developer Portal (Rich Presence); vazio desliga.
    #[serde(default)]
    pub discord_client_id: String,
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

/// URLs https bem-formadas (esquema https + host). A trava é deliberada: override digitado
/// errado não pode apontar o cliente pra lugar nenhum sem cair de volta no padrão.
pub fn valid_https_url(raw: &str) -> bool {
    match url::Url::parse(raw.trim()) {
        Ok(u) => u.scheme() == "https" && u.host_str().is_some_and(|h| !h.is_empty()),
        Err(_) => false,
    }
}

/// Deriva (site, nuvem, supabase) de um domínio — aceita `exemplo.com` ou URL completa.
pub fn derive_urls(domain: &str) -> Option<(String, String, String)> {
    let d = domain.trim();
    if d.is_empty() {
        return None;
    }
    let with_scheme = if d.contains("://") { d.to_owned() } else { format!("https://{d}") };
    let url = url::Url::parse(&with_scheme).ok()?;
    let host = url.host_str().filter(|h| !h.is_empty())?;
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    Some((
        format!("https://{host}{port}"),
        format!("https://nuvem.{host}{port}"),
        format!("https://auth.{host}{port}"),
    ))
}

/// URLs em vigor (override válido ou padrão embutido). Os endereços são vazados (`Box::leak`)
/// a cada troca: trocar de domínio é raro (a sessão é limpa junto), então o vazamento é de
/// poucos bytes por troca — shortcut: se virar frequente, guardar `String` e mudar as assinaturas.
#[derive(Clone, Copy)]
struct Effective {
    site: &'static str,
    nuvem: &'static str,
    supabase: &'static str,
}

static EFFECTIVE: OnceLock<RwLock<Effective>> = OnceLock::new();

fn resolve(site: &str, nuvem: &str, supabase: &str) -> Effective {
    let d = get();
    let pick = |raw: &str, default: &'static str| -> &'static str {
        let cleaned = clean_url(raw);
        if cleaned.is_empty() || !valid_https_url(&cleaned) {
            default
        } else {
            Box::leak(cleaned.into_boxed_str())
        }
    };
    Effective {
        site: pick(site, &d.site_url),
        nuvem: pick(nuvem, &d.nuvem_url),
        supabase: pick(supabase, &d.supabase_url),
    }
}

fn effective() -> std::sync::RwLockReadGuard<'static, Effective> {
    EFFECTIVE
        .get_or_init(|| RwLock::new(resolve("", "", "")))
        .read()
        .expect("config efetiva envenenada")
}

/// Aplica o override manual (do `settings.json`). Chamado no startup e ao salvar nas
/// configurações; campo vazio/inválido mantém o padrão embutido.
pub fn set_overrides(site: &str, nuvem: &str, supabase: &str) {
    let resolved = resolve(site, nuvem, supabase);
    let lock = EFFECTIVE.get_or_init(|| RwLock::new(resolve("", "", "")));
    *lock.write().expect("config efetiva envenenada") = resolved;
}

pub fn site_url() -> &'static str {
    effective().site
}

pub fn nuvem_url() -> &'static str {
    effective().nuvem
}

pub fn supabase_url() -> &'static str {
    effective().supabase
}

pub fn discord_client_id() -> &'static str {
    get().discord_client_id.trim()
}

/// JSON colado da staff: `{"siteUrl": "...", "nuvemUrl": "...", "supabaseUrl": "..."}`.
/// Campos ausentes/vazios são derivados do site quando ele vem preenchido.
pub fn parse_server_json(text: &str) -> Option<(String, String, String)> {
    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase", default)]
    struct Pasted {
        site_url: String,
        nuvem_url: String,
        supabase_url: String,
    }
    let p: Pasted = serde_json::from_str(text.trim()).ok()?;
    let (mut site, mut nuvem, mut supabase) =
        (clean_url(&p.site_url), clean_url(&p.nuvem_url), clean_url(&p.supabase_url));
    if site.is_empty() && nuvem.is_empty() && supabase.is_empty() {
        return None;
    }
    if nuvem.is_empty() || supabase.is_empty() {
        let (ds, dn, da) = derive_urls(&site)?;
        if site.is_empty() {
            site = ds;
        }
        if nuvem.is_empty() {
            nuvem = dn;
        }
        if supabase.is_empty() {
            supabase = da;
        }
    }
    if [site.as_str(), nuvem.as_str(), supabase.as_str()].iter().any(|u| !u.is_empty() && !valid_https_url(u)) {
        return None;
    }
    Some((site, nuvem, supabase))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_parses() {
        for raw in [get().site_url.as_str(), nuvem_url(), supabase_url()] {
            assert!(raw.starts_with("https://"), "URL esperada com https://: {raw}");
            assert!(!raw.ends_with('/'));
            let parsed = url::Url::parse(raw).expect("URL válida na config");
            assert!(parsed.host_str().is_some());
        }
    }

    #[test]
    fn derives_subdomains_from_bare_domain_or_url() {
        let expected = (
            "https://twicestans.moe".to_owned(),
            "https://nuvem.twicestans.moe".to_owned(),
            "https://auth.twicestans.moe".to_owned(),
        );
        assert_eq!(derive_urls("twicestans.moe").as_ref(), Some(&expected));
        assert_eq!(derive_urls("https://twicestans.moe/").as_ref(), Some(&expected));
        assert_eq!(derive_urls(""), None);
        assert_eq!(derive_urls("  "), None);
    }

    #[test]
    fn invalid_override_falls_back_to_compiled_default() {
        let d = get();
        let e = resolve("não é url", "", "http://inseguro.moe");
        assert_eq!(e.site, d.site_url);
        assert_eq!(e.nuvem, d.nuvem_url);
        assert_eq!(e.supabase, d.supabase_url);
        let e = resolve("https://novo.moe", "", "");
        assert_eq!(e.site, "https://novo.moe");
        assert_eq!(e.nuvem, d.nuvem_url);
    }

    #[test]
    fn parses_pasted_server_json() {
        let p = parse_server_json(r#"{"siteUrl":"https://novo.moe","nuvemUrl":"","supabaseUrl":""}"#);
        assert_eq!(
            p,
            Some((
                "https://novo.moe".to_owned(),
                "https://nuvem.novo.moe".to_owned(),
                "https://auth.novo.moe".to_owned()
            ))
        );
        let p = parse_server_json(
            r#"{"siteUrl":"https://a.moe","nuvemUrl":"https://nuvem.a.moe","supabaseUrl":"https://auth.a.moe"}"#,
        );
        assert_eq!(p.unwrap().1, "https://nuvem.a.moe");
        assert_eq!(parse_server_json("copia qualquer coisa"), None);
        assert_eq!(parse_server_json(r#"{"siteUrl":"http://x.moe"}"#), None);
    }
}
