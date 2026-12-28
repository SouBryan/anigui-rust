//! Nome e foto do perfil que vêm na sessão.

use serde_json::Value;

/// Nome de exibição do Discord (`global_name`), não o @.
pub(crate) fn discord_name(session: &Value) -> Option<String> {
    let token = session["provider_token"].as_str()?;
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .user_agent("AniGUI/0.3")
        .build()
        .ok()?;
    let body: Value = http
        .get("https://discord.com/api/users/@me")
        .bearer_auth(token)
        .send()
        .ok()?
        .json()
        .ok()?;
    body["global_name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| body["username"].as_str())
        .map(|s| s.trim().to_owned())
}

fn value_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for key in path {
        cur = cur.get(*key)?;
    }
    cur.as_str()
}

/// Nome para mostrar no cabeçalho.
pub(crate) fn display_name(session: &Value) -> String {
    // `global_name` primeiro: no Discord atual é o nome de exibição. `full_name`/`name` do Supabase
    // guardam o @ (handle) e o handle com o `#0000` antigo, que o Discord aposentou em 2023.
    for path in [
        &["user", "user_metadata", "custom_claims", "global_name"][..],
        &[
            "user",
            "identities",
            "0",
            "identity_data",
            "custom_claims",
            "global_name",
        ][..],
        &["user", "user_metadata", "preferred_username"][..],
        &["user", "user_metadata", "full_name"][..],
        &["user", "user_metadata", "name"][..],
        &["user", "email"][..],
    ] {
        if let Some(v) = value_at(session, path) {
            // Sessão antiga pode trazer `nome#0000`: o discriminador não faz parte do nome.
            let v = v.split('#').next().unwrap_or(v).trim();
            if !v.is_empty() {
                return v.to_owned();
            }
        }
    }
    "Conta".to_owned()
}

fn avatar_url(session: &Value) -> Option<String> {
    for path in [
        &["user", "user_metadata", "avatar_url"][..],
        &["user", "user_metadata", "picture"][..],
        &["user", "identities", "0", "identity_data", "avatar_url"][..],
    ] {
        if let Some(v) = value_at(session, path)
            && v.starts_with("https://")
        {
            return Some(v.to_owned());
        }
    }
    None
}

/// Baixa o avatar do perfil.
pub(crate) fn fetch_avatar(session: &Value) -> Option<Vec<u8>> {
    let url = avatar_url(session)?;
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("AniGUI/0.1")
        .build()
        .ok()?;
    let resp = http.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?.to_vec();
    (bytes.len() <= 2_000_000).then_some(bytes)
}

#[cfg(test)]
mod tests;
