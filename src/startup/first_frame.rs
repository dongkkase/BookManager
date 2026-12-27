//! Resolve only first-frame options before the library worker completes.
use super::*;

pub(crate) struct Launch {
    pub(crate) locale:usize,
    pub(crate) motion:settings::Motion,
    pub(crate) theme:Option<appearance::Theme>,
    prefs:preferences::Values,
}

impl Launch {
    pub(crate) fn read(workspace:&settings::Workspace,raw:&serde_json::Value)->Self {
        let mut prefs=if raw.is_object() {preferences::Values::read(raw)}
            else {workspace.native_preferences.clone().unwrap_or_default()};
        workspace.bind_motion(&mut prefs);
        Self{
            locale:interface::language(&prefs.language),
            motion:prefs.motion(),
            theme:raw.is_object().then(||appearance::Theme::read(raw)),
            prefs,
        }
    }

    pub(crate) fn select_renderer(&self,automated:bool) {
        graphics::configure(self.prefs.hardware_acceleration,automated);
    }

    pub(crate) fn apply(&self,cx:&mut App) {
        let v=&self.prefs;
        // Use one coverage value per pixel so opaque Windows views don't
        // acquire RGB fringes when GPUI switches away from the splash.
        #[cfg(windows)]
        cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
        cx.set_global(self.motion);
        interface::sync(&v.language,&v.font_family,v.font_scale,cx);
    }
}

#[derive(Clone,Copy,Debug)]
pub(crate) enum Failure {Display,Artwork,Window}

impl Failure {
    fn text(self)->&'static str {
        interface::tr(match self {
            Self::Display=>"사용할 수 있는 화면을 찾지 못했습니다. 디스플레이 연결을 확인하고 다시 시작하세요.",
            Self::Artwork=>"시작 화면을 준비하지 못했습니다. 앱을 다시 실행하세요.",
            Self::Window=>"기본 창을 열지 못했습니다. 다른 창을 닫고 화면 연결을 확인한 뒤 다시 시도하세요.",
        })
    }

    pub(crate) fn stop(self,locale:usize,automated:bool,cx:&mut App) {
        interface::with_language(locale,||{
            let message=self.text();
            eprintln!("BookManager · {message}");
            if !automated {alert(message);}
            #[cfg(feature="visual-checks")]
            if automated {println!("STARTUP {self:?} {message}");}
        });
        cx.quit();
    }
}

#[cfg(target_os="macos")]
fn alert(message:&str) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSAlert,NSAlertStyle,NSApplication};
    use objc2_foundation::NSString;
    let Some(main)=MainThreadMarker::new() else {return;};
    let alert=NSAlert::new(main);
    alert.setAlertStyle(NSAlertStyle::Critical);
    alert.setMessageText(&NSString::from_str("BookManager"));
    alert.setInformativeText(&NSString::from_str(message));
    let _=alert.addButtonWithTitle(&NSString::from_str(interface::tr("종료")));
    let app=NSApplication::sharedApplication(main);
    if objc2::available!(macos=14.0) {app.activate();}
    alert.runModal();
}

#[cfg(windows)]
fn alert(message:&str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW,MB_ICONERROR,MB_OK,MB_SETFOREGROUND};
    let text=message.encode_utf16().chain([0]).collect::<Vec<_>>();
    // SAFETY: Both strings are nul-terminated and live until the modal call returns.
    unsafe {MessageBoxW(std::ptr::null_mut(),text.as_ptr(),windows_sys::w!("BookManager"),MB_OK|MB_ICONERROR|MB_SETFOREGROUND);}
}

#[cfg(not(any(target_os="macos",windows)))]
fn alert(_: &str) {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[::core::prelude::v1::test]
    fn launch_options_are_independent_of_window_placement() {
        let workspace=settings::Workspace::default();
        let raw=json!({"language":"ja","font_scale":117,"motion_preference":"reduce","hardware_acceleration":false});
        let boot=Launch::read(&workspace,&raw);
        assert_eq!(boot.locale,2);
        assert_eq!(boot.motion,settings::Motion::Reduced);
        assert_eq!(boot.prefs.font_scale,117);
        assert!(!boot.prefs.hardware_acceleration);
        for failure in [Failure::Display,Failure::Artwork,Failure::Window] {
            let messages=[0,1,2].map(|i|interface::with_language(i,||failure.text()));
            assert_ne!(messages[0],messages[1]);
            assert_ne!(messages[0],messages[2]);
            assert_ne!(messages[1],messages[2]);
        }
    }
}
