//! A dialog owns its draft and a small decoded preview. Only the Apply
//! callback receives the full-resolution result. Closing discards the draft.
use super::*;
use crate::publication::artwork::Candidate;
use anyhow::Result;
use recipe::{Area,Recipe,Transform,Mask,Size,MAX_MASKS,MAX_SIDE};
use render::Output;

mod recipe;
mod render;
mod pointer;
mod controls;
mod panel;
mod options;
mod samples;
use controls::{Control, Navigation};
#[cfg(test)]
mod tests;

type Accept=Box<dyn FnOnce(&mut Desk,Candidate,&mut Window,&mut Context<Desk>)>;

#[derive(Clone,Copy,PartialEq,Debug)]
enum Page {Size,Crop,Effects,Masks,Border}

const PAGES:[(Page,&str);5]=[
    (Page::Size,"크기 조절"),(Page::Crop,"자르기"),(Page::Effects,"효과"),(Page::Masks,"모자이크"),(Page::Border,"테두리"),
];

#[derive(Clone,Copy,Debug,PartialEq)]
enum Action {
    Show(Page),Compare,Reset,Undo(bool),Lock,Transform(Transform),Ratio(usize),Full,
    Adjust(bool),Filter(usize),Tune(usize,i16),Border(usize),Palette,Color(u32),
    Blur(bool),Ellipse(bool),Select(usize),Add,Remove,ClearMasks,RemoveAt(usize),
}

pub(super) struct Editor {
    source:Candidate,
    recipe:Recipe,
    output:Output,
    accept:Option<Accept>,
    return_to:Menu,
    stop:Progress,
    reduced:Option<Arc<image::RgbaImage>>,
    image:Option<Picture>,
    original:bool,
    editing:bool,
    page:Page,
    locked:bool,
    palette:bool,
    ratio:usize,
    fields: [Entity<TextInput>; 7],
    nav: Navigation,
    scroll: ScrollHandle,
    samples: Option<samples::Samples>,
    stage: pointer::Anchor,
    preview_limit: u32,
    adjustments:bool,
    template:Mask,
    selected:Option<usize>,
    invalid:bool,
    pointer:Option<pointer::Gesture>,
    history:Vec<Recipe>,
    future:Vec<Recipe>,
    loading:bool,
    dirty:bool,
    message:String,
}

impl Drop for Editor {
    fn drop(&mut self) {self.stop.cancel();}
}

impl Editor {
    pub(super) fn waiting(&self)->bool {self.loading || self.dirty || self.editing}

    fn ratio(&self)->f32 {
        let (w,h)=self.recipe.transformed();
        [w as f32/h as f32,0.,1.,4./3.,1.5,2.,2./3.,0.75][self.ratio]
    }

    fn canvas(&self) -> bool { self.original || self.page == Page::Crop }

    fn dimensions(&self) -> Size {
        if self.original { self.recipe.source }
        else if self.canvas() { self.recipe.transformed() }
        else { self.recipe.size }
    }

    fn record(&mut self,recipe:Recipe) {
        if self.recipe!=recipe {
            if self.history.len()>=64 {self.history.remove(0);}
            self.history.push(recipe);
            self.future.clear();
        }
    }

    fn change(&mut self,action:Action) {
        use self::Action::*;
        if self.editing {return;}
        self.pointer=None;
        let before=self.recipe.clone();
        if matches!(action, Reset | Show(_)) { self.original = false; }
        self.message.clear();
        match action {
            Show(page) => {
                if self.page != page { self.scroll.set_offset(Point::default()); }
                self.page = page;
                if !matches!(self.nav.focus, Some(Control::Button(Show(_)))) { self.nav.focus = None; }
            }
            Compare=>self.original = !self.original,
            Reset=>{
                self.recipe=Recipe::new(self.source.dimensions());
                self.ratio=1;
                self.selected=None;
            }
            Undo(redo)=>{
                let (from,to)=if redo {(&mut self.future,&mut self.history)} else {(&mut self.history,&mut self.future)};
                if let Some(next)=from.pop() {to.push(std::mem::replace(&mut self.recipe,next));}
                self.selected=None;
                self.ratio=1;
            }
            Lock=>self.locked = !self.locked,
            Transform(op)=>{
                self.recipe.transform(op);
                if op == recipe::Transform::Turn { self.ratio = 1; }
            }
            Ratio(i)=>{
                self.ratio=i;
                if i!=1 {
                    let rect=self.recipe.crop.fit(self.ratio(),self.recipe.transformed());
                    self.recipe.recrop(rect);
                }
            }
            Full=>{self.ratio=1;self.recipe.recrop(Area::FULL);}
            Adjust(custom)=>self.adjustments=custom,
            Filter(i)=>self.recipe.filter=i,
            Tune(i,n)=>match i {
                0..5=>self.recipe.adjust[i]=n,
                5=>self.recipe.width=n as u32,
                6=>self.recipe.radius=n as u32,
                _=>self.template.strength=n as u8,
            },
            Border(i)=>self.recipe.border=i,
            Palette => self.palette = !self.palette,
            Color(rgb) => self.recipe.color = rgb,
            Blur(on)=>self.template.blur=on,
            Ellipse(on)=>self.template.ellipse=on,
            Select(i)=>{
                if let Some(mask)=self.recipe.masks.get(i) {self.selected=Some(i);self.template = *mask;}
            }
            Add if self.recipe.masks.len()<MAX_MASKS=>{
                self.selected=Some(self.recipe.masks.len());
                let area = self.recipe.add_area(self.template.ellipse);
                self.recipe.masks.push(Mask { area, ..self.template });
            }
            Add=>self.message="한 이미지에 최대 100개 영역을 추가할 수 있습니다.".into(),
            ClearMasks => {
                self.recipe.masks.clear();
                self.selected = None;
            }
            RemoveAt(i) => {
                if i < self.recipe.masks.len() {
                    self.recipe.masks.remove(i);
                    self.selected = self.selected.filter(|&j| j != i).map(|j| if j > i { j - 1 } else { j });
                }
            }
            Remove=>{
                if let Some(i)=self.selected.take().filter(|i|*i<self.recipe.masks.len()) {self.recipe.masks.remove(i);}
            }
        }
        if matches!(action,Blur(_)|Ellipse(_)|Tune(7,_))
            && let Some(v)=self.selected.and_then(|i|self.recipe.masks.get_mut(i)) {
            *v=Mask{area:v.area,..self.template};
        }
        if matches!(action, Ellipse(true)) && let Some(i) = self.selected.filter(|&i| i < self.recipe.masks.len()) {
            self.recipe.masks[i].area = self.recipe.circle(self.recipe.masks[i].area);
        }
        if !matches!(action, Undo(_)) { self.record(before); }
        if !matches!(action, Palette | Color(_)) { self.palette = false; }
        self.invalid = self.recipe.oversized();
        self.dirty |= !matches!(action, Lock | Adjust(_) | Palette | Select(_));
    }
}

impl Desk {
    pub(crate) fn edit_picture(&mut self,source:Candidate,png_only:bool,w:&mut Window,cx:&mut Context<Self>,
        accept:impl FnOnce(&mut Desk,Candidate,&mut Window,&mut Context<Self>)+'static) {
        if self.work.imaging.is_some() || self.work_busy() {return;}
        let fields = std::array::from_fn(|i| cx.new(|cx| TextInput::new(match i {
            0 | 1 => "px", 2 => "#FFFFFF", _ => "%",
        }, cx)));
        let mut editor=Editor{
            recipe:Recipe::new(source.dimensions()),source,fields,return_to:self.menu,accept:Some(Box::new(accept)),
            output:if matches!(self.menu, Menu::AuthorEdit(_)) { Output { png_only: true, max: 16 << 20 } }
                else if png_only {Output{png_only:true,max:20<<20}} else {Output::COVER},
            nav: Navigation::default(), scroll: ScrollHandle::new(), samples: None,
            stage: pointer::Anchor::default(), preview_limit: 0,
            reduced:None,image:None,original:false,editing:false,page:Page::Crop,locked:true,palette:false,ratio:1,
            adjustments:false,template:Mask::default(),selected:None,invalid:false,pointer:None,history:vec![],future:vec![],
            stop:Progress::default(),loading:false,dirty:true,message:String::new(),
        };
        editor.sync(None,w,cx);
        self.menu=Menu::ImageEditor;
        self.focus.focus(w,cx);
        self.work.imaging=Some(editor);
        // Only Cancel and Close are available before the image has decoded.
        self.focus_picture(Control::Cancel, false, w, cx);
        cx.notify();
    }

    pub(super) fn picture_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::ImageEditor {
            if let Some(mut editor) = self.work.imaging.take() { editor.release(w, cx); }
            return;
        }
        let Some(v) = &self.work.imaging else { self.menu = Menu::None; return; };
        let limit = self.preview_limit(w, v);
        let v = self.work.imaging.as_mut().unwrap();
        v.update_focus(w, cx);
        v.dirty |= limit != v.preview_limit;
        if !v.dirty || v.editing || v.loading {return;}
        v.dirty=false;
        v.preview_limit = limit;
        v.loading=true;
        let stop=v.stop.clone();
        let guard=stop.clone();
        let original=v.source.clone();
        let mut settings=if v.original {Recipe::new(original.dimensions())} else {v.recipe.clone()};
        if v.page == Page::Masks { settings.border = 0; }
        let initial = v.samples.is_none() && matches!(v.page, Page::Border | Page::Effects);
        let canvas=v.canvas();
        let current=v.reduced.clone();
        let task=cx.background_spawn(async move {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->Result<_>{
                let small=match current {Some(img)=>img,None=>Arc::new(render::reduced(&original)?)};
                let result=render::apply((*small).clone(),&settings,true,canvas,&stop)?;
                let samples = initial.then(|| samples::Samples::new(&small));
                Ok((small, art::texture(render::preview(result, limit)), samples))
            })).ok().and_then(Result::ok)
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=task.await;
            let _=view.update_in(cx,|s,w,cx|{
                if guard.stopped() {return;}
                let Some(editor)=&mut s.work.imaging else {return;};
                editor.loading=false;
                if let Some((small, image, samples)) = result {
                    if let Some(samples) = samples { editor.samples = Some(samples); }
                    editor.reduced=Some(small);
                    if !editor.dirty && let Some(old)=editor.image.replace(image) {cx.drop_image(old,Some(w));}
                } else if !editor.editing {editor.message="이미지 미리보기를 그리지 못했습니다.".into();}
                cx.notify();
            });
        }).detach();
    }

    fn image_action(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        let Some(editor)=self.work.imaging.as_mut() else {return;};
        editor.commit_active(w, cx);
        self.focus.focus(w,cx);
        if matches!(action, Action::Palette) && editor.page == Page::Border {
            let id = editor.fields[2].entity_id();
            let sample = editor.recipe.color;
            if self.pick_color(sample, move |s| s.menu == Menu::ImageEditor && s.work.imaging.as_ref()
                .is_some_and(|v| v.fields[2].entity_id() == id && v.page == Page::Border && !v.editing),
                |s, rgb, w, cx| s.image_action(Action::Color(rgb), w, cx), w, cx) { return; }
        }
        let Some(editor) = self.work.imaging.as_mut() else { return; };
        editor.change(action);
        editor.sync(None,w,cx);
        cx.notify();
    }

    fn close_image(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(mut v)=self.work.imaging.take() else {return;};
        v.release(w, cx);
        self.menu=v.return_to;
        if matches!(self.menu, Menu::AuthorEdit(_)) { self.resume_portrait(); }
        self.focus.focus(w,cx);
        if !v.output.png_only && self.menu == Menu::None {
            self.focus_tool_control(("art-candidate", 1usize).into(), w, cx);
        }
        cx.notify();
    }

    pub(super) fn apply_image(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(v)=&mut self.work.imaging else {return;};
        v.commit_active(w, cx);
        if v.invalid || v.editing || v.image.is_none() { return; }
        v.sync(None,w,cx);
        v.editing=true;
        v.dirty=false;
        self.focus.focus(w,cx);
        let (source,settings,output)=(v.source.clone(),v.recipe.clone(),v.output);
        let token=v.stop.clone();
        let guard=token.clone();
        let task=cx.background_spawn(async move {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(||render::save(&source,&settings,output,&token)))
                .unwrap_or_else(|_|Err(anyhow::anyhow!("이미지를 만들지 못했습니다.")))
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=task.await;
            let _=view.update_in(cx,|s,w,cx|{
                if guard.stopped() {return;}
                let Some(v)=&mut s.work.imaging else {return;};
                v.editing=false;
                match result {
                    Ok(asset)=>{
                        let accept=v.accept.take();
                        s.close_image(w,cx);
                        if let Some(f)=accept {f(s,asset,w,cx);}
                    }
                    Err(e)=>v.message=format!("{e:#}"),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(super) fn image_report(&self, cx: &App)->serde_json::Value {
        let Some(editor)=&self.work.imaging else {return serde_json::Value::Null;};
        serde_json::json!({"size":editor.recipe.size,"masks":editor.recipe.masks.len(),"page":format!("{:?}",editor.page),
            "focus":format!("{:?}", editor.nav.focus), "crop":editor.recipe.crop.percentages(),
            "selected":editor.selected, "original":editor.original, "mask": editor.selected.and_then(|i| editor.recipe.masks.get(i))
                .map(|m| m.area.relative_to(editor.recipe.crop).percentages()),
            "draft":editor.nav.focus.and_then(|f| if let Control::Field(i) = f { Some(editor.fields[i].read(cx).content.to_string()) } else { None }),
            "slider":editor.nav.focus.and_then(|f| if let Control::Slider(i) = f { Some(editor.slider(i).0) } else { None }),
            "valid":!editor.invalid,"loaded":editor.image.is_some(),"dirty":editor.recipe!=Recipe::new(editor.recipe.source)})
    }

    pub(crate) fn exercise_portrait_adjustment(&mut self, rotate: bool, w: &mut Window, cx: &mut Context<Self>) {
        assert!(self.automated && self.menu == Menu::ImageEditor && self.lib.shared.is_none()
            && self.work.imaging.as_ref().is_some_and(|v| matches!(v.return_to, Menu::AuthorEdit(_))));
        self.exercise_image(if rotate { "organize-tool-edit-rotate" } else { "organize-tool-edit-apply" }, w, cx);
    }

    pub(super) fn exercise_image(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && self.menu==Menu::ImageEditor);
        let actions=match op {
            "organize-tool-edit-rotate"=>vec![Action::Show(Page::Size),Action::Transform(Transform::Turn)],
            "organize-tool-edit-full" => vec![Action::Show(Page::Crop), Action::Full],
            "organize-tool-edit-wide" => vec![Action::Show(Page::Crop), Action::Ratio(5)],
            "organize-tool-edit-resize" => vec![Action::Show(Page::Size)],
            "organize-tool-edit-source" => vec![Action::Compare],
            "organize-tool-edit-masks" => vec![Action::Show(Page::Masks)],
            "organize-tool-edit-effects" => vec![Action::Show(Page::Effects), Action::Adjust(false)],
            "organize-tool-edit-borders" => vec![Action::Show(Page::Border)],
            "organize-tool-edit-palette" => vec![Action::Palette],
            "organize-tool-edit-slider" => {
                self.image_action(Action::Show(Page::Effects), w, cx);
                self.image_action(Action::Adjust(true), w, cx);
                self.focus_picture(Control::Slider(0), true, w, cx);
                return;
            }
            "organize-tool-edit-crop"=>vec![Action::Show(Page::Crop),Action::Ratio(2)],
            "organize-tool-edit-mask"=>vec![Action::Show(Page::Masks),Action::Add,Action::Ellipse(true),Action::Tune(7,81)],
            "organize-tool-edit-color"=>vec![Action::Show(Page::Effects),Action::Filter(13)],
            "organize-tool-edit-frame"=>vec![Action::Show(Page::Border),Action::Border(2),Action::Tune(6,100)],
            "organize-tool-edit-apply"=>{self.apply_image(w,cx);return;}
            "organize-tool-edit-size" | "organize-tool-edit-draft" => {
                self.focus_picture(Control::Field(0), true, w, cx);
                let field = self.work.imaging.as_ref().unwrap().fields[0].clone();
                field.update(cx, |t, cx| t.set(if op.ends_with("draft") { "257" } else { "384" }, w, cx));
                return;
            }
            _=>panic!("unknown image check"),
        };
        for action in actions {self.image_action(action,w,cx);}
    }
}
