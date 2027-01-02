//! Filtered native open panels for covers and preference media, and cover export.
use crate::interface;
use anyhow::{Context as _, Result, ensure};
use gpui::{App, Window};
use std::path::{Path, PathBuf};

const IMAGES: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];

fn image_extension(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?;
    IMAGES.iter().copied().find(|candidate| candidate.eq_ignore_ascii_case(ext))
}

type Extensions = &'static [&'static str];

pub(crate) fn open_files(title: &'static str, extensions: Extensions, w: &Window, cx: &App)
    -> impl Future<Output = Result<Vec<PathBuf>>> + use<> {
    choose(title, None, Some(extensions), w, cx)
}

pub(crate) fn cover_file(audio: bool, save: Option<PathBuf>, w: &Window, cx: &mut App)
    -> impl Future<Output = Result<Option<PathBuf>>> + use<> {
    let title = interface::tr(match (audio, save.is_some()) {
        (true, true) => "오디오북 썸네일 내보내기",
        (true, false) => "오디오북 표지 이미지 선택",
        (false, true) => "표지 이미지 저장",
        (false, false) => "표지 이미지 선택",
    });
    let saving = save.is_some();
    let request = choose(title, save, None, w, cx);
    async move {
        let paths = request.await.context(interface::tr("표지 파일 선택 창을 열지 못했습니다."))?;
        let Some(path) = paths.into_iter().next() else {
            return Ok(None);
        };
        ensure!(saving || image_extension(&path).is_some(), interface::tr("선택한 이미지를 표지로 사용할 수 없습니다."));
        Ok(Some(path))
    }
}

#[cfg(target_os = "macos")]
fn choose(title: &'static str, save: Option<PathBuf>, multiple: Option<Extensions>, w: &Window, _: &App)
    -> impl Future<Output = Result<Vec<PathBuf>>> + use<> {
    use objc2::{class, msg_send, rc::Retained};
    use objc2_app_kit::{NSModalResponseOK, NSOpenPanel, NSSavePanel};
    use objc2_foundation::{NSArray, NSString, NSURL};
    use objc2_uniform_type_identifiers::UTType;

    let parent = super::question::parent_window(w);
    async move {
        let parent = parent.context("No parent window")?;
        if !parent.isVisible() || parent.attachedSheet().is_some() { return Ok(Vec::new()); }
        // AppKit can return nil when its out-of-process file dialog is unavailable.
        // Both class methods run on the main thread after the GPUI update.
        let mut open = None;
        let panel: Retained<NSSavePanel> = if let Some(path) = &save {
            let panel: Option<Retained<NSSavePanel>> = unsafe { msg_send![class!(NSSavePanel), savePanel] };
            let panel = panel.context("NSSavePanel")?;
            if let Some(dir) = path.parent().and_then(Path::to_str) {
                panel.setDirectoryURL(Some(&NSURL::fileURLWithPath_isDirectory(&NSString::from_str(dir), true)));
            }
            if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                panel.setNameFieldStringValue(&NSString::from_str(name));
            }
            panel.setExtensionHidden(false);
            panel.setAllowsOtherFileTypes(false);
            panel
        } else {
            let panel: Option<Retained<NSOpenPanel>> = unsafe { msg_send![class!(NSOpenPanel), openPanel] };
            let panel = panel.context("NSOpenPanel")?;
            panel.setCanChooseFiles(true);
            panel.setCanChooseDirectories(false);
            panel.setResolvesAliases(false);
            panel.setAllowsMultipleSelection(multiple.is_some());
            panel.setAllowsOtherFileTypes(false);
            open = Some(panel.clone());
            panel.into_super()
        };
        let ext = save.as_deref().and_then(image_extension);
        let mut types = Vec::new();
        for name in ext.as_ref().map_or(multiple.unwrap_or(IMAGES), std::slice::from_ref) {
            if let Some(kind) = UTType::typeWithFilenameExtension(&NSString::from_str(name))
                && !types.contains(&kind) {
                types.push(kind);
            }
        }
        ensure!(!types.is_empty(), "No supported file types");
        panel.setAllowedContentTypes(&NSArray::from_retained_slice(&types));
        panel.setTitle(Some(&NSString::from_str(title)));
        panel.setCanCreateDirectories(true);
        let (tx, rx) = async_channel::bounded(1);
        let handler = block2::RcBlock::new(move |response: isize| {
            let _ = tx.try_send(response);
        });
        panel.beginSheetModalForWindow_completionHandler(&parent, &handler);
        if rx.recv().await? != NSModalResponseOK { return Ok(Vec::new()); }
        if let Some(open) = open {
            let urls = open.URLs();
            return (0..urls.count()).map(|i| urls.objectAtIndex(i).to_file_path()
                .context("Expected a file URL")).collect();
        }
        Ok(panel.URL().and_then(|url| url.to_file_path()).into_iter().collect())
    }
}

#[cfg(windows)]
fn choose(title: &'static str, save: Option<PathBuf>, multiple: Option<Extensions>, w: &Window, _: &App)
    -> impl Future<Output = Result<Vec<PathBuf>>> + use<> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

    let owner = match HasWindowHandle::window_handle(w).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get()),
        _ => None,
    };
    async move {
        let owner = owner.context("No parent window")?;
        let (tx, rx) = async_channel::bounded(1);
        // Keep the shell's modal loop and its COM apartment off the GPUI thread.
        std::thread::Builder::new().name("cover-picker".into()).spawn(move || {
            // SAFETY: This thread owns the apartment and drops the dialog before uninitializing it.
            let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok().map_err(anyhow::Error::from)
                .and_then(|()| {
                    let picked = windows_dialog(owner, title, save.as_deref(), multiple);
                    unsafe { CoUninitialize() };
                    picked
                });
            let _ = tx.try_send(result);
        })?;
        rx.recv().await?
    }
}

#[cfg(windows)]
fn windows_dialog(owner: isize, title: &str, save: Option<&Path>, multiple: Option<Extensions>) -> Result<Vec<PathBuf>> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows::{core::{HRESULT, HSTRING, Interface, PCWSTR, w}, Win32::{
        Foundation::{HWND, ERROR_CANCELLED},
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
        UI::Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IShellItem,
            FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
            FOS_FORCEFILESYSTEM, SHCreateItemFromParsingName, SIGDN_FILESYSPATH},
    }};

    // SAFETY: COM is initialized on this thread. The owner is a window handle, and
    // the UTF-16 filter buffers live through Show. Free the returned shell string once.
    unsafe {
        let class = if save.is_some() { FileSaveDialog } else { FileOpenDialog };
        let dialog: IFileDialog = CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER)?;
        let options = if save.is_some() { FOS_OVERWRITEPROMPT }
            else if multiple.is_some() { FOS_FILEMUSTEXIST | FOS_ALLOWMULTISELECT }
            else { FOS_FILEMUSTEXIST };
        dialog.SetOptions(dialog.GetOptions()? | FOS_NOCHANGEDIR | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | options)?;
        let caption = HSTRING::from(title);
        dialog.SetTitle(&caption)?;
        let ext = save.and_then(image_extension);
        let extensions = ext.as_ref().map_or(multiple.unwrap_or(IMAGES), std::slice::from_ref);
        let spec = HSTRING::from(format!("*.{}", extensions.join(";*.")));
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: if multiple.is_some() { PCWSTR(caption.as_ptr()) }
                else if save.is_some() { w!("Image") } else { w!("Images") },
            pszSpec: PCWSTR(spec.as_ptr()),
        }])?;
        if let Some(path) = save {
            if let Some(suffix) = ext { dialog.SetDefaultExtension(&HSTRING::from(suffix))?; }
            if let Some(dir) = path.parent() {
                let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(dir), None)?;
                dialog.SetFolder(&item)?;
            }
            if let Some(name) = path.file_name() { dialog.SetFileName(&HSTRING::from(name))?; }
        }
        if let Err(error) = dialog.Show(Some(HWND(owner as *mut _))) {
            if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) { return Ok(Vec::new()); }
            return Err(error.into());
        }
        let file_path = |item: IShellItem| -> Result<PathBuf> {
            let path = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let file = OsString::from_wide(path.as_wide());
            CoTaskMemFree(Some(path.0.cast()));
            Ok(PathBuf::from(file))
        };
        if multiple.is_some() {
            let files = dialog.cast::<IFileOpenDialog>()?.GetResults()?;
            return (0..files.GetCount()?).map(|i| file_path(files.GetItemAt(i)?)).collect();
        }
        Ok(vec![file_path(dialog.GetResult()?)?])
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn choose(title: &'static str, save: Option<PathBuf>, multiple: Option<Extensions>, _: &Window, cx: &App)
    -> impl Future<Output = Result<Vec<PathBuf>>> + use<> {
    let output = save.as_ref().map(|path| cx.prompt_for_new_path(path.parent().unwrap_or(Path::new(".")),
        path.file_name().and_then(|name| name.to_str())));
    let input = save.is_none().then(|| cx.prompt_for_paths(gpui::PathPromptOptions {
        files: true, directories: false, multiple: multiple.is_some(), prompt: Some(title.into()),
    }));
    async move {
        if let Some(output) = output { return Ok(output.await??.into_iter().collect()); }
        Ok(input.unwrap().await??.unwrap_or_default())
    }
}

#[test]
fn cover_picker_matches_supported_extensions_without_parsing_the_filename_as_a_url() {
    for name in ["(미완) 여름 #1.jpg", "cover.JpEg", "02.PNG", "cover.bmp", "image.gif", "backup.webp"] {
        assert!(image_extension(Path::new(name)).is_some(), "{name}");
    }
    for name in ["no suffix", "novel.txt", "cover.jpg.exe", "folder.png/note"] {
        assert!(image_extension(Path::new(name)).is_none(), "{name}");
    }
}
