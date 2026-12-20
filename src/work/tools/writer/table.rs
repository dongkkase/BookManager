use super::*;
use crate::writer::table::{self,Action,Selection,Rect};
mod dialog;

pub(super) struct Matrix {
    pub fields:[Entity<TextInput>;7],
    pub header:bool,
    pub active:(usize,usize),
    pub hover:Option<(usize,usize)>,
    pub align:&'static str,
    pub layout:Option<Selection>,
}

impl Matrix {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let fields=["행","열","끝 행","끝 열","기본값","6","자동"].map(|hint|{
            let v=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&v,|_,_,cx|cx.notify()).detach();
            v
        });
        Self{fields,header:true,active:(3,3),hover:None,align:"top",layout:None}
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

    fn edit(&self,command:Operation,cx:&App)->Result<(Selection,Action)> {
        let mut sel=self.selection(cx)?;
        let action=match command {
            Operation::Action(a)=>a,
            Operation::Header(row)=>{
                header(&mut sel,row)?
            }
            Operation::Style=>{
                let background=if self.value(4,cx).is_empty() {None} else {
                    Some(typography::color::hex(self.value(4,cx)).context("배경색은 3자리 또는 6자리 HEX로 입력하세요.")?)
                };
                let padding=self.value(5,cx).parse().context("안쪽 여백을 0~32 사이로 입력하세요.")?;
                Action::Style{align:self.align,padding,background}
            }
            Operation::Resize=>Action::Width(sel.area.left,if self.value(6,cx).is_empty() {0} else {self.num(6,cx)?}),
        };
        Ok((sel,action))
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
pub(super) enum Operation {Action(Action),Header(bool),Style,Resize}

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
            let Rect{top,left,bottom,right}=selected.area;
            let Some(cell)=selected.grid.locate(top,left) else {return;};
            let n=&cell.node;
            m.align=match n.attr("verticalAlign") {"bottom"=>"bottom","middle"=>"middle",_=>"top"};
            let width=selected.grid.widths[left];
            m.fill(&[(top+1).to_string(),(left+1).to_string(),(bottom+1).to_string(),(right+1).to_string(),
                n.attr("backgroundColor").into(),n.attrs["cellPadding"].as_u64().unwrap_or(6).to_string(),
                if width==0 {String::new()} else {width.to_string()}],w,cx);
            m.layout=Some(selected);
        } else {
            m.active=(3,3);m.header=true;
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
                _=>bail!("표 편집 창에서 세부 항목을 입력하세요."),
            };
            let at=selection.change(&mut root,&s.flow,action)?;
            s.edited(root,at..at)
        });
    }

    pub(super) fn edit_table(&mut self,command:Operation,w:&mut Window,cx:&mut Context<Self>) {
        let edit=self.studio().matrix.edit(command,cx);
        self.writer_edit(w,cx,move|s,_|{
            let (selection,action)=edit?;
            let mut root=s.current().content.clone();
            let at=selection.change(&mut root,&s.flow,action)?;
            s.edited(root,at..at)
        });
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
