//! Argumentos da linha de comando e os comandos de diagnóstico.

mod diagnostics;

use diagnostics::{
    catalog_cmd, dl_cmd, find_cmd, live_check, live_data, ls_cmd, mangas_cmd, net_check,
    refresh_cmd,
};

/// Roda o comando de diagnóstico pedido em `args`, se houver. `None` = abrir a janela.
pub(crate) fn diagnostic(args: &[String]) -> Option<eframe::Result<()>> {
    if has_flag(args, "--refresh") {
        return Some(refresh_cmd());
    }
    if let Some(q) = arg_value(args, "--find") {
        return Some(find_cmd(q));
    }
    if let Some(p) = arg_value(args, "--ls") {
        return Some(ls_cmd(p));
    }
    if let Some(p) = arg_value(args, "--dl") {
        let resume = has_flag(args, "--resume");
        let stop_at = arg_value(args, "--stop-at").and_then(|v| v.parse::<u64>().ok());
        let ranges = arg_value(args, "--ranges")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1);
        return Some(dl_cmd(p, resume, stop_at, ranges));
    }
    if has_flag(args, "--live-data") {
        return Some(live_data());
    }
    if has_flag(args, "--net-check") {
        return Some(net_check());
    }
    if has_flag(args, "--catalog") {
        return Some(catalog_cmd());
    }
    if has_flag(args, "--mangas") {
        return Some(mangas_cmd());
    }
    if has_flag(args, "--login-live") {
        return Some(live_check());
    }
    None
}

/// A opção `flag` está em `args`?
pub(crate) fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

/// Valor que vem logo depois de `key`.
pub(crate) fn arg_value(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

#[cfg(test)]
mod tests;
