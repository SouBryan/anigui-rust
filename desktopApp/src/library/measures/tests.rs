use super::*;

#[test]
fn table_cols_drag_respects_minimums_and_keeps_total() {
    let cols = [300.0, 150.0, 180.0];
    assert_eq!(drag_col(cols, 0, 50.0), [350.0, 100.0, 180.0]);
    assert_eq!(
        drag_col(cols, 0, -1000.0),
        [COL_MIN[0], 150.0 + 300.0 - COL_MIN[0], 180.0]
    );
    assert_eq!(
        drag_col(cols, 1, 1000.0),
        [300.0, 150.0 + 180.0 - COL_MIN[2], COL_MIN[2]]
    );
    // Sem arrastar vale o proporcional de antes; arrastando, o nome absorve o resize.
    let fit = fit_table_cols(None, 1000.0, 48.0, 72.0);
    assert_eq!(fit.iter().sum::<f32>(), 880.0);
    assert_eq!(
        fit_table_cols(Some(cols), 900.0, 48.0, 72.0),
        [450.0, 150.0, 180.0]
    );
}

#[test]
fn grid_columns_follow_measured_breakpoints() {
    assert_eq!(columns_for_width(600.0), 1);
    assert_eq!(columns_for_width(639.9), 1);
    assert_eq!(columns_for_width(640.0), 2);
    assert_eq!(columns_for_width(1023.9), 2);
    assert_eq!(columns_for_width(1024.0), 3);
}
