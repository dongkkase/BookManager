//! Settings read from a private copy of legacy2 Local Storage. New display
//! preferences belong to the GPUI workspace and do not open Chromium for writing.
use super::*;

pub(crate) const COUNT:&str="bookmanager.folderSidebar.libraryVisibleCount";
pub(crate) const FIELDS:&str="bookmanager.folderSidebar.libraryDisplayFields";
pub(crate) const COLLAPSED:&str="bookmanager.folderSidebar.collapsedSections";
const LIMITS:[usize;5]=[5,8,12,20,0];

#[derive(Clone,Copy,Serialize,Deserialize,PartialEq,Eq,Debug)]
#[serde(default)]
pub(crate) struct Libraries {
    pub count:usize,
    pub info:[bool;3],
}

impl Default for Libraries {
    fn default()->Self {Self{count:5,info:[true;3]}}
}

impl Libraries {
    pub(crate) fn imported(count:Value,fields:Value)->Self {
        let n=count.as_u64().or_else(||count.as_str()?.parse().ok())
            .and_then(|i|usize::try_from(i).ok()).unwrap_or(5);
        Self {
            count:if LIMITS.contains(&n) {n} else {5},
            info:["folders","files","updatedAt"].map(|key|fields[key]!=false),
        }
    }

    fn limit(&self)->usize {
        if self.count==0 {usize::MAX} else if LIMITS.contains(&self.count) {self.count} else {5}
    }

    pub(crate) fn height(&self)->f32 {
        if self.info.contains(&true) {interface::row_height(interface::row_height(39.))}
        else {interface::row_height(30.)}
    }

    pub(crate) fn max_height(&self, rows: &[LibraryRow]) -> f32 {
        if rows.is_empty() { return interface::row_height(28.); }
        rows.iter().take(self.limit()).map(|r| {
            self.height() + if r.header { group_height() } else { 0. }
        }).sum()
    }
}

pub(crate) fn group_height() -> f32 { interface::row_height(22.) }

pub(crate) struct LibraryRow {
    pub slot: usize,
    pub id: usize,
    pub header: bool,
}

// Keep the registry slot for status and actions. Only the presentation order changes.
pub(crate) fn grouped_roots(lib: &Library) -> Vec<LibraryRow> {
    let mut order = std::collections::HashMap::new();
    let mut groups = Vec::<Vec<LibraryRow>>::new();
    for (slot, &id) in lib.roots.iter().enumerate() {
        let name = lib.folders[id].group.as_str();
        let index = *order.entry(name).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        let group = &mut groups[index];
        group.push(LibraryRow { slot, id, header: group.is_empty() && !name.is_empty() });
    }
    groups.into_iter().flatten().collect()
}

pub(crate) fn sections(value:Value)->[bool;3] {
    ["reading","libraries","folders"].map(|name|value[name]!=true)
}

impl Desk {
    pub(crate) fn library_display(&self)->Libraries {
        self.workspace.library_display.unwrap_or(self.lib.library_display)
    }

    pub(crate) fn update_library_display(&mut self,i:usize,cx:&mut Context<Self>) {
        let mut settings=self.library_display();
        if let Some(&count)=LIMITS.get(i) {settings.count=count;}
        else if let Some(value)=settings.info.get_mut(i-LIMITS.len()) {*value= !*value;}
        else {return;}
        self.workspace.library_display=Some(settings);
        self.workspace.changed=true;
        self.libs_scroll.set_offset(point(px(0.),px(0.)));
        cx.notify();
    }

    pub(crate) fn display_options_height(&self) -> Pixels {
        let rows = LIMITS.len() as f32 * interface::row_height(28.)
            + self.library_display().info.len() as f32 * interface::row_height(30.);
        px(rows + 10. + 9.)
    }

    pub(crate) fn display_options(&self,cx:&Context<Self>)->Div {
        let settings=self.library_display();
        let c=self.c;
        let mut body = col().w_full().flex_none();
        for (i, &count) in LIMITS.iter().enumerate() {
            let on = settings.count == count;
            let text = if count == 0 { interface::tr("모두 표시").to_owned() }
                else { interface::translated!("{}개 항목 표시", number(count)) };
            let option = row().w_full().h(px(interface::row_height(28.))).flex_none().px(px(20.)).gap(px(8.))
                .child(center().w(px(14.)).when(on, |n| n.child(icon("Check", 13., c.accent))))
                .child(line(text, 12., 400., if on { c.accent } else { c.ink }));
            body = body.child(click(option, ("library-option", i), cx, move |s, w, cx| {
                s.update_library_display(i, cx);
                s.menu = Menu::None;
                s.focus.focus(w, cx);
            }).hover(move |n| n.bg(rgb(c.tint))));
            keyboard::checked(on);
        }
        body = body.child(hairline(c.line).my(px(4.)));
        for (field, title) in ["폴더 수 표시", "파일 수 표시", "업데이트 날짜 표시"].into_iter().enumerate() {
            let i = field + LIMITS.len();
            let option = self.field_toggle(interface::tr(title), ENTRIES.len() + field, settings.info[field]).w_full().flex_none().px(px(20.));
            body = body.child(click(option, ("library-option", i), cx, move |s, _, cx| {
                s.update_library_display(i, cx);
            }).hover(move |n| n.bg(rgb(c.tint))));
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::{Libraries, Library, group_height, grouped_roots, interface};

    #[test]
    fn display_groups_keep_first_appearance_order_and_original_targets() {
        let mut lib = Library::empty();
        for (i, group) in ["", "Reading", "", "Study", "Reading", "Study"].into_iter().enumerate() {
            let name = format!("Shelf {i}");
            let root = lib.add_folder(name.clone(), name.into(), group.to_owned(), None);
            lib.add_folder("Child".into(), "child".into(), String::new(), Some(root));
        }
        let rows = grouped_roots(&lib);
        assert_eq!(rows.iter().map(|r| (r.slot, r.id, r.header)).collect::<Vec<_>>(), [
            (0, 0, false), (2, 4, false), (1, 2, true), (4, 8, false), (3, 6, true), (5, 10, false),
        ]);
        let settings = Libraries::default();
        assert_eq!(settings.max_height(&rows), 5. * settings.height() + 2. * group_height());
        assert_eq!(settings.max_height(&[]), interface::row_height(28.));
        assert_eq!(lib.roots, [0, 2, 4, 6, 8, 10]);
    }
}
