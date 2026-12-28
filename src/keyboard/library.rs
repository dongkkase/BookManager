//! Dispatch the same keystroke only to the currently active source.
use super::*;

fn catalog(route:Route) -> bool {
    matches!(route,Route::Dashboard | Route::Notes | Route::Authors | Route::Author(_))
}

fn file_command(key:&str,command:bool,shift:bool) -> bool {
    matches!(key,"f1"|"f2"|"f3"|"delete"|"backspace"|"1"|"2"|"3")
        || (command && matches!(key,"a"|"i"|"z")) || (shift && key=="r")
}

impl Desk {
    pub(crate) fn library_shortcut(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        if !self.work.folder() || !matches!(self.menu,Menu::None|Menu::Search) || event.prefer_character_input {
            return false;
        }
        let stroke=&event.keystroke;
        let m=stroke.modifiers;
        let key=stroke.key.as_str();
        let primary=(m.control || m.platform) && !m.alt;
        if primary && !m.shift && key=="l" {
            if !event.is_held && self.splash.is_none() && !self.pending && !self.lifting() && self.drag.is_none() {
                self.focus_location(w, cx);
            }
            cx.stop_propagation();
            return true;
        }
        if self.menu==Menu::Search {return self.query_history_key(event,w,cx);}
        if self.search.focus_handle(cx).is_focused(w) || self.jump.focus_handle(cx).is_focused(w) {
            return false;
        }
        if self.browser.route==Route::Notes && self.notebook.feed && self.notebook.search.focus_handle(cx).is_focused(w) {
            return false;
        }
        let source=self.browser.route;
        let locked=catalog(source) && file_command(key,primary,m.shift);
        let repeated=event.is_held && (file_command(key,primary,m.shift) || key=="f5" || (primary && key=="f"));
        if locked || repeated {
            cx.stop_propagation();
            return true;
        }
        false
    }

    pub(crate) fn enter_result(&mut self, item:Entry,w:&mut Window,cx:&mut Context<Self>) {
        if let Entry::Book(id)=item && self.gap(item).is_none() && !catalog(self.browser.route) {
            if let Some(path)=self.lib.path(id) {
                self.reveal_book(path,w,cx);
            }
        } else {
            self.show_entry(item,w,cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{catalog,file_command,Route};
    #[test]
    fn catalog_file_shortcuts_leave_find_and_refresh_available() {
        for route in [Route::Dashboard,Route::Authors,Route::Author(0),Route::Notes] {
            assert!(catalog(route));
        }
        for route in [Route::All,Route::Folder(0),Route::Collections,Route::Collection(0),Route::Recent] {
            assert!(!catalog(route));
        }
        for key in ["f1","f2","f3","delete","backspace","1","2","3"] {
            assert!(file_command(key,false,false));
        }
        assert!(file_command("r",false,true));
        for key in ["a","i","z"] {assert!(file_command(key,true,false));}
        for key in ["f","l","f5"] {assert!(!file_command(key,true,false));}
    }
}
