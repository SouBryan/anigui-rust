use super::*;

#[test]
fn quad_fragment_shader_forces_opaque_alpha() {
    assert!(QUAD_FS.contains("vec4(texture(tex, v_uv).rgb, 1.0)"));
}
