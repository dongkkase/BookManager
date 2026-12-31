use super::*;
use leaf::epub::BUNDLED;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Menu {
    pub open:bool,
    pub loading:bool,
    pub system:Option<Vec<String>>,
    pub items:Vec<(String,bool)>,
    pub focused: Option<usize>,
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
    fn build(&mut self,book:&[String]) {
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
        self.edges.clear();
        self.edges.push(0.);
        let mut y = 0.;
        for (_, heading) in &self.items {
            y += if *heading { 25. } else { 35. };
            self.edges.push(y);
        }
    }

    // Scrolling a virtual list must not unmount the active button. Keep
    // both tab stops around it even when a group heading intervenes.
    pub(super) fn rows(&self) -> Vec<usize> {
        let count = self.items.len();
        let y = -f32::from(self.scroll.offset().y);
        let start = self.edges.partition_point(|&end| end <= y).saturating_sub(3);
        let end = self.edges.partition_point(|&end| end < y + 360.) + 2;
        let mut rows: Vec<_> = (start..end.min(count)).collect();
        rows.extend(0..count.min(2));
        rows.extend(count.saturating_sub(1)..count);
        if let Some(i) = self.focused.filter(|&i| i < count) {
            rows.extend(i.saturating_sub(2)..(i + 3).min(count));
        }
        rows.sort_unstable();
        rows.dedup();
        rows
    }
}

impl Reader {
    pub(super) fn active_font(&self)->&str {
        if !self.prefs.text.font_family.is_empty() {&self.prefs.text.font_family}
        else if !self.prefs.sans {"명조"}
        else {self.families.first().map_or(BUNDLED[0],String::as_str)}
    }

    pub(super) fn toggle_fonts(&mut self,cx:&mut Context<Self>) {
        self.typefaces.focused = None;
        self.typefaces.open = !self.typefaces.open;
        if !self.typefaces.open {return;}
        self.typefaces.scroll = ScrollHandle::new();
        self.typefaces.build(&self.families);
        if self.typefaces.system.is_some() || self.typefaces.loading {return;}
        self.typefaces.loading=true;
        let task=cx.background_spawn(async {leaf::epub::installed_families()});
        cx.spawn(async move |view,cx|{
            let mut names = task.await;
            order_system_fonts(&mut names);
            let _=view.update(cx,|s,cx|{
                s.typefaces.loading=false;
                s.typefaces.system=Some(names);
                s.typefaces.build(&s.families);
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
        menu.build(&["Original".into(),"Jua".into()]);
        assert_eq!(menu.items.iter().filter(|(_,header)|!*header).count(),6);
        let names: Vec<_> = menu.items.iter().filter(|(_, header)| !header).map(|(s, _)| s.as_str()).collect();
        assert_eq!(&names[..3], ["Original", "Jua", "Noto Sans KR"]);
    }

    #[test]
    fn huge_font_list_keeps_the_tab_neighbours_and_both_ends() {
        let mut menu = Menu {
            system: Some((0..10000).map(|i| format!("Family {i}")).collect()),
            focused: Some(7000),
            ..Default::default()
        };
        menu.build(&[]);
        let rows = menu.rows();
        assert!(rows.len() < 24);
        assert!(rows.windows(2).all(|w| w[0] < w[1]));
        assert!(rows.contains(&1) && rows.contains(&(menu.items.len() - 1)));
        assert!((6998..=7002).all(|i| rows.contains(&i)));
    }
}
