use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn image_caption(&self,w:&Window,cx:&App)->Option<AnyElement> {
        let t=self.studio();
        let current=t.illustration.current.as_ref()?;
        let s=t.session.as_ref()?;
        if !current.matches(s) {return None;}
        let r=s.flow.locate_path(&current.path)?;
        let (bounds, font_size) = t.body.read(cx).caption(r.start)?;
        let field = &t.illustration.fields[0];
        let focused = field.focus_handle(cx).is_focused(w);
        Some(div().flex().flex_row().items_start().absolute().left(bounds.origin.x).top(bounds.origin.y)
            .w(bounds.size.width).h(bounds.size.height).overflow_hidden().px(px(6.)).py(px(3.))
            .text_color(rgb(0x282923)).text_size(font_size).opacity(0.8).border_1().rounded(px(4.))
            .border_color(rgba(if focused { 0x789d87ff } else { 0 }))
            .when(focused, |n| n.bg(rgba(0x789d8710)))
            .child(field.clone()).id("inline-caption")
            .when(!focused, |n| n.hover(|n| n.border_color(rgba(0x789d8740)))).into_any_element())
    }
}
