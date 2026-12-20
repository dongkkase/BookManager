//! GPUI returns plain text and optional private metadata. Read the system
//! rich-text format only in response to the user's Paste command.
#[cfg(target_os="macos")]
pub(super) fn html()->Option<String> {
    use objc2_app_kit::{NSPasteboard,NSPasteboardTypeHTML};
    let board=NSPasteboard::generalPasteboard();
    // The pasteboard type is an immutable AppKit constant.
    let data=board.stringForType(unsafe {NSPasteboardTypeHTML})?;
    (data.len()<=super::LIMIT).then(||data.to_string())
}

#[cfg(target_os="windows")]
pub(super) fn html()->Option<String> {
    use windows_sys::Win32::System::{DataExchange::*,Memory::*};
    // The memory is owned by the clipboard. Copy the bounded fragment while
    // both the clipboard and its global block are locked, then release both.
    unsafe {
        let format=RegisterClipboardFormatA(c"HTML Format".as_ptr().cast());
        if format==0 || OpenClipboard(std::ptr::null_mut())==0 {return None;}
        let data=GetClipboardData(format);
        let mut text=None;
        if !data.is_null() {
            let len=GlobalSize(data);
            if (1..=super::LIMIT).contains(&len) {
                let ptr=GlobalLock(data);
                if !ptr.is_null() {
                    let bytes=std::slice::from_raw_parts(ptr.cast::<u8>(),len);
                    let end=bytes.iter().position(|&ch|ch==0).unwrap_or(len);
                    text=std::str::from_utf8(&bytes[..end]).ok().map(str::to_owned);
                    GlobalUnlock(data);
                }
            }
        }
        CloseClipboard();
        text
    }
}

#[cfg(not(any(target_os="windows",target_os="macos")))]
pub(super) fn html()->Option<String> {None}
