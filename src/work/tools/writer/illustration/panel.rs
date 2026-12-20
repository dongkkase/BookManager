use super::*;
use crate::work::panel::check;

impl Desk {
    pub(in crate::work::tools::writer) fn picture_controls(&self,n:&Node,short:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut line=row().gap(px(4.)).flex_wrap();
        let wrap=n.attr("textWrap");
        for (index,(side,title)) in [("left","왼쪽"),("center","가운데"),("right","오른쪽"),("left","글 왼쪽"),("right","글 오른쪽")].into_iter().enumerate() {
            let on=if index<3 {n.attr("align")==side && matches!(wrap,""|"none")} else {wrap==side};
            line=line.child(button(toggle(on,title,c),(if short {"float-img"} else {"opt-img"},index),c,cx,
                move|s,w,cx|s.image_setting(if index<3 {Change::Align(side)} else {Change::Wrap(side)},w,cx)));
        }
        line.child(button(toggle(true,"이미지 편집",c),if short {"float-pixels"} else {"edit-pixels"},c,cx,Self::edit_illustration))
    }

    pub(in crate::work::tools::writer) fn picture_details(&self,node:&Node,cx:&Context<Self>)->Div {
        let c=self.c;
        let f=&self.studio().illustration;
        let fixed=node.attr("widthUnit")=="px";
        let decorative=node.attrs["decorative"]==true;
        let mut size=row().w_full().gap(px(5.)).child(outline(c).flex_1().min_w_0().child(f.fields[2].clone()));
        for (i,unit) in ["%","px"].into_iter().enumerate() {
            size=size.child(button(toggle(fixed==(i==1),unit,c),("image-unit",i),c,cx,move|d,w,cx|d.image_setting(Change::Unit(i==1),w,cx)));
        }
        let mut out=col().gap(px(7.)).w_full().child(self.picture_controls(node,false,cx))
            .child(label("본문 표시 너비",12.,610.,c.muted)).child(size)
            .child(muted(if matches!(node.attr("textWrap"),"left"|"right") {"글 배치는 본문 너비의 50%까지입니다."} else if fixed {"1~8,192px · 본문 너비 이내에 표시"} else {"1~100% · 그림 모서리를 끌어 조절"},c))
            .child(button(row().gap(px(6.)).w_full().h(px(26.)).child(check(usize::from(decorative),1,c))
                .child(label("장식용 그림",12.5,570.,c.ink)),"image-decor",c,cx,move|s,w,cx|s.image_setting(Change::Decorative(!decorative),w,cx)));
        if !decorative {out=out.child(label("대체 텍스트",12.,610.,c.muted)).child(outline(c).w_full().child(f.fields[1].clone()));}
        if !f.error.is_empty() {out=out.child(muted(crate::interface::tr(&f.error).to_owned(),c));}
        out.child(hairline(c.line))
    }

    pub(in crate::work::tools::writer) fn image_caption(&self,cx:&App)->Option<Div> {
        let t=self.studio();
        let current=t.illustration.current.as_ref()?;
        let s=t.session.as_ref()?;
        if !current.matches(s) {return None;}
        let r=s.flow.locate_path(&current.path)?;
        let bounds=t.body.read(cx).caption(r.start)?;
        let c=self.c;
        Some(row().absolute().left(bounds.origin.x).top(bounds.origin.y).w(bounds.size.width).h(bounds.size.height)
            .border_1().rounded(px(4.)).border_color(rgb(c.line)).bg(rgb(c.card)).px(px(5.)).child(t.illustration.fields[0].clone()))
    }
}
