//! Archive structure organizer. Each checked source can yield multiple volumes.
use super::*;
mod names;
mod layout;
mod engine;
#[cfg(test)]
mod tests;
mod plan;

pub(super) use plan::{Plan,analyze};

mod actions;
mod tree;
mod panel;
mod dialogs;

use layout::{Layout,Output};

pub(super) struct Editor {
    pub layout:Layout,
    input:Entity<TextInput>,
    files:Vec<usize>,
    group:Option<usize>,
    format:String,
    seen:u64,
    checking:Option<Arc<AtomicBool>>,
    outputs:HashMap<(usize,usize),Output>,
    conflicts:usize,
    error:Option<String>,
    result:Option<engine::Completion>,
    area:Option<tree::Area>,
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        Self{layout:Default::default(),input:cx.new(|cx|TextInput::new("저장할 폴더의 전체 경로",cx)),
            files:vec![],group:None,format:String::new(),seen:0,checking:None,outputs:HashMap::new(),
            conflicts:0,error:None,result:None,area:None}
    }

    pub(super) fn invalidate(&mut self) {
        if let Some(cancel)=self.checking.take() {cancel.store(true,Ordering::Relaxed);}
        self.outputs.clear();
        self.conflicts=0;
        self.error=None;
        self.format.clear();
    }

    pub(super) fn waiting(&self)->bool {self.checking.is_some()}

    fn ready(&self)->bool {!self.waiting() && self.error.is_none() && !self.outputs.is_empty()}
}

impl Desk {
    pub(super) fn organizer_tick(&mut self,cx:&mut Context<Self>) {
        if self.work.tab!=Tab::Organizer {
            let state=&mut self.work.organizer;
            state.area=None;
            if state.waiting() {state.invalidate();}
            return;
        }
        if self.work_busy() {return;}
        let state=&mut self.work.organizer;
        let q=&mut self.work.queues[0];
        let format=&self.work.rename.opts.format;
        if state.layout.invalid || state.layout.len!=q.files.len() {
            state.layout.rebuild(q,false);
            state.area=None;
            state.invalidate();
        }
        if &state.format==format && state.seen==q.revision {return;}
        state.invalidate();
        state.format.clone_from(format);
        state.seen=q.revision;
        if q.checked==0 {return;}
        let wanted=layout::desired(&q.files,format);
        let flag=Arc::new(AtomicBool::new(false));
        state.checking=Some(flag.clone());
        let stop=flag.clone();
        let future=cx.background_spawn(async move {
            layout::resolve(wanted,||stop.load(Ordering::Relaxed))
        });
        cx.spawn(async move |desk,cx|{
            let result=future.await;
            let _=desk.update(cx,|s,cx|{
                let editor=&mut s.work.organizer;
                if !editor.checking.as_ref().is_some_and(|v|Arc::ptr_eq(v,&flag)) {return;}
                editor.checking=None;
                match result {
                    Ok(outputs)=>{
                        editor.conflicts=outputs.values().filter(|f|f.conflict).count();
                        editor.outputs=outputs;
                    }
                    Err(err)=>editor.error=Some(err.to_string()),
                }
                cx.notify();
            });
        }).detach();
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(crate) fn organizer_probe(&self)->[usize;5] {
        let state=&self.work.organizer;
        [state.layout.groups.len(),state.layout.rows.len(),state.layout.selected.len(),state.outputs.len(),state.conflicts]
    }

    pub(crate) fn exercise_organizer(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-org-add"=>{
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                self.work.rename.opts.format="cbz".into();
                self.work.rename.opts.backup=true;
                self.work.rename.opts.flatten=true;
                let folder=profile::root().parent().unwrap().join("books");
                self.receive_work(Tab::Organizer,vec![folder.join("Series.zip"),folder.join("Series 02.zip")],true,w,cx);
            }
            "organize-org-fold"=>{self.organizer_key("left",false,false,w,cx);}
            "organize-org-expand"=>{self.organizer_key("right",false,false,w,cx);}
            "organize-org-path"=>self.organizer_dir(None,None,w,cx),
            "organize-org-rules"=>self.organizer_rule_menu(None,w,cx),
            "organize-org-drafts"=>{
                self.organizer_highlight(1,false,false,w,cx);
                self.organizer_highlight(2,true,false,w,cx);
                self.organizer_key("r",false,true,w,cx);
            }
            "organize-org-assign"=>{
                assert_eq!(self.menu,Menu::Rename);
                self.organizer_sample_names(w,cx);
            }
            "organize-org-confirm"=>self.confirm_organizer(w,cx),
            "organize-org-next"=>self.result_continue(w,cx),
            _=>panic!("unknown organizer operation"),
        }
        cx.notify();
    }
}
