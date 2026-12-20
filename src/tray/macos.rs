use super::{Command,Sender,HasWindowHandle,RawWindowHandle,Window,interface};
use objc2::{define_class,msg_send,sel,AnyThread,DefinedClass,MainThreadOnly,rc::Retained};
use objc2_app_kit::{NSApplication,NSEventMask,NSEventModifierFlags,NSEventType,NSImage,NSMenu,NSMenuItem,
    NSSquareStatusItemLength,NSStatusBar,NSStatusBarButton,NSStatusItem,NSView,NSWindow};
use objc2_foundation::{MainThreadMarker,NSData,NSObject,NSObjectProtocol,NSSize,NSString};

define_class!(
    // SAFETY: NSObject has no subclassing requirements. AppKit sends both actions
    // on the main thread. They enqueue work instead of reentering GPUI.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Sender<Command>]
    struct BookManagerTrayTarget;

    // SAFETY: No additional requirements for NSObjectProtocol.
    unsafe impl NSObjectProtocol for BookManagerTrayTarget {}

    impl BookManagerTrayTarget {
        #[unsafe(method(bookManagerTrayClick:))]
        fn click(&self,button:&NSStatusBarButton){
            let app=NSApplication::sharedApplication(self.mtm());
            if let Some(event)=app.currentEvent()
                && (event.r#type()==NSEventType::RightMouseUp || event.modifierFlags().contains(NSEventModifierFlags::Control)){
                NSMenu::popUpContextMenu_withEvent_forView(&self.menu(),&event,button);
            }else{
                let _=self.ivars().try_send(Command::Toggle);
            }
        }

        #[unsafe(method(bookManagerTrayItem:))]
        fn item(&self,item:&NSMenuItem){
            let action=match item.tag(){1=>Command::Open,2=>Command::Quit,_=>return};
            let _=self.ivars().try_send(action);
        }
    }
);

impl BookManagerTrayTarget {
    fn menu(&self)->Retained<NSMenu>{
        let mtm=self.mtm();
        let menu=NSMenu::new(mtm);
        for (tag,text) in [(1,"BookManager 열기"),(2,"종료")] {
            if tag==2 {menu.addItem(&NSMenuItem::separatorItem(mtm));}
            let entry=NSMenuItem::new(mtm);
            entry.setTitle(&NSString::from_str(interface::tr(text)));
            entry.setTag(tag);
            // SAFETY: The target lives at least as long as the synchronous popup
            // and implements this selector with a single NSMenuItem argument.
            unsafe{
                entry.setTarget(Some(self));
                entry.setAction(Some(sel!(bookManagerTrayItem:)));
            }
            menu.addItem(&entry);
        }
        menu
    }
}

pub(crate) struct Handle {
    item:Retained<NSStatusItem>,
    target:Retained<BookManagerTrayTarget>,
}

impl Drop for Handle {
    fn drop(&mut self){
        if let Some(button)=self.item.button(self.target.mtm()){
            // SAFETY: Detach the unretained target before dropping it.
            unsafe {button.setAction(None);button.setTarget(None);}
        }
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

pub(super) fn install(_: &Window,tx:Sender<Command>,icon:&[u8])->Option<Handle>{
    let mtm=MainThreadMarker::new()?;
    let image=NSImage::initWithData(NSImage::alloc(),&NSData::with_bytes(icon))?;
    image.setSize(NSSize::new(16.,16.));
    image.setTemplate(true);
    let target=BookManagerTrayTarget::alloc(mtm).set_ivars(tx);
    // SAFETY: NSObject's designated initializer returns the allocated instance.
    let target=unsafe{msg_send![super(target),init]};
    let item=NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
    let registration=Handle{target,item};
    let button=registration.item.button(mtm)?;
    button.setImage(Some(&image));
    button.setToolTip(Some(&NSString::from_str("BookManager")));
    // SAFETY: AppKit sends this action on the status button, which matches
    // the method signature and retains no reference to GPUI's window.
    unsafe{
        button.setTarget(Some(&registration.target));
        button.setAction(Some(sel!(bookManagerTrayClick:)));
    }
    button.sendActionOn(NSEventMask::LeftMouseUp|NSEventMask::RightMouseUp);
    Some(registration)
}

fn window(w:&Window)->Option<Retained<NSWindow>>{
    let RawWindowHandle::AppKit(handle)=HasWindowHandle::window_handle(w).ok()?.as_raw() else{return None;};
    // SAFETY: GPUI's handle borrows a live NSView on the main thread.
    let view=unsafe{handle.ns_view.cast::<NSView>().as_ref()};
    view.window()
}

pub(super) fn visible(w:&Window)->bool{
    window(w).is_some_and(|window|window.isVisible() && !window.isMiniaturized())
}

pub(super) fn hide(w:&Window){
    if let Some(window)=window(w){window.orderOut(None);}
}

pub(super) fn restore(w:&Window,automated:bool){
    if let Some(window)=window(w){
        if window.isMiniaturized(){window.deminiaturize(None);}
        if automated && !window.isVisible(){window.orderFront(None);}
    }
}

#[cfg(feature="visual-checks")]
impl Handle {
    pub(super) fn exercise(&self,cmd:Command){
        let menu=self.target.menu();
        match cmd {
            Command::Open=>menu.performActionForItemAtIndex(0),
            Command::Quit=>menu.performActionForItemAtIndex(2),
            Command::Toggle=>{
                let button=self.item.button(self.target.mtm()).unwrap();
                // SAFETY: This is the button and action registered above.
                unsafe{button.performClick(None);}
            }
        }
    }
}
