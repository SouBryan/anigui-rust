//! Argumentos da linha de comando e os comandos de diagnóstico.

pub(crate) mod diagnostics;

pub(crate) fn arg_value(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .cloned()
}
