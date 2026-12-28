//! Settings read from a private copy of legacy2 Local Storage. New display
//! preferences belong to the GPUI workspace and do not open Chromium for writing.
use super::*;

pub(crate) const COUNT:&str="bookmanager.folderSidebar.libraryVisibleCount";
pub(crate) const FIELDS:&str="bookmanager.folderSidebar.libraryDisplayFields";
pub(crate) const COLLAPSED:&str="bookmanager.folderSidebar.collapsedSections";
pub(super) const LIMITS:[usize;5]=[5,8,12,20,0];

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

    pub(crate) fn limit(&self)->usize {
        if self.count==0 {usize::MAX} else if LIMITS.contains(&self.count) {self.count} else {5}
    }

    pub(crate) fn name_height() -> f32 { leading(interface::size(12.), 1.38) }

    pub(crate) fn status_height() -> f32 { leading(interface::size(10.), 1.4) }

    pub(crate) fn height(&self)->f32 {
        let status = if self.info.contains(&true) { 2. + Self::status_height() } else { 0. };
        6. + (Self::name_height() + status).max(interface::size(24.))
    }

    pub(crate) fn max_height(&self, rows: &[LibraryRow]) -> f32 {
        if rows.is_empty() { return interface::row_height(28.); }
        rows.iter().take(self.limit()).map(|r| {
            self.height() + if r.header { group_height() } else { 0. }
        }).sum()
    }
}

pub(crate) fn group_height() -> f32 { (9. + leading(interface::size(11.), 1.15)).max(20.) }

/// The configured limit counts libraries, while the scroller also contains
/// group headings. Use the rendered rows so wrapped counts do not hide a row.
pub(crate) fn viewport(scroll: &ScrollHandle, children: usize) -> Option<f32> {
    let first = scroll.bounds_for_item(0)?;
    let last = scroll.bounds_for_item(children.checked_sub(1)?)?;
    Some(f32::from(last.bottom() - first.top()).ceil())
}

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
        let expected = 5. * settings.height() + 2. * group_height();
        assert!((settings.max_height(&rows) - expected).abs() < 0.001);
        assert_eq!(settings.max_height(&[]), interface::row_height(28.));
        assert_eq!(lib.roots, [0, 2, 4, 6, 8, 10]);
    }
}
