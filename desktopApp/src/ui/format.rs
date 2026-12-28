//! Tamanhos, datas, velocidade e duração no formato que a tela mostra.

/// Tamanho em bytes para leitura.
pub(crate) fn format_size(bytes: i64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut v = bytes as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < units.len() {
        v /= 1024.0;
        i += 1;
    }
    if v >= 10.0 {
        format!("{v:.0} {}", units[i])
    } else {
        format!("{v:.1} {}", units[i])
    }
}

/// Data da listagem como `Jan 5, 2024`.
pub(crate) fn format_date(s: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let date = s.get(0..10).unwrap_or(s);
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() == 3
        && let (Ok(y), Ok(m), Ok(d)) = (
            parts[0].parse::<i32>(),
            parts[1].parse::<usize>(),
            parts[2].parse::<u32>(),
        )
        && (1..=12).contains(&m)
    {
        return format!("{} {}, {}", MONTHS[m - 1], d, y);
    }
    s.to_owned()
}

/// Velocidade em bytes e em bits por segundo.
pub(crate) fn format_speed(bytes_per_sec: f64) -> String {
    if !bytes_per_sec.is_finite() || bytes_per_sec <= 0.0 {
        return "0 KB/s (0.0 Mbps)".to_owned();
    }
    let mbps = (bytes_per_sec * 8.0) / 1_000_000.0;
    if bytes_per_sec >= 1_048_576.0 {
        format!("{:.1} MB/s ({mbps:.1} Mbps)", bytes_per_sec / 1_048_576.0)
    } else {
        format!("{:.0} KB/s ({mbps:.1} Mbps)", bytes_per_sec / 1024.0)
    }
}

/// Tempo de vídeo para leitura.
pub(crate) fn mmss(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// Fração da barra de progresso, de 0 a 1. É a mesma do "abrindo" do leitor.
pub(crate) fn bar_frac(done: u64, total: u64) -> f32 {
    if total > 0 {
        (done.min(total) as f32 / total as f32).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests;
