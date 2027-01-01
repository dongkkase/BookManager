use super::*;
use crate::{publication::artwork::Candidate,writer::illustration::{self,Change}};

mod panel;
mod attributes;

#[derive(Clone)]
struct Selected {
    owner:String,
    chapter:String,
    path:Vec<usize>,
    node:Arc<Node>,
}

impl Selected {
    fn matches(&self,s:&Session)->bool {
        self.owner==s.work.id && self.chapter==s.current().id && s.current().content.at(&self.path).is_some_and(|n|Arc::ptr_eq(n,&self.node))
    }
}

pub(super) struct Form {
    pub(super) fields:[Entity<TextInput>;4],
    pub(super) attributes: attributes::Attributes,
    current:Option<Selected>,
    last:Option<(usize,Instant)>,
    pub(super) error:String,
}

impl Form {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let fields=std::array::from_fn(|i|{
            let input = cx.new(|cx| {
                let mut f = TextInput::new(["", "", "너비", "이미지를 설명해 보세요"][i], cx);
                if i != 2 { f.max_length = Some(2000); }
                if i == 0 { f.set_centered(true); f.textarea(23., 23., cx); }
                if i == 1 { f.lines(3, cx); }
                f
            });
            cx.observe(&input,move|view,v,cx|{
                if view.work.tools.current==Tool::Writer && v.read(cx).marked_range.is_none() {
                    let value=v.read(cx).content.clone();
                    view.illustration_text(i,&value,cx);
                }
            }).detach();
            input
        });
        Self{fields,attributes: attributes::Attributes::new(cx),current:None,last:None,error:String::new()}
    }

    pub(super) fn active(&self) -> bool { self.current.is_some() }

    pub fn clear(&mut self) {self.current=None;self.last=None;self.error.clear();}

    pub fn sync(&mut self,s:&Session,at:usize,w:&mut Window,cx:&mut Context<Desk>) {
        let row=s.flow.row(at);
        if row.node.kind!="image" {self.clear();return;}
        if self.current.as_ref().is_some_and(|sel|sel.matches(s) && sel.path==row.path) {
            for i in [0, 3] {
                let field = &self.fields[i];
                let caption = row.node.attr("caption");
                if !field.focus_handle(cx).is_focused(w) && field.read(cx).content.as_ref() != caption {
                    field.update(cx, |v, cx| v.set(caption, w, cx));
                }
            }
            return;
        }
        self.clear();
        let n=&row.node;
        self.current=Some(Selected{owner:s.work.id.clone(),chapter:s.current().id.clone(),path:row.path.clone(),node:n.clone()});
        let width=n.attrs["width"].to_string();
        for (f,value) in self.fields.iter().zip([n.attr("caption"),n.attr("alt"),&width,n.attr("caption")]) {
            if f.read(cx).content.as_ref()!=value {f.update(cx,|v,cx|v.set(value,w,cx));}
        }
    }
}

impl Session {
    pub(super) fn scale_picture(&mut self,at:usize,width:f32,paper:f32)->Result<()> {
        let mut root=self.current().content.clone();
        let row=self.flow.row(at);
        let px=row.node.attr("widthUnit")=="px";
        let w = if px { width.round().clamp(1., 8192.) } else { (width * 100. / paper).round().clamp(1., 100.) };
        illustration::apply(&mut root,&row.path,paper.into(),Change::Width(w.into(),px))?;
        self.edited(root,row.start..row.end)
    }

    fn accept_picture(&mut self,selected:&Selected,image:Candidate)->Result<()> {
        ensure!(selected.matches(self),"편집하던 이미지가 변경됐습니다. 원본을 유지합니다.");
        let mut book=self.work.book.clone();
        let source=book.project.asset(selected.node.attr("assetId")).context("원본 자료가 없습니다.")?;
        let base=source.name.rsplit_once('.').map_or(source.name.as_str(),|(s,_)|s);
        let name=format!("{} 편집.png",base.chars().take(256).collect::<String>());
        let next=book.add(&name,image.bytes()?)?;
        let mut root=self.current().content.clone();
        illustration::apply(&mut root,&selected.path,1.,Change::Replace(next))?;
        let range=self.flow.locate_path(&selected.path).context("편집 중인 그림의 위치를 확인하세요.")?;
        self.edited(root,range)?;
        self.work.book.project.assets=book.project.assets;
        self.work.book.resources=book.resources;
        Ok(())
    }
}

impl Desk {
    fn illustration_text(&mut self,i:usize,raw:&str,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let f=&mut t.illustration;
        let (Some(s),Some(selected))=(&mut t.session,f.current.as_mut()) else {return;};
        if !selected.matches(s) {return;}
        let current=&selected.node;
        let value=match i {
            0 | 3 if current.attr("caption")!=raw=>Change::Caption(raw.into()),
            1 if current.attr("alt")!=raw=>Change::Alt(raw.into()),
            2=>{
                let n=raw.trim().parse::<f64>().unwrap_or_default();
                if Some(n)==current.attrs["width"].as_f64() {f.error.clear();cx.notify();return;}
                Change::Width(n,current.attr("widthUnit")=="px")
            }
            _=>return,
        };
        let mut root=s.current().content.clone();
        let body=t.body.read(cx);
        let r=body.range();
        let join=f.last.is_some_and(|(prev,time)|prev==i && time.elapsed()<Duration::from_millis(750));
        let result=illustration::apply(&mut root,&selected.path,body.paper_width(),value)
            .and_then(|_|s.replace_body(root,r.clone(),r,join));
        match result {
            Ok(())=>{
                f.error.clear();
                f.last=Some((i,Instant::now()));
                s.last_type=None;
                if let Some(n)=s.current().content.at(&selected.path) {selected.node=n.clone();}
                t.changed();
            }
            Err(e)=>f.error=e.to_string(),
        }
        cx.notify();
    }

    pub(super) fn image_setting(&mut self,action:Change,w:&mut Window,cx:&mut Context<Self>) {
        let focus = if matches!(action, Change::Unit(_) | Change::Decorative(_)) { w.focused(cx) } else { None };
        let width=self.studio().body.read(cx).paper_width();
        self.writer_edit(w,cx,move |s,r|{
            let mut root=s.current().content.clone();
            let row=s.flow.row(r.start);
            illustration::apply(&mut root,&row.path,width,action)?;
            s.edited(root,row.start..row.end)
        });
        if let Some(handle) = focus { handle.focus(w, cx); }
    }

    pub(super) fn edit_illustration(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let (Some(s),Some(selected))=(&t.session,t.illustration.current.clone()) else {return;};
        if !selected.matches(s) {return;}
        let id=selected.node.attr("assetId");
        let Some(data)=s.work.book.resources.get(id).cloned() else {self.message("이미지 자료가 없습니다.",cx);return;};
        self.run_job("그림 불러오기",w,cx,move|p|{
            let input=Candidate::new(&data)?;
            ensure!(p.finish(),"중단");
            Ok(input)
        },move|d,result,w,cx|{
            d.edit_picture(result,true,w,cx,move|d,edited,w,cx|{
                d.writer_edit(w,cx,|s,_|s.accept_picture(&selected,edited));
            });
        });
    }

    pub(super) fn step_image_width(&self, up: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.in_studio() || self.menu != Menu::None { return false; }
        let state = &self.studio().illustration;
        let Some(selected) = state.current.as_ref() else { return false; };
        let input = &state.fields[2];
        if input.read(cx).marked_range.is_some() { return false; }
        let value = input.read(cx).content.parse::<f64>().ok().filter(|n| n.is_finite());
        let max = if selected.node.attr("widthUnit") == "px" { 8192. } else { 100. };
        let next = (value.unwrap_or_default() + if up { 1. } else { -1. }).clamp(1., max);
        if value == Some(next) { return false; }
        input.update(cx, |v, cx| v.set(&next.to_string(), w, cx));
        true
    }

    pub(super) fn illustration_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let t=self.studio();
        if self.menu!=Menu::None || t.illustration.current.is_none() {return false;}
        let Some(input)=t.illustration.fields.iter().find(|f|f.focus_handle(cx).is_focused(w)) else {return false;};
        if input.read(cx).marked_range.is_some() {return true;}
        let k=&event.keystroke;
        let cmd=k.modifiers.platform || k.modifiers.control;
        match k.key.as_str() {
            "s" if cmd=>return false,
            "z"|"y" if cmd=>self.writer_history(k.modifiers.shift || k.key=="y",false,w,cx),
            "up" | "down" if !cmd && (input == &t.illustration.fields[0] || input == &t.illustration.fields[1]) =>
                input.update(cx, |v, cx| v.vertical(k.key == "down", k.modifiers.shift, w, cx)),
            "up" | "down" if !cmd && input == &t.illustration.fields[2] => {
                self.step_image_width(k.key == "up", w, cx);
            }
            "enter" if !cmd && (input == &t.illustration.fields[0] || input == &t.illustration.fields[1]) =>
                input.update(cx, |v, cx| v.newline(w, cx)),
            "enter" if !cmd => { cx.stop_propagation(); return true; }
            "escape"=>{
                t.body.update(cx, |body, cx| body.reveal_picture_edge(cx));
                t.body.focus_handle(cx).focus(w,cx);
                cx.notify();
            }
            _=>return true,
        }
        cx.stop_propagation();
        true
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(super) fn figure_report(&self)->serde_json::Value {
        let t=self.studio();
        let Some(s)=&t.session else {return json!(null);};
        let nodes=s.flow.rows.iter().filter(|r|r.node.kind=="image").map(|r|&r.node).collect::<Vec<_>>();
        let Some(n)=nodes.first() else {return json!(null);};
        json!({"count":nodes.len(),"same":nodes.last().is_some_and(|other|other.attr("assetId")==n.attr("assetId")),
            "width":n.attrs["width"],"unit":n.attr("widthUnit"),"wrap":n.attr("textWrap"),
            "caption":!n.attr("caption").is_empty(),"alt":!n.attr("alt").is_empty(),"decorative":n.attrs["decorative"]==true})
    }

    pub(super) fn figure_probe(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "pic-first"=>self.writer_edit(w,cx,|s,_|s.insert_assets(0,&[s.project().assets[0].id.clone()])),
            "pic-select"=>{
                let t=self.studio();
                let row=&t.session.as_ref().unwrap().flow.rows[0];
                t.body.update(cx,|m,cx|m.show(row.start..row.end,false,w,cx));
            }
            "pic-caption"=>{
                let f=&self.studio().illustration.fields;
                for (input,text) in [(&f[0],"그림 1. 바람의 방향"),(&f[1],"두 개의 바람개비")] {
                    input.update(cx,|v,cx|v.set(text,w,cx));
                }
            }
            "pic-wrap"=>self.image_setting(Change::Wrap("right"),w,cx),
            "pic-unit"=>self.image_setting(Change::Unit(true),w,cx),
            "pic-drag"=>self.writer_edit(w,cx,|s,r|s.scale_picture(r.start,212.,640.)),
            "pic-decoration"=>self.image_setting(Change::Decorative(true),w,cx),
            "pic-editor"=>self.edit_illustration(w,cx),
            "pic-save"=>self.writer_target(folder.join("Picture.bmepub"),true,w,cx),
            _=>panic!("unknown figure command"),
        }
    }
}
