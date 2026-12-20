//! File-level choices survive filtering and selection. Rendering the queue or
//! exploring estimates never schedules a conversion or creates a backup.
use super::*;
use crate::{files::engine,publication::optimize::{Analysis,Estimate,Kind,Outcome,Settings,Exception,Resource},
    library::bytes,work::panel::check};
use anyhow::{Result,ensure};
use unicode_normalization::UnicodeNormalization;
mod state;
mod actions;
mod queue;
mod settings;
mod resources;
mod panel;
mod dialogs;
#[cfg(feature="visual-checks")]
mod probe;

const PAGE:usize=40;
const ROW:f32=66.;

fn normalized(text:&str)->String {text.trim().nfkc().collect::<String>().to_lowercase()}
fn percent(size:u64,saved:u64)->String {format!("{:.1}%",100.*saved as f64/size.max(1) as f64)}
fn text(value:impl crate::interface::Caption,c:Colors)->Div {
    div().text_size(px(12.)).line_height(px(18.)).text_color(rgb(c.muted)).child(value.caption())
}

struct Tip(String,Colors);
impl Render for Tip {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        card(self.1).max_w(px(448.)).p(px(10.)).child(text(self.0.clone(),self.1))
    }
}

fn toggle(on:bool,title:&str,c:Colors)->Div {
    outline(c).px(px(7.)).h(px(28.)).when(on,|v|v.bg(rgb(c.tint)).border_color(rgb(c.accent)))
        .child(label(crate::interface::tr(title).to_string(),12.,590.,if on {c.accent} else {c.ink}))
}

struct Book {
    path:PathBuf,
    name:String,
    search:String,
    checked:bool,
    data:Option<Arc<Analysis>>,
    error:String,
    settings:Settings,
    estimate:Estimate,
    outcome:String,
}

struct Log {
    path:PathBuf,
    unchanged:bool,
    summary:String,
    detail:Vec<String>,
    good:bool,
}

#[derive(Default)]
struct Covers {
    pictures:HashMap<usize,Option<art::Picture>>,
    loading:HashSet<usize>,
    cancelled:Arc<AtomicBool>,
}

struct Filters {
    books:Entity<TextInput>,
    condition:usize,
    sort:usize,
    assets:Entity<TextInput>,
    kind:usize,
    status:usize,
    order:usize,
}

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
    cursor:usize,
    compare:bool,
    show_resources:bool,
    scroll:UniformListScrollHandle,
    assets:ScrollHandle,
    inputs:[Entity<TextInput>;2],
    exception:[Entity<TextInput>;2],
    covers:Covers,
    logs:Vec<Log>,
    stopped:bool,
    message:String,
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let books=cx.new(|cx|TextInput::new("파일명 · 폴더 검색",cx));
        let assets=cx.new(|cx|TextInput::new("자료 이름 · 경로 검색",cx));
        cx.observe(&books,|s,_,cx|{s.work.tools.epub.filter(cx);cx.notify();}).detach();
        cx.observe(&assets,|s,_,cx|{
            s.work.tools.epub.list(true,cx);
            cx.notify();
        }).detach();
        let mut fields=||[cx.new(|cx|TextInput::new("40~100",cx)),cx.new(|cx|TextInput::new("0, 256~8192",cx))];
        let inputs=fields();
        let exception=fields();
        for input in &inputs {
            cx.observe(input,|s,_,cx|{
                let t=&mut s.work.tools.epub;
                if let Some((quality,dimension))=state::numbers(&t.inputs,cx)
                    && let Some(book)=t.selected_mut() && book.settings.general.images {
                    let g=&mut book.settings.general;
                    if (g.quality,g.dimension)!=(quality,dimension) {
                        g.quality=quality;
                        g.dimension=dimension;
                        t.changed(cx);
                    }
                }
                cx.notify();
            }).detach();
        }
        for input in &exception {cx.observe(input,|_,_,cx|cx.notify()).detach();}
        Self{books:vec![],offer:None,backup:true,checked:0,estimates:(0,0,0),active:None,anchor:None,visible:vec![],
            resources:vec![],page:0,filters:Filters{books,assets,condition:0,sort:0,kind:0,status:0,order:0},cursor:0,compare:false,
            show_resources:false,scroll:UniformListScrollHandle::new(),assets:ScrollHandle::new(),inputs,exception,
            covers:Covers::default(),logs:vec![],message:String::new(),stopped:false}
    }

    pub(super) fn count(&self)->usize {self.books.len()}
    pub(super) fn loading(&self)->bool {!self.covers.loading.is_empty()}

    pub(super) fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.reset_covers(w,cx);
        self.books.clear();
        self.backup=true;
        self.offer=None;
        self.anchor=None;
        self.active=None;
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
