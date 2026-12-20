use super::*;
use gpui::{ScrollStrategy,UniformListScrollHandle};
use leaf::epub::BUNDLED;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Menu {
    pub open:bool,
    pub loading:bool,
    pub system:Option<Vec<String>>,
    pub items:Vec<(String,bool)>,
    pub cursor:usize,
    pub scroll:UniformListScrollHandle,
}

impl Menu {
    fn build(&mut self,book:&[String],active:&str) {
        self.items.clear();
        let mut seen=HashSet::new();
        let mut group=|label:&str,names:&[String]|{
            let first=self.items.len();
            for name in names {
                if !seen.insert(name.to_lowercase()) {continue;}
                if self.items.len()==first {self.items.push((label.to_string(),true));}
                self.items.push((name.clone(),false));
            }
        };
        group("EPUB 폰트",book);
        group("프로그램 제공 폰트",&BUNDLED.map(str::to_string));
        if let Some(names)=&self.system {group("시스템 폰트",names);}
        self.cursor=self.items.iter().position(|(s,header)|!*header && s.eq_ignore_ascii_case(active)).unwrap_or(1);
        self.scroll.scroll_to_item(self.cursor,ScrollStrategy::Nearest);
    }

    fn advance(&mut self,next:bool) {
        let mut i=self.cursor;
        while let Some(n)=i.checked_add_signed(if next {1}else{-1}) && let Some((_,header))=self.items.get(n) {
            i=n;
            if !header {
                self.cursor=i;
                self.scroll.scroll_to_item(i,ScrollStrategy::Nearest);
                break;
            }
        }
    }
}

impl Reader {
    pub(super) fn active_font(&self)->&str {
        if !self.prefs.text.font_family.is_empty() {&self.prefs.text.font_family}
        else if !self.prefs.sans {"명조"}
        else {self.families.first().map_or(BUNDLED[0],String::as_str)}
    }

    pub(super) fn toggle_fonts(&mut self,cx:&mut Context<Self>) {
        self.typefaces.open = !self.typefaces.open;
        if !self.typefaces.open {return;}
        let active=self.active_font().to_string();
        self.typefaces.build(&self.families,&active);
        if self.typefaces.system.is_some() || self.typefaces.loading {return;}
        self.typefaces.loading=true;
        let task=cx.background_spawn(async {leaf::epub::installed_families()});
        cx.spawn(async move |view,cx|{
            let names=task.await;
            let _=view.update(cx,|s,cx|{
                s.typefaces.loading=false;
                s.typefaces.system=Some(names);
                let active=s.active_font().to_string();
                s.typefaces.build(&s.families,&active);
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn pick_font(&mut self,index:usize)->bool {
        let Some((name,false))=self.typefaces.items.get(index) else {return false;};
        self.prefs.text.font_family=name.clone();
        self.prefs.sans=true;
        true
    }

    pub(super) fn font_key(&mut self,key:&str,w:&mut Window,cx:&mut Context<Self>)->bool {
        use super::input::Action;
        match key {
            "escape"=>self.action(Action::Fonts,w,cx),
            "enter"=>self.action(Action::Typeface(self.typefaces.cursor),w,cx),
            "up"|"down"=>self.typefaces.advance(key=="down"),
            _=>return false,
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_skip_repeated_families_and_headers() {
        let mut menu=Menu{system:Some(vec!["Other".into(),"JUA".into()]),..Default::default()};
        menu.build(&["Original".into(),"Jua".into()],"jua");
        assert_eq!(menu.items.iter().filter(|(_,header)|!*header).count(),6);
        assert_eq!(menu.cursor,2);
        menu.advance(true);
        assert_eq!(menu.items[menu.cursor].0,"Noto Sans KR");
        menu.advance(false);
        assert_eq!(menu.cursor,2);
    }
}
