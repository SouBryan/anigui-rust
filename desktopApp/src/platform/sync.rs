//! Cadeados que continuam valendo depois de um pânico em outra thread.

use std::sync::{Mutex, MutexGuard};

/// Tranca mesmo que outra thread tenha entrado em pânico com o cadeado na mão: o conteúdo segue
/// legível, e derrubar a janela por causa de um download seria pior.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests;
