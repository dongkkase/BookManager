//! File-level choices survive filtering and selection. Rendering the queue or
//! exploring estimates never schedules a conversion or creates a backup.
use super::*;
use crate::{files::engine,publication::optimize::{Analysis,Estimate,Kind,Outcome,Settings,Exception,Resource}};
use anyhow::{Result,ensure};
use unicode_normalization::UnicodeNormalization;
mod state;
mod actions;
mod queue;
mod settings;
mod resources;
mod panel;
mod dialogs;
mod navigation;
mod summary;
#[cfg(feature="visual-checks")]
mod probe;

const PAGE:usize=40;
pub(super) const CHOICES: [&[&str]; 4] = [
    &["전체 자료", "변환 대상", "삭제 예정", "삭제 가능 자료", "이미지", "폰트", "본문·스타일", "오디오", "기타"],
    &["용량 큰 순", "경로순", "EPUB 저장 순"],
    &["전체", "체크됨", "미체크", "확인 필요"],
    &["추가순", "파일명순", "용량 큰 순", "절감량 큰 순", "절감률 높은 순"],
];

pub(super) fn epub_label(key: &'static str) -> &'static str {
    let [en, ja] = match key {
        "EPUB 용량 최적화" => ["EPUB size optimizer", "EPUB容量の最適化"],
        "확인 필요" => ["Needs review", "要確認"],
        "작업 목록" => ["Work list", "作業リスト"],
        "이미지 최적화" => ["Optimize images", "画像を最適化"],
        "삭제 예정" => ["Will be removed", "削除予定"],
        "이미지" => ["Images", "画像"],
        "오디오" => ["Audio", "音声"],
        "분석 완료" => ["Analyzed", "解析済み"],
        "중단됨" => ["Cancelled", "中止"],
        "최적화 실행" => ["Run optimization", "最適化を実行"],
        "다시 검사" => ["Inspect again", "再検査"],
        "저장 위치" => ["Saved to", "保存先"],
        _ => return interface::tr(key),
    };
    [key, en, ja][interface::current()]
}

pub(super) fn choice(slot: usize, i: usize) -> &'static str {
    if (slot, i) == (0, 2) {
        ["삭제 예정", "Selected for removal", "削除予定"][interface::current()]
    } else {
        epub_label(CHOICES[slot][i])
    }
}

fn normalized(text:&str)->String {text.trim().nfkc().collect::<String>().to_lowercase()}
fn percent(size:u64,saved:u64)->String {
    let rate = (1000. * saved as f64 / size.max(1) as f64).round() / 10.;
    format!("{rate}%")
}

fn bytes(value: u64) -> String {
    match value {
        0..=1023 => format!("{value} B"),
        1024..=1048575 => format!("{:.1} KB", value as f64 / 1024.),
        1048576..=1073741823 => format!("{:.2} MB", value as f64 / 1048576.),
        _ => format!("{:.2} GB", value as f64 / 1073741824.),
    }
}

pub(super) fn control_height() -> f32 { style::header_hit().max(32.) }

fn control(c: Colors) -> Div {
    center().min_w_0().h(px(control_height())).gap(px(6.)).px(px(10.))
        .border_1().border_color(rgb(c.line)).rounded(c.round(8.)).bg(rgb(c.card))
}

fn field(c: Colors) -> Div {
    row().h(px(control_height())).min_w_0().px(px(9.)).gap(px(8.))
        .border_1().border_color(rgb(c.line)).rounded(px(8.)).bg(rgb(c.panel))
}

impl Desk {
    fn epub_search(&self, id: &'static str, input: &Entity<TextInput>, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let search = field(c).text_size(px(interface::size(12.)))
            .when(input.focus_handle(cx).is_focused(w), |n| n.bg(rgb(c.card))
                .shadow(vec![style::outline_ring(c.accent, 3.), style::outline_ring(c.card, 1.)]))
            .child(icon("Search", 15., c.muted))
            .child(self.inline_search(id, input, 12., w, cx));
        TextInput::label(input, search, cx)
    }

    fn epub_button(&self, node: Div, name: &'static str, index: Option<usize>, selected: bool, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Stateful<Div> {
        let c = self.c;
        let key = shell::BarButton::ToolButton(name, index.unwrap_or_default());
        let id: ElementId = index.map_or_else(|| name.into(), |i| (name, i).into());
        let amount = self.bar_hover.amount(key);
        let primary = name == "compact-save";
        let bg = if primary { mix(c.accent, c.ink, amount * 0.12) }
            else if selected { c.tint } else { mix(c.card, c.hover, amount) };
        let pressed = if primary { mix(c.accent, c.ink, 0.2) } else { c.tint };
        let node = click(node.bg(rgb(bg)), id, cx, action).active(move |n| n.bg(rgb(pressed)).border_color(rgb(pressed)));
        self.bar_button(node, key, cx)
    }
}

type ImageFields = [Entity<TextInput>; 2];

struct Book {
    path:PathBuf,
    name:String,
    search:String,
    checked:bool,
    data:Option<Arc<Analysis>>,
    error:String,
    settings:Settings,
    estimate:Estimate,
    outcome: Option<&'static str>,
}

struct Log {
    path:PathBuf,
    unchanged:bool,
    summary:String,
    sizes: Option<(u64, u64)>,
    backup: Option<PathBuf>,
    cancelled: bool,
    detail:Vec<String>,
    good:bool,
}

struct Filters {
    books:Entity<TextInput>,
    condition:usize,
    sort:usize,
    assets:Entity<TextInput>,
    kind:usize,
    order:usize,
}

type ControlBounds<T> = std::rc::Rc<std::cell::Cell<Option<T>>>;

pub(super) struct Editor {
    books:Vec<Book>,
    pub(super) offer:Option<Vec<PathBuf>>,
    checked:usize,
    estimates:(u64,u64,usize),
    backup:bool,
    active:Option<usize>,
    anchor:Option<usize>,
    visible:Vec<usize>,
    resources:Vec<usize>,
    page:usize,
    filters:Filters,
    warnings: bool,
    compare:bool,
    show_resources:bool,
    scroll:UniformListScrollHandle,
    assets:ScrollHandle,
    table: ScrollHandle,
    table_focus: FocusHandle,
    body: ScrollHandle,
    settings: ScrollHandle,
    summary: ScrollHandle,
    resource_pane: ScrollHandle,
    cards: ScrollHandle,
    queue_panel: ScrollHandle,
    compare_table: ScrollHandle,
    queue_focus: FocusHandle,
    focus_ring: bool,
    table_ring: bool,
    quality_ring: bool,
    queue_button: Option<(usize, bool)>,
    removed_origin: FocusHandle,
    removed_row: Option<usize>,
    book_reset_origin: FocusHandle,
    asset_reset_origin: FocusHandle,
    after_result: FocusHandle,
    quality: FocusHandle,
    remove_bounds: ControlBounds<(usize, Bounds<Pixels>)>,
    number_focus: Option<EntityId>,
    quality_bounds: ControlBounds<Bounds<Pixels>>,
    dimension: Entity<TextInput>,
    overrides: HashMap<usize, ImageFields>,
    logs:Vec<Log>,
    stopped:bool,
    message:String,
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let books=cx.new(|cx|TextInput::new("파일명·폴더 검색",cx));
        let assets=cx.new(|cx|TextInput::single_line("파일 이름·경로 검색",cx));
        cx.observe(&books,|s,_,cx|{s.work.tools.epub.refilter(cx);cx.notify();}).detach();
        cx.observe(&assets,|s,_,cx|{
            s.work.tools.epub.list(true,cx);
            cx.notify();
        }).detach();
        let dimension = cx.new(|cx| TextInput::new("", cx).centered());
        cx.observe(&dimension, |_, _, cx| cx.notify()).detach();
        Self{books:vec![],offer:None,backup:true,checked:0,estimates:(0,0,0),active:None,anchor:None,visible:vec![],
            resources:vec![],page:0,filters:Filters{books,assets,condition:0,sort:0,kind:0,order:0},warnings:false,compare:false,
            show_resources:false,scroll:UniformListScrollHandle::new(),assets:ScrollHandle::new(), table: ScrollHandle::new(),
            body: ScrollHandle::new(), settings: ScrollHandle::new(), summary: ScrollHandle::new(),
            queue_panel: ScrollHandle::new(), compare_table: ScrollHandle::new(),
            cards: ScrollHandle::new(), resource_pane: ScrollHandle::new(),
            table_focus: cx.focus_handle().tab_stop(true),
            queue_focus: cx.focus_handle().tab_stop(true), queue_button: None, focus_ring: false, table_ring: false, quality_ring: false,
            removed_origin: cx.focus_handle().tab_stop(false), removed_row: None,
            book_reset_origin: cx.focus_handle().tab_stop(false), asset_reset_origin: cx.focus_handle().tab_stop(false),
            after_result: cx.focus_handle().tab_stop(false),
            quality: cx.focus_handle().tab_stop(true), quality_bounds: Default::default(), remove_bounds: Default::default(), number_focus: None, dimension, overrides: HashMap::new(),
            logs:vec![],message:String::new(),stopped:false}
    }

    pub(super) fn count(&self)->usize {self.books.len()}

    pub(super) fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.backup = true;
        self.clear_books(w, cx);
    }

    // The backup choice belongs to the tool, not to the current list.
    fn clear_books(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        self.books.clear();
        self.offer=None;
        self.anchor=None;
        self.active=None;
        self.queue_button = None;
        self.removed_row = None;
        self.warnings = false;
        self.overrides.clear();
        self.body.set_offset(Point::default());
        self.settings.set_offset(Point::default());
        self.summary.set_offset(Point::default());
        self.logs.clear();
        self.compare=false;
        self.show_resources=false;
        self.filters.condition=0;
        self.filters.sort=0;
        self.filters.books.update(cx,|t,cx|t.set("",w,cx));
        self.reset_filter(w,cx);
        self.filter(cx);
    }

    pub(super) fn remap(&mut self,map:&engine::Remap) {
        for book in &mut self.books {
            if let Some(new)=map.find(&book.path) {
                book.path=new;
                book.name=engine::label(&book.path);
                book.search=normalized(&book.path.to_string_lossy());
                book.invalidate("경로가 변경됐습니다. 다시 검사하세요.".into());
            }
        }
    }
}
