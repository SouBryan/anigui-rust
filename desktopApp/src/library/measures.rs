//! Medidas da grade de cards e das colunas da tabela.

/// Quantas colunas da grade cabem na largura.
pub(crate) fn columns_for_width(width: f32) -> usize {
    if width >= 1024.0 {
        3
    } else if width >= 640.0 {
        2
    } else {
        1
    }
}

/// Larguras mínimas de [nome, tamanho, modificado] ao arrastar a divisória.
const COL_MIN: [f32; 3] = [100.0, 64.0, 90.0];

/// Larguras efetivas da lista: o padrão proporcional de sempre, ou as arrastadas — nestas o
/// nome absorve o resize da janela para tamanho/modificado ficarem onde o usuário deixou.
/// shortcut: janela menor que a soma dos mínimos deixa estourar (o recorte corta, como hoje).
pub(crate) fn fit_table_cols(
    stored: Option<[f32; 3]>,
    inner_w: f32,
    check_w: f32,
    action_w: f32,
) -> [f32; 3] {
    let avail = (inner_w - check_w - action_w).max(0.0);
    let mut cols = stored.unwrap_or_else(|| {
        let size_w = (inner_w * 0.18).clamp(90.0, 187.0);
        let date_w = (inner_w * 0.22).clamp(110.0, 237.0);
        [(avail - size_w - date_w).max(120.0), size_w, date_w]
    });
    cols[0] = (avail - cols[1] - cols[2]).max(COL_MIN[0]);
    cols
}

/// Arrasta a divisória entre a coluna `idx` e a próxima, sem deixar nenhuma abaixo do mínimo.
pub(crate) fn drag_col(cols: [f32; 3], idx: usize, dx: f32) -> [f32; 3] {
    let applied = dx.clamp(
        -(cols[idx] - COL_MIN[idx]),
        cols[idx + 1] - COL_MIN[idx + 1],
    );
    let mut out = cols;
    out[idx] += applied;
    out[idx + 1] -= applied;
    out
}

#[cfg(test)]
mod tests;
