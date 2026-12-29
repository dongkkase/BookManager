//! GPUI uses logical points. On macOS the window origin is local to the
//! selected display, while the imported window positions are desktop-wide.
use gpui::{App,Bounds,Context,DisplayId,Global,Pixels,PlatformDisplay,Window,WindowBounds,WindowOptions,point,px,size};
use serde::{Deserialize,Serialize};
use serde_json::Value;
use crate::{Desk,profile};

#[cfg(test)]
mod tests;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Role { Main,Reader,Audio }
use Role::*;

/// Minimum workspace size in logical pixels, excluding the title bar.
pub(crate) const MAIN_MINIMUM: [i32; 2] = [1280, 720];
pub(crate) const VIEWER_MINIMUM: [i32; 2] = [820, 560];

impl Role {
    fn defaults(self)->([i32;2],[i32;2],&'static str){
        match self {
            Main => ([MAIN_MINIMUM[0], 800], MAIN_MINIMUM, ""),
            Reader=>([1280,860],VIEWER_MINIMUM,"viewer_"),
            Audio=>([1280,860],VIEWER_MINIMUM,"audio_viewer_"),
        }
    }
}

#[derive(Clone,Copy,Default,Serialize,Deserialize,Debug,PartialEq,Eq)]
struct Rect {
    x:i32,y:i32,width:i32,height:i32,
}

impl Rect {
    fn gpui(bounds:Bounds<Pixels>)->Self {
        let point=|x:Pixels|f32::from(x).round() as i32;
        Self{x:point(bounds.origin.x),y:point(bounds.origin.y),width:point(bounds.size.width),height:point(bounds.size.height)}
    }

    fn overlap(self,other:Self)->i64{
        let common=|a:i32,w:i32,b:i32,h:i32|i64::from(a.saturating_add(w).min(b.saturating_add(h))
            .saturating_sub(a.max(b)).max(0));
        common(self.x,self.width,other.x,other.width)*common(self.y,self.height,other.y,other.height)
    }
}

#[derive(Clone,Debug,PartialEq,Eq)]
struct Screen {
    id:DisplayId,
    uuid:String,
    work:Rect,
    desktop:Rect,
}

impl Screen {
    fn read(d:&dyn PlatformDisplay)->Self{
        let work=Rect::gpui(d.visible_bounds());
        #[cfg(target_os="macos")]
        let desktop={
            let display=core_graphics::display::CGDisplay::new(u64::from(d.id()) as u32);
            let origin=display.bounds().origin;
            Rect{x:work.x.saturating_add(origin.x.round() as i32),y:work.y.saturating_add(origin.y.round() as i32),..work}
        };
        #[cfg(not(target_os="macos"))]
        let desktop=work;
        let uuid=d.uuid().map(|s|s.to_string()).unwrap_or_else(|_|format!("display-{}",u64::from(d.id())));
        Self{id:d.id(),uuid,work,desktop}
    }

    fn all(cx:&App)->Vec<Self>{
        let main=cx.primary_display().map(|d|d.id());
        let mut screens=cx.displays().iter().map(|d|Self::read(d.as_ref())).filter(|s|s.work.width>0 && s.work.height>0)
            .collect::<Vec<_>>();
        screens.sort_by_key(|s|Some(s.id)!=main);
        screens
    }
}

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
struct Position {
    display:String,
    // A windowed content rectangle relative to the visible work area.
    normal:Rect,
    border:[i32;2],
    maximized:bool,
}

#[derive(Clone,Default,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct Positions([Option<Position>;3]);
impl Global for Positions {}

#[derive(Clone,Debug)]
struct Open {
    target:DisplayId,
    normal:Rect,
    minimum:[i32;2],
    maximized:bool,
}

fn decoration()->[i32;2]{
    if cfg!(target_os="macos") { [0, crate::titlebar::HEIGHT as i32] }
    else if cfg!(windows) { [16, crate::titlebar::HEIGHT as i32 + 8] }
    else { [16,38] }
}

fn fit(area:&Screen,role:Role,requested:[i32;2],border:[i32;2],offset:Option<[i32;2]>,maximized:bool)->Open{
    let (_,minimum,_)=role.defaults();
    let axis=|i:usize,origin:i32,limit:i32|{
        let space=(limit-border[i].clamp(0,160)).max(1);
        // Keep the main window's title bar reachable even if a smaller display
        // cannot accommodate all of the workspace. Viewers still fit the display.
        let min = if role == Main { minimum[i] } else { minimum[i].min(space) };
        let length = requested[i].clamp(min, space.max(min));
        let spare = (space - length).max(0);
        let p=offset.map_or(spare/2,|v|v[i].clamp(0,spare));
        (origin.saturating_add(p),length,min)
    };
    let (x,width,w)=axis(0,area.work.x,area.work.width);
    let (y,height,h)=axis(1,area.work.y,area.work.height);
    Open{target:area.id,normal:Rect{x,y,width,height},minimum:[w,h],maximized}
}

fn saved(role:Role,old:&Position,screens:&[Screen])->Open{
    let found=screens.iter().find(|s|s.uuid==old.display);
    let rect=old.normal;
    // Saved native frames can report a smaller (even zero) title bar. Reserve
    // the new caption once when fitting the workspace to the visible display.
    let mut border = old.border;
    if cfg!(any(target_os = "macos", windows)) {
        border[1] = border[1].max(crate::titlebar::HEIGHT as i32);
    }
    fit(found.unwrap_or(&screens[0]),role,[rect.width,rect.height],border,found.map(|_|[rect.x,rect.y]),old.maximized)
}

fn legacy(role:Role,settings:&Value,screens:&[Screen])->Open{
    let ([width,height],_,prefix)=role.defaults();
    let field=|name:&str|&settings[format!("{prefix}{name}")];
    let coordinate=|key:&str|{
        let v=field(key);
        let n=v.as_f64().or_else(||v.as_str()?.trim().parse::<f64>().ok())?;
        n.is_finite().then(||n.round() as i32)
    };
    let width=coordinate("width").filter(|n|*n>0).unwrap_or(width);
    let height=coordinate("height").filter(|n|*n>0).unwrap_or(height);
    let previous=coordinate("x").zip(coordinate("y")).map(|(x,y)|Rect{x,y,width,height});
    let best=previous.and_then(|r|screens.iter().filter_map(|s|{
        let overlap=r.overlap(s.desktop);
        (overlap>0).then_some((s,overlap))
    }).max_by_key(|v|v.1).map(|v|v.0));
    let offset=previous.zip(best).map(|(r,s)|[r.x.saturating_sub(s.desktop.x),r.y.saturating_sub(s.desktop.y)]);
    fit(best.unwrap_or(&screens[0]),role,[width,height],decoration(),offset,field("is_maximized")==true)
}

fn position(open:&Open,s:&Screen,border:[i32;2])->Position {
    let rect=open.normal;
    Position{display:s.uuid.clone(),normal:Rect{x:rect.x.saturating_sub(s.work.x),y:rect.y.saturating_sub(s.work.y),..rect},
        maximized:open.maximized,border}
}

fn current(role:Role,old:&Position,s:&Screen,frame:Rect,content:[i32;2],maximized:bool)->Position{
    // A fullscreen transition or an OS minimize can briefly report a zero
    // viewport. A maximized macOS frame does not contain its restore size.
    if content[0]<1 || content[1]<1 || frame.width<1 || frame.height<1 {return old.clone();}
    if maximized {return Position{display:s.uuid.clone(),maximized:true,..old.clone()};}
    let border=[frame.width.saturating_sub(content[0]).clamp(0,160),frame.height.saturating_sub(content[1]).clamp(0,160)];
    let local=[frame.x.saturating_sub(s.work.x),frame.y.saturating_sub(s.work.y)];
    position(&fit(s,role,content,border,Some(local),false),s,border)
}

impl Positions {
    fn fill(&mut self,raw:&Value,screens:&[Screen]){
        if screens.is_empty(){return;}
        for role in [Main,Reader,Audio] {
            let slot=&mut self.0[role as usize];
            if slot.is_some(){continue;}
            let open=legacy(role,raw,screens);
            if let Some(screen)=screens.iter().find(|s|s.id==open.target){
                *slot=Some(position(&open,screen,decoration()));
            }
        }
    }

    pub(crate) fn install(&self,raw:&Value,cx:&mut App){
        let mut state=self.clone();
        state.fill(raw,&Screen::all(cx));
        cx.set_global(state);
    }
}

pub(crate) fn previous()->Option<Value>{
    let source=profile::source()?;
    let file=source.join("config.json");
    let metadata=file.symlink_metadata().ok()?;
    if source.is_symlink() || !metadata.is_file() || metadata.len()>64*1024*1024 {return None;}
    serde_json::from_slice(&std::fs::read(file).ok()?).ok()
}

pub(crate) fn test_window(args:&[String])->anyhow::Result<bool>{
    if !args.iter().any(|s|s=="--window-check"){return Ok(false);}
    let path=profile::root();
    let parent=path.parent().ok_or_else(||anyhow::anyhow!("검사 경로가 올바르지 않습니다."))?;
    anyhow::ensure!(cfg!(feature="visual-checks") && args.iter().any(|s|s=="--reader-check")
        && profile::source().is_none() && std::env::var_os("BM_NATIVE_PROFILE").is_some()
        && path==parent.join("app") && !path.is_symlink() && parent.canonicalize()?==parent
        && parent.parent()==Some(std::env::temp_dir().canonicalize()?.as_path())
        && parent.file_name().is_some_and(|n|n.to_string_lossy().starts_with("bm-windows-")),
        "격리된 임시 폴더만 창 복원 검사를 실행할 수 있습니다.");
    Ok(true)
}

pub(crate) fn apply(role:Role,mut options:WindowOptions,cx:&App)->WindowOptions {
    let Some(memory)=cx.try_global::<Positions>() else{return options;};
    let Some(record)=memory.0[role as usize].as_ref() else{return options;};
    let screens=Screen::all(cx);
    if screens.is_empty(){return options;}
    let state=saved(role,record,&screens);
    let rect=state.normal;
    let bounds=Bounds::new(point(px(rect.x as f32),px(rect.y as f32)),size(px(rect.width as f32),px(rect.height as f32)));
    options.display_id=Some(state.target);
    options.window_bounds=Some(if state.maximized{WindowBounds::Maximized(bounds)}else{WindowBounds::Windowed(bounds)});
    options.window_min_size=Some(size(px(state.minimum[0] as f32),px(state.minimum[1] as f32)));
    options
}

fn capture(role:Role,w:&Window,cx:&mut App){
    let Some(data)=cx.try_global::<Positions>() else{return;};
    let Some(old)=&data.0[role as usize] else{return;};
    let Some(display)=w.display(cx) else{return;};
    let bounds=w.window_bounds();
    if w.is_fullscreen() || matches!(bounds,WindowBounds::Fullscreen(_)){return;}
    let frame=Rect::gpui(w.bounds());
    let viewport=crate::titlebar::viewport(w);
    let content=[f32::from(viewport.width).round() as i32,f32::from(viewport.height).round() as i32];
    let maximized=w.is_maximized() || matches!(bounds,WindowBounds::Maximized(_));
    let next=current(role,old,&Screen::read(display.as_ref()),frame,content,maximized);
    if old!=&next {cx.global_mut::<Positions>().0[role as usize]=Some(next);}
}

pub(crate) fn track<T:'static>(role:Role,w:&mut Window,cx:&mut Context<T>){
    if cx.try_global::<Positions>().is_none(){return;}
    cx.observe_window_bounds(w,move|_,w,cx|capture(role,w,cx)).detach();
    cx.on_next_frame(w,move|_,w,cx|capture(role,w,cx));
}

impl Desk {
    pub(crate) fn remember_windows(&mut self,cx:&mut Context<Self>){
        let Some(state)=cx.try_global::<Positions>() else{return;};
        if self.workspace.windows!=*state && self.splash.is_none(){
            self.workspace.windows=state.clone();
            self.workspace.changed=true;
            self.remember_settings(cx);
        }
    }

    pub(crate) fn track_windows(&self,w:&mut Window,cx:&mut Context<Self>){
        let remember = cx.try_global::<Positions>().is_some();
        if remember || !self.automated {
            // Native minimums constrain dragging. Programmatic resizes (notably
            // AppKit setContentSize) can still report an undersized viewport.
            let [width, height] = MAIN_MINIMUM.map(|n| px(n as f32));
            let mut requested = None;
            cx.observe_window_bounds(w, move |_, w, _| {
                let actual = w.viewport_size();
                if actual.width <= px(0.) || actual.height <= px(0.) || w.is_fullscreen()
                    || w.is_maximized() || !matches!(w.window_bounds(), WindowBounds::Windowed(_)) {
                    requested = None;
                    return;
                }
                let target = size(actual.width.max(width), actual.height.max(height + crate::titlebar::height(w)));
                if target == actual {
                    requested = None;
                } else if requested != Some(target) {
                    // Do not loop when the window manager enforces its own size.
                    requested = Some(target);
                    w.resize(target);
                }
            }).detach();
        }
        if !remember { return; }
        cx.observe_global::<Positions>(Self::remember_windows).detach();
        track(Main,w,cx);
    }
}
