//! Hora atual em segundos desde 1970.

use std::time::{SystemTime, UNIX_EPOCH};

/// Segundos desde 1970; `0` se o relógio estiver antes disso.
pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
