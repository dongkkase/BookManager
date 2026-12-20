use super::{Command,Sender,HasWindowHandle,RawWindowHandle,Window,interface};
use std::{cell::RefCell,collections::HashMap,ptr::null,rc::Rc};
use windows_sys::Win32::{
    Foundation::{HWND,LPARAM,LRESULT,POINT,WPARAM},
    UI::{
        Shell::{DefSubclassProc,NIF_ICON,NIF_MESSAGE,NIF_TIP,NIM_ADD,NIM_DELETE,NOTIFYICONDATAW,
            RemoveWindowSubclass,SetWindowSubclass,Shell_NotifyIconW},
        WindowsAndMessaging::{AppendMenuW,CreateIconFromResourceEx,CreatePopupMenu,DestroyIcon,DestroyMenu,
            GetCursorPos,IsIconic,IsWindowVisible,MF_SEPARATOR,MF_STRING,PostMessageW,RegisterWindowMessageW,
            SW_HIDE,SW_RESTORE,SW_SHOW,SW_SHOWNOACTIVATE,SetForegroundWindow,ShowWindowAsync,TPM_RETURNCMD,
            TPM_RIGHTBUTTON,TrackPopupMenu,WM_APP,WM_LBUTTONUP,WM_NCDESTROY,WM_NULL,WM_RBUTTONUP},
    },
};

const ID:usize=2;
const MESSAGE:u32=WM_APP+0x252;

struct Item {
    data:NOTIFYICONDATAW,
    tx:Sender<Command>,
    taskbar:u32,
}

thread_local! {
    static ITEMS:RefCell<HashMap<usize,Rc<Item>>>=RefCell::default();
}

pub(crate) struct Handle(HWND);

fn registered(hwnd:HWND)->Option<Rc<Item>>{
    ITEMS.try_with(|all|all.try_borrow().ok()?.get(&(hwnd as usize)).cloned()).ok().flatten()
}

impl Drop for Item {
    fn drop(&mut self){
        // SAFETY: This registration owns the icon created from our embedded PNG.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE,&self.data);
            DestroyIcon(self.data.hIcon);
        }
    }
}

fn unregister(hwnd:HWND){
    let old=ITEMS.try_with(|all|all.try_borrow_mut().ok()?.remove(&(hwnd as usize))).ok().flatten();
    if old.is_some(){
        // SAFETY: Registration and removal run on the thread owning this HWND.
        unsafe{RemoveWindowSubclass(hwnd,Some(procedure),ID);}
    }
}

impl Drop for Handle {
    fn drop(&mut self){unregister(self.0);}
}

fn wide(text:&str)->Vec<u16>{text.encode_utf16().chain([0]).collect()}

fn menu(hwnd:HWND)->Option<Command>{
    let mut point=POINT::default();
    let open=wide(interface::tr("BookManager 열기"));
    let quit=wide(interface::tr("종료"));
    // SAFETY: All command labels are NUL terminated and live through the
    // synchronous tracking call. Destroy the owned popup on every return.
    let selected=unsafe{
        if GetCursorPos(&mut point)==0{return None;}
        let menu=CreatePopupMenu();
        if menu.is_null(){return None;}
        AppendMenuW(menu,MF_STRING,1,open.as_ptr());
        AppendMenuW(menu,MF_SEPARATOR,0,null());
        AppendMenuW(menu,MF_STRING,2,quit.as_ptr());
        SetForegroundWindow(hwnd);
        let result=TrackPopupMenu(menu,TPM_RIGHTBUTTON|TPM_RETURNCMD,point.x,point.y,0,hwnd,null());
        PostMessageW(hwnd,WM_NULL,0,0);
        DestroyMenu(menu);
        result
    };
    match selected {1=>Some(Command::Open),2=>Some(Command::Quit),_=>None}
}

unsafe extern "system" fn procedure(hwnd:HWND,msg:u32,wparam:WPARAM,lparam:LPARAM,_id:usize,_ptr:usize)->LRESULT{
    if msg==WM_NCDESTROY {
        unregister(hwnd);
    }else if msg>=WM_APP && let Some(slot)=registered(hwnd){
        if msg==MESSAGE && wparam==ID {
            let command=match lparam as u32 {
                WM_LBUTTONUP=>Some(Command::Toggle),
                WM_RBUTTONUP=>menu(hwnd),
                _=>None,
            };
            if let Some(command)=command{let _=slot.tx.try_send(command);}
            return 0;
        }
        if msg==slot.taskbar {
            // SAFETY: Explorer may have restarted. The HWND and icon are live.
            unsafe{Shell_NotifyIconW(NIM_ADD,&slot.data);}
        }
    }
    // SAFETY: Forward the original message from this HWND unchanged.
    unsafe{DefSubclassProc(hwnd,msg,wparam,lparam)}
}

fn window(w:&Window)->Option<HWND>{
    let RawWindowHandle::Win32(handle)=HasWindowHandle::window_handle(w).ok()?.as_raw() else{return None;};
    Some(handle.hwnd.get() as HWND)
}

pub(super) fn install(w:&Window,tx:Sender<Command>,icon:&[u8])->Option<Handle>{
    let hwnd=window(w)?;
    if registered(hwnd).is_some(){return None;}
    // SAFETY: Windows decodes this 32 px PNG during the call. The byte buffer
    // remains valid throughout. The returned private icon is owned by Item.
    let image=unsafe{CreateIconFromResourceEx(icon.as_ptr(),icon.len().try_into().ok()?,1,0x00030000,32,32,0)};
    if image.is_null(){return None;}
    let mut tip=[0;128];
    let title=wide("BookManager");
    tip[..title.len()].copy_from_slice(&title);
    let data=NOTIFYICONDATAW{cbSize:size_of::<NOTIFYICONDATAW>() as u32,hWnd:hwnd,uID:ID as u32,
        uFlags:NIF_ICON|NIF_MESSAGE|NIF_TIP,uCallbackMessage:MESSAGE,hIcon:image,szTip:tip,..Default::default()};
    // SAFETY: NUL-terminated registered message. No reference is saved by USER32.
    let taskbar=unsafe{RegisterWindowMessageW(wide("TaskbarCreated").as_ptr())};
    let slot=Rc::new(Item{data,tx,taskbar});
    // SAFETY: The GPUI thread owns this live window. No borrowed Rust pointer
    // crosses the callback. An unsuccessful install also removes the icon.
    if unsafe{Shell_NotifyIconW(NIM_ADD,&slot.data)}==0 ||
        unsafe{SetWindowSubclass(hwnd,Some(procedure),ID,0)}==0{return None;}
    ITEMS.with(|all|all.borrow_mut().insert(hwnd as usize,slot));
    Some(Handle(hwnd))
}

pub(super) fn visible(w:&Window)->bool{
    // SAFETY: Only queries a current GPUI window on the same thread.
    window(w).is_some_and(|hwnd|unsafe{IsWindowVisible(hwnd)!=0 && IsIconic(hwnd)==0})
}

pub(super) fn hide(w:&Window){
    // SAFETY: The handle is live, and the asynchronous call owns no pointers.
    if let Some(hwnd)=window(w){unsafe{ShowWindowAsync(hwnd,SW_HIDE);}}
}

pub(super) fn restore(w:&Window,automated:bool){
    if let Some(hwnd)=window(w){
        // SAFETY: Only show or restore our own top-level window.
        unsafe{
            if !visible(w){
                let show=if automated {SW_SHOWNOACTIVATE}else if IsIconic(hwnd)!=0{SW_RESTORE}else{SW_SHOW};
                ShowWindowAsync(hwnd,show);
            }
        }
    }
}

#[cfg(feature="visual-checks")]
impl Handle {
    pub(super) fn exercise(&self,cmd:Command){
        if cmd==Command::Toggle {
            // SAFETY: Send the same notification to our registered window.
            unsafe{PostMessageW(self.0,MESSAGE,ID,WM_LBUTTONUP as LPARAM);}
        }else if let Some(item)=registered(self.0){let _=item.tx.try_send(cmd);}
    }
}
