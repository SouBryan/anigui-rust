//! Funções e estruturas da libmpv, carregadas em tempo de execução.

use std::ffi::{c_char, c_int, c_void};
use std::sync::OnceLock;

pub(crate) type Handle = *mut c_void;

pub(crate) type RenderCtx = *mut c_void;

#[repr(C)]
pub(crate) struct RenderParam {
    pub(crate) kind: c_int,
    pub(crate) data: *mut c_void,
}

#[repr(C)]
pub(crate) struct OpenglInit {
    pub(crate) get_proc_address: Option<extern "C" fn(*mut c_void, *const c_char) -> *mut c_void>,
    pub(crate) get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
pub(crate) struct OpenglFbo {
    pub(crate) fbo: c_int,
    pub(crate) w: c_int,
    pub(crate) h: c_int,
    pub(crate) internal_format: c_int,
}

pub(crate) const PARAM_API_TYPE: c_int = 1;

pub(crate) const PARAM_OPENGL_INIT: c_int = 2;

pub(crate) const PARAM_OPENGL_FBO: c_int = 3;

pub(crate) const PARAM_FLIP_Y: c_int = 4;

pub(crate) const PARAM_BLOCK_FOR_TARGET: c_int = 12;

pub(crate) const FORMAT_DOUBLE: c_int = 5;

/// Funções da libmpv, carregadas em tempo de execução.
pub(crate) struct Api {
    pub(crate) create: unsafe extern "C" fn() -> Handle,
    pub(crate) init: unsafe extern "C" fn(Handle) -> c_int,
    pub(crate) set_option: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    pub(crate) command: unsafe extern "C" fn(Handle, *mut *const c_char) -> c_int,
    pub(crate) get_property:
        unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int,
    pub(crate) get_property_string: unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char,
    pub(crate) free: unsafe extern "C" fn(*mut c_void),
    pub(crate) render_create:
        unsafe extern "C" fn(*mut RenderCtx, Handle, *mut RenderParam) -> c_int,
    pub(crate) render: unsafe extern "C" fn(RenderCtx, *mut RenderParam) -> c_int,
    pub(crate) render_set_update:
        unsafe extern "C" fn(RenderCtx, Option<extern "C" fn(*mut c_void)>, *mut c_void),
    pub(crate) render_free: unsafe extern "C" fn(RenderCtx),
    pub(crate) terminate_destroy: unsafe extern "C" fn(Handle),
    pub(crate) request_log_messages: unsafe extern "C" fn(Handle, *const c_char) -> c_int,
    pub(crate) wait_event: unsafe extern "C" fn(Handle, f64) -> *mut MpvEvent,
}

unsafe impl Send for Api {}

unsafe impl Sync for Api {}

/// `mpv_event` de `client.h`. Só o começo é lido; o resto depende do tipo do evento.
#[repr(C)]
pub(crate) struct MpvEvent {
    pub(crate) event_id: c_int,
    _error: c_int,
    _reply_userdata: u64,
    pub(crate) data: *mut c_void,
}

/// `mpv_event_log_message`.
#[repr(C)]
pub(crate) struct LogMessage {
    pub(crate) _prefix: *const c_char,
    _level: *const c_char,
    pub(crate) text: *const c_char,
    pub(crate) log_level: c_int,
}

pub(crate) const EVENT_LOG_MESSAGE: c_int = 2;

pub(crate) const EVENT_END_FILE: c_int = 7;

pub(crate) const LOG_LEVEL_ERROR: c_int = 20;

/// `mpv_end_file_reason`.
pub(crate) const END_FILE_EOF: c_int = 0;

pub(crate) const END_FILE_ERROR: c_int = 4;

/// Início de `mpv_event_end_file`: só estes dois campos são lidos.
#[repr(C)]
pub(crate) struct EndFile {
    pub(crate) reason: c_int,
    pub(crate) error: c_int,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

/// A libmpv carregada, ou por que não deu para carregar.
pub(crate) fn api() -> Result<&'static Api, String> {
    API.get_or_init(|| unsafe { load() })
        .as_ref()
        .map_err(Clone::clone)
}

#[cfg(target_os = "windows")]
const LIB_NAMES: &[&str] = &["libmpv-2.dll"];

#[cfg(target_os = "macos")]
const LIB_NAMES: &[&str] = &["libmpv.2.dylib", "libmpv.dylib"];

#[cfg(all(unix, not(target_os = "macos")))]
const LIB_NAMES: &[&str] = &["libmpv.so.2", "libmpv.so.1", "libmpv.so"];

unsafe fn load() -> Result<Api, String> {
    let mut tried: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(custom) = std::env::var("ANIGUI_LIBMPV") {
        tried.push(std::path::PathBuf::from(custom));
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    // Também até três pastas acima do exe: a build de debug roda em target/debug, com o libmpv
    // na raiz do desktopApp.
    let mut dirs: Vec<std::path::PathBuf> = exe_dir.iter().cloned().collect();
    if let Some(start) = &exe_dir {
        let mut up = start.as_path();
        for _ in 0..3 {
            let Some(parent) = up.parent() else { break };
            dirs.push(parent.to_path_buf());
            up = parent;
        }
    }
    for name in LIB_NAMES {
        for dir in &dirs {
            tried.push(dir.join(name));
        }
        #[cfg(target_os = "macos")]
        if let Some(dir) = &exe_dir {
            tried.push(dir.join("../Frameworks").join(name));
        }
        tried.push(std::path::Path::new("desktopApp/vendor").join(name));
        // dlopen com nome solto não procura no prefixo do Homebrew.
        #[cfg(target_os = "macos")]
        for prefix in ["/opt/homebrew/lib", "/usr/local/lib"] {
            tried.push(std::path::Path::new(prefix).join(name));
        }
    }
    let mut last = String::new();
    for cand in &tried {
        if !cand.exists() {
            continue;
        }
        match unsafe { libloading::Library::new(cand) } {
            Ok(lib) => return build_api(lib),
            Err(e) => last = format!("{}: {e}", cand.display()),
        }
    }
    // Último recurso: deixa o loader do sistema procurar (pacote do distro/brew).
    for name in LIB_NAMES {
        if let Ok(lib) = unsafe { libloading::Library::new(name) } {
            return build_api(lib);
        }
    }
    // O toast corta em 96 colunas: o aviso acionável vem antes do detalhe do dyld.
    #[cfg(target_os = "macos")]
    const MSG: &str =
        "libmpv não carregou (macOS 15+ tem player embutido): use MPV ou VLC externo.";
    #[cfg(not(target_os = "macos"))]
    const MSG: &str = "libmpv não encontrado: instale o pacote mpv/libmpv ou defina ANIGUI_LIBMPV.";
    // O detalhe (todos os caminhos tentados) vai para o stderr, que no debug vira anigui-debug.log.
    eprintln!("libmpv: nenhum candidato carregou; tentados: {tried:?}");
    if last.is_empty() {
        Err(MSG.to_owned())
    } else {
        eprintln!("libmpv: último erro: {last}");
        Err(format!("libmpv não carregou: {last}"))
    }
}

fn build_api(lib: libloading::Library) -> Result<Api, String> {
    let lib: &'static libloading::Library = Box::leak(Box::new(lib));
    let get = |name: &str| -> Result<*const c_void, String> {
        unsafe {
            lib.get::<*const c_void>(name.as_bytes())
                .map(|s| *s)
                .map_err(|e| format!("símbolo {name}: {e}"))
        }
    };
    macro_rules! f {
        ($name:literal, $ty:ty) => {{
            let ptr = get($name)?;
            unsafe { std::mem::transmute::<*const c_void, $ty>(ptr) }
        }};
    }
    Ok(Api {
        create: f!("mpv_create", unsafe extern "C" fn() -> Handle),
        init: f!("mpv_initialize", unsafe extern "C" fn(Handle) -> c_int),
        set_option: f!(
            "mpv_set_option_string",
            unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int
        ),
        command: f!(
            "mpv_command",
            unsafe extern "C" fn(Handle, *mut *const c_char) -> c_int
        ),
        get_property: f!(
            "mpv_get_property",
            unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int
        ),
        get_property_string: f!(
            "mpv_get_property_string",
            unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char
        ),
        free: f!("mpv_free", unsafe extern "C" fn(*mut c_void)),
        render_create: f!(
            "mpv_render_context_create",
            unsafe extern "C" fn(*mut RenderCtx, Handle, *mut RenderParam) -> c_int
        ),
        render: f!(
            "mpv_render_context_render",
            unsafe extern "C" fn(RenderCtx, *mut RenderParam) -> c_int
        ),
        render_set_update: f!(
            "mpv_render_context_set_update_callback",
            unsafe extern "C" fn(RenderCtx, Option<extern "C" fn(*mut c_void)>, *mut c_void)
        ),
        render_free: f!("mpv_render_context_free", unsafe extern "C" fn(RenderCtx)),
        terminate_destroy: f!("mpv_terminate_destroy", unsafe extern "C" fn(Handle)),
        request_log_messages: f!(
            "mpv_request_log_messages",
            unsafe extern "C" fn(Handle, *const c_char) -> c_int
        ),
        wait_event: f!(
            "mpv_wait_event",
            unsafe extern "C" fn(Handle, f64) -> *mut MpvEvent
        ),
    })
}
