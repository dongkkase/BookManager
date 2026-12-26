use super::*;

impl Desk {
    pub(in crate::work::tools) fn cover_tool_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let key=e.keystroke.key.as_str();
        let cmd=e.keystroke.modifiers.platform || e.keystroke.modifiers.control;
        if matches!(self.menu,Menu::ArtGroup(_)|Menu::ArtImage(_)|Menu::ArtGallery|Menu::ArtSources|Menu::ArtRemote|Menu::ArtSave|Menu::ArtDone) {
            if key=="escape" && !e.is_held {self.dismiss_tool_menu(w,cx);}
            else if self.menu==Menu::ArtGallery {
                let state=&mut self.work.tools.covers;
                let pages=state.gallery.pages();
                let page=state.gallery.page;
                let index=state.cursor;
                let count=state.gallery.items.len();
                if !state.fetching {
                    match key {
                        "left"|"right"|"up"|"down"=>{
                            let delta=match key {"left"=>-1,"right"=>1,"up"=>-4,_=>4};
                            state.cursor=index.saturating_add_signed(delta).min(count.saturating_sub(1));
                        }
                        "pageup" if page>0=>self.tool_gallery(page-1,w,cx),
                        "pagedown" if page+1<pages=>self.tool_gallery(page+1,w,cx),
                        "enter" if !e.is_held=>self.gallery_choice(index,w,cx),
                        _=>()
                    }
                }
            } else if key=="enter" && !e.is_held {
                match self.menu {
                    Menu::ArtGroup(g)=>self.remove_tool_group(g,w,cx),
                    Menu::ArtRemote=>self.accept_remote_cover(w,cx),
                    Menu::ArtSave=>self.save_tool_art(w,cx),
                    _=>self.dismiss_tool_menu(w,cx),
                }
            }
        } else if self.menu==Menu::None {
            let q=&self.work.queues[SLOT];
            let editor=&self.work.tools.covers;
            let active=q.active.unwrap_or(0);
            let next=q.files.len().saturating_sub(1);
            if editor.picker.focus_handle(cx).is_focused(w) {
                if editor.picker.read(cx).marked_range.is_some() {return true;}
                if key=="escape" {self.focus.focus(w,cx);}
                else if key=="enter" && !e.is_held {self.begin_art_search(1,w,cx);}
                else {return true;}
            } else {
                match key {
                    "v" if cmd && !e.is_held=>self.tool_paste(w,cx),
                    "s" if cmd && !e.is_held=>self.art_confirm(w,cx),
                    "home"|"end"|"up"|"down"|"pageup"|"pagedown"=>{
                        let i=match key {
                            "home"=>0,"end"=>next,"up"=>active.saturating_sub(1),"down"=>(active+1).min(next),
                            "pageup"=>active.saturating_sub(7),_=>(active+7).min(next)
                        };
                        self.tool_select_file(i,true,w,cx);
                    }
                    "escape" if !e.is_held=>self.tool_back(w,cx),
                    "space" if e.is_held=>(),
                    _=>return false,
                }
            }
        } else {return false;}
        cx.stop_propagation();
        cx.notify();
        true
    }
}
