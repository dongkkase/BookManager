use super::*;
use leaf::epub::BUNDLED;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Menu {
    pub open:bool,
    pub loading:bool,
    pub system:Option<Vec<String>>,
    pub items:Vec<(String,bool)>,
    pub cursor:usize,
    pub keyboard:bool,
    pub scroll: ScrollHandle,
    pub edges: Vec<f32>,
}

fn order_system_fonts(names: &mut [String]) {
    let locale = crate::interface::collation::current();
    names.sort_by(|a, b| locale.lexical.compare(a, b));
    // The macOS viewer falls back to this group if the font profiler times out.
    // Keep its installed entries first without hiding other available families.
    #[cfg(target_os = "macos")]
    {
        const COMMON: [&str; 6] = ["Apple SD Gothic Neo", "Arial", "Helvetica Neue", "Hiragino Sans", "Menlo", "SF Pro Text"];
        names.sort_by_key(|name| !COMMON.contains(&name.as_str()));
    }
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
        self.edges.clear();
        self.edges.push(0.);
        let mut y = 0.;
        for (_, heading) in &self.items {
            y += if *heading { 25. } else { 35. };
            self.edges.push(y);
        }
    }

    pub(super) fn visible(&self) -> std::ops::Range<usize> {
        let y = -f32::from(self.scroll.offset().y);
        let start = self.edges.partition_point(|&end| end <= y).saturating_sub(3);
        let end = self.edges.partition_point(|&end| end < y + 360.) + 2;
        start..end.min(self.items.len())
    }

    fn advance(&mut self,next:bool) {
        let mut i=self.cursor;
        while let Some(n)=i.checked_add_signed(if next {1}else{-1}) && let Some((_,header))=self.items.get(n) {
            i=n;
            if !header {
                self.cursor=i;
                let from = -f32::from(self.scroll.offset().y);
                let available = (f32::from(self.scroll.bounds().size.height) - 10.).max(35.);
                let to = (self.edges[i + 1] - available).max(from).min(self.edges[i]);
                self.scroll.set_offset(point(px(0.), px(-to)));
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
        self.typefaces.keyboard = false;
        self.typefaces.open = !self.typefaces.open;
        if !self.typefaces.open {return;}
        self.typefaces.scroll = ScrollHandle::new();
        let active=self.active_font().to_string();
        self.typefaces.build(&self.families,&active);
        if self.typefaces.system.is_some() || self.typefaces.loading {return;}
        self.typefaces.loading=true;
        let task=cx.background_spawn(async {leaf::epub::installed_families()});
        cx.spawn(async move |view,cx|{
            let mut names = task.await;
            order_system_fonts(&mut names);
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
            "escape"=>self.action(Action::Dismiss,w,cx),
            "enter"=>self.action(Action::Typeface(self.typefaces.cursor),w,cx),
            "up"|"down"=>{
                if let Some(("typeface", _)) = self.controls.current(w)
                    && let Some(index) = self.controls.index(w) {
                    self.typefaces.cursor = index;
                }
                self.typefaces.keyboard = true;
                self.typefaces.advance(key=="down");
                w.focus(&self.focus,cx);
            }
            _=>return false,
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[test]
    fn common_families_only_appear_when_available() {
        let mut names = ["Zebra", "Menlo", "Arial", "Academy Engraved LET", "Apple SD Gothic Neo"].map(String::from);
        order_system_fonts(&mut names);
        assert_eq!(names, ["Apple SD Gothic Neo", "Arial", "Menlo", "Academy Engraved LET", "Zebra"]);
    }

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
