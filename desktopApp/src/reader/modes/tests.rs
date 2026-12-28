use super::*;

#[test]
fn zoom_steps_are_rounded_and_clamped() {
    assert_eq!(reader_zoom_step(1.0, ZOOM_STEP), 1.15);
    assert_eq!(reader_zoom_step(1.15, ZOOM_STEP), 1.3);
    assert_eq!(reader_zoom_step(ZOOM_MAX, ZOOM_STEP), ZOOM_MAX);
    assert_eq!(reader_zoom_step(ZOOM_MIN, -ZOOM_STEP), ZOOM_MIN);
    assert_eq!(reader_zoom_mul(1.0, 1.1), 1.1);
    assert_eq!(reader_zoom_mul(3.9, 2.0), ZOOM_MAX);
    assert_eq!(reader_zoom_mul(1.0, 0.1), ZOOM_MIN);
}

#[test]
fn reader_mode_cycles_through_three_modules_and_invalid_values_fall_back_to_ltr() {
    assert_eq!(ReaderMode::Ltr.next().as_str(), "rtl");
    assert_eq!(ReaderMode::Rtl.next().as_str(), "webtoon");
    assert_eq!(ReaderMode::Webtoon.next().as_str(), "ltr");
    assert_eq!(ReaderMode::Webtoon.label(), "WEB");
    let prefs = settings::Settings {
        reader_mode: "rtl".into(),
        ..settings::Settings::default()
    };
    assert_eq!(ReaderMode::of(&prefs), ReaderMode::Rtl);
    let prefs = settings::Settings {
        reader_mode: "webtoon".into(),
        ..settings::Settings::default()
    };
    assert_eq!(ReaderMode::of(&prefs), ReaderMode::Webtoon);
    let prefs = settings::Settings {
        reader_mode: "vertical".into(),
        ..settings::Settings::default()
    };
    assert_eq!(
        ReaderMode::of(&prefs),
        ReaderMode::Ltr,
        "valor inválido cai em LTR"
    );
}
