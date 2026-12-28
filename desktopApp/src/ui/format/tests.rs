use super::*;

#[test]
fn formats_dates_and_sizes() {
    assert_eq!(format_date("2026-09-15T20:35:28.302036"), "Sep 15, 2026");
    assert_eq!(format_date("lixo"), "lixo");
    assert_eq!(format_size(512), "512 B");
    assert_eq!(format_size(52_921_308), "50 MB");
    assert_eq!(format_size(1_048_576), "1.0 MB");
}
