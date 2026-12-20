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
mod panel;
#[cfg(test)]
mod tests;

type Accept=Box<dyn FnOnce(&mut Desk,Candidate,&mut Window,&mut Context<Desk>)>;

#[derive(Clone,Copy,PartialEq,Debug)]
enum Page {Size,Crop,Effects,Masks,Border}

const PAGES:[(Page,&str);5]=[
    (Page::Size,"크기 조절"),(Page::Crop,"자르기"),(Page::Effects,"효과"),(Page::Masks,"영역 가림"),(Page::Border,"테두리"),
];

#[derive(Clone,Copy)]
enum Action {
    Show(Page),Compare,Reset,Undo(bool),Lock,Transform(Transform),Ratio(usize),Full,
    Adjust(bool),Filter(usize),Tune(usize,i16),Border(usize),Color(u32),
    Blur(bool),Ellipse(bool),Select(usize),Add,Remove,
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
    aspect:Size,
    ratio:usize,
    fields:[Entity<TextInput>;3],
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

    fn canvas(&self)->bool {self.original || matches!(self.page,Page::Crop|Page::Masks)}

    fn dimensions(&self)->Size {
        if self.original {self.recipe.source} else if self.canvas() {self.recipe.transformed()} else {self.recipe.size}
    }

    fn record(&mut self,recipe:Recipe) {
        if self.recipe!=recipe {
            if self.history.len()>=64 {self.history.remove(0);}
            self.history.push(recipe);
            self.future.clear();
        }
    }

    fn values(&self)->[String;3] {
        let (w,h)=self.recipe.size;
        [w.to_string(),h.to_string(),format!("#{:06X}",self.recipe.color)]
    }

    fn sync(&mut self,except:Option<usize>,w:&mut Window,cx:&mut Context<Desk>) {
        for (i,text) in self.values().into_iter().enumerate() {
            if Some(i)==except || self.fields[i].read(cx).content.as_ref()==text {continue;}
            self.fields[i].update(cx,|t,cx|t.set(&text,w,cx));
        }
        self.invalid=false;
    }

    fn input(&mut self,i:usize,w:&mut Window,cx:&mut Context<Desk>) {
        let field=self.fields[i].read(cx);
        if !field.focus_handle(cx).is_focused(w) || field.marked_range.is_some() || self.editing {return;}
        let text=field.content.trim();
        if text==self.values()[i] {self.invalid=false;return;}
        let before=self.recipe.clone();
        self.invalid=true;
        if i==2 {
            let digits=text.trim_start_matches('#');
            if digits.len()!=6 || !digits.bytes().all(|v|v.is_ascii_hexdigit()) {return;}
            self.recipe.color=u32::from_str_radix(digits,16).unwrap_or(self.recipe.color);
        } else {
            let Some(v)=text.parse::<u32>().ok().filter(|n|(1..=MAX_SIDE).contains(n)) else {return;};
            self.recipe.resize(i,v,self.locked.then_some(self.aspect));
        }
        self.original=false;
        self.record(before);
        self.dirty=true;
        self.sync(Some(i),w,cx);
    }

    fn change(&mut self,action:Action) {
        use self::Action::*;
        if self.editing {return;}
        self.pointer=None;
        let before=self.recipe.clone();
        if !matches!(action,Compare) {self.original=false;}
        self.message.clear();
        match action {
            Show(page)=>self.page=page,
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
                if op==recipe::Transform::Turn && self.ratio>2 {self.ratio=1;}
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
            Color(rgb)=>self.recipe.color=rgb,
            Blur(on)=>self.template.blur=on,
            Ellipse(on)=>self.template.ellipse=on,
            Select(i)=>{
                if let Some(mask)=self.recipe.masks.get(i) {self.selected=Some(i);self.template = *mask;}
            }
            Add if self.recipe.masks.len()<MAX_MASKS=>{
                self.selected=Some(self.recipe.masks.len());
                self.recipe.masks.push(Mask{area:Mask::default().area,..self.template});
            }
            Add=>self.message="영역은 최대 100개까지 추가할 수 있습니다.".into(),
            Remove=>{
                if let Some(i)=self.selected.take().filter(|i|*i<self.recipe.masks.len()) {self.recipe.masks.remove(i);}
            }
        }
        if matches!(action,Blur(_)|Ellipse(_)|Tune(7,_))
            && let Some(v)=self.selected.and_then(|i|self.recipe.masks.get_mut(i)) {
            *v=Mask{area:v.area,..self.template};
        }
        if matches!(action,Undo(_)|Reset|Full|Lock|Transform(_)|Ratio(_)) {self.aspect=self.recipe.size;}
        if !matches!(action,Undo(_)) {self.record(before);}
        self.dirty=true;
    }
}

impl Desk {
    pub(in crate::work) fn edit_picture(&mut self,source:Candidate,png_only:bool,w:&mut Window,cx:&mut Context<Self>,
        accept:impl FnOnce(&mut Desk,Candidate,&mut Window,&mut Context<Self>)+'static) {
        if self.work.imaging.is_some() || self.work_busy() {return;}
        let fields=std::array::from_fn(|i|{
            let field=cx.new(|cx|TextInput::new(if i==2 {"#FFFFFF"} else {"px"},cx));
            cx.observe_in(&field,w,move |s,_,w,cx|{
                if let Some(v)=&mut s.work.imaging {v.input(i,w,cx);cx.notify();}
            }).detach();
            field
        });
        let aspect=recipe::limited(source.dimensions());
        let mut editor=Editor{
            recipe:Recipe::new(source.dimensions()),source,fields,return_to:self.menu,accept:Some(Box::new(accept)),
            output:if png_only {Output{png_only:true,max:20<<20}} else {Output::COVER},
            reduced:None,image:None,original:false,editing:false,page:Page::Crop,locked:true,aspect,ratio:1,
            adjustments:false,template:Mask::default(),selected:None,invalid:false,pointer:None,history:vec![],future:vec![],
            stop:Progress::default(),loading:false,dirty:true,message:String::new(),
        };
        editor.sync(None,w,cx);
        self.menu=Menu::ImageEditor;
        self.focus.focus(w,cx);
        self.work.imaging=Some(editor);
        cx.notify();
    }

    pub(super) fn picture_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::ImageEditor {
            if let Some(mut editor)=self.work.imaging.take() && let Some(pic)=editor.image.take() {cx.drop_image(pic,Some(w));}
            return;
        }
        let Some(v)=&mut self.work.imaging else {self.menu=Menu::None;return;};
        if !v.dirty || v.editing || v.loading {return;}
        v.dirty=false;
        v.loading=true;
        let stop=v.stop.clone();
        let guard=stop.clone();
        let original=v.source.clone();
        let settings=if v.original {Recipe::new(original.dimensions())} else {v.recipe.clone()};
        let canvas=v.canvas();
        let current=v.reduced.clone();
        let task=cx.background_spawn(async move {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->Result<_>{
                let small=match current {Some(img)=>img,None=>Arc::new(render::reduced(&original)?)};
                let result=render::apply((*small).clone(),&settings,true,canvas,&stop)?;
                Ok((small,art::texture(result)))
            })).ok().and_then(Result::ok)
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=task.await;
            let _=view.update_in(cx,|s,w,cx|{
                if guard.stopped() {return;}
                let Some(editor)=&mut s.work.imaging else {return;};
                editor.loading=false;
                if let Some((small,image))=result {
                    editor.reduced=Some(small);
                    if !editor.dirty && let Some(old)=editor.image.replace(image) {cx.drop_image(old,Some(w));}
                } else if !editor.editing {editor.message="이미지 미리보기를 그리지 못했습니다.".into();}
                cx.notify();
            });
        }).detach();
    }

    fn image_action(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        let Some(editor)=self.work.imaging.as_mut() else {return;};
        self.focus.focus(w,cx);
        editor.change(action);
        editor.sync(None,w,cx);
        cx.notify();
    }

    fn close_image(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(mut v)=self.work.imaging.take() else {return;};
        v.stop.cancel();
        self.menu=v.return_to;
        if let Some(pic)=v.image.take() {cx.drop_image(pic,Some(w));}
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(super) fn apply_image(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(v)=&mut self.work.imaging else {return;};
        if v.invalid || v.editing {return;}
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
    pub(super) fn image_report(&self)->serde_json::Value {
        let Some(editor)=&self.work.imaging else {return serde_json::Value::Null;};
        serde_json::json!({"size":editor.recipe.size,"masks":editor.recipe.masks.len(),"page":format!("{:?}",editor.page),
            "valid":!editor.invalid,"loaded":editor.image.is_some(),"dirty":editor.recipe!=Recipe::new(editor.recipe.source)})
    }

    pub(super) fn exercise_image(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && self.menu==Menu::ImageEditor);
        let actions=match op {
            "organize-tool-edit-rotate"=>vec![Action::Show(Page::Size),Action::Transform(Transform::Turn)],
            "organize-tool-edit-crop"=>vec![Action::Show(Page::Crop),Action::Ratio(2)],
            "organize-tool-edit-mask"=>vec![Action::Show(Page::Masks),Action::Add,Action::Ellipse(true),Action::Tune(7,81)],
            "organize-tool-edit-color"=>vec![Action::Show(Page::Effects),Action::Filter(13)],
            "organize-tool-edit-frame"=>vec![Action::Show(Page::Border),Action::Border(2),Action::Tune(6,143)],
            "organize-tool-edit-apply"=>{self.apply_image(w,cx);return;}
            "organize-tool-edit-size"=>{
                let field=self.work.imaging.as_ref().unwrap().fields[0].clone();
                field.focus_handle(cx).focus(w,cx);
                field.update(cx,|t,cx|t.set("384",w,cx));
                return;
            }
            _=>panic!("unknown image check"),
        };
        for action in actions {self.image_action(action,w,cx);}
    }
}
