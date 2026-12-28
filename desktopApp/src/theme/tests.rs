
use super::*;

#[test]
fn light_and_dark_differ_but_keep_primary() {
    set_mode(Mode::Dark);
    assert_ne!(BACKGROUND(), SURFACE());
    set_mode(Mode::Light);
    assert_ne!(BACKGROUND(), SURFACE());
    assert_eq!(PRIMARY(), Color32::from_rgb(0xc4, 0x1e, 0x3a));
    set_mode(Mode::Twice);
    assert_eq!(BACKGROUND(), Color32::from_rgb(0xff, 0xf4, 0xec));
    assert_eq!(PRIMARY(), Color32::from_rgb(0xff, 0x5f, 0xa2));
    assert!(is_twice());
    set_mode(Mode::parse("twice-dark"));
    assert!(is_twice() && is_twice_dark());
    assert!(visuals().dark_mode);
    assert_eq!(BACKGROUND(), Color32::from_rgb(0x12, 0x07, 0x0f));
    assert_eq!(BORDER(), PRIMARY());
    assert_eq!(twice_folder_palette(1).0, SURFACE());
    set_mode(Mode::Dark);
}
