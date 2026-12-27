use super::*;
use crate::writer::table::{self,Action,Selection};
mod dialog;
mod picker;

pub(super) struct Matrix {
    pub fields:[Entity<TextInput>;4],
    pub header:bool,
    grid: FocusHandle,
    pub hover:Option<(usize,usize)>,
    pub layout:Option<Selection>,
}

impl Matrix {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let fields=["행","열","끝 행","끝 열"].map(|hint|{
            let v=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&v,|_,_,cx|cx.notify()).detach();
            v
        });
        Self{fields,header:true,grid:cx.focus_handle().tab_stop(true),hover:None,layout:None}
    }

    fn value<'a>(&'a self,i:usize,cx:&'a App)->&'a str {self.fields[i].read(cx).content.trim()}
    fn num(&self,i:usize,cx:&App)->Result<usize> {
        self.value(i,cx).parse::<usize>().ok().filter(|n|*n>0).context("1 이상의 정수를 입력하세요.")
    }
    pub fn composing(&self,cx:&App)->bool {self.fields.iter().any(|f|f.read(cx).marked_range.is_some())}

    fn selection(&self,cx:&App)->Result<Selection> {
        let mut sel=self.layout.clone().context("표 안의 셀을 선택하세요.")?;
        let p=|i|->Result<_>{Ok((self.num(i,cx)?-1,self.num(i+1,cx)?-1))};
        sel.area=sel.grid.extent(p(0)?,p(2)?)?;
        Ok(sel)
    }

    fn fill(&mut self,values:&[String],w:&mut Window,cx:&mut Context<Desk>) {
        for (field,value) in self.fields.iter().zip(values) {field.update(cx,|v,cx|v.set(value,w,cx));}
    }
}

fn header(sel:&mut Selection,row:bool)->Result<Action> {
    let (start,end)=if row {((sel.area.top,0),(sel.area.bottom,sel.grid.columns-1))}
        else {((0,sel.area.left),(sel.grid.rows-1,sel.area.right))};
    sel.area=sel.grid.extent(start,end)?;
    Ok(Action::Header)
}

#[derive(Clone)]
pub(super) enum Operation {Action(Action),Header(bool)}

impl Session {
    pub(super) fn resize_column(&mut self,at:usize,col:usize,width:usize)->Result<()> {
        let mut root=self.current().content.clone();
        let table=self.flow.table(&root,&(at..at))?;
        let at=table.change(&mut root,&self.flow,Action::Width(col,width))?;
        self.edited(root,at..at)
    }
}

impl Desk {
    pub(super) fn writer_table(&mut self,edit:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        let m=&mut t.matrix;
        m.layout=None;
        m.hover=None;
        if edit {
            let selected=match s.flow.table(&s.current().content,&t.body.read(cx).range()) {
                Ok(value)=>value,
                Err(e)=>{self.message(e.to_string(),cx);return;}
            };
            m.fill(&["1".into(), "1".into(), "1".into(), selected.grid.columns.min(2).to_string()], w, cx);
            m.layout=Some(selected);
        } else {
            m.header=true;
            m.fill(&["3".into(),"3".into()],w,cx);
        }
        self.writer_prompt(Dialog::Table(edit),w,cx);
    }

    pub(super) fn add_table(&mut self,exact:Option<(usize,usize)>,w:&mut Window,cx:&mut Context<Self>) {
        let m=&self.studio().matrix;
        let size=exact.map_or_else(||m.num(0,cx).and_then(|r|Ok((r,m.num(1,cx)?))),Ok);
        let header=m.header;
        self.writer_edit(w,cx,move|s,r|{
            let (rows,columns)=size?;
            let table=table::create(rows,columns,header)?;
            s.place(r.start,vec![table])
        });
    }

    pub(super) fn direct_table(&mut self,op:Operation,w:&mut Window,cx:&mut Context<Self>) {
        self.writer_edit(w,cx,move|s,range|{
            let mut root=s.current().content.clone();
            let mut selection=s.flow.table(&root,&range)?;
            let action=match op {
                Operation::Header(row)=>header(&mut selection,row)?,
                Operation::Action(action)=>action,
            };
            let at=selection.change(&mut root,&s.flow,action)?;
            s.edited(root,at..at)
        });
    }

    pub(super) fn select_table_cells(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio();
        let Some(s) = &t.session else { return; };
        let Ok(range) = t.matrix.selection(cx).and_then(|cells| cells.text_range(&s.flow)) else { return; };
        self.dismiss_tool_menu(w, cx);
        let t = self.studio_mut();
        t.toolbar.take();
        t.body.update(cx, |m, cx| m.show(range, false, w, cx));
        t.body.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(super) fn cell_tab(&mut self,back:bool,w:&mut Window,cx:&mut Context<Self>)->bool {
        let t=self.studio();
        let Some(s)=&t.session else {return false;};
        let range=t.body.read(cx).range();
        let node=s.flow.row(range.start);
        let root=&s.current().content;
        let Some(depth)=table::parent(root,&node.path) else {return false;};
        if node.node.kind=="codeBlock" || (depth+1..node.path.len()).any(|d|root.at(&node.path[..d]).is_some_and(|v|v.kind=="listItem")) {
            return false;
        }
        let mut next=root.clone();
        match s.flow.table(root,&range).and_then(|table|table.tab(&mut next,&s.flow,back)) {
            Ok(Some(at)) if Arc::ptr_eq(&next,root)=>t.body.update(cx,|m,cx|m.show(at..at,false,w,cx)),
            Ok(Some(at))=>self.writer_edit(w,cx,|s,_|s.edited(next,at..at)),
            Ok(None)=>w.focus_prev(cx),
            Err(e)=>self.message(e.to_string(),cx),
        }
        true
    }
}
