//! Context menus have different scopes. Decide the scope and file types from
//! the library index, leaving all filesystem checks to the tool's worker.
use super::*;

fn menu_icon(tool: Tool) -> &'static str {
    match tool {
        Tool::Names => "ContextFileSignature",
        Tool::Cover => "ContextImage",
        Tool::RemoveTags | Tool::Epub => "ContextSliders",
        Tool::AddTags => "SidebarPlus",
        Tool::Cleaner => "ContextFileLines",
        _ => tool.icon(),
    }
}

#[derive(Clone,Debug)]
struct Input {
    path:PathBuf,
    folder:bool,
}

impl Input {
    fn of(lib:&Library,entry:Entry)->Option<Self> {
        let folder=matches!(entry,Entry::Folder(_));
        let path=if let Entry::Folder(i)=entry {lib.folders.get(i)?.path.clone()}
            else {lib.path(entry.book(lib)?)?};
        (!path.as_os_str().is_empty()).then_some(Self{path,folder})
    }

    fn allows(&self,tool:Tool)->bool {
        if self.folder {return matches!(tool,Tool::Names|Tool::Cover|Tool::AddTags|Tool::RemoveTags);}
        let ext=intake::ext(&self.path);
        match tool {
            Tool::Names=>true,
            Tool::Cleaner=>ext=="txt",
            Tool::Writer=>matches!(ext.as_str(),"epub"|"txt"|"bmepub"),
            Tool::Epub=>ext=="epub",
            Tool::AddTags|Tool::RemoveTags=>ext=="cbz",
            Tool::Cover=>intake::accepts(Tab::Tools,&ext),
            Tool::Home=>false,
        }
    }
}

#[derive(Default)]
struct Delivery {
    paths:Vec<PathBuf>,
    skipped:usize,
}

fn collect(tool:Tool,clicked:&Input,selected:impl IntoIterator<Item=Input>)->Delivery {
    if !clicked.allows(tool) {return Delivery::default();}
    let one=matches!(tool,Tool::Cleaner|Tool::Writer);
    let mut seen=HashSet::new();
    let mut accepted=vec![];
    let mut skipped=0;
    let mut folders=HashSet::new();
    for item in selected {
        if one {
            if item.path!=clicked.path {skipped+=1;}
            continue;
        }
        if !item.allows(tool) || (tool==Tool::Cover && !clicked.folder && item.folder) {
            skipped+=1;
            continue;
        }
        let key=intake::combined(&item.path.to_string_lossy(),tool==Tool::Names);
        if !seen.insert(key.clone()) {continue;}
        if item.folder && tool!=Tool::Names {folders.insert(key.clone());}
        accepted.push((key,item.path));
    }
    if one {return Delivery{paths:vec![clicked.path.clone()],skipped};}
    // Scanning an entire folder already includes the selected children.
    // Filename optimization needs both levels in order to rename both.
    let paths=accepted.into_iter().filter_map(|(key,path)|{
        if !folders.is_empty() && Path::new(&key).ancestors().skip(1)
            .any(|a|a.to_str().is_some_and(|p|folders.contains(p))) {None} else {Some(path)}
    }).collect();
    Delivery{paths,skipped}
}

impl Desk {
    fn send_to_tool(&mut self,tool:Tool,target:Entry,single:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(clicked)=Input::of(&self.lib,target) else {return;};
        let entries=if single || self.browser.route==Route::Dashboard {vec![target]}
            else {crate::catalog::Picker::selected(target,&self.browser,&self.lib)};
        let Delivery{paths,skipped}=collect(tool,&clicked,entries.into_iter().filter_map(|e|Input::of(&self.lib,e)));
        if paths.is_empty() {
            self.message("이 도구에서 사용할 수 있는 파일이 없습니다.",cx);
            return;
        }
        self.open_tool(tool,paths,w,cx);
        if skipped>0 {
            let status=if matches!(tool,Tool::Cleaner|Tool::Writer) {
                crate::interface::translated!("선택한 한 권만 열고 나머지 {}개는 제외했습니다.",number(skipped))
            } else {
                crate::interface::translated!("이 도구에서 지원하지 않는 항목 {}개를 제외했습니다.",number(skipped))
            };
            self.message(status,cx);
        }
    }

    pub(crate) fn folder_tools(&self,mut body:Div,target:Entry,single:bool,cx:&Context<Self>)->Div {
        let Some(input)=Input::of(&self.lib,target) else {return body;};
        let c=self.c;
        let tools=[Tool::Cover,Tool::Names,Tool::RemoveTags,Tool::AddTags,Tool::Epub,Tool::Cleaner];
        for (i,tool) in tools.into_iter().enumerate() {
            let enabled=input.allows(tool);
            if (tool==Tool::Cleaner && self.browser.route.reading_list()) ||
                (!enabled && (input.folder || matches!(tool,Tool::Cover|Tool::Writer))) {continue;}
            let mut colors = c;
            if !enabled { colors.ink = c.disabled; colors.muted = c.disabled; }
            let base = crate::popup::context_item(menu_icon(tool), tool.title(), "", false, colors);
            if enabled {
                body=body.child(click(base,("folder-tool",i),cx,move |s,w,cx| {
                    s.menu = Menu::None;
                    s.send_to_tool(tool,target,single,w,cx);
                }).hover(move |n| n.bg(rgb(c.tint))));
            } else {
                body=body.child(base);
            }
        }
        body
    }

    pub(crate) fn root_tool_options(&self,id:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut body=col().w_full().flex_none();
        for (i,tool) in [Tool::Names,Tool::RemoveTags,Tool::AddTags].into_iter().enumerate() {
            let node = crate::popup::context_item(menu_icon(tool), tool.title(), "", false, c);
            body = body.child(click(node, ("option", i), cx, move |s, w, cx| {
                s.menu = Menu::None;
                s.open_tool(tool, vec![s.lib.folders[id].path.clone()], w, cx);
            }).hover(move |n| n.bg(rgb(c.tint))));
        }
        body
    }

    pub(crate) fn can_edit_cover(&self, id: usize) -> bool {
        self.lib.local && Input::of(&self.lib, Entry::Book(id)).is_some_and(|v| v.allows(Tool::Cover))
    }

    pub(crate) fn edit_selected_covers(&mut self, entry: Entry, w: &mut Window, cx: &mut Context<Self>) {
        self.send_to_tool(Tool::Cover, entry, false, w, cx);
    }

    pub(crate) fn edit_single_cover(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.send_to_tool(Tool::Cover, Entry::Book(id), true, w, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{Browser,Entry,Input,Library,Route,Tool,collect};

    fn input(name:&str,folder:bool)->Input {Input{path:name.into(),folder}}

    #[test]
    fn one_hundred_and_one_items_keep_their_order_or_report_the_single_book_limit() {
        for (tool,ext) in [(Tool::Cover,"pdf"),(Tool::Names,"zip"),(Tool::RemoveTags,"CBZ"),(Tool::AddTags,"cbz"),
            (Tool::Epub,"epub"),(Tool::Cleaner,"TXT"),(Tool::Writer,"epub")] {
            let items=(0..101).map(|i|input(&format!("books/{i}.{ext}"),false)).collect::<Vec<_>>();
            let delivery=collect(tool,&items[73],items.clone());
            if matches!(tool,Tool::Cleaner|Tool::Writer) {
                assert_eq!(delivery.paths,[items[73].path.clone()]);
                assert_eq!(delivery.skipped,100);
            } else {
                assert_eq!(delivery.paths,items.into_iter().map(|v|v.path).collect::<Vec<_>>());
                assert_eq!(delivery.skipped,0);
            }
        }
    }

    #[test]
    fn mixed_files_nested_targets_and_unsupported_contexts() {
        let folder=input("books/01",true);
        let cbz=input("books/01/만화.cbz",false);
        let epub=input("books/문학.epub",false);
        let other=input("books/011/권.CBZ",false);
        let all=[cbz.clone(),epub.clone(),folder.clone(),other.clone(),other.clone()];
        let send=|tool,t:&Input|collect(tool,t,all.clone()).paths;
        assert_eq!(send(Tool::Epub,&epub),std::slice::from_ref(&epub.path));
        assert_eq!(send(Tool::Cover,&folder),[epub.path.clone(),folder.path.clone(),other.path.clone()]);
        assert_eq!(send(Tool::Cover,&epub),[cbz.path.clone(),epub.path.clone(),other.path.clone()]);
        assert_eq!(send(Tool::AddTags,&cbz),[folder.path.clone(),other.path.clone()]);
        assert_eq!(send(Tool::Names,&folder),[cbz.path.clone(),epub.path.clone(),folder.path.clone(),other.path.clone()]);
        for (tool,target) in [(Tool::Cleaner,&folder),(Tool::Epub,&cbz),(Tool::RemoveTags,&epub),(Tool::Writer,&cbz)] {
            assert!(send(tool,target).is_empty());
        }
        let first=input("C:\\Books\\가.CBZ",false);
        let alias=input("c:/books/가.cbz",false);
        assert_eq!(collect(Tool::AddTags,&first,[first.clone(),alias]).paths,[first.path]);
        assert!(Route::Recent.reading_list() && Route::Want.reading_list() && !Route::Folder(2).reading_list());
    }

    #[test]
    fn clicked_outside_the_selection_does_not_borrow_the_group() {
        let lib=Library::default();
        let mut b=Browser{entries:vec![Entry::Book(1),Entry::Folder(1),Entry::Book(0)],..Default::default()};
        b.selection.indices.extend([0,1]);
        let selected=|e|crate::catalog::Picker::selected(e,&b,&lib);
        assert_eq!(selected(Entry::Book(0)),[Entry::Book(0)]);
        assert_eq!(selected(Entry::Book(1)),b.entries[..2]);
        assert_eq!(selected(Entry::Folder(1)),b.entries[..2]);
        let isolated=crate::catalog::Picker::from_entries(vec![Entry::Folder(1)]);
        assert_eq!(isolated.entries,[Entry::Folder(1)]);
    }
}
