use super::*;
use crate::{style::square,work::panel::check};
use tree::HEIGHT;

fn tail(path:&Path,width:f32)->String {
    let text=path.to_string_lossy();
    let mut left=width.max(44.);
    for (i,c) in text.char_indices().rev() {
        left-=if c.is_ascii() {7.2} else {12.5};
        if left<12. && i>0 {return format!("…{}",&text[i..]);}
    }
    text.into_owned()
}

fn cell(c:Colors,index:usize)->Div {
    let node=row().h_full().overflow_hidden().min_w_0().border_r_1().border_color(rgb(c.line)).px(px(7.)).gap(px(5.));
    match index {
        0|1=>node.flex_1(),
        _=>node.w(px([64.,84.,60.][index-2])).flex_none().justify_center(),
    }
}

fn control(c:Colors)->Div {
    outline(c).px(px(6.)).h(px(26.)).gap(px(3.))
        .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation())
}

fn box_button(c:Colors,name:&'static str)->Div {
    square(name,c).size(px(23.)).on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation())
}

impl Desk {
    fn organizer_group(&self,g:usize,pinned:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let tree=&self.work.organizer.layout;
        let group=&tree.groups[g];
        let q=&self.work.queues[0];
        let first=&q.files[group.files[0]];
        let checked=group.files.iter().filter(|&&i|q.files[i].checked).count();
        let mixed=group.files.iter().any(|&i|q.files[i].org.target!=first.org.target);
        let size=group.files.iter().map(|&i|q.files[i].stamp.size as f64).sum::<f64>()/1048576.;
        let collapsed=tree.collapsed.contains(&group.id);
        let i=group.start;
        let id=g*2+usize::from(pinned);
        let dest=if mixed {crate::interface::tr("여러 경로").to_string()} else {tail(&first.org.target,(self.width-208.)/2.-if self.width>=865. {158.} else {110.})};
        let title=if group.title.is_empty() {filename(&first.path)} else {group.title.clone()};
        let mut path=cell(c,1).gap(px(3.))
            .child(button(control(c).flex_1().min_w_0().overflow_hidden().justify_start().child(icon("Folder",14.,c.muted))
                .child(line(dest,12.,570.,if mixed {c.gold} else {c.ink})),("org-dir",id),c,cx,move|s,w,cx|s.organizer_dir(Some(g),None,w,cx)))
            .child(button(control(c).child(label("일괄",11.,610.,c.ink)).child(icon("ChevronDown",12.,c.muted)),
                ("org-batch",id),c,cx,move|s,w,cx|s.organizer_rule_menu(Some(g),w,cx)));
        if self.width>=865. {
            for (search,name) in [(false,"Copy"),(true,"Search")] {
                let btn=box_button(c,name);
                if mixed {path=path.child(btn.opacity(0.4));}
                else {path=path.child(button(btn,("org-dir-op",2*id+usize::from(search)),c,cx,move|s,_,cx|s.organizer_clip(g,search,cx)));}
            }
        }
        row().w_full().h(px(HEIGHT)).flex_none().bg(rgb(if tree.selected.contains(&i) {c.tint} else {c.panel}))
            .border_b_1().border_color(rgb(c.line)).cursor_pointer()
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,w,cx|{
                let m=e.modifiers;
                s.organizer_highlight(i,m.shift,m.platform || m.control,w,cx);
                if e.click_count==2 {s.work.organizer.layout.expand(Some(g),collapsed);}
            }))
            .child(cell(c,0)
                .child(button(check(checked,group.files.len(),c).on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation()),
                    ("org-group",id),c,cx,move|s,_,_|s.organizer_select_group(g)))
                .child(button(box_button(c,if collapsed {"ChevronRight"} else {"ChevronDown"}),("org-expand",id),c,cx,
                    move|s,_,_|s.work.organizer.layout.expand(Some(g),collapsed)))
                .child(icon("Archive",16.,c.accent))
                .child(line(title,13.,680.,if tree.active==i {c.accent} else {c.ink}))
                .when(group.files.len()>1,|n|n.child(label(crate::interface::translated!("{}개",number(group.files.len())),11.,620.,c.muted))))
            .child(path)
            .child(cell(c,2).child(label(number(group.count),12.,640.,c.ink)))
            .child(cell(c,3).child(line(format!("{size:.1} MB"),11.5,590.,c.ink)))
            .child(cell(c,4).child(button(box_button(c,"X"),("org-remove",id),c,cx,move|s,_,cx|s.organizer_remove(Some(g),cx))))
    }

    fn organizer_row(&self,index:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.organizer;
        let tree=&state.layout;
        let Some(&info)=tree.rows.get(index) else {return div().h(px(HEIGHT));};
        let Some((i,j))=info.at else {return self.organizer_group(info.group,false,cx);};
        let file=&self.work.queues[0].files[i];
        let volume=&file.org.volumes[j];
        let output=state.outputs.get(&(i,j));
        let conflict=output.is_some_and(|v|v.conflict);
        let proposed=output.map_or_else(||format!("{}.{}",volume.name,volume.extension(&self.work.rename.opts.format)),
            |v|filename(&v.path));
        let source=filename(&file.path);
        let selected=tree.selected.contains(&index);
        let detail=if volume.original=="Root_Files" {source} else {format!("{source}  /  {}",volume.original)};
        let mut name=cell(c,0).pl(px(34.));
        if tree.groups[info.group].files.len()>1 {
            name=name.child(button(check(usize::from(file.checked),1,c)
                .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation()),("org-file",index),c,cx,move|s,_,_|s.work.queues[0].toggle(i)));
        }
        let type_icon=if volume.nested.is_some() {"FileArchive"} else {"FolderOpen"};
        row().w_full().h(px(HEIGHT)).flex_none().bg(rgb(if selected {c.tint} else {c.card})).cursor_pointer()
            .when(!selected,|d|d.hover(move|n|n.bg(rgb(c.hover))))
            .border_b_1().border_color(rgb(c.line))
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,w,cx|s.organizer_start(index,e,w,cx)))
            .child(name.child(icon(type_icon,15.,if selected {c.accent} else {c.muted})).child(line(detail,12.,540.,c.ink)))
            .child(cell(c,1).when(conflict,|n|n.child(icon("AlertCircle",15.,c.gold)))
                .child(line(proposed,12.5,600.,if conflict {c.gold} else if file.checked {c.accent} else {c.muted}).flex_1())
                .child(button(box_button(c,"Folder"),("org-subdir",index),c,cx,move|s,w,cx|s.organizer_dir(None,Some(i),w,cx))))
            .child(cell(c,2).child(line(if volume.pages>0 {crate::interface::page_count(volume.pages)} else {crate::interface::tr("압축").into()},11.5,510.,c.muted)))
            .child(cell(c,3).child(line(if conflict {"중복 조정"} else if !file.checked {"제외"} else {""},11.5,600.,if conflict {c.gold} else {c.muted})))
            .child(cell(c,4).child(button(box_button(c,"FilePenLine"),("org-edit",index),c,cx,move|s,w,cx|{
                if !s.work.organizer.layout.selected.contains(&index) {s.organizer_highlight(index,false,false,w,cx);}
                s.organizer_names(w,cx);
            })))
    }

    pub(crate) fn organizer_screen(&self,body:Div,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.organizer;
        let tree=&state.layout;
        let q=&self.work.queues[0];
        let expand=!tree.collapsed.is_empty();
        let toolbar=row().w_full().h(px(48.)).flex_none().px(px(14.)).gap(px(7.)).border_b_1().border_color(rgb(c.line))
            .child(button(outline(c).child(icon("ListTree",15.,c.accent))
                .child(label(if expand {"전체 펼치기"} else {"전체 접기"},12.,610.,c.ink)),"org-expand-all",c,cx,
                move|s,_,_|s.work.organizer.layout.expand(None,expand)))
            .child(button(outline(c).child(icon("Folder",15.,c.muted)).child(label("저장 경로",12.,610.,c.ink)),"org-paths",c,cx,
                |s,w,cx|s.organizer_dir(None,None,w,cx)))
            .child(button(outline(c).child(icon("FilePenLine",15.,c.muted)).child(label("일괄 설정",12.,610.,c.ink))
                .child(icon("ChevronDown",13.,c.muted)),"org-rules",c,cx,|s,w,cx|s.organizer_rule_menu(None,w,cx)))
            .when(self.width>965.,|n|n.child(button(outline(c).child(label("이름 변경  ⇧R",12.,610.,c.ink)),
                "org-names",c,cx,Self::organizer_names)))
            .child(grow()).child(line(crate::interface::translated!("{}개 그룹  ·  원본 {}개",number(tree.groups.len()),number(q.files.len())),12.,590.,c.muted));
        let mut head=row().w_full().h(px(33.)).flex_none().bg(rgb(c.panel)).border_b_1().border_color(rgb(c.line));
        for (i,name) in ["파일 및 폴더명","저장 경로 / 출력 파일명","수량","용량","제외"].into_iter().enumerate() {
            head=head.child(cell(c,i).child(line(name,12.,660.,c.ink)));
        }
        let list=uniform_list("organizer-tree",tree.rows.len(),cx.processor(|s,r:std::ops::Range<usize>,_,cx|{
            r.map(|i|s.organizer_row(i,cx)).collect::<Vec<_>>()
        })).track_scroll(&q.scroll).size_full().on_scroll(cx.listener(|_,_,_,cx|cx.notify()));
        let mut view=div().relative().w_full().min_h_0().flex_1().overflow_hidden().child(list);
        let offset=-f32::from(q.scroll.0.borrow().base_handle.offset().y);
        let index=(offset/HEIGHT) as usize;
        if let Some(row)=tree.rows.get(index) && !tree.collapsed.contains(&tree.groups[row.group].id)
            && offset>HEIGHT*tree.groups[row.group].start as f32 {
            let end=tree.groups.get(row.group+1).map_or(tree.rows.len(),|g|g.start);
            let top=(end as f32*HEIGHT-offset-HEIGHT).min(0.);
            view=view.child(div().absolute().left_0().right_0().top(px(top)).occlude().shadow_sm()
                .child(self.organizer_group(row.group,true,cx)));
        }
        view=view.when_some(self.organizer_area(),|v,area|v.child(area));
        let opts=&self.work.rename.opts;
        let txt=if let Some(e)=&state.error {crate::interface::tr(e).to_owned()} else if state.waiting() {crate::interface::tr("저장 경로 확인 중…").into()}
            else if q.checked==0 {crate::interface::tr("작업할 파일을 체크하세요.").into()}
            else {crate::interface::translated!("출력 {}개  ·  이름 중복 {}개  ·  {}",number(state.outputs.len()),number(state.conflicts),
                crate::interface::tr(if opts.backup {"원본 백업"} else {"원본 교체"}))};
        let foot=row().w_full().h(px(51.)).flex_none().gap(px(9.)).px(px(16.)).bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line))
            .child(line(txt,12.5,620.,if state.conflicts>0 || state.error.is_some() {c.gold} else {c.muted}).flex_1())
            .child(button(outline(c).child(icon("Settings",15.,c.muted)).child(label(
                if opts.format=="none" {crate::interface::tr("기존 형식").into()} else {opts.format.to_uppercase()},12.,630.,c.ink)),
                "org-settings",c,cx,|s,w,cx|s.pop(Menu::ArchiveSettings,w,cx)))
            .child(button(chip("Play","압축 평탄화 실행",c).when(!state.ready(),|n|n.opacity(0.55)),
                "org-run",c,cx,Self::confirm_organizer));
        body.child(toolbar).child(head).child(view).child(foot)
    }
}
