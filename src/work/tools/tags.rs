use super::*;
use crate::work::jobs::{TagJob, TagProgress};
use crate::{files::engine,shared::metadata::tags as batch,publication::metadata::get};
use unicode_normalization::UnicodeNormalization;
use anyhow::ensure;
mod actions;
mod panel;
mod items;
mod dialogs;
#[cfg(feature="visual-checks")]
mod probe;

const PAGE:usize=50;
const INPUT_HINT: &str = "직접 입력 후 Enter 또는 쉼표";
const KEYS:[&str;2]=["장르","태그"];

pub(super) fn tag_label(key: &'static str) -> &'static str {
    let [en, ja] = match key {
        "장르/태그 일괄 제거" => ["Batch remove genres/tags", "ジャンル・タグの一括削除"],
        "장르/태그 일괄 추가" => ["Batch add genres/tags", "ジャンル・タグの一括追加"],
        "검사 대상" => ["Inspection scope", "検査対象"],
        "목록에서 제외" => ["Remove from list", "リストから除外"],
        "원본 백업 보관" => ["Keep original backups", "元ファイルのバックアップを保存"],
        "원본 백업 없음" => ["No original backup", "元ファイルのバックアップなし"],
        "원본 백업" => ["Original backup", "元のバックアップ"],
        "태그" => ["Tag", "タグ"],
        "권" => ["Volume", "巻"],
        "화" => ["Chapter", "話"],
        "전체 권수" => ["Total count", "総巻数"],
        "없음" => ["Empty", "なし"],
        "작업 결과" => ["Results", "処理結果"],
        "저장 완료" => ["Saved", "保存完了"],
        "표시할 항목이 없습니다." => ["No items to display.", "表示する項目がありません。"],
        "중단된 작업 확인" => ["Check interrupted operations", "中断した処理を確認"],
        "권/화/전체 권수 자동 수정" => ["Automatically update volume/chapter/total count", "巻・話・総巻数を自動修正"],
        "Kavita · Komga 예시" => ["Kavita · Komga examples", "Kavita・Komgaの例"],
        _ => return interface::tr(key),
    };
    [key, en, ja][interface::current()]
}

fn path_query(value: &str) -> String { value.nfc().collect::<String>().to_lowercase() }

struct Target {
    path:PathBuf,
    name:String,
    search:String,
    checked:bool,
}

impl Target {
    fn new(path: PathBuf, checked: bool) -> Self {
        let name = engine::label(&path);
        let search = path_query(&path.to_string_lossy());
        Self{path,name,checked,search}
    }
}

struct Log {
    journal: Option<PathBuf>,
    path:PathBuf,
    note:String,
    backup:Option<PathBuf>,
    ok:bool,
}

struct Summary {
    lines:Vec<Log>,
    saved:usize,
    errors:usize,
    skipped:usize,
    warnings:usize,
    blocked:bool,
    cancelled: bool,
}

#[derive(Clone, Copy, Default)]
struct FilterBar {
    top: Pixels,
    height: Pixels,
    travel: Pixels,
}

impl FilterBar {
    fn pinned_height(self, body: &ScrollHandle) -> Pixels {
        if body.bounds().size.height >= self.height + px(interface::row_height(60.)) { self.height }
        else { px(0.) }
    }

    fn shift(self, body: &ScrollHandle) -> Pixels {
        if self.pinned_height(body) == px(0.) { return px(0.); }
        (-body.offset().y - self.top - px(2.)).clamp(px(0.), self.travel)
    }
}

pub(super) struct Editor {
    library:bool,
    add:bool,
    provided:Vec<Target>,
    libraries:Vec<Target>,
    folded:bool,
    page:usize,
    search:Entity<TextInput>,
    query:Entity<TextInput>,
    values:[Entity<TextInput>;2],
    raw:[String;2],
    auto:bool,
    backup:bool,
    pub(super) filter: usize,
    details:bool,
    errors_open: bool,
    pending_visible: bool,
    result_page: usize,
    targets_focus: FocusHandle,
    samples_focus: FocusHandle,
    samples: ScrollHandle,
    filters: std::rc::Rc<std::cell::Cell<FilterBar>>,
    scope: ScrollHandle,
    existing: [ScrollHandle; 2],
    existing_height: [std::rc::Rc<std::cell::Cell<f32>>; 2],
    token_gap: layout::RowGap,
    selection:[HashSet<String>;2],
    scan:Option<Arc<batch::Scan>>,
    plan:Option<batch::Plan>,
    reveal_preview: std::cell::Cell<bool>,
    saving: std::sync::Weak<batch::Preview>,
    save_anchor: Option<Pixels>,
    result:Option<Summary>,
    recovery:Vec<batch::Pending>,
    recovery_page:usize,
    body:ScrollHandle,
    targets:ScrollHandle,
    removed_origin: FocusHandle,
    removed_slot: usize,
    page_origin: layout::RowGap,
    visible:Vec<usize>,
    needle:String,
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let search = cx.new(|cx| TextInput::clipped_search("폴더명·파일명 또는 경로 검색", cx));
        let query = cx.new(|cx| TextInput::clipped_search("항목 검색", cx));
        let values = [INPUT_HINT; 2].map(|label| cx.new(|cx| {
            let mut field = TextInput::folder_field(label, cx);
            field.inherit_line_height = true;
            field
        }));
        cx.observe(&search,|s,field,cx|{
            let t=&mut s.work.tools.tags;
            let term=path_query(&field.read(cx).content);
            if term!=t.needle {t.needle=term;t.page=0;t.filter_paths();}
            cx.notify();
        }).detach();
        cx.observe(&query,|_,_,cx|cx.notify()).detach();
        for input in &values {
            cx.observe(input, |s, field, cx| {
                if !field.read(cx).content.is_empty() { s.work.tools.tags.plan = None; }
                cx.notify();
            }).detach();
        }
        Self{library:false,add:false,provided:vec![],libraries:vec![],folded:false,page:0,search,query,
            values,raw:Default::default(),auto:false,backup:true,filter:0,details:false, errors_open: false, pending_visible: false, result_page: 0,
            targets_focus: cx.focus_handle().tab_stop(true),
            removed_origin: cx.focus_handle().tab_stop(false), removed_slot: 0, page_origin: layout::RowGap::default(),
            filters: Default::default(),
            samples_focus: cx.focus_handle().tab_stop(false), samples: ScrollHandle::new(),
            scope: ScrollHandle::new(), existing: Default::default(), existing_height: Default::default(), token_gap: Default::default(), selection:Default::default(),
            saving: Default::default(), save_anchor: None,
            reveal_preview: Default::default(),
            scan:None,plan:None,result:None,recovery:vec![],recovery_page:0,body:ScrollHandle::new(),targets:ScrollHandle::new(),
            visible:vec![],needle:String::new()}
    }

    fn rows(&self)->&[Target] {if self.library {&self.libraries} else {&self.provided}}
    fn rows_mut(&mut self)->&mut Vec<Target> {if self.library {&mut self.libraries} else {&mut self.provided}}
    fn checked(&self)->usize {self.rows().iter().filter(|t|t.checked).count()}
    fn pages(&self)->usize {self.visible.len().div_ceil(PAGE).max(1)}
    fn selected(&self)->usize {self.selection.iter().map(HashSet::len).sum()}

    fn input(&self,cx:&Context<Desk>)->batch::Input {
        if self.add {
            batch::Input::Add{values: std::array::from_fn(|i| batch::merge(&self.raw[i], &self.values[i].read(cx).content)),auto:self.auto}
        } else {batch::Input::Remove(self.selection.clone())}
    }

    fn invalidate(&mut self) {
        self.scan=None;
        self.filters.set(FilterBar::default());
        self.errors_open = false;
        self.result_page = 0;
        self.save_anchor = None;
        self.reveal_preview.set(false);
        self.result = None;
        self.plan=None;
        self.selection=Default::default();
        self.body.set_offset(Point::default());
    }

    fn filter_paths(&mut self) {
        self.visible=self.rows().iter().enumerate().filter(|(_,item)|item.search.contains(&self.needle))
            .map(|(i,_)|i).collect();
        self.page=self.page.min(self.pages()-1);
        self.targets.set_offset(Point::default());
    }

    fn use_libraries(&mut self,on:bool) {
        self.library=on;
        self.invalidate();
        self.page=0;
        self.filter_paths();
    }

    pub(super) fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        for input in [&self.query,&self.search,&self.values[0],&self.values[1]] {
            input.update(cx,|v,cx|v.set("",w,cx));
        }
        self.needle.clear();
        self.add=false;
        self.provided.clear();
        self.libraries.clear();
        self.auto=false;
        self.backup=true;
        self.folded=false;
        self.details=false;
        self.token_gap = Default::default();
        self.raw = Default::default();
        self.pending_visible = false;
        self.scope.set_offset(Point::default());
        self.filter=0;
        self.recovery.clear();
        self.result=None;
        self.use_libraries(false);
    }

    pub(super) fn remap(&mut self,map:&engine::Remap) {
        for item in self.provided.iter_mut().chain(self.libraries.iter_mut()) {
            if let Some(path)=map.find(&item.path) {
                item.path=path;
                item.name=engine::label(&item.path);
                item.search=path_query(&item.path.to_string_lossy());
            }
        }
        self.invalidate();
        self.filter_paths();
    }

    fn update_targets(&mut self,paths:Vec<PathBuf>,replace:bool) {
        if replace {
            self.provided.clear();
            self.needle.clear();
        }
        let mut exists=self.provided.iter().enumerate().map(|(i,t)|(snapshot::key(&t.path),i)).collect::<HashMap<_,_>>();
        for path in paths {
            let at=exists.entry(snapshot::key(&path)).or_insert(self.provided.len());
            if *at == self.provided.len() { self.provided.push(Target::new(path, true)); }
        }
        self.folded=false;
        self.use_libraries(false);
    }

    fn select(&mut self,index:Option<usize>,exclude:bool) {
        let checked=self.checked();
        let library=self.library;
        let rows=self.rows_mut();
        if let Some(i)=index {
            if !library && exclude {rows.remove(i);}
            else if let Some(item)=rows.get_mut(i) {item.checked= !item.checked;}
        } else if exclude && !library {rows.retain(|v|!v.checked);}
        else {
            let on=checked<rows.len();
            for row in rows {row.checked=on;}
        }
        self.invalidate();
        if exclude && !library {
            let previous = self.page;
            let offset = self.targets.offset();
            self.page = 0;
            self.filter_paths();
            if previous == 0 { self.targets.set_offset(offset); }
        }
    }
}
