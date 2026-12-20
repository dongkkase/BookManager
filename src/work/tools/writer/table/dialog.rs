use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn table_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let k=&e.keystroke;
        let m=&self.studio().matrix;
        if m.composing(cx) {return true;}
        let typing=m.fields.iter().any(|f|f.focus_handle(cx).is_focused(w));
        let edit=self.studio().dialog==Dialog::Table(true);
        let (r,c)=m.active;
        if !typing && !edit && matches!(k.key.as_str(),"up"|"down"|"left"|"right") {
            let at=match k.key.as_str() {
                "up"=>(r.saturating_sub(1).max(1),c),"down"=>((r+1).min(8),c),
                "left"=>(r,c.saturating_sub(1).max(1)),_=>(r,(c+1).min(8)),
            };
            let m=&mut self.studio_mut().matrix;
            m.hover=None;m.active=at;
            m.fill(&[at.0.to_string(),at.1.to_string()],w,cx);
        } else if k.key=="enter" && !e.is_held {
            if edit {self.edit_table(Operation::Style,w,cx);}
            else {self.add_table(None,w,cx);}
        } else if k.key=="tab" {
            let count=if edit {7} else {2};
            let n=m.fields.iter().position(|f|f.focus_handle(cx).is_focused(w)).unwrap_or(count);
            let i=if k.modifiers.shift {(n+count)%(count+1)} else {(n+1)%(count+1)};
            if i==count {self.focus.focus(w,cx);} else {m.fields[i].focus_handle(cx).focus(w,cx);}
        } else {return false;}
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(in crate::work::tools::writer) fn table_dialog(&self,edit:bool,cx:&Context<Self>)->Div {
        let m=&self.studio().matrix;
        let c=self.c;
        let field=|i:usize,label:&'static str,width:f32|{
            col().gap(px(6.)).w(px(width)).child(muted(label,c)).child(outline(c).w_full().child(m.fields[i].clone()))
        };
        let mut form=col().w_full().p(px(12.)).gap(px(13.));
        let mut bottom=row().w_full().gap(px(7.)).child(grow()).child(button(toggle(false,"취소",c),"table-close",c,cx,Self::close_writer_prompt));
        let title=|s:&str|label(s.to_owned(),13.,650.,c.ink);
        if !edit {
            let highlight=m.hover.unwrap_or(m.active);
            let mut grid=col().gap(px(4.));
            for row_index in 1..=8 {
                let mut line=row().gap(px(4.));
                for column in 1..=8 {
                    let on=row_index<=highlight.0 && column<=highlight.1;
                    let pos=(row_index,column);
                    let tile=div().size(px(23.)).rounded(px(4.)).border_1()
                        .border_color(rgb(if on {c.good} else {c.line})).bg(rgb(if on {mix(c.good,c.card,0.81)} else {c.soft}));
                    line=line.child(click(tile,("table-grid",row_index*10+column),cx,move|s,w,cx|s.add_table(Some(pos),w,cx))
                        .on_hover(cx.listener(move|s,hover,_,cx|{
                            let m=&mut s.studio_mut().matrix;
                            if *hover {m.hover=Some(pos);} else if m.hover==Some(pos) {m.hover=None;}
                            cx.notify();
                        })));
                }
                grid=grid.child(line);
            }
            let valid=m.num(0,cx).is_ok_and(|n|n<=30) && m.num(1,cx).is_ok_and(|n|n<=20);
            let size=col().w(px(190.)).gap(px(14.))
                .child(title(&crate::interface::translated!("{}행 × {}열",highlight.0,highlight.1)))
                .child(row().gap(px(8.)).child(field(0,"행 1~30",83.)).child(field(1,"열 1~20",83.)))
                .child(button(toggle(m.header,if m.header {"✓ 첫 행을 머리글로"} else {"첫 행을 머리글로"},c),
                    "table-header",c,cx,|s,_,_|s.studio_mut().matrix.header= !s.studio().matrix.header))
                .child(muted(if valid {"방향키로 크기를 정한 뒤 Enter를 누르세요. Tab으로 숫자 입력과 격자를 오갑니다."}
                    else {"행과 열의 범위를 확인하세요."},c));
            form=form.child(row().gap(px(25.)).items_start().child(grid).child(size));
            bottom=bottom.child(button(toggle(true,"표 삽입",c).when(!valid,|d|d.opacity(0.4)),"insert-matrix",c,cx,|s,w,cx|s.add_table(None,w,cx)));
        } else if let Some(active)=&m.layout {
            let action=|i:usize,name:&str,op:Operation|{
                button(toggle(false,name.to_owned(),c),("grid-action",i),c,cx,move|s,w,cx|s.edit_table(op.clone(),w,cx))
            };
            let mut tools=col().gap(px(7.)).w_full();
            for (i,names) in [["위에 행 추가","아래에 행 추가","행 삭제","머리글 행"],["왼쪽 열 추가","오른쪽 열 추가","열 삭제","머리글 열"]].into_iter().enumerate() {
                let column=i==1;
                tools=tools.child(row().gap(px(6.)).w_full().flex_wrap()
                    .child(action(i*4,names[0],Operation::Action(Action::Insert{column,after:false})))
                    .child(action(i*4+1,names[1],Operation::Action(Action::Insert{column,after:true})))
                    .child(action(i*4+2,names[2],Operation::Action(Action::Delete{column})))
                    .child(action(i*4+3,names[3],Operation::Header(!column))));
            }
            let mut style=row().gap(px(6.));
            for (i,(id,name)) in [("top","위"),("middle","가운데"),("bottom","아래")].into_iter().enumerate() {
                style=style.child(button(toggle(m.align==id,name,c),("vertical-cell",i),c,cx,move|s,_,_|s.studio_mut().matrix.align=id));
            }
            form=form.child(title(&crate::interface::translated!("셀 범위   ·   {}행 × {}열",active.grid.rows,active.grid.columns)))
                .child(row().gap(px(11.)).child(field(0,"시작 행",85.)).child(field(1,"시작 열",85.))
                    .child(label("→",14.,610.,c.muted)).child(field(2,"끝 행",85.)).child(field(3,"끝 열",85.)))
                .child(tools)
                .child(row().gap(px(6.)).child(action(8,"셀 병합",Operation::Action(Action::Merge)))
                    .child(action(9,"셀 분할",Operation::Action(Action::Split))).child(action(10,"머리글 셀",Operation::Action(Action::Header))))
                .child(row().gap(px(12.)).child(field(4,"배경색 HEX",122.)).child(field(5,"안쪽 여백 0~32",115.))
                    .child(col().gap(px(6.)).child(muted("세로 정렬",c)).child(style)))
                .child(row().gap(px(9.)).items_end().child(field(6,"시작 열 너비 (px)",126.))
                    .child(action(11,"열 너비 적용",Operation::Resize)).child(muted("비우면 너비 자동",c)));
            bottom=row().w_full().gap(px(8.)).child(action(12,"표 삭제",Operation::Action(Action::Remove))).child(grow())
                .child(button(toggle(false,"닫기",c),"edit-matrix-close",c,cx,Self::close_writer_prompt))
                .child(button(toggle(true,"셀 서식 적용",c),"apply-matrix",c,cx,|s,w,cx|s.edit_table(Operation::Style,w,cx)));
        }
        form.child(bottom)
    }
}
