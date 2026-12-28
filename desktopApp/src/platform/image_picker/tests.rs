#[cfg(target_os = "windows")]
use super::*;

#[cfg(target_os = "windows")]
#[test]
fn openfilenamew_matches_win32_layout() {
    // Layout errado aqui faz GetOpenFileNameW falhar na hora (CDERR_STRUCTSIZE).
    assert_eq!(std::mem::size_of::<OpenFileNameW>(), 152);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, custom_data), 112);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, hook), 120);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, template_name), 128);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, reserved), 136);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, reserved2), 144);
    assert_eq!(std::mem::offset_of!(OpenFileNameW, flags_ex), 148);
}
