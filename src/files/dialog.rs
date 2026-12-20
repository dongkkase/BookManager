use super::*;
use preview::State;

fn field(input:&Entity<TextInput>,c:Colors)->Div {
    row().h(px(35.)).min_w_0().flex_1().px(px(10.)).rounded(px(7.))
        .border_1().border_color(rgb(c.edge)).bg(rgb(c.card)).child(input.clone())
}

fn flag(name:&'static str,on:bool,c:Colors)->Div {
    outline(c).when(on,|n|n.bg(rgb(c.tint)).border_color(rgb(c.accent)))
        .child(icon(if on {"Check"} else {"Square"},13.,if on {c.accent} else {c.muted}))
        .child(label(name,12.,610.,if on {c.accent} else {c.ink}))
}

impl Desk {
    pub fn rename_size(&self)->(&'static str,f32,bool,f32) {
        let title=if self.files.undo.is_some() {"최근 변경 취소"}
            else if !self.files.drafts.is_empty() {"출력 예정 이름 변경"}
            else if self.files.multi() {"일괄 이름 변경"}
            else if self.files.sources.first().and_then(|s|s.version.as_ref()).is_some_and(|v|v.folder) {"폴더 이름 변경"}
            else {"이름 바꾸기"};
        if self.files.multi() || self.files.undo.is_some() {
            (title,888f32.min(self.width-42.),true,650.)
        } else {(title,504.,true,295.)}
    }

    pub(super) fn regex_toggle(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let previous=self.files.current(cx);
        let (old,new)=if previous.regex {
            if let Some((old,new,converted,replace))=&self.files.original
                && previous.old==*converted && previous.new==*replace {
                (old.clone(),new.clone())
            } else {
                let mut n=0;
                let pattern=regex::Regex::new(r"\(\.\*\??\)|\(\\d\+\)").unwrap();
                let old=pattern.replace_all(&previous.old,|_:&regex::Captures|{
                    n+=1;
                    format!("%{n}")
                }).into_owned();
                let new=regex::Regex::new(r"\\([0-9]+)").unwrap().replace_all(&previous.new,"%$1").into_owned();
                (old,new)
            }
        } else {
            let (old,new)=previous.as_regex();
            self.files.original=Some((previous.old,previous.new,old.clone(),new.clone()));
            (old,new)
        };
        self.files.mode.regex = !previous.regex;
        self.files.inputs[0].update(cx,|t,cx|t.set(&old,w,cx));
        self.files.inputs[1].update(cx,|t,cx|t.set(&new,w,cx));
        self.preview_names(cx);
    }

    fn rename_rules(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let mode=&self.files.mode;
        let mut options=row().w_full().gap(px(7.))
            .child(button(flag("정규식",mode.regex,c),"name-regex",c,cx,Self::regex_toggle))
            .child(button(flag("대소문자 구분",mode.case,c),"name-case",c,cx,|s,_,cx|{
                s.files.mode.case = !s.files.mode.case;
                s.preview_names(cx);
            }));
        if self.files.sources.first().is_some_and(|f|!f.parent().is_empty()) {
            options=options.child(button(outline(c).child(icon("Folder",14.,c.muted))
                .child(label("폴더명 사용",12.,590.,c.ink)),"name-parent",c,cx,|s,w,cx|{
                    let pattern=s.files.current(cx).use_parent(&s.files.sources[0].parent());
                    s.files.inputs[1].update(cx,|t,cx|t.set(&pattern,w,cx));
                    s.preview_names(cx);
                }));
        }
        options=options.child(grow()).child(line(if mode.regex {r"그룹은 \1, \2 … 로 넣으세요."}
            else {"%1, %2 … 는 이름에서 달라지는 부분입니다."},11.5,520.,c.muted));
        let mut rules=col().w_full().gap(px(8.)).child(options);
        for (i,name) in ["기존 형식","바꿀 형식"].into_iter().enumerate() {
            rules=rules.child(row().w_full().gap(px(9.))
                .child(label(name,12.5,620.,c.ink).w(px(68.))).child(field(&self.files.inputs[i],c)));
        }
        let mut seq=row().w_full().gap(px(6.))
            .child(button(flag("숫자 채우기",mode.pad,c),"name-pad",c,cx,|s,_,cx|{
                s.files.mode.pad = !s.files.mode.pad;s.preview_names(cx);
            }))
            .child(button(outline(c).child(label(crate::interface::translated!("{}자리",mode.digits),12.,600.,c.ink)),
                "name-digits",c,cx,|s,_,cx|{
                    s.files.mode.digits=s.files.mode.digits%4+1;s.files.mode.pad=true;s.preview_names(cx);
                }))
            .child(rule(c.edge,20.).mx(px(6.)))
            .child(button(flag("순번 추가",mode.sequence,c),"name-seq",c,cx,|s,_,cx|{
                s.files.mode.sequence = !s.files.mode.sequence;s.preview_names(cx);
            }));
        if mode.sequence {
            seq=seq.child(label("시작",12.,550.,c.muted).ml(px(5.)))
                .child(row().w(px(76.)).child(field(&self.files.inputs[2],c)))
                .child(button(outline(c).child(label(crate::interface::translated!("{}자리",mode.width),12.,600.,c.ink)),
                    "name-width",c,cx,|s,_,cx|{
                        s.files.mode.width=s.files.mode.width%4+1;s.preview_names(cx);
                    }))
                .child(button(outline(c).child(label(if mode.before {"이름 앞"} else {"이름 뒤"},12.,600.,c.ink)),
                    "name-before",c,cx,|s,_,cx|{
                        s.files.mode.before = !s.files.mode.before;s.preview_names(cx);
                    }));
        }
        rules.child(seq)
    }

    fn rename_table(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let dialog=&self.files;
        let undo=dialog.undo.is_some();
        let height=(self.height-if undo {320.} else {440.}).clamp(98.,if undo {342.} else {259.});
        let widths=dialog.widths;
        let height=height.min((dialog.sources.len().max(3)*33) as f32);
        let width=(widths[0]+widths[1]+330.).max(self.rename_size().1-44.);
        let mut header=row().flex_none().w_full().h(px(32.)).bg(rgb(c.soft)).px(px(9.));
        for (slot,name) in ["이전 이름","새 이름"].into_iter().enumerate() {
            let w=widths[slot];
            header=header.child(label(name,12.,630.,c.muted).w(px(w-10.)).flex_none())
                .child(center().w(px(10.)).h_full().id(("rename-adjust",slot)).cursor_col_resize()
                    .child(rule(c.edge,16.)).on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,_,cx|{
                        cx.stop_propagation();
                        if e.click_count>1 {
                            let longest=if slot==0 {s.files.sources.iter().map(|r|r.old.chars().count()).max()}
                                else {s.files.preview.rows.iter().map(|r|r.next.chars().count()).max()};
                            s.files.resize(slot,longest.unwrap_or_default() as f32*10.+22.);
                        } else {s.drag=Some(Drag::RenameWidth(slot,f32::from(e.position.x),w));}
                        cx.notify();
                    })));
        }
        header=header.child(label("상태",12.,630.,c.muted).w(px(88.))).child(label("경로",12.,630.,c.muted));
        let table=uniform_list("rename-list",dialog.sources.len(),cx.processor(move |s,range:std::ops::Range<usize>,_,_|{
            let data=&s.files;
            range.filter_map(|i|{
                let source=data.sources.get(i)?;
                let result=data.preview.rows.get(i);
                let state=result.map_or(State::Same,|r|r.state);
                let color=if data.pending || result.is_none() {c.muted}
                    else {match state {State::Ready=>c.good,State::Same=>c.muted,_=>0xd95b3d}};
                let status=if data.pending {"확인 중"} else if result.is_none() {"—"} else {state.text()};
                let next=result.map_or("",|r|r.next.as_str());
                let path=if undo {data.preview.changes.get(i).map(|v|&v.to).unwrap_or(&source.path)} else {&source.path};
                let path=path.parent().unwrap_or(path).to_string_lossy().nfc().collect::<String>();
                Some(row().w_full().h(px(33.)).px(px(9.)).border_t_1().border_color(rgb(c.line))
                    .child(line(source.old.clone(),12.,510.,c.ink).w(px(widths[0])).pr(px(9.)).flex_none())
                    .child(line(next.to_owned(),12.,590.,if state==State::Ready {c.accent} else {c.ink})
                        .w(px(widths[1])).pr(px(9.)).flex_none())
                    .child(label(status,11.5,610.,color).w(px(88.)).flex_none())
                    .child(row().id(("rename-full-path",i)).min_w_0().flex_1().overflow_x_scroll()
                        .child(label(path,11.5,480.,c.muted).whitespace_nowrap().flex_none())))
            }).collect::<Vec<_>>()
        })).w_full().h(px(height)).track_scroll(&dialog.scroll);
        col().w_full().flex_none().rounded(px(8.)).border_1().border_color(rgb(c.line)).overflow_hidden()
            .child(div().id("rename-horizontal").w_full().overflow_x_scroll().child(
                col().w(px(width)).flex_none().child(header).child(table)))
    }

    pub fn rename_view(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.files;
        let undo=d.undo.is_some();
        let count=d.ready();
        let mut body=col().p(px(11.)).gap(px(13.)).w_full().flex_none();
        if d.multi() || undo {
            body=if undo {
                body.child(label("최근에 변경한 파일과 연결된 서재 기록의 경로를 되돌립니다.",12.5,560.,c.ink))
            } else {body.child(self.rename_rules(cx))};
            body=body.child(self.rename_table(cx));
        } else if let Some(file)=d.sources.first() {
            body=body.child(line(file.old.clone(),13.,620.,c.ink))
                .child(row().id("rename-single-path").w_full().overflow_x_scroll()
                    .child(label(file.path.to_string_lossy().nfc().collect::<String>(),12.,540.,c.muted).whitespace_nowrap().flex_none()))
                .child(row().gap(px(8.)).child(label("새 이름",12.,600.,c.ink)).child(field(&d.inputs[1],c)));
        }
        let problem=d.preview.rows.iter().filter(|r|!matches!(r.state,State::Same|State::Ready)).count();
        let summary=if d.pending {"미리보기를 갱신하고 있습니다…".into()}
            else if let Some(error)=&d.error {error.clone()}
            else if !d.multi() && !undo && problem>0 {
                crate::interface::translated!("{} · 경로와 파일명을 확인하세요.",d.preview.rows[0].state.text())
            } else if !d.drafts.is_empty() {crate::interface::translated!("출력 예정 이름만 변경  ·  변경 {}개  ·  제외 {}개",number(count),number(problem))}
            else if self.lib.shared.is_none() {"읽기 전용 서재에서는 미리보기만 할 수 있습니다.".into()}
            else if d.multi() {
                crate::interface::translated!("총 {}개  ·  변경 {}개  ·  변경 없음 {}개  ·  제외 {}개",number(d.sources.len()),number(count),
                    number(d.sources.len().saturating_sub(count+problem)),number(problem))
            } else if count==0 {"변경된 이름이 없습니다.".into()}
            else {"실제 파일과 공유 서재의 경로가 함께 바뀝니다.".into()};
        let mut actions=row().w_full().gap(px(7.))
            .child(line(summary,12.,550.,if d.error.is_some() || problem>0 {0xd95b3d} else {c.muted}).flex_1().min_w_0())
            .child(button(outline(c).child(label("취소",12.,600.,c.muted)),"name-cancel",c,cx,|s,w,cx|{
                s.menu=Menu::None;s.focus.focus(w,cx);
            }));
        let apply=chip(if undo {"RotateCcw"} else {"Check"},
            &if undo {crate::interface::translated!("{}개 되돌리기",number(count))} else if d.multi() {crate::interface::translated!("{}개 변경",number(count))}
            else {"변경".into()},c);
        if !d.pending && count>0 && (self.lib.shared.is_some() || !d.drafts.is_empty()) {
            actions=actions.child(button(apply,"name-apply",c,cx,Self::change_names));
        } else {actions=actions.child(apply.opacity(0.45));}
        body.child(actions)
    }
}
