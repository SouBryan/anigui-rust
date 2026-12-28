use super::*;

#[test]
fn take_frame_dirty_throttles_idle_ui_repaints() {
    let dirty = AtomicBool::new(true);
    assert!(take_frame_dirty(&dirty, false));
    assert!(
        !take_frame_dirty(&dirty, false),
        "repaint de cursor/foco sem quadro novo reutiliza o FBO"
    );
    assert!(
        take_frame_dirty(&dirty, true),
        "resize do FBO sempre exige render novo"
    );
    dirty.store(true, Ordering::Release);
    assert!(take_frame_dirty(&dirty, true));
    assert!(
        !dirty.load(Ordering::Acquire),
        "flag deve ter sido consumida mesmo no resize"
    );
}
