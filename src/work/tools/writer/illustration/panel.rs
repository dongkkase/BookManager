use super::*;

impl Desk {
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
