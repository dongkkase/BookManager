//! The tray only controls the main window. Keep the reader, queue, and sharing
//! listeners alive while the window is hidden.
use super::*;
use async_channel::Sender;
#[cfg(any(target_os="macos",windows))]
use raw_window_handle::{HasWindowHandle,RawWindowHandle};

#[cfg(all(feature="visual-checks",any(target_os="macos",windows)))]
mod probe;

#[cfg(target_os="macos")]
#[path="tray/macos.rs"]
mod platform;

#[cfg(windows)]
#[path="tray/windows.rs"]
mod platform;

#[cfg(not(any(target_os="macos",windows)))]
mod platform {
    use super::*;
    pub(crate) struct Handle;
    pub(super) fn install(_: &Window,_:Sender<Command>,_:&[u8])->Option<Handle>{None}
    pub(super) fn visible(_: &Window)->bool{true}
    pub(super) fn hide(_: &Window){}
    pub(super) fn restore(_: &Window,_:bool){}
}

pub(crate) use platform::Handle;

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
enum Command {Toggle,Open,Quit}

fn action(cmd:Command,visible:bool,dialog:bool)->Command {
    match cmd {
        Command::Toggle if !visible || dialog=>Command::Open,
        _=>cmd,
    }
}

const TEMPLATE: &[u8] = include_bytes!("../assets/tray-template.png");
const COLOR: &[u8] = include_bytes!("../assets/tray.png");

pub(crate) fn main_visible(w:&Window)->bool {platform::visible(w)}

pub(crate) fn reveal(w:&mut Window,cx:&mut App,automated:bool){
    platform::restore(w,automated);
    if !automated {
        cx.activate(true);
        w.activate_window();
    }
}

impl Desk {
    pub(super) fn install_tray(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.tray.is_some() || self.exit.draining(){return;}
        let icon = if cfg!(target_os = "macos") { TEMPLATE } else { COLOR };
        let (tx,rx)=async_channel::bounded(16);
        let Some(handle)=platform::install(w,tx,icon) else{return;};
        self.tray=Some(handle);
        cx.spawn_in(w,async move|weak,cx|{
            while let Ok(command)=rx.recv().await {
                if weak.update_in(cx,|s,w,cx|{
                    if s.tray.is_some(){s.tray_command(command,w,cx);}
                }).is_err(){break;}
            }
        }).detach();
    }

    fn tray_command(&mut self,command:Command,w:&mut Window,cx:&mut Context<Self>){
        match action(command,platform::visible(w),self.exit.active()) {
            Command::Toggle=>platform::hide(w),
            Command::Open=>reveal(w,cx,self.automated),
            Command::Quit=>self.request_exit(w,cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn opening_a_hidden_or_minimized_window_does_not_hide_the_quit_prompt(){
        for visible in [false,true]{
            for dialog in [false,true] {
                assert_eq!(action(Command::Quit,visible,dialog),Command::Quit);
                assert_eq!(action(Command::Open,visible,dialog),Command::Open);
                assert_eq!(action(Command::Toggle,visible,dialog),
                    if visible && !dialog {Command::Toggle}else{Command::Open});
            }
        }
    }

    #[::core::prelude::v1::test]
    fn tray_keeps_the_cat_and_book_and_cuts_out_the_pages_on_macos(){
        for (bytes, template) in [(TEMPLATE, true), (COLOR, false)] {
            let icon = image::load_from_memory(bytes).unwrap().to_rgba8();
            assert_eq!(icon.dimensions(),(32,32));
            assert!(icon.get_pixel(0,0)[3]<10);
            let cat = icon.get_pixel(16, 8);
            let book = icon.get_pixel(8, 21);
            let page = icon.get_pixel(6, 13);
            assert!(cat[3] > 240 && book[3] > 240);
            if template{
                assert!(page[3] < 90);
                assert!(icon.get_pixel(16, 24)[3] < 90);
                assert!(icon.pixels().all(|p|p.0[..3]==[0;3]));
            } else {
                assert!(cat[0] < 50 && cat[1] < 50 && cat[2] < 50);
                assert!(book[0] > 190 && book[1] < 90 && book[2] < 55);
                assert!(page[0] > 230 && page[1] > 220 && page[2] > 200);
            }
        }
    }
}
