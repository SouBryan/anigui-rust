//! Janela nativa para escolher uma imagem do disco.

/// `OPENFILENAMEW` do Win32, campo por campo (152 bytes em x64).
#[cfg(target_os = "windows")]
#[repr(C)]
struct OpenFileNameW {
    struct_size: u32,
    hwnd_owner: *mut core::ffi::c_void,
    instance: *mut core::ffi::c_void,
    filter: *const u16,
    custom_filter: *mut u16,
    max_custom_filter: u32,
    filter_index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_file_title: u32,
    initial_dir: *const u16,
    title: *const u16,
    flags: u32,
    file_offset: u16,
    file_extension: u16,
    def_ext: *const u16,
    custom_data: usize,
    hook: *mut core::ffi::c_void,
    template_name: *const u16,
    reserved: *mut core::ffi::c_void,
    reserved2: u32,
    flags_ex: u32,
}

/// Diálogo nativo de arquivo (comdlg32), sem dependência nova.
#[cfg(target_os = "windows")]
pub(crate) fn pick_image() -> Option<std::path::PathBuf> {
    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
    const OFN_EXPLORER: u32 = 0x0008_0000;

    let filter: Vec<u16> = "Imagens\0*.png;*.jpg;*.jpeg\0Todos os arquivos\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Escolher capa\0".encode_utf16().collect();
    let mut file = vec![0u16; 1024];
    let mut ofn = OpenFileNameW {
        struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: std::ptr::null_mut(),
        instance: std::ptr::null_mut(),
        filter: filter.as_ptr(),
        custom_filter: std::ptr::null_mut(),
        max_custom_filter: 0,
        filter_index: 1,
        file: file.as_mut_ptr(),
        max_file: file.len() as u32,
        file_title: std::ptr::null_mut(),
        max_file_title: 0,
        initial_dir: std::ptr::null(),
        title: title.as_ptr(),
        flags: OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        file_offset: 0,
        file_extension: 0,
        def_ext: std::ptr::null(),
        custom_data: 0,
        hook: std::ptr::null_mut(),
        template_name: std::ptr::null(),
        reserved: std::ptr::null_mut(),
        reserved2: 0,
        flags_ex: 0,
    };
    // SAFETY: layout e ordem dos campos espelham OPENFILENAMEW; os buffers vivem até o retorno.
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(std::path::PathBuf::from(String::from_utf16_lossy(
        &file[..len],
    )))
}

#[cfg(target_os = "macos")]
pub(crate) fn pick_image() -> Option<std::path::PathBuf> {
    let script = r#"POSIX path of (choose file with prompt "Escolher capa" of type {"public.png","public.jpeg"})"#;
    let out = std::process::Command::new("osascript")
        .args(["-e", script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn pick_image() -> Option<std::path::PathBuf> {
    let zenity = std::process::Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Escolher capa",
            "--file-filter=Imagens | *.png *.jpg *.jpeg",
        ])
        .output();
    let out = match zenity {
        Ok(o) if o.status.success() => o,
        _ => std::process::Command::new("kdialog")
            .args([
                "--title",
                "Escolher capa",
                "--getopenfilename",
                "",
                "*.png *.jpg *.jpeg",
            ])
            .output()
            .ok()?,
    };
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

#[cfg(test)]
mod tests;
