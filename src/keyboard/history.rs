//! Recent search commands use the menu buttons without rewriting the input.
use super::*;

impl Desk {
    pub(crate) fn query_field(&self)->&Entity<TextInput> {
        if self.browser.route==Route::Notes && self.notebook.feed {&self.notebook.search}
        else {&self.search}
    }

    fn focus_query(&mut self,index:Option<usize>,w:&mut Window,cx:&mut Context<Self>) {
        let button=index.and_then(|i|self.keys.options().entries.iter()
            .find(|b|b.id==ElementId::named_usize("option",i)));
        if let Some(button)=button {
            button.focus.focus(w,cx);
            self.keys.reveal_focus(w);
        } else {
            self.query_field().focus_handle(cx).focus(w,cx);
        }
        cx.notify();
    }

    pub(crate) fn begin_query_history(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.lib.searches.is_empty() {return;}
        if self.menu==Menu::Search {
            self.focus_query(Some(0),w,cx);
        } else {
            self.start_search(w,cx);
            cx.on_next_frame(w,|s,w,cx| {
                if s.menu==Menu::Search && s.query_field().focus_handle(cx).is_focused(w) {
                    s.focus_query(Some(0),w,cx);
                }
            });
        }
    }

    pub(super) fn query_history_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let key=e.keystroke.key.as_str();
        let m=e.keystroke.modifiers;
        let active=self.keys.options().active(w);
        if m.platform || m.control || m.alt {
            if key=="f" && !m.alt {
                self.focus_query(None,w,cx);
                cx.stop_propagation();
                return true;
            }
            return active.is_some();
        }
        let at=active.and_then(|b| {
            if let ElementId::NamedInteger(name,i)=&b.id && matches!(name.as_ref(),"option"|"remove-search") {
                Some(*i as usize)
            } else {None}
        });
        match key {
            "escape"=>{
                self.menu=Menu::None;
                self.focus_query(None,w,cx);
            }
            "down"|"up" if active.is_some()=>{
                let target=if let Some(i)=at {
                    i.checked_add_signed(if key=="down" {1} else {-1})
                } else {
                    (key=="down").then_some(0)
                };
                self.focus_query(target,w,cx);
            }
            "tab" if active.is_some()=>{
                if m.shift {w.focus_prev(cx);} else {w.focus_next(cx);}
                if self.keys.options().active(w).is_none() {
                    self.focus_query(None,w,cx);
                    self.menu=Menu::None;
                } else {self.keys.reveal_focus(w);}
            }
            _ if active.is_some()=>{}
            _=>return false,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
