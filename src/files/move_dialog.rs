use super::*;
use movement::{Choice,Draft};
use std::path::Path;

struct Face {
    image:Option<Picture>,
    dimensions:String,
    name:String,
    size:String,
}

impl Face {
    fn load(db:Option<&rusqlite::Connection>,path:&Path,version:&engine::Version)->Self {
        let mut fields=publication::info::Fields::new();
        if let Some(db)=db {let _=inspect::read_row(db,path,&mut fields);}
        let image=if version.folder {None} else {art::local_cover(path)};
        let dimensions=fields.remove("resolution").unwrap_or_else(||image.as_ref().map_or("해상도 정보 없음".into(),|p|{
            let size=p.size(0);
            crate::interface::translated!("미리보기 {} × {}",u32::from(size.width),u32::from(size.height))
        }));
        Self {name:engine::label(path),image,dimensions,size:if version.folder {"폴더".into()} else {bytes(version.size())}}
    }

    fn show(&self,heading:&'static str,c:Colors)->Div {
        let picture=if let Some(img)=&self.image {cover_photo(img.clone(),44.,62.,4.)}
            else {center().w(px(44.)).h(px(62.)).rounded(px(5.)).bg(rgb(c.soft)).child(icon("FileImage",18.,c.muted))};
        row().min_w_0().flex_1().gap(px(10.)).child(picture)
            .child(col().min_w_0().flex_1().gap(px(3.)).child(label(heading,11.,620.,c.accent))
                .child(line(self.name.clone(),12.,620.,c.ink))
                .child(line(format!("{}  ·  {}",self.size,self.dimensions),11.,540.,c.muted)))
    }
}

pub struct MoveDialog {
    paths:Arc<Vec<PathBuf>>,
    folder:bool,
    target:Option<usize>,
    parent:bool,
    cleanup:bool,
    apply_all:bool,
    draft:Draft,
    signal:work::Progress,
    loading:bool,
    faces:Option<[Face;2]>,
    error:Option<String>,
    scroll:UniformListScrollHandle,
}

impl Drop for MoveDialog {
    fn drop(&mut self) {self.signal.cancel();}
}

impl Desk {
    pub fn move_waiting(&self)->bool {
        self.files.movement.as_ref().is_some_and(|d|
            d.loading || (!d.draft.conflicts.is_empty() && d.faces.is_none()))
    }

    pub fn move_probe(&self)->[usize;3] {
        if let Some(d)=&self.files.movement {
            let (count,waiting)=d.draft.counts();
            [count,waiting,d.draft.excluded.len()]
        } else {[0,0,0]}
    }

    pub fn move_title(&self)->&'static str {
        if self.files.movement.as_ref().is_some_and(|m|m.target.is_none()) {"책 제목으로 시리즈 분류"}
        else {"라이브러리로 이동"}
    }

    pub fn move_target(&mut self,entry:Entry,series:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.local || self.pending || self.opening_book || self.tracking_reader {return;}
        let entries = catalog::Picker::selected(entry, &self.browser, &self.lib);
        self.move_entries(entries, matches!(entry, Entry::Folder(_)), series, w, cx);
    }

    pub(crate) fn move_entries(&mut self, entries: Vec<Entry>, folder: bool, series: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.pending || self.opening_book || self.tracking_reader {return;}
        let mut paths=Vec::new();
        for e in entries {
            match e {
                Entry::Folder(i) if folder && !self.lib.folders[i].transient && !self.lib.roots.contains(&i)=>paths.push(self.lib.folders[i].path.clone()),
                Entry::Book(i) if !folder && i<self.lib.registered().len()=>{
                    if let Some(path)=self.lib.path(i) {paths.push(path);}
                }
                _=>{}
            }
        }
        if paths.is_empty() || self.lib.roots.is_empty() {self.message("등록 루트를 제외한 항목을 선택하세요.",cx);return;}
        let saved=self.lib.snapshot.as_ref().and_then(|s|s.display.browse.last_library_move_target.as_ref());
        let target=if series {None} else {
            let root=|i:&usize|&self.lib.folders[*i].path;
            self.lib.roots.iter().find(|i|saved.is_some_and(|p|snapshot::key(p)==snapshot::key(root(i))))
                .or_else(||self.lib.roots.iter().find(|i|!paths[0].starts_with(root(i))))
                .or_else(||self.lib.roots.first()).copied()
        };
        self.files.movement=Some(MoveDialog {paths:Arc::new(paths),folder,target,parent:true,cleanup:false,
            apply_all:false,draft:Draft::default(),signal:work::Progress::default(),loading:true,
            faces:None,error:None,scroll:UniformListScrollHandle::new()});
        self.pop(Menu::MoveFiles,w,cx);
        self.build_moves(cx);
    }

    fn build_moves(&mut self,cx:&mut Context<Self>) {
        let Some(d)=self.files.movement.as_mut() else {return;};
        d.signal.cancel();
        d.signal=work::Progress::default();
        let worker=d.signal.clone();
        let paths=d.paths.clone();
        let parent=d.parent;
        let target=d.target.map(|i|self.lib.folders[i].path.clone());
        d.draft=Draft::default();
        d.error=None;
        d.faces=None;
        d.loading=true;
        d.scroll=UniformListScrollHandle::new();
        let task=cx.background_spawn(async move {
            let result=Draft::build(&paths,target,parent,&worker);
            (worker,result)
        });
        cx.spawn(async move|view,cx|{
            let (worker,result)=task.await;
            if worker.stopped() {return;}
            let _=view.update(cx,|s,cx|{
                if worker.stopped() || s.menu!=Menu::MoveFiles {return;}
                let Some(d)=s.files.movement.as_mut() else {return;};
                d.loading=false;
                match result {
                    Ok(draft)=>d.draft=draft,
                    Err(err)=>d.error=Some(err.to_string()),
                }
                s.move_faces(cx);
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn move_faces(&mut self,cx:&mut Context<Self>) {
        let Some(d)=self.files.movement.as_mut() else {return;};
        let Some(current)=d.draft.current() else {return;};
        let Some(other)=current.conflict.as_ref() else {return;};
        let row=current.change.clone();
        let dest=other.other.clone();
        let version=other.version.clone();
        let cursor=d.draft.cursor;
        let signal=d.signal.clone();
        d.faces=None;
        let link=self.lib.shared.clone();
        let task=cx.background_spawn(async move {
            let db=link.and_then(|l|l.read().ok());
            [Face::load(db.as_ref(),&row.from,&row.version),Face::load(db.as_ref(),&dest,&version)]
        });
        cx.spawn(async move|view,cx|{
            let images=task.await;
            let _=view.update(cx,|s,cx|{
                if !signal.stopped() && let Some(d)=s.files.movement.as_mut() && d.draft.cursor==cursor {
                    d.faces=Some(images);
                    cx.notify();
                }
            });
        }).detach();
    }

    fn choose_move(&mut self,action:Choice,cx:&mut Context<Self>) {
        if let Some(d)=&mut self.files.movement {
            let old=d.draft.cursor;
            d.draft.choose(action,d.apply_all);
            if old!=d.draft.cursor {self.move_faces(cx);}
        }
    }

    pub(super) fn confirm_moves(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(d)=self.files.movement.as_mut() else {return;};
        if d.loading || d.error.is_some() {return;}
        match d.draft.plan(d.cleanup) {
            Ok(plan)=>self.apply_paths(plan,None,w,cx),
            Err(e)=>self.message(e.to_string(),cx),
        }
    }

    fn conflict_view(&self,d:&MoveDialog,cx:&Context<Self>)->Div {
        let Some(row_info)=d.draft.current() else {return div();};
        let current=row_info.conflict.as_ref().unwrap();
        let c=self.c;
        let mut body=col().w_full().flex_none().bg(rgb(c.soft)).rounded(px(9.)).p(px(10.)).gap(px(7.));
        let mut heading=row().w_full().gap(px(7.)).child(icon("AlertTriangle",14.,0xd18a21))
            .child(label(crate::interface::translated!("이름 중복  {} / {}",d.draft.cursor+1,d.draft.conflicts.len()),12.,630.,c.ink))
            .child(line(if current.planned {"이번 선택에서 중복"} else {"이미 대상 폴더에 있음"},11.,540.,c.muted))
            .child(grow());
        for (i,name) in ["ChevronLeft","ChevronRight"].into_iter().enumerate() {
            heading=heading.child(button(square(name,c).size(px(22.)),("move-nav",i),c,cx,move|s,_,cx|{
                if let Some(d)=&mut s.files.movement {
                    let n=d.draft.conflicts.len();
                    d.draft.cursor=(d.draft.cursor+if i==0 {n-1} else {1})%n;
                    s.move_faces(cx);
                }
            }));
        }
        body=body.child(heading);
        if let Some(faces)=&d.faces {
            body=body.child(row().w_full().gap(px(14.)).child(faces[0].show("옮길 파일",c))
                .child(rule(c.edge,58.)).child(faces[1].show("같은 이름의 파일",c)));
        } else {body=body.child(center().h(px(62.)).child(label("표지를 확인하고 있습니다…",12.,560.,c.muted)));}
        let mut actions=row().w_full().gap(px(6.))
            .child(button(outline(c).child(icon(if d.apply_all {"SquareCheck"} else {"Square"},13.,c.accent))
                .child(label("남은 중복에 적용",11.5,570.,c.ink)),"move-all",c,cx,|s,_,_|{
                    if let Some(d)=&mut s.files.movement {d.apply_all = !d.apply_all;}
                })).child(grow());
        for (i,(name,action)) in [("건너뛰기",Choice::Skip),("새 이름",Choice::Rename),
            ("대상 교체·원본 보존",Choice::Replace)].into_iter().enumerate() {
            if !current.allowed(action) {continue;}
            actions=actions.child(button(outline(c).when(current.choice==action,|v|v.bg(rgb(c.tint)).border_color(rgb(c.accent)))
                .child(label(name,11.5,620.,c.ink)),("move-choice",i),c,cx,move|s,_,cx|s.choose_move(action,cx)));
        }
        body.child(actions).child(line(crate::interface::translated!("‘새 이름’은 옮길 파일에, ‘대상 교체’는 기존 파일에 {} 이름을 붙입니다.",
            engine::label(&current.alternative)),11.5,520.,c.muted))
    }

    pub fn move_view(&self,cx:&Context<Self>)->Div {
        let Some(d)=&self.files.movement else {return div();};
        let c=self.c;
        let mut body=col().p(px(9.)).w_full().gap(px(11.)).flex_none();
        if let Some(target)=d.target {
            let mut options=row().w_full().gap(px(8.)).child(label("대상 서재",12.,630.,c.ink)).child(grow());
            if !d.folder {
                options=options.child(button(outline(c).child(icon(if d.parent {"SquareCheck"} else {"Square"},13.,c.accent))
                    .child(label("현재 폴더명으로 폴더 만들기",11.5,570.,c.ink)),"move-parent",c,cx,|s,_,cx|{
                        if let Some(d)=&mut s.files.movement {d.parent = !d.parent;s.build_moves(cx);}
                    }));
            }
            options=options.child(button(outline(c).child(icon(if d.cleanup {"SquareCheck"} else {"Square"},13.,c.accent))
                .child(label("이동 후 빈 폴더 정리",11.5,570.,c.ink)),"move-empty",c,cx,|s,_,_|{
                    if let Some(d)=&mut s.files.movement {d.cleanup = !d.cleanup;}
                }));
            let mut roots=row().id("move-targets").gap(px(6.)).w_full().overflow_x_scroll();
            for &i in &self.lib.roots {
                let dir=&self.lib.folders[i];
                let text=if dir.group.is_empty() {dir.name.clone()} else {format!("{} / {}",dir.group,dir.name)};
                roots=roots.child(button(outline(c).when(i==target,|v|v.bg(rgb(c.tint)).border_color(rgb(c.accent)))
                    .child(icon("Folder",13.,if i==target {c.accent} else {c.muted}))
                    .child(line(text,12.,590.,c.ink).max_w(px(172.))),("move-target",i),c,cx,move |s,_,cx|{
                        if let Some(d)=&mut s.files.movement {d.target=Some(i);s.build_moves(cx);}
                    }));
            }
            body=body.child(options).child(roots).child(line(self.lib.folders[target].path.to_string_lossy().nfc().collect::<String>(),11.5,560.,c.muted));
        } else {
            body=body.child(label("파일명에서 권차와 부가 표기를 빼고 현재 위치 아래에 시리즈별 폴더를 만듭니다.",12.,560.,c.muted));
        }
        let review = !d.draft.conflicts.is_empty();
        if review {body=body.child(self.conflict_view(d,cx));}
        let total=d.draft.rows.len()+d.draft.excluded.len();
        let (count,waiting)=d.draft.counts();
        if d.loading || total==0 {
            let detail=if d.loading {"이동 경로를 확인하고 있습니다…"} else {d.error.as_deref().unwrap_or("이동할 항목이 없습니다.")};
            body=body.child(center().w_full().h(px(88.)).child(line(crate::interface::tr(detail).to_owned(),12.,600.,c.muted)));
        } else {
            let height=(total*62).clamp(62,if review {164} else {310}) as f32;
            let list=uniform_list("move-list",total,cx.processor(|s,range:std::ops::Range<usize>,_,_|{
                let c=s.c;
                range.filter_map(|i|{
                    let plan=&s.files.movement.as_ref()?.draft;
                    let (from,to,status,color)=if let Some(row)=plan.rows.get(i) {
                        let dest=row.resolved.as_ref().unwrap_or(&row.change.to);
                        let (to,status,color)=match row.conflict.as_ref().map(|v|v.choice) {
                            Some(Choice::Ask)=>(dest,"중복 확인",0xd18a21),
                            Some(Choice::Skip)=>(dest,"건너뜀",c.muted),
                            Some(Choice::Rename)=>(&row.conflict.as_ref().unwrap().alternative,"새 이름",c.accent),
                            Some(Choice::Replace)=>(dest,"대상 교체",c.accent),
                            None=>(dest,"이동",c.good)
                        };
                        (&row.change.from,to.to_string_lossy().nfc().collect::<String>(),status,color)
                    } else {
                        let (from,reason)=plan.excluded.get(i-plan.rows.len())?;
                        (from,reason.clone(),"제외",c.muted)
                    };
                    Some(row().h(px(62.)).w_full().gap(px(8.)).border_b_1().border_color(rgb(c.line)).px(px(10.))
                        .child(label(status,11.,630.,color).w(px(62.)).flex_none())
                        .child(col().id(("move-item",i)).flex_1().min_w_0().overflow_x_scroll().gap(px(3.))
                            .child(label(from.to_string_lossy().nfc().collect::<String>(),11.5,530.,c.muted).flex_none())
                            .child(row().gap(px(6.)).child(icon("ArrowRight",12.,color))
                                .child(label(to,12.,580.,c.ink).flex_none()))))
                }).collect::<Vec<_>>()
            })).w_full().h(px(height)).track_scroll(&d.scroll);
            body=body.child(div().w_full().rounded(px(7.)).border_1().border_color(rgb(c.line)).overflow_hidden().child(list));
        }
        let status=if self.lib.shared.is_none() {"읽기 전용 서재에서는 이동할 수 없습니다.".into()}
            else {crate::interface::translated!("이동 {}개 · 제외 {}개 · 중복 미결정 {}개",number(count),number(total-count),number(waiting))};
        let mut actions=row().w_full().gap(px(8.)).child(line(status,12.,570.,c.muted)).child(grow())
            .child(button(outline(c).child(label("취소",12.,630.,c.muted)),"move-cancel",c,cx,|s,w,cx|{
                s.menu=Menu::None;s.focus.focus(w,cx);
            }));
        let confirm=chip("FolderInput","이동",c);
        if !d.loading && count>0 && waiting==0 && self.lib.shared.is_some() {
            actions=actions.child(button(confirm,"move-now",c,cx,Self::confirm_moves));
        } else {actions=actions.child(confirm.opacity(0.4));}
        body.child(actions)
    }
}
