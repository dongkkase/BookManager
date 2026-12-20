use super::*;
use crate::work::panel::check;

pub(super) const PATTERNS:[&str;5]=["숫자","Cover / Page","압축명 + 숫자","압축명 + Cover / Page","사용자 정의"];

#[derive(Clone)]
struct DragPage {
    file:usize,
    row:usize,
    text:String,
    c:Colors,
}

impl Render for DragPage {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        outline(self.c).shadow_sm().max_w(px(300.)).child(icon("GripVertical",15.,self.c.muted))
            .child(line(self.text.clone(),12.,660.,self.c.ink))
    }
}

fn cell(width:f32,c:Colors)->Div {
    center().h_full().w(relative(width)).min_w_0().overflow_hidden().px(px(4.)).border_r_1().border_color(rgb(c.line))
}

fn header<const N:usize>(items:[(&'static str,f32);N],c:Colors)->Div {
    row().w_full().h(px(29.)).flex_none().bg(rgb(c.panel)).border_b_1().border_color(rgb(c.line))
        .children(items.map(|(text,width)|cell(width,c).child(line(text,12.,680.,c.ink))))
}

pub(super) fn flag(text:&str,on:bool,c:Colors)->Div {
    row().h(px(28.)).gap(px(3.)).px(px(4.)).rounded(px(6.)).flex_none()
        .when(on,|v|v.bg(rgb(c.tint)))
        .child(check(usize::from(on),1,c)).child(label(crate::interface::tr(text).to_owned(),12.,600.,if on {c.accent} else {c.ink}))
}

fn shell(c:Colors)->Div {
    col().min_h_0().w_full().overflow_hidden().rounded(px(7.)).border_1().border_color(rgb(c.line)).bg(rgb(c.card))
}

impl Desk {
    fn preview_column(&self)->Div {
        let q=&self.work.queues[1];
        let f=q.active.and_then(|n|q.files.get(n));
        let c=self.c;
        let mut left=shell(c).h_full().flex_none().w(px((self.width*0.235).clamp(165.,280.))).p(px(9.)).gap(px(9.));
        for (i,(symbol,text)) in [("BookOpen","표지 미리보기"),("ImageOutline","내부 이미지")].into_iter().enumerate() {
            let preview=&self.work.previews[i];
            let caption=f.and_then(|file|{
                if i==0 {Some(filename(&file.path))}
                else {file.pages.rows.get(file.pages.active).map(|p|file.members[p.member].name.clone())}
            }).unwrap_or_default();
            if i>0 {left=left.child(div().w_full().h(px(2.)).flex_none().bg(rgb(c.line)));}
            let mut frame=center().flex_1().min_h_0().w_full().overflow_hidden();
            if let Some(picture)=&preview.image {
                frame=frame.child(img(picture.clone()).object_fit(ObjectFit::Contain).size_full().rounded(px(4.)));
            } else {
                let hint=if preview.loading {"불러오는 중"} else if f.is_some() {"미리보기 없음"} else {"선택한 항목 없음"};
                frame=frame.child(col().justify_center().items_center().gap(px(7.)).bg(rgb(c.soft)).rounded(px(7.))
                    .w(relative(0.78)).h_full().child(icon(symbol,36.,c.muted)).child(label(hint,12.,550.,c.muted)));
            }
            left=left.child(center().w_full().gap(px(6.)).child(icon(symbol,15.,c.muted)).child(label(text,13.,700.,c.ink)))
                .child(frame).child(center().w_full().h(px(19.)).flex_none().child(line(caption,12.,530.,c.muted)));
        }
        left
    }

    fn rename_options(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let editor=&self.work.rename;
        let opts=&editor.opts;
        let mut bar=row().w_full().h(px(43.)).px(px(9.)).gap(px(6.)).flex_none().bg(rgb(c.panel))
            .border_1().border_color(rgb(c.line)).rounded(px(7.)).overflow_hidden()
            .when(self.width>1030.,|b|b.child(label("이름 패턴",12.,650.,c.ink)))
            .child(button(outline(c).max_w(px(if self.width<920. {132.} else {188.}))
                .child(line(PATTERNS[opts.pattern],12.,640.,c.ink)).child(icon("ChevronDown",14.,c.muted)),
                "rename-pattern",c,cx,|s,w,cx|s.pop(Menu::ArchivePattern,w,cx)));
        if opts.pattern==4 {
            let mut input=outline(c).min_w_0().w(px((self.width*0.13).clamp(90.,180.)));
            if matches!(editor.editing,Some(Edit::Custom(_))) {bar=bar.child(input.child(editor.input.clone()));}
            else {
                input=input.child(line(if opts.custom.is_empty() {"Custom".into()} else {opts.custom.clone()},12.,550.,c.ink));
                bar=bar.child(button(input,"archive-custom",c,cx,|s,w,cx|{
                    let value=s.work.rename.opts.custom.clone();
                    s.start_edit(Edit::Custom(value.clone()),&value,w,cx);
                }));
            }
        }
        let step=|name:&'static str,up:bool|{
            button(center().h_full().w(px(25.)).flex_none().child(icon(name,14.,c.muted)),("rename-step",usize::from(up)),c,cx,move|s,w,cx|{
                let n=&mut s.work.rename.opts.start;
                *n=if up {(*n+1).min(999999)} else {n.saturating_sub(1)};
                s.work.rename.editing=None;
                s.focus.focus(w,cx);
            })
        };
        let mut control=outline(c).gap(px(0.)).px(px(0.)).child(step("Minus",false));
        let center_cell=center().h_full().w(px(58.)).border_x_1().border_color(rgb(c.line)).px(px(3.));
        if matches!(editor.editing,Some(Edit::Start(_))) {
            control=control.child(center_cell.child(editor.input.clone()));
        } else {
            control=control.child(button(center_cell.child(label(opts.start.to_string(),12.,630.,c.ink)),
                "archive-start",c,cx,|s,w,cx|{
                    let n=s.work.rename.opts.start;
                    s.start_edit(Edit::Start(n),&n.to_string(),w,cx);
                }));
        }
        bar.when(self.width>=960. || opts.pattern!=4,|b|b.child(label("시작 번호",12.,650.,c.ink)))
            .child(control.child(step("Plus",true)))
            .child(button(flag("내부 이름 유지",opts.keep,c),"rename-keep",c,cx,|s,_,_|{
                s.work.rename.opts.keep = !s.work.rename.opts.keep;
            })).child(grow())
            .child(button(square("Settings2",c),"rename-settings",c,cx,|s,w,cx|s.pop(Menu::ArchiveSettings,w,cx)))
    }

    fn archive_row(&self,i:usize,cx:&Context<Self>)->Div {
        let q=&self.work.queues[1];
        let f=&q.files[i];
        let selected=q.active==Some(i);
        let c=self.c;
        let opts=&self.work.rename.opts;
        let pages=&f.pages;
        let mut name=cell(0.32,c).justify_start().gap(px(4.))
            .child(button(check(usize::from(f.checked),1,c),("archive-check",i),c,cx,move|s,_,_|s.work.queues[1].toggle(i)))
            .child(line(filename(&f.path),12.,600.,if selected {c.accent} else {c.ink}));
        for badge in [(opts.target(&f.path)!=f.path).then(||opts.format.to_ascii_uppercase()),opts.webp.then(||"WEBP".to_owned())]
            .into_iter().flatten() {
            name=name.child(label(badge,10.,680.,c.accent).px(px(4.)).flex_none().bg(rgb(c.tint)).rounded(px(4.)));
        }
        let option=|strip:bool,on:bool|{
            let width=if strip {0.09} else {0.14};
            cell(width,c).child(button(check(usize::from(on),1,c),("archive-option",i*2+usize::from(strip)),c,cx,move|s,_,_|{
                let v=&mut s.work.queues[1].files[i].pages;
                if strip {v.strip = !v.strip;} else {v.optimize = !v.optimize;}
            }))
        };
        let node=row().h(px(31.)).w_full().border_b_1().border_color(rgb(c.line)).bg(rgb(if selected {c.tint} else {c.card}))
            .child(name)
            .child(cell(0.14,c).child(line(if pages.gaps.is_empty() {"–".into()} else {pages.gaps.clone()},12.,620.,
                if pages.gaps.is_empty() {c.muted} else {c.gold})))
            .child(cell(0.1,c).child(line(number(pages.rows.len()),12.,550.,c.ink)))
            .child(cell(0.12,c).child(line(bytes(f.stamp.size),11.,550.,c.ink)))
            .child(option(false,pages.optimize)).child(option(true,pages.strip))
            .child(cell(0.09,c).child(button(center().size(px(24.)).child(icon("X",14.,c.muted)),("archive-remove",i),c,cx,
                move|s,w,cx|s.remove_source(i,w,cx))));
        div().child(button(node,("archive-row",i),c,cx,move|s,w,cx|s.focus_source(i,w,cx))
            .on_mouse_down(MouseButton::Right,cx.listener(move|s,_,w,cx|{
                cx.stop_propagation();
                s.focus_source(i,w,cx);
                s.pop(Menu::ArchiveSource,w,cx);
            })))
    }

    fn archive_table(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let q=&self.work.queues[1];
        let all=q.checked==q.files.len();
        let batch=|name:&str,strip:bool|{
            let on=q.files.iter().all(|f|if strip {f.pages.strip} else {f.pages.optimize});
            button(flag(name,on,c),("archive-batch",usize::from(strip)),c,cx,move|s,_,_|{
                for f in &mut s.work.queues[1].files {
                    if strip {f.pages.strip = !on;} else {f.pages.optimize = !on;}
                }
                let opts=&mut s.work.rename.opts;
                if strip {opts.strip = !on;} else {opts.optimize = !on;}
            })
        };
        let title=row().w_full().flex_none().h(px(36.)).gap(px(7.)).px(px(7.))
            .child(label("대상 압축 파일",13.,700.,c.ink))
            .child(line(format!("{} / {}",number(q.checked),number(q.files.len())),12.,600.,c.accent))
            .child(grow()).child(batch("이미지 압축",false)).child(batch("EXIF 제거",true));
        let mut head=row().w_full().h(px(29.)).flex_none().bg(rgb(c.panel)).border_b_1().border_color(rgb(c.line))
            .child(cell(0.32,c).justify_start().gap(px(4.))
                .child(button(check(q.checked,q.files.len(),c),"archive-all",c,cx,move|s,_,_|s.work.queues[1].check_all(!all)))
                .child(label("파일명",12.,680.,c.ink)));
        for (name,width) in [("누락 쪽",0.14),("쪽수",0.1),("용량",0.12),("이미지 압축",0.14),("EXIF",0.09),("제외",0.09)] {
            head=head.child(cell(width,c).child(line(name,12.,660.,c.ink)));
        }
        let list=uniform_list("renamer-files",q.files.len(),cx.processor(|s,r:std::ops::Range<usize>,_,cx|{
            r.map(|i|s.archive_row(i,cx)).collect::<Vec<_>>()
        })).track_scroll(&q.scroll).size_full();
        shell(c).flex_1().child(title).child(head).child(div().min_h_0().flex_1().child(list))
    }

    fn page_row(&self,file:usize,i:usize,offset:usize,cx:&Context<Self>)->Div {
        let f=&self.work.queues[1].files[file];
        let pages=&f.pages;
        let item=&pages.rows[i];
        let member=&f.members[item.member];
        let c=self.c;
        let editor=&self.work.rename;
        let selected=pages.active==i;
        let proposed=pages.proposed(i,offset,&f.path,&f.members,&editor.opts);
        let mut name=cell(0.31,c).justify_start();
        if !item.deleted {
            let editing=matches!(&editor.editing,Some(Edit::Page{file:a,row:b,path,..}) if *a==file && *b==i && *path==f.path);
            name=if editing {
                name.border_1().border_color(rgb(c.accent)).bg(rgb(c.card)).child(editor.input.clone())
            } else {
                name.child(button(row().w_full().h_full().px(px(3.)).child(line(proposed,12.,550.,
                    if item.manual.is_some() {c.accent} else {c.ink})),("page-edit",i),c,cx,move|s,w,cx|s.edit_page(i,w,cx)))
            };
        }
        let last=pages.rows.len()-1;
        let mut moves=cell(0.16,c).px(px(0.));
        let width=if self.width>=900. {24.} else {18.};
        for (k,(symbol,to)) in [("ArrowUpToLine",0),("ArrowUp",i.saturating_sub(1)),("ArrowDown",(i+1).min(last)),
            ("ArrowDownToLine",last)].into_iter().enumerate() {
            let node=center().w(px(width)).h(px(25.)).rounded(px(4.)).child(icon(symbol,14.,c.muted));
            if i==to {moves=moves.child(node.opacity(0.35));}
            else {moves=moves.child(button(node,("page-move",i*4+k),c,cx,move|s,w,cx|s.move_page(i,to,w,cx)));}
        }
        let drag=DragPage{file,row:i,text:member.name.clone(),c};
        let row=row().w_full().h(px(31.)).border_b_1().border_color(rgb(c.line))
            .bg(rgb(if selected {c.tint} else {c.card}))
            .child(cell(0.09,c).child(button(check(usize::from(item.deleted),1,c),("ren-delete",i),c,cx,move|s,w,cx|{
                s.work.queues[1].files[file].pages.toggle(i);
                s.focus_page(i,w,cx);
            })))
            .child(cell(0.31,c).justify_start().gap(px(5.)).id(("page-grip",i)).cursor_grab()
                .child(icon("GripVertical",14.,c.muted)).child(line(member.name.clone(),12.,530.,
                    if item.deleted {c.muted} else {c.ink}).when(item.deleted,|n|n.line_through()))
                .on_drag(drag,|info,_,_,cx|cx.new(|_|info.clone())))
            .child(name).child(cell(0.13,c).child(line(bytes(member.size),11.,530.,c.muted))).child(moves);
        div().child(button(row,("rename-page",i),c,cx,move|s,w,cx|s.focus_page(i,w,cx))
            .drag_over::<DragPage>(move|n,_,_,_|n.bg(rgb(c.tint)).border_t_2().border_color(rgb(c.accent)))
            .on_drop(cx.listener(move|s,drag:&DragPage,w,cx|{
                cx.stop_propagation();
                if drag.file==file && s.work.queues[1].active==Some(file) {s.move_page(drag.row,i,w,cx);}
            })))
    }

    fn page_table(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let q=&self.work.queues[1];
        let Some(file)=q.active else {return shell(c).flex_1();};
        let f=&q.files[file];
        let pages=&f.pages;
        let title=row().w_full().flex_none().h(px(36.)).gap(px(7.)).px(px(7.))
            .child(label("내부 파일",13.,700.,c.ink))
            .child(label(crate::interface::page_count(pages.count()),12.,630.,c.accent))
            .when(pages.deleted!=0,|n|n.child(label(crate::interface::translated!("{}쪽 삭제 예정",number(pages.deleted)),12.,660.,c.gold)))
            .child(line(filename(&f.path),12.,530.,c.muted)).child(grow())
            .when(self.width>970.,|n|n.child(icon("GripVertical",14.,c.muted)).child(label("끌어서 순서 변경",11.,520.,c.muted)));
        let head=header([("삭제",0.09),("기존 파일명",0.31),("새 파일명",0.31),("용량",0.13),("순서",0.16)],c);
        let rows=uniform_list(("rename-pages",file),pages.rows.len(),cx.processor(move|s,r:std::ops::Range<usize>,_,cx|{
            let Some(f)=s.work.queues[1].files.get(file) else {return vec![];};
            let mut offset=f.pages.offset(r.start);
            r.map(|i|{
                let row=s.page_row(file,i,offset,cx);
                offset+=usize::from(!f.pages.rows[i].deleted);
                row
            }).collect::<Vec<_>>()
        })).size_full().track_scroll(&q.detail);
        shell(c).flex_1().child(title).child(head).child(div().min_h_0().flex_1().child(rows))
    }

    pub(crate) fn rename_screen(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let q=&self.work.queues[1];
        let state=&self.work.rename;
        let opts=&state.opts;
        let mut right=col().flex_1().min_w_0().h_full().gap(px(6.)).child(self.rename_options(cx));
        if q.files.is_empty() {
            right=right.child(shell(c).flex_1().items_center().justify_center().gap(px(12.))
                .child(icon("FileArchive",42.,c.accent))
                .child(label("내부 파일명을 변경할 압축 파일을 놓으세요.",15.,670.,c.ink))
                .child(line("ZIP · CBZ · RAR · CBR · 7Z · CB7",12.,540.,c.muted))
                .child(button(chip("FolderOpen","폴더에서 선택해 보내기  F2",c),"renamer-browse",c,cx,|s,w,cx|s.return_folder(w,cx))));
        } else {
            right=right.child(self.archive_table(cx)).child(self.page_table(cx));
        }
        let mut summary=format!("{} · {}",crate::interface::tr(if opts.backup {"원본 백업"} else {"백업 안 함"}),
            if opts.format=="none" {crate::interface::tr("형식 유지").to_owned()} else {opts.format.to_ascii_uppercase()});
        if opts.flatten {summary.push(' ');summary.push_str(crate::interface::tr("· 하위 경로 제거"));}
        if opts.webp {summary.push_str(" · WebP");}
        let start=chip("Play",&crate::interface::translated!("변경 시작  {}",number(q.checked)),c);
        right=right.child(row().h(px(35.)).flex_none().w_full().px(px(2.)).gap(px(7.))
            .child(button(row().gap(px(6.)).h(px(29.)).rounded(px(6.)).px(px(6.))
                .child(icon("Settings",14.,c.muted)).child(line(summary,12.,560.,c.muted)),"renamer-format",c,cx,
                |s,w,cx|s.pop(Menu::ArchiveSettings,w,cx))).child(grow())
            .when(state.result.is_some(),|n|n.child(button(outline(c).child(label("작업 결과",12.,600.,c.accent)),
                "renamer-result",c,cx,|s,w,cx|s.pop(Menu::ArchiveDone,w,cx))))
            .when_else(q.checked>0,|n|n.child(button(start,"rename-go",c,cx,|s,w,cx|s.pop(Menu::ArchiveConfirm,w,cx))),
                |n|n.child(chip("Play","변경 시작  0",c).opacity(0.5))));
        col().size_full().min_h_0().bg(rgb(c.bg)).child(self.work_toolbar(1,cx))
            .child(row().w_full().flex_1().min_h_0().px(px(12.)).py(px(9.)).gap(px(6.)).child(self.preview_column()).child(right))
    }
}
