use super::*;
use crate::work::image_address;
use raw_window_handle::{HasWindowHandle,RawWindowHandle};
use std::{cell::Cell,ffi::OsString,os::windows::ffi::OsStringExt,sync::OnceLock};
use windows::{
    core::{implement,w,Ref,Result},
    Win32::{
        Foundation::{HINSTANCE,HWND,LPARAM,LRESULT,POINTL,S_OK,WPARAM},
        System::{
            Com::{DVASPECT_CONTENT,FORMATETC,IDataObject,STGMEDIUM,TYMED_HGLOBAL},
            DataExchange::RegisterClipboardFormatW,LibraryLoader::GetModuleHandleW,
            Memory::{GlobalLock,GlobalSize,GlobalUnlock},
            Ole::{CF_HDROP,CF_UNICODETEXT,DROPEFFECT,DROPEFFECT_COPY,DROPEFFECT_LINK,DROPEFFECT_NONE,
                IDropTarget,IDropTarget_Impl,RegisterDragDrop,ReleaseStgMedium,RevokeDragDrop},
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{Shell::{DragQueryFileW,HDROP},WindowsAndMessaging::*},
    },
};

#[derive(Clone,Copy)]
enum Kind {Files,Png,Html,Wide}

fn formats()->&'static [(u16,Kind);5] {
    static FORMATS:OnceLock<[(u16,Kind);5]>=OnceLock::new();
    // SAFETY: Register only static, null-terminated names. Skip failures (zero).
    FORMATS.get_or_init(||unsafe{[
        (CF_HDROP.0,Kind::Files),
        (RegisterClipboardFormatW(w!("PNG")) as u16,Kind::Png),
        (RegisterClipboardFormatW(w!("HTML Format")) as u16,Kind::Html),
        (RegisterClipboardFormatW(w!("UniformResourceLocatorW")) as u16,Kind::Wide),
        (CF_UNICODETEXT.0,Kind::Wide),
    ]})
}

fn format(id:u16)->FORMATETC {
    FORMATETC{cfFormat:id,ptd:std::ptr::null_mut(),dwAspect:DVASPECT_CONTENT.0,lindex:-1,tymed:TYMED_HGLOBAL.0 as u32}
}

struct Medium(STGMEDIUM);
impl Drop for Medium {
    fn drop(&mut self) {
        // SAFETY: IDataObject::GetData transfers one medium to the caller.
        unsafe{ReleaseStgMedium(&mut self.0);}
    }
}

fn receive(data:&IDataObject)->Option<ImageInput> {
    for &(id,kind) in formats().iter().filter(|(id,_)|*id!=0) {
        // SAFETY: Request HGLOBAL media and hold the returned medium until all
        // reads complete. No pointer or borrowed clipboard data leaves this call.
        let Ok(raw)=(unsafe{data.GetData(&format(id))}) else {continue;};
        let medium=Medium(raw);
        if medium.0.tymed!=TYMED_HGLOBAL.0 as u32 {continue;}
        let handle=unsafe{medium.0.u.hGlobal};
        if handle.is_invalid() {continue;}
        if matches!(kind,Kind::Files) {
            let drop=HDROP(handle.0);
            // SAFETY: CF_HDROP owns the file list. Query count and path length
            // before copying the single path, including the terminating NUL.
            unsafe {
                if DragQueryFileW(drop,u32::MAX,None)!=1 {return None;}
                let n=DragQueryFileW(drop,0,None) as usize;
                if n==0 || n>32_767 {return None;}
                let mut path=vec![0;n+1];
                if DragQueryFileW(drop,0,Some(&mut path)) as usize!=n {return None;}
                return Some(ImageInput::Path(OsString::from_wide(&path[..n]).into()));
            }
        }
        let limit=if matches!(kind,Kind::Png) {16<<20} else {128<<10};
        // SAFETY: Use the allocation's reported length only while the block
        // is locked. Drop the medium after unlocking the copied data.
        let bytes=unsafe {
            let size=GlobalSize(handle);
            if size==0 || size>limit {continue;}
            let ptr=GlobalLock(handle);
            if ptr.is_null() {continue;}
            let bytes=std::slice::from_raw_parts(ptr.cast::<u8>(),size).to_vec();
            let _=GlobalUnlock(handle);
            bytes
        };
        let text=match kind {
            Kind::Png=>return Some(ImageInput::Bytes(bytes)),
            Kind::Html=>String::from_utf8_lossy(bytes.split(|v|*v==0).next()?).into_owned(),
            Kind::Wide=>String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter()
                .map(|&v|u16::from_le_bytes(v)).take_while(|&v|v!=0).collect::<Vec<_>>()),
            Kind::Files=>continue,
        };
        if let Some(input)=image_address(&text) {return Some(input);}
    }
    None
}

#[implement(IDropTarget)]
struct Target {
    send:Sender<Option<ImageInput>>,
    accept:Cell<bool>,
}

fn effect(ptr:*mut DROPEFFECT,accept:bool) {
    if ptr.is_null() {return;}
    // SAFETY: OLE passes a valid effect pointer for the duration of this
    // callback. Never report a move that could delete the original.
    unsafe {
        *ptr=if !accept {DROPEFFECT_NONE}
            else if (*ptr).0&DROPEFFECT_COPY.0!=0 {DROPEFFECT_COPY}
            else {DROPEFFECT((*ptr).0 & DROPEFFECT_LINK.0)};
    }
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self,data:Ref<IDataObject>,_:MODIFIERKEYS_FLAGS,_:&POINTL,ptr:*mut DROPEFFECT)->Result<()> {
        let data=data.ok()?;
        // SAFETY: QueryGetData reads the given FORMATETC synchronously.
        let accepts=formats().iter().any(|&(id,_)|id!=0 && unsafe{data.QueryGetData(&format(id))}==S_OK);
        self.accept.set(accepts);
        effect(ptr,accepts);
        Ok(())
    }

    fn DragOver(&self,_:MODIFIERKEYS_FLAGS,_:&POINTL,ptr:*mut DROPEFFECT)->Result<()> {
        effect(ptr,self.accept.get());
        Ok(())
    }

    fn DragLeave(&self)->Result<()> {
        self.accept.set(false);
        Ok(())
    }

    fn Drop(&self,data:Ref<IDataObject>,_:MODIFIERKEYS_FLAGS,_:&POINTL,ptr:*mut DROPEFFECT)->Result<()> {
        let image=receive(data.ok()?);
        let valid=image.is_some();
        self.accept.set(false);
        effect(ptr,self.send.try_send(image).is_ok() && valid);
        Ok(())
    }
}

unsafe extern "system" fn window_proc(handle:HWND,message:u32,wparam:WPARAM,lparam:LPARAM)->LRESULT {
    // SAFETY: Windows dispatches this for our registered child class. Revoke
    // even if the parent's destruction removes the child before the Rust view.
    unsafe {
        if message==WM_DESTROY {let _=RevokeDragDrop(handle);}
        DefWindowProcW(handle,message,wparam,lparam)
    }
}

pub(super) struct Destination {
    handle:HWND,
    frame:Cell<Option<[i32;4]>>,
}

impl Destination {
    pub(super) fn new(w:&Window,send:Sender<Option<ImageInput>>)->Option<Self> {
        let RawWindowHandle::Win32(handle)=HasWindowHandle::window_handle(w).ok()?.as_raw() else {return None;};
        let parent=HWND(handle.hwnd.get() as *mut _);
        let target:IDropTarget=Target{send,accept:Cell::new(false)}.into();
        static CLASS:OnceLock<bool>=OnceLock::new();
        let name=w!("BookManager.PhotoDrop");
        // SAFETY: GPUI owns the live parent and the UI thread's OLE apartment.
        // Use a separate, unpainted child with no brush or window user data.
        let child=unsafe {
            let instance=HINSTANCE(GetModuleHandleW(None).ok()?.0);
            if !*CLASS.get_or_init(||RegisterClassW(&WNDCLASSW{lpfnWndProc:Some(window_proc),hInstance:instance,
                lpszClassName:name,..Default::default()})!=0) {return None;}
            let child=CreateWindowExW(WS_EX_TRANSPARENT|WS_EX_NOACTIVATE,name,None,WS_CHILD,
                0,0,0,0,Some(parent),None,Some(instance),None).ok()?;
            if RegisterDragDrop(child,&target).is_err() {
                let _=DestroyWindow(child);
                return None;
            }
            child
        };
        Some(Self{handle:child,frame:Cell::new(None)})
    }

    pub(super) fn place(&self,b:Bounds<Pixels>,scale:f32) {
        let frame=[b.origin.x,b.origin.y,b.size.width,b.size.height].map(|value|(f32::from(value)*scale).round() as i32);
        if self.frame.get()==Some(frame) {return;}
        self.frame.set(Some(frame));
        let [x,y,width,height]=frame;
        // SAFETY: Only update the owned child on the UI thread.
        unsafe {
            let show=if width>0 && height>0 {SWP_SHOWWINDOW} else {SWP_HIDEWINDOW};
            let _=SetWindowPos(self.handle,Some(HWND_TOP),x,y,width.max(0),height.max(0),show|SWP_NOACTIVATE);
        }
    }
}

impl Drop for Destination {
    fn drop(&mut self) {
        // SAFETY: The child belongs to the current thread. WM_DESTROY
        // releases its own registration without affecting the parent.
        unsafe {let _=DestroyWindow(self.handle);}
    }
}
