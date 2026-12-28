//! Peças de OpenGL que levam o quadro do mpv para a janela.

use eframe::glow;
use eframe::glow::HasContext;
use std::ffi::{CStr, c_char, c_void};

/// Textura onde o mpv desenha.
pub(crate) struct Target {
    pub(crate) fbo: glow::Framebuffer,
    pub(crate) tex: glow::Texture,
    pub(crate) w: i32,
    pub(crate) h: i32,
}

/// O retângulo que leva a textura para a tela.
pub(crate) struct Quad {
    pub(crate) program: glow::Program,
    pub(crate) vao: glow::VertexArray,
    _vbo: glow::Buffer,
    pub(crate) tex_uniform: Option<glow::UniformLocation>,
}

pub(crate) unsafe fn make_target(gl: &glow::Context, w: i32, h: i32) -> Option<Target> {
    unsafe {
        let tex = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            w,
            h,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_S,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_T,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.bind_texture(glow::TEXTURE_2D, None);

        let fbo = gl.create_framebuffer().ok()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(tex),
            0,
        );
        let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        if !ok {
            gl.delete_framebuffer(fbo);
            gl.delete_texture(tex);
            return None;
        }
        Some(Target { fbo, tex, w, h })
    }
}

// Força alfa 1.0 ao blitar para o framebuffer RGBA8 da janela: o libmpv pode deixar alpha 0
// no FBO (bordas, limpeza ou interop DXGI/WGL), o que deixa o vídeo transparente no DWM.
const QUAD_FS: &str = "#version 330 core\nin vec2 v_uv; uniform sampler2D tex; out vec4 color; void main(){ color=vec4(texture(tex, v_uv).rgb, 1.0); }";

pub(crate) unsafe fn make_quad(gl: &glow::Context) -> Option<Quad> {
    unsafe {
        let vs = gl.create_shader(glow::VERTEX_SHADER).ok()?;
        gl.shader_source(
            vs,
            "#version 330 core\nlayout(location=0) in vec2 a_pos; layout(location=1) in vec2 a_uv; out vec2 v_uv; void main(){ v_uv=a_uv; gl_Position=vec4(a_pos,0.0,1.0); }",
        );
        gl.compile_shader(vs);
        if !gl.get_shader_compile_status(vs) {
            return None;
        }
        let fs = gl.create_shader(glow::FRAGMENT_SHADER).ok()?;
        gl.shader_source(fs, QUAD_FS);
        gl.compile_shader(fs);
        if !gl.get_shader_compile_status(fs) {
            return None;
        }
        let program = gl.create_program().ok()?;
        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return None;
        }
        gl.delete_shader(vs);
        gl.delete_shader(fs);

        let verts: [f32; 16] = [
            -1.0, -1.0, 0.0, 1.0, //
            1.0, -1.0, 1.0, 1.0, //
            1.0, 1.0, 1.0, 0.0, //
            -1.0, 1.0, 0.0, 0.0, //
        ];
        let vbo = gl.create_buffer().ok()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.buffer_data_u8_slice(
            glow::ARRAY_BUFFER,
            std::slice::from_raw_parts(verts.as_ptr() as *const u8, std::mem::size_of_val(&verts)),
            glow::STATIC_DRAW,
        );
        let vao = gl.create_vertex_array().ok()?;
        gl.bind_vertex_array(Some(vao));
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);
        gl.bind_vertex_array(None);

        let tex_uniform = gl.get_uniform_location(program, "tex");
        Some(Quad {
            program,
            vao,
            _vbo: vbo,
            tex_uniform,
        })
    }
}

pub(crate) extern "C" fn proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return std::ptr::null_mut();
    }
    let name = match unsafe { CStr::from_ptr(name) }.to_str() {
        Ok(n) => n,
        Err(_) => return std::ptr::null_mut(),
    };
    resolve_gl(name)
}

#[cfg(target_os = "windows")]
fn resolve_gl(name: &str) -> *mut c_void {
    use std::sync::OnceLock;
    static OPENGL32: OnceLock<Option<libloading::Library>> = OnceLock::new();
    let lib = OPENGL32.get_or_init(|| unsafe { libloading::Library::new("opengl32.dll").ok() });

    #[link(name = "opengl32")]
    unsafe extern "system" {
        fn wglGetProcAddress(name: *const u8) -> *mut c_void;
    }

    let cname = format!("{name}\0");
    let p = unsafe { wglGetProcAddress(cname.as_ptr()) };
    let bogus = [1usize, 2, 3, usize::MAX];
    if !p.is_null() && !bogus.contains(&(p as usize)) {
        return p;
    }
    if let Some(lib) = lib {
        if let Ok(sym) = unsafe { lib.get::<*mut c_void>(name.as_bytes()) } {
            return *sym;
        }
    }
    std::ptr::null_mut()
}

/// Linux: GLX (X11) ou EGL (Wayland), do mesmo libGL/libEGL que o egui já usa.
#[cfg(all(unix, not(target_os = "macos")))]
fn resolve_gl(name: &str) -> *mut c_void {
    use std::sync::OnceLock;
    type Getter = unsafe extern "C" fn(*const u8) -> *mut c_void;
    static GETTER: OnceLock<Option<Getter>> = OnceLock::new();
    let Some(getter) = *GETTER.get_or_init(|| unsafe {
        for lib in ["libGL.so.1", "libEGL.so.1"] {
            let Ok(lib) = libloading::Library::new(lib) else {
                continue;
            };
            let lib: &'static libloading::Library = Box::leak(Box::new(lib));
            for sym in ["glXGetProcAddressARB", "eglGetProcAddress"] {
                if let Ok(f) = lib.get::<Getter>(sym.as_bytes()) {
                    return Some(*f);
                }
            }
        }
        None
    }) else {
        return std::ptr::null_mut();
    };
    let cname = format!("{name}\0");
    unsafe { getter(cname.as_ptr()) }
}

/// macOS: não há glXGetProcAddress/wglGetProcAddress; as funções GL são
/// símbolos exportados do OpenGL.framework (o mesmo que o glutin do eframe carrega).
#[cfg(target_os = "macos")]
fn resolve_gl(name: &str) -> *mut c_void {
    use std::sync::OnceLock;
    static OPENGL: OnceLock<Option<libloading::Library>> = OnceLock::new();
    let lib = OPENGL.get_or_init(|| unsafe {
        libloading::Library::new("/System/Library/Frameworks/OpenGL.framework/OpenGL").ok()
    });
    let Some(lib) = lib else {
        return std::ptr::null_mut();
    };
    match unsafe { lib.get::<*mut c_void>(name.as_bytes()) } {
        Ok(sym) => *sym,
        Err(_) => std::ptr::null_mut(),
    }
}

#[cfg(test)]
mod tests;
