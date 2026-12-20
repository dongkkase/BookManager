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

const LOGO:&[u8]=include_bytes!("../assets/app.png");

fn small_icon(bytes:&[u8],template:bool)->Option<Vec<u8>>{
    let decoded=image::load_from_memory_with_format(bytes,image::ImageFormat::Png).ok()?;
    let mut pixels=decoded.to_rgba8();
    if template {
        // The macOS source icon has an opaque navy tile. Preserve the B as
        // negative space so it remains legible when AppKit applies its tint.
        for p in pixels.pixels_mut(){
            let shade=255-u32::from(p[0].max(25)-25)*255/230;
            *p=image::Rgba([0,0,0,(u32::from(p[3])*shade/255) as u8]);
        }
    }
    let pixels=image::imageops::resize(&pixels,32,32,image::imageops::FilterType::Lanczos3);
    let mut output=std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut output,image::ImageFormat::Png).ok()?;
    Some(output.into_inner())
}

pub(crate) fn main_visible(w:&Window)->bool {platform::visible(w)}

pub(crate) fn reveal(w:&mut Window,cx:&mut App,automated:bool){
    platform::restore(w,automated);
    if !automated {
        cx.activate(true);
        w.activate_window();
    }
}

impl Desk {
    pub(super) fn prepare_tray(w:&mut Window,cx:&mut Context<Self>){
        let picture=cx.background_spawn(async{small_icon(LOGO,cfg!(target_os="macos"))});
        cx.spawn_in(w,async move|view,cx|{
            let Some(icon)=picture.await else {return;};
            let _=view.update_in(cx,|s,w,cx|s.install_tray(&icon,w,cx));
        }).detach();
    }

    fn install_tray(&mut self,icon:&[u8],w:&mut Window,cx:&mut Context<Self>){
        if self.tray.is_some() || self.exit.draining(){return;}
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
    fn high_density_template_is_transparent_on_the_letter_and_bad_icons_are_optional(){
        assert_eq!(small_icon(b"not a png",true),None);
        for template in [true,false]{
            let icon=image::load_from_memory(&small_icon(LOGO,template).unwrap()).unwrap().to_rgba8();
            assert_eq!(icon.dimensions(),(32,32));
            assert!(icon.get_pixel(0,0)[3]<10);
            assert!(icon.get_pixel(6,16)[3]>200);
            if template{
                assert!(icon.get_pixel(10,16)[3]<90);
                assert!(icon.pixels().all(|p|p.0[..3]==[0;3]));
            }else{assert!(icon.get_pixel(10,16)[3]>220);}
        }
    }
}
