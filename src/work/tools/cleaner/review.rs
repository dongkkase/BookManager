use super::*;

impl Session {
    fn scroll(&self,from:usize,fraction:f64,cx:&mut Context<Desk>) {
        let mut next=fraction;
        if !self.manual && !self.changes.is_empty() && fraction>0. && fraction<1. {
            let text=self.docs[from].read(cx).text();
            let other=self.docs[1-from].read(cx).text();
            let at=text.char_to_byte((text.len_chars() as f64*fraction).round() as usize);
            let mut prev=(0,0);
            let mut end=(text.len_bytes(),other.len_bytes());
            for change in &self.changes {
                let (a,b)=if from==0 {(&change.source,&change.result)} else {(&change.result,&change.source)};
                if a.start>at {end=(a.start,b.start);break;}
                if a.end>=at {prev=(a.start,b.start);end=(a.end,b.end);break;}
                prev=(a.end,b.end);
            }
            let ratio=at.saturating_sub(prev.0) as f64/end.0.saturating_sub(prev.0).max(1) as f64;
            let mapped=prev.1+(end.1.saturating_sub(prev.1) as f64*ratio) as usize;
            next=other.byte_to_char(mapped.min(other.len_bytes())) as f64/other.len_chars().max(1) as f64;
        }
        self.docs[1-from].update(cx,|m,cx|m.scroll_to(next,cx));
    }
}

impl Desk {
    pub(super) fn txt_event(&mut self,i:usize,event:&Signal,cx:&mut Context<Self>) {
        let t=self.txt_mut();
        let Some(session)=&mut t.session else {return;};
        match event {
            Signal::Scroll(f)=>{if t.sync {session.scroll(i,*f,cx);}return;}
            Signal::Edited(e)=>{
                session.manual=true;
                t.status.clear();
                for change in &mut session.changes {
                    let r=&mut change.result;
                    if r.end<e.at {continue;}
                    let start=e.map(r.start,false);
                    *r=start..e.map(r.end,true).max(start);
                }
                session.review=txt::Review::default();
                if session.quote {session.filter();}
                stop(&mut t.review);
                t.inspect = !session.docs[1].read(cx).composing();
            }
            Signal::Revision(_)|Signal::History(_)|Signal::Quick(_)|Signal::Paste(..)|Signal::Resize(..)|Signal::Element(..)|Signal::Scale(..)=>return,
            Signal::Committed=>t.inspect=true,
            Signal::Limit=>self.message("결과가 너무 길어 반영하지 못했습니다. 저장 한도는 256 MiB입니다.",cx),
        }
        cx.notify();
    }

    pub(super) fn inspect_txt(&mut self,cx:&mut Context<Self>) {
        let t=self.txt_mut();
        t.inspect=false;
        let Some(doc)=t.doc(1) else {return;};
        let d=doc.read(cx);
        if d.composing() {return;}
        let revision=d.revision();
        let text=d.text().clone();
        stop(&mut t.review);
        let flag=Arc::new(AtomicBool::new(false));
        t.review=Some(flag.clone());
        cx.spawn(async move|view,cx|{
            cx.background_executor().timer(Duration::from_millis(350)).await;
            if flag.load(Ordering::Acquire) {return;}
            let stop=flag.clone();
            let data=cx.background_spawn(async move {
                txt::inspect(&text.to_string(),&||stop.load(Ordering::Acquire))
            }).await;
            let _=view.update(cx,|s,cx|{
                if flag.load(Ordering::Acquire) {return;}
                let t=s.txt_mut();
                t.review=None;
                let Some(session)=&mut t.session else {return;};
                let d=session.docs[1].read(cx);
                if d.revision()!=revision || d.composing() {return;}
                match data {
                    Ok(review)=>{
                        session.review=review;
                        session.highlight(cx);
                        if session.quote {session.filter();}
                    }
                    Err(error)=>s.message(error.to_string(),cx),
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn txt_row(&mut self,n:usize,w:&mut Window,cx:&mut Context<Self>) {
        let Some(session)=&mut self.txt_mut().session else {return;};
        let Some(&i)=session.visible.get(n) else {return;};
        session.cursor=Some(n);
        session.scroll.scroll_to_item(n,ScrollStrategy::Nearest);
        if session.quote {
            let range=session.review.issues[i].range.clone();
            session.docs[1].update(cx,|m,cx|m.show(range,true,w,cx));
        } else {
            let change=&session.changes[i];
            let spans=[change.source.clone(),change.result.clone()];
            for (i,r) in spans.into_iter().enumerate() {session.docs[i].update(cx,|m,cx|m.show(r,false,w,cx));}
        }
    }

    pub(super) fn txt_next_change(&mut self,forward:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(session)=&self.txt().session else {return;};
        if session.visible.is_empty() {return;}
        let n=session.visible.len();
        self.txt_row(if forward {session.cursor.map_or(0,|i|(i+1)%n)} else {session.cursor.unwrap_or(0).checked_sub(1).unwrap_or(n-1)},w,cx);
    }

    fn txt_review_row(&self,n:usize,i:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let Some(session)=&self.txt().session else {return div();};
        let active=session.cursor==Some(n);
        let base=row().h(px(30.)).w_full().px(px(9.)).gap(px(9.)).rounded(px(5.)).when(active,|d|d.bg(rgb(c.tint)));
        let content=if session.quote {
            let item=&session.review.issues[i];
            let mut reason=crate::interface::tr(item.reason.title()).to_owned();
            if let Some(ch)=item.actual {reason.push_str(&format!("  {ch}"));}
            if let Some(ch)=item.expected {reason.push_str(&format!("  →  {ch}"));}
            base.child(label(crate::interface::line_number(item.line),11.5,570.,c.muted).w(px(64.)))
                .child(label(reason,12.,600.,c.gold)).child(line(item.preview.clone(),12.5,500.,c.ink).flex_1())
        } else {
            let item=&session.changes[i];
            let display=|text:&str|if text.is_empty() {crate::interface::tr("(없음)").into()} else {text.replace('\n'," ↵ ")};
            base.child(label(crate::interface::line_number(item.line),11.5,570.,c.muted).w(px(64.)))
                .child(label(item.kind.title(),11.5,600.,c.accent).w(px(66.)))
                .child(line(display(&item.before),12.,490.,c.muted).flex_1())
                .child(icon("ArrowRight",12.,c.muted))
                .child(line(display(&item.after),12.,530.,c.ink).flex_1())
        };
        div().w_full().h(px(31.)).child(button(content,("txt-review",n),c,cx,move|s,w,cx|s.txt_row(n,w,cx)))
    }

    pub(super) fn txt_review(&self,session:&Session,cx:&Context<Self>)->Div {
        let c=self.c;
        let h=(self.height*0.22).clamp(125.,220.);
        let mut head=row().w_full().h(px(34.)).gap(px(4.)).px(px(6.)).flex_none();
        let inspecting=self.txt().review.is_some() || self.txt().inspect;
        for (i,(title,n)) in [("변경",session.count),("따옴표",session.review.total)].into_iter().enumerate() {
            let text=if i==1 && inspecting {crate::interface::tr("따옴표 검사 중").into()} else {format!("{title}  {}",number(n))};
            head=head.child(button(toggle(session.quote==(i==1),text,c),("txt-group",i),c,cx,move|s,_,_|{
                if let Some(session)=&mut s.txt_mut().session {session.quote=i==1;session.filter();}
            }));
        }
        if !session.quote {
            use txt::Kind::*;
            for (i,k) in [None,Some(Whitespace),Some(LineBreak),Some(BlankLine),Some(Indentation)].into_iter().enumerate() {
                head=head.child(button(toggle(k==session.filter,k.map_or("전체",txt::Kind::title),c),("txt-filter",i),c,cx,move|s,_,_|{
                    if let Some(session)=&mut s.txt_mut().session {session.filter=k;session.filter();}
                }));
            }
        }
        let more=if session.quote {session.review.total-session.review.issues.len()} else {session.count-session.changes.len()};
        head=head.child(grow());
        if more>0 {head=head.child(label(crate::interface::translated!("{}건 생략",number(more)),11.,520.,c.gold));}
        let count=session.visible.len();
        head=head.child(label(format!("{} / {}",session.cursor.map_or(0,|n|n+1),number(count)),11.5,540.,c.muted))
            .child(button(square("ChevronUp",c),"txt-review-up",c,cx,|s,w,cx|s.txt_next_change(false,w,cx)))
            .child(button(square("ChevronDown",c),"txt-review-down",c,cx,|s,w,cx|s.txt_next_change(true,w,cx)));
        let mut panel=card(c).w_full().h(px(h)).flex_none().child(head).child(hairline(c.line));
        if count==0 {
            let msg=if session.quote && inspecting {"수정한 결과를 다시 검사하고 있습니다."}
                else if session.quote {"의심되는 따옴표가 없습니다."} else {"해당하는 변경이 없습니다."};
            panel=panel.child(center().flex_1().child(label(msg,12.,540.,c.muted)));
        } else {
            let list=uniform_list("txt-review-list",count,cx.processor(|s,range:Range<usize>,_,cx|{
                let Some(session)=&s.txt().session else {return vec![];};
                range.filter_map(|n|session.visible.get(n).map(|&i|s.txt_review_row(n,i,cx))).collect::<Vec<_>>()
            })).track_scroll(&session.scroll).size_full();
            panel=panel.child(div().flex_1().min_h_0().p(px(4.)).child(list));
        }
        panel
    }
}
