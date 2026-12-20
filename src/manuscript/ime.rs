use super::*;

impl EntityInputHandler for Manuscript {
    fn text_for_range(&mut self,range:Range<usize>,actual:&mut Option<Range<usize>>,_:&mut Window,_:&mut Context<Self>)->Option<String> {
        let range=self.doc.bytes(range);
        actual.replace(self.doc.utf16(range.start)..self.doc.utf16(range.end));
        Some(self.text().byte_slice(range).to_string())
    }
    fn selected_text_range(&mut self,_:bool,_:&mut Window,_:&mut Context<Self>)->Option<UTF16Selection> {
        let range=self.range();
        Some(UTF16Selection{range:self.doc.utf16(range.start)..self.doc.utf16(range.end),reversed:self.doc.selection().reversed()})
    }
    fn set_selected_text_range(&mut self,range:Range<usize>,w:&mut Window,cx:&mut Context<Self>) {
        let r=self.doc.bytes(range);
        self.doc.select(r.start,r.end);
        self.moved(false,w,cx);
    }
    fn text_length_utf16(&mut self,_:&mut Window,_:&mut Context<Self>)->Option<usize> {Some(self.text().len_utf16_cu())}
    fn marked_text_range(&self,_:&mut Window,_:&mut Context<Self>)->Option<Range<usize>> {
        self.doc.marked.as_ref().map(|r|self.doc.utf16(r.start)..self.doc.utf16(r.end))
    }
    fn unmark_text(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.doc.marked.take().is_some() {
            w.notify_text_input_changed(&self.focus);
            cx.emit(Signal::Committed);
            cx.notify();
        }
    }
    fn replace_text_in_range(&mut self,range:Option<Range<usize>>,value:&str,w:&mut Window,cx:&mut Context<Self>) {
        if self.locked {return;}
        let target=range.map(|r|self.doc.bytes(r)).or_else(||self.doc.marked.clone()).unwrap_or_else(||self.range());
        let mods=w.modifiers();
        if !self.composing() && !mods.control && !mods.platform && !mods.alt && !target.is_empty()
            && target==self.range() && value.chars().count()==1 && let Some(pair)=value.chars().next().and_then(pair) {
            self.wrap(pair,false,w,cx);
            return;
        }
        let text=value.replace("\r\n","\n").replace('\r',"\n");
        if let Some(edit)=self.doc.replace(target,&text) {self.changed(edit,w,cx);}
        else if !value.is_empty() {cx.emit(Signal::Limit);}
    }
    fn replace_and_mark_text_in_range(&mut self,range:Option<Range<usize>>,value:&str,selected:Option<Range<usize>>,w:&mut Window,cx:&mut Context<Self>) {
        if self.locked {return;}
        let target=range.map(|r|self.doc.bytes(r)).or_else(||self.doc.marked.clone()).unwrap_or_else(||self.range());
        let start=target.start;
        let Some(edit)=self.doc.replace(target,value) else {if !value.is_empty() {cx.emit(Signal::Limit);}return;};
        if !value.is_empty() {self.doc.marked=Some(start..start+value.len());}
        if let Some(selected)=selected {
            let offset=self.doc.utf16(start);
            let len=value.encode_utf16().count();
            let r=self.doc.bytes(offset+selected.start.min(len)..offset+selected.end.min(len));
            self.doc.select(r.start,r.end);
        }
        self.changed(edit,w,cx);
    }
    fn bounds_for_range(&mut self,range:Range<usize>,_:Bounds<Pixels>,_:&mut Window,_:&mut Context<Self>)->Option<Bounds<Pixels>> {
        self.layout.bounds_for(self.doc.bytes(range))
    }
    fn selection_bounds_for_range(&mut self,range:Range<usize>,_:Bounds<Pixels>,_:&mut Window,_:&mut Context<Self>)->Vec<Bounds<Pixels>> {
        self.layout.bounds_for(self.doc.bytes(range)).into_iter().collect()
    }
    fn character_index_for_point(&mut self,p:Point<Pixels>,_:&mut Window,_:&mut Context<Self>)->Option<usize> {
        Some(self.doc.utf16(self.layout.hit(p)))
    }
}
