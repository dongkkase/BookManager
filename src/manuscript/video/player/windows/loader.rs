//! Microsoft's Windows GNU loader is a DLL. Keep the portable build self-contained
//! and resolve the one entry point on the first explicit playback request only.
use std::{ffi::c_void, fs::OpenOptions, io::Read, os::windows::fs::OpenOptionsExt, sync::OnceLock};
use windows::{
    Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    core::{HRESULT, HSTRING, Interface, PCWSTR, s},
};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler;

type Create = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;
static CREATE: OnceLock<Create> = OnceLock::new();

fn load() -> Option<Create> {
    use crate::profile;
    const DLL: &[u8] = include_bytes!(env!("BOOKMANAGER_WEBVIEW_LOADER"));
    let root = profile::root().join("media");
    profile::ensure_private(&root).ok()?;
    let file = root.join("WebView2Loader.dll");
    let verified = || {
        if file.is_symlink() { return None; }
        // Keep this handle open without write or delete sharing through LoadLibraryExW.
        let mut input = OpenOptions::new().read(true).share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ).open(&file).ok()?;
        if input.metadata().ok()?.len() != DLL.len() as u64 { return None; }
        let mut saved = vec![0; DLL.len()];
        input.read_exact(&mut saved).ok()?;
        (saved == DLL).then_some(input)
    };
    let _guard = verified().or_else(|| {
        profile::publish(&file, DLL).ok()?;
        verified()
    })?;
    // SAFETY: The path is absolute and the file matches the locked Cargo package.
    // Dependencies are restricted to System32. The loader is held for the lifetime
    // of the process, including pending environment callbacks.
    unsafe {
        let module = LoadLibraryExW(&HSTRING::from(file.as_os_str()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let proc = GetProcAddress(module, s!("CreateCoreWebView2EnvironmentWithOptions"))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(proc))
    }
}

pub(super) fn start(profile: &HSTRING, done: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler) -> Option<()> {
    let create = match CREATE.get() {
        Some(&create) => create,
        None => {
            let entry = load()?;
            *CREATE.get_or_init(|| entry)
        }
    };
    // SAFETY: Matching Win32 ABI, the string and handler remain live during the
    // call. WebView2 retains the handler for asynchronous completion.
    unsafe { create(PCWSTR::null(), PCWSTR(profile.as_ptr()), std::ptr::null_mut(), done.as_raw()).ok().ok() }
}
