use super::*;

impl Desk {
    pub(crate) fn exercise_control(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) -> Option<Keystroke> {
        assert!(self.automated && self.lib.shared.is_none() && self.lib.snapshot.is_none());
        if let Some(name)=op.strip_prefix("focus-") {
            assert!(matches!(name,"filters"|"groups"|"sort"|"more"|"actions"|"detail-more"|"detail-info"|
                "search-go"|"view-options"|"panel"|"menu"|"genres"|"new-list"|"choose-path"|"path-folders"));
            let button=self.keys.groups.iter().flat_map(|g|&g.entries).find(|b|b.name()==name).expect("control");
            button.focus.focus(w,cx);
            return None;
        }
        if op=="book" {
            self.detail=true;
            let ix=self.browser.entries.iter().position(|entry|matches!(entry,Entry::Book(_))).unwrap();
            self.choose(ix,false,false,w,cx);
            return None;
        }
        if op=="target" {
            self.pop(Menu::Target,w,cx);
            return None;
        }
        assert!(matches!(op,"tab"|"shift-tab"|"enter"|"space"|"down"|"up"|"left"|"right"|
            "escape"|"home"|"end"|"f1"|"f2"|"f3"|"backspace"));
        Some(Keystroke::parse_with_os(op,if cfg!(target_os="macos"){OperatingSystem::Mac}else{OperatingSystem::Windows}).unwrap())
    }

    pub(crate) fn control_probe(&self,w:&Window,cx:&App) -> serde_json::Value {
        let current=self.keys.active(w);
        let options=self.keys.options();
        let visible=options.entries.iter().filter(|b|b.present()).collect::<Vec<_>>();
        let viewport=self.keys.scroll.bounds();
        let in_view=options.active(w).and_then(|b|b.bounds.get()).is_some_and(|r|
            r.top()>=viewport.top()-px(1.) && r.bottom()<=viewport.bottom()+px(1.));
        let menu=match self.menu {
            Menu::Format=>"format",Menu::None=>"none",Menu::Group=>"group",Menu::Filter=>"filter",Menu::Sort=>"sort",
            Menu::More=>"more",Menu::Context(_)=>"context",Menu::Book(_)=>"book",Menu::Target=>"target",
            Menu::SendTo(_)=>"send",Menu::Columns=>"columns",Menu::Genres=>"genres",Menu::GoTo=>"path",
            Menu::NewCollection=>"new",Menu::EditBook(_)=>"edit",_=>"other",
        };
        serde_json::json!({
            "hint":self.control_hint(w).is_some(),"menu":menu, "control":current.map(Button::name), "count":visible.len(),
            "cursor":visible.iter().position(|b|b.focus.is_focused(w)),
            "checked":visible.iter().position(|b|b.checked),
            "inView":in_view,"scroll":f32::from(-self.keys.scroll.offset().y),
            "main":self.focus.is_focused(w), "search":self.search.focus_handle(cx).is_focused(w),
            "selection":self.browser.selection.indices.len(),"tab":self.work.folder(),
        })
    }
}
