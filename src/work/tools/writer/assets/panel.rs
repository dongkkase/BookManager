use super::*;
use std::{cell::Cell,rc::Rc};

fn audio_slider(gain:bool,value:f32,c:Colors,cx:&Context<Desk>)->Stateful<Div> {
    let anchor=Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let cell=anchor.clone();
    let portion=value.clamp(0.,1.);
    div().id(if gain {"asset-gain"}else{"asset-time"}).flex_1().min_w_0().h(px(26.)).relative().cursor_pointer()
        .child(canvas(move|bounds,_,_|cell.set(Some(bounds)),|_,_,_,_|{}).absolute().size_full())
        .child(div().absolute().top(px(11.)).w_full().h(px(4.)).rounded_full().bg(rgb(c.edge)))
        .child(div().absolute().top(px(11.)).w(relative(portion)).h(px(4.)).rounded_full().bg(rgb(c.accent)))
        .child(div().absolute().top(px(7.)).left(relative(portion)).ml(px(-6.)).size(px(12.)).rounded_full().bg(rgb(c.accent)))
        .on_mouse_down(MouseButton::Left,cx.listener(move|d,e:&MouseDownEvent,_,cx|{
            let Some(bounds)=anchor.get() else {return;};
            let fraction=(f32::from(e.position.x-bounds.left())/f32::from(bounds.size.width).max(1.)).clamp(0.,1.);
            d.control_asset(if gain {Action::Volume(fraction)}else{Action::Seek(fraction.into())},cx);
            cx.stop_propagation();
        }))
}

fn sound(p:&preview::Preview,c:Colors,cx:&Context<Desk>)->Div {
    let s=&p.sample;
    let (pos,len)=(s.position.as_secs_f64(),s.length.as_secs_f64());
    let clock=|value:f64|if len<10. {format!("0:{value:05.2}")} else {crate::audio::clock(value)};
    let mut body=col().w_full().gap(px(16.)).px(px(28.)).items_center()
        .child(icon("Music",36.,c.good));
    if len>0. {
        body=body.child(row().gap(px(13.)).w_full()
            .child(muted(clock(pos),c))
            .child(audio_slider(false,(pos/len) as f32,c,cx))
            .child(muted(clock(len),c)));
    }
    body.child(row().gap(px(12.)).w_full()
        .child(button(toggle(s.playing,if s.playing {"일시 정지"}else{"재생"},c),"asset-play",c,cx,
            |d,_,cx|d.control_asset(Action::Toggle,cx)))
        .child(grow()).child(muted("음량",c)).child(audio_slider(true,p.gain,c,cx))
        .child(muted(format!("{:.0}%",p.gain*100.),c).w(px(38.)).text_right()))
}

impl Desk {
    pub(in crate::work::tools::writer) fn writer_asset_preview(&self,cx:&Context<Self>)->Div {
        let t=self.studio();
        let c=self.c;
        let Some(s)=&t.session else {return div();};
        let Some(p)=&t.resources.preview else {return div();};
        let Some(a)=s.project().asset(&p.id) else {return div();};
        let mut content=center().w_full().h(px((self.height-320.).clamp(145.,265.))).bg(rgb(c.soft))
            .overflow_hidden().rounded(px(9.)).border_1().border_color(rgb(c.edge));
        if p.loading {
            content=content.child(muted("불러오는 중",c));
        } else if let Some(pic)=&p.picture {
            content=content.child(img(pic.clone()).object_fit(ObjectFit::Contain).size_full());
        } else if let Some(font)=&p.font {
            let sample=s.project().meta("title");
            content=content.child(div().font_family(font.clone()).w_full().px(px(20.)).text_center().text_size(px(24.))
                .line_height(px(38.)).text_color(rgb(c.ink)).child(div().truncate().child(sample.to_string()))
                .child(div().child("Aa · 가나다 · 123")));
        } else if p.sample.ready {
            content=content.child(sound(p,c,cx));
        } else {content=content.child(icon("File",27.,c.muted));}
        let mut detail=format!("{}   ·   {} B",a.mime,number(a.size));
        if let Some((width,height))=p.size {detail.push_str(&format!("   ·   {width} × {height} px"));}
        if let Some(name)=&p.font {detail.push_str(&format!("   ·   {name}"));}
        let primary=if a.kind=="font" {"글꼴 적용"} else {"삽입"};
        let mut form=col().p(px(15.)).w_full().gap(px(9.)).child(content)
            .child(line(a.name.clone(),14.,630.,c.ink).w_full()).child(line(detail,12.,540.,c.muted).w_full());
        if !p.warning.is_empty() {form=form.child(muted(crate::interface::tr(&p.warning).to_string(),c));}
        form.child(row().w_full().gap(px(7.)).mt(px(8.)).child(grow())
            .child(button(toggle(false,"닫기",c),"asset-close",c,cx,Self::close_writer_prompt))
            .child(click(center().h(px(29.)).px(px(14.)).rounded(px(7.)).bg(rgb(0x19704e))
                .child(label(primary,12.5,650.,0xffffff)),"asset-use",cx,Self::insert_writer_preview).hover(|d|d.bg(rgb(0x12553b)))))
    }

    pub(in crate::work::tools::writer) fn rejected_files(&self,cx:&Context<Self>)->Option<Div> {
        let errors=&self.studio().resources.rejected;
        if errors.is_empty() {return None;}
        let c=self.c;
        let mut list=col().w_full().gap(px(3.)).max_h(px(72.)).id("asset-rejected-files").overflow_y_scroll();
        for (name,msg) in errors {
            list=list.child(muted(format!("{name}  ·  {}",crate::interface::tr(msg)),c).w_full().flex_none());
        }
        let heading=row().w_full().child(label(crate::interface::translated!("자료 {}개 제외",errors.len()),12.,630.,c.ink))
            .child(grow()).child(button(toggle(false,"닫기",c),"asset-errors-close",c,cx,|d,_,cx|{
                d.studio_mut().resources.rejected.clear();
                cx.notify();
            }));
        Some(col().w_full().flex_none().px(px(12.)).py(px(5.)).bg(rgb(c.soft)).gap(px(3.)).child(heading).child(list))
    }

    fn writer_file(&self,i:usize,a:&Asset,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.studio();
        let thumb=t.resources.thumbs.iter().find(|(id,_)|*id==a.id).and_then(|(_,p)|p.as_ref());
        let kind=FILTERS.iter().find(|(key,_)|*key==a.kind).map_or("자료",|x|x.1);
        let mut stamp=center().size(px(37.)).flex_none().bg(rgb(c.soft)).rounded(px(6.)).overflow_hidden();
        if let Some(pic)=thumb {
            stamp=stamp.child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain));
        } else if a.kind=="font" {
            stamp=stamp.child(label("Aa",16.,620.,c.ink));
        } else {stamp=stamp.child(icon(if a.kind=="image" {"Image"}else{"Music"},17.,c.muted));}
        let heading=row().flex_1().min_w_0().gap(px(7.)).h(px(43.)).rounded(px(6.)).child(stamp)
            .child(col().gap(px(3.)).flex_1().min_w_0().child(line(a.name.clone(),12.,610.,c.ink).w_full())
                .child(line(format!("{} · {}",crate::interface::tr(kind),bytes(a.size as u64)),11.,530.,c.muted).w_full()));
        let insert=a.id.clone();
        let mut heading=click(heading,("asset-title",i),cx,move|d,w,cx|d.use_writer_asset(&insert,w,cx))
            .hover(move|d|d.bg(rgb(c.tint)));
        if a.kind!="font" {
            let drag=Item{owner:t.session.as_ref().map(|s|s.work.id.clone()).unwrap_or_default(),id:a.id.clone(),name:a.name.clone(),c};
            heading=heading.cursor_grab().on_drag(drag,|info,_,_,cx|cx.new(|_|info.clone()));
        }
        let id=a.id.clone();
        let peek=id.clone();
        let insert=id.clone();
        col().w_full().h(px(84.)).gap(px(4.)).border_b_1().border_color(rgb(c.line))
            .child(heading)
            .child(row().gap(px(4.)).w_full()
                .child(button(toggle(false,"미리보기",c).px(px(6.)),("asset-preview",i),c,cx,move|d,w,cx|d.show_writer_asset(&peek,w,cx)))
                .child(button(toggle(false,if a.kind=="font" {"적용"}else{"삽입"},c).px(px(6.)),("writer-add-file",i),c,cx,
                    move|d,w,cx|d.use_writer_asset(&insert,w,cx)))
                .child(grow()).child(button(toggle(false,"제거",c).px(px(6.)),("writer-remove-file",i),c,cx,
                    move|d,w,cx|d.discard_writer_asset(&id,w,cx))))
    }

    pub(in crate::work::tools::writer) fn writer_assets(&self,s:&Session,cx:&Context<Self>)->Div {
        let files=&s.project().assets;
        let c=self.c;
        let lib=&self.studio().resources;
        let indices=lib.results(s.project(),cx);
        let size=files.iter().map(|f|f.size as u64).sum();
        let mut top=col().w_full().gap(px(6.)).child(row().w_full().child(label("자료",13.5,650.,c.ink)).child(grow())
            .child(button(toggle(false,"등록",c),"writer-import-assets",c,cx,Self::choose_writer_assets)))
            .child(muted(crate::interface::translated!("{}개   ·   {} / 128 MiB",files.len(),bytes(size)),c));
        if !files.is_empty() {
            let mut kinds=row().w_full().gap(px(3.)).flex_wrap();
            for (i,(_,title)) in FILTERS.into_iter().enumerate() {
                kinds=kinds.child(button(toggle(lib.filter==i,title,c).px(px(5.)),("asset-filter",i),c,cx,
                    move|d,_,cx|d.filter_assets(i,cx)));
            }
            top=top.child(outline(c).w_full().gap(px(4.)).child(lib.query.clone())
                .child(muted(format!("{}/{}",indices.len(),files.len()),c).flex_none())).child(kinds);
        }
        let mut body=col().p(px(10.)).w_full().flex_1().min_h_0().gap(px(8.)).child(top);
        if indices.is_empty() {
            return body.child(muted(if files.is_empty() {"이미지나 오디오를 본문에 끌어 놓으세요. 파일 한 개당 최대 20 MiB"}
                else {"일치하는 자료가 없습니다."},c));
        }
        let count=indices.len();
        let list=uniform_list("writer-assets",count,cx.processor(move|d,range:Range<usize>,w,cx|{
            if let Some(visible)=indices.get(range.clone()) {d.asset_thumbnails(visible,w,cx);}
            let Some(session)=&d.studio().session else {return vec![];};
            range.filter_map(|j|{
                let i=*indices.get(j)?;
                Some(d.writer_file(i,session.project().assets.get(i)?,cx))
            }).collect::<Vec<_>>()
        })).track_scroll(&lib.scroll).size_full();
        body=body.child(div().flex_1().min_h_0().child(list));
        body
    }
}
