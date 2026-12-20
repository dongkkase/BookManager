use super::*;

#[derive(Clone)]
struct Item {id:String,name:String,c:Colors}

impl Render for Item {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        card(self.c).w(px(174.)).p(px(9.)).child(line(self.name.clone(),12.,610.,self.c.ink))
    }
}

impl Session {
    pub(super) fn place(&mut self,at:usize,blocks:Vec<Arc<Node>>)->Result<()> {
        let mut root=self.current().content.clone();
        let next=self.flow.insert_blocks(&mut root,at,blocks)?;
        self.edited(root,next)
    }

    pub(super) fn insert_assets(&mut self,at:usize,ids:&[String])->Result<()> {
        let mut blocks=vec![];
        for id in ids {
            let file=self.project().asset(id).context("등록한 자료를 찾을 수 없습니다.")?;
            let key=crate::writer::uid("n");
            match file.kind.as_str() {
                "image"=>blocks.push(Node::leaf("image",json!({"id":key,"assetId":id,"align":"center","width":100,
                    "widthUnit":"%","textWrap":"none","alt":"","caption":"","decorative":false}))),
                "audio"=>blocks.push(Node::leaf("audio",json!({"id":key,"assetId":id,"kind":"effect","volume":1,
                    "loop":false,"controls":true,"title":file.name}))),
                _=>{}
            }
        }
        if blocks.is_empty() {bail!("글꼴은 책 서식에서 선택하세요.");}
        self.place(at,blocks)
    }
}

impl Desk {
    pub(super) fn register_writer_assets(&mut self,paths:Vec<PathBuf>,at:Option<usize>,w:&mut Window,cx:&mut Context<Self>) {
        let Some(s)=&self.studio().session else {return;};
        let mut book=s.work.book.clone();
        let revision=s.project().revision;
        self.run_job("원고에 사용할 자료를 확인하고 있습니다",w,cx,move|p|{
            ensure!(paths.len()<=1000,"자료는 1,000개까지 선택할 수 있습니다.");
            let mut ids=vec![];
            let mut errors=vec![];
            for (i,path) in paths.iter().enumerate() {
                let name=crate::files::engine::label(path);
                p.mark("자료 등록",&name,i,paths.len());
                ensure!(!p.stopped(),"중단했습니다.");
                match book.register(path) {
                    Ok(id)=>ids.push(id),
                    Err(e)=>errors.push(format!("{name} · {e}")),
                }
            }
            ensure!(!ids.is_empty(),"{}",errors.first().context("자료를 선택하세요.")?);
            Ok((book,ids,errors))
        },move|d,(book,ids,errors),w,cx|{
            let t=d.studio_mut();
            let Some(s)=&mut t.session else {return;};
            if revision!=s.project().revision {d.message("원고가 바뀌었습니다. 자료를 다시 추가하세요.",cx);return;}
            let count=book.project.assets.len().saturating_sub(s.project().assets.len());
            s.work.book=book;
            if count>0 {s.bump();}
            let mut status=crate::interface::translated!("자료 {}개 추가 · {}개 재사용",count,ids.len()-count);
            if let Some(at)=at && let Err(e)=s.insert_assets(at,&ids) {status.push_str(&format!("  ·  {e}"));}
            if let Some(first)=errors.first() {status.push_str(&crate::interface::translated!("  ·  {}개 제외 ({})",errors.len(),crate::interface::tr(first)));}
            t.changed();
            t.status=status;
            t.focus=false;
            t.left=Some(Panel::Assets);
            d.writer_sync(w,cx);
            cx.notify();
        });
    }

    pub(super) fn choose_writer_assets(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.pick_writer_asset(false,w,cx);
    }

    pub(super) fn pick_writer_asset(&mut self,picture:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        let owner=s.work.id.clone();
        let revision=s.project().revision;
        let at=picture.then(||t.body.read(cx).range().start);
        let label=if picture {"이미지 삽입"} else {"자료 등록"};
        let choose=cx.prompt_for_paths(PathPromptOptions{files:true,directories:false,multiple:true,prompt:Some(label.into())});
        cx.spawn_in(w,async move|view,cx|{
            if let Ok(Ok(Some(paths)))=choose.await {
                let _=view.update_in(cx,|s,w,cx|{
                    if s.studio().session.as_ref().is_none_or(|session|session.work.id!=owner || session.project().revision!=revision) || s.menu!=Menu::None {return;}
                    if picture && paths.iter().any(|path|!matches!(intake::ext(path).as_str(),"jpg"|"jpeg"|"png"|"webp")) {
                        s.message("PNG·JPEG·WebP 이미지를 선택하세요.",cx);
                        return;
                    }
                    s.register_writer_assets(paths,at,w,cx);
                });
            }
        }).detach();
    }

    fn discard_writer_asset(&mut self,id:&str,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        if s.history.needs_asset(id) {
            self.message("본문 또는 실행 취소 기록에서 사용 중입니다. 본문에서 제거하고 원고를 다시 연 뒤 삭제하세요.",cx);
            return;
        }
        if let Err(e)=s.work.book.discard_asset(id) {self.message(e.to_string(),cx);return;}
        s.bump();
        t.changed();
        cx.notify();
    }

    pub(super) fn writer_drop(&self,cx:&Context<Self>)->Stateful<Div> {
        let c=self.c;
        div().id("writer-page").relative().size_full().child(self.studio().body.clone()).children(self.image_caption(cx))
            .drag_over::<Item>(move|d,_,_,_|d.bg(rgb(c.tint)))
            .on_drop(cx.listener(|s,element:&Item,w,cx|{
                cx.stop_propagation();
                if let Some(at)=s.studio().body.read(cx).drop_at(w.mouse_position()) {
                    s.writer_edit(w,cx,|s,_|s.insert_assets(at,std::slice::from_ref(&element.id)));
                }
            }))
    }

    pub(super) fn writer_assets(&self,s:&Session,cx:&Context<Self>)->Div {
        let files=&s.project().assets;
        let c=self.c;
        let size=files.iter().map(|f|f.size as u64).sum();
        let top=col().w_full().gap(px(7.)).child(row().w_full().child(label("자료",13.5,650.,c.ink)).child(grow())
            .child(button(toggle(false,"등록",c),"writer-import-assets",c,cx,Self::choose_writer_assets)))
            .child(muted(crate::interface::translated!("{}개   ·   {} / 128 MiB",files.len(),bytes(size)),c))
            .child(muted("이미지나 오디오를 본문에 끌어 놓으세요. 파일 한 개당 최대 20 MiB",c));
        let list=uniform_list("writer-assets",files.len(),cx.processor(|s,range:Range<usize>,_,cx|{
            let Some(session)=&s.studio().session else {return vec![];};
            range.filter_map(|i|session.project().assets.get(i).map(|asset|{
                let drag=Item{id:asset.id.clone(),name:asset.name.clone(),c:s.c};
                let c=s.c;
                let id=asset.id.clone();
                let heading=row().w_full().gap(px(5.)).h(px(26.)).child(icon("GripVertical",13.,c.muted))
                    .child(line(asset.name.clone(),12.,590.,c.ink).flex_1().min_w_0())
                    .id(("writer-asset-drag",i)).cursor_grab()
                    .on_drag(drag,|info,_,_,cx|cx.new(|_|info.clone()));
                let mut actions=row().gap(px(5.)).child(muted(bytes(asset.size as u64),c)).child(grow());
                if asset.kind!="font" {
                    let id=id.clone();
                    actions=actions.child(button(toggle(false,"삽입",c),("writer-add-file",i),c,cx,
                        move|s,w,cx|s.writer_edit(w,cx,|s,range|s.insert_assets(range.start,std::slice::from_ref(&id)))));
                }
                col().w_full().h(px(67.)).gap(px(4.)).border_b_1().border_color(rgb(c.line)).child(heading)
                    .child(actions.child(button(toggle(false,"제거",c),("writer-remove-file",i),c,cx,
                        move|s,_,cx|s.discard_writer_asset(&id,cx))))
            })).collect::<Vec<_>>()
        })).size_full();
        col().p(px(10.)).w_full().flex_1().min_h_0().gap(px(9.)).child(top).child(div().flex_1().min_h_0().child(list))
    }
}
