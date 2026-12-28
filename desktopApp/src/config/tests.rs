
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
