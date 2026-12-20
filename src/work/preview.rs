use super::*;
use crate::import::Identity;

#[derive(Clone,PartialEq)]
pub(super) struct Target {
    pub path:PathBuf,
    pub stamp:Identity,
    pub index:usize,
}

#[derive(Default)]
pub(super) struct Preview {
    target:Option<Target>,
    pub image:Option<Picture>,
    pub loading:bool,
    task:Option<Task<()>>,
    signal:Progress,
}

impl Preview {
    fn assign(&mut self,target:Option<Target>,w:&mut Window,cx:&mut Context<Desk>)->bool {
        if self.target==target {return false;}
        self.signal.cancel();
        self.signal=Progress::default();
        self.task=None;
        self.target=target;
        self.loading=self.target.is_some();
        if let Some(old)=self.image.take() {cx.drop_image(old,Some(w));}
        self.loading
    }
}

fn read(target:&Target,p:&Progress)->anyhow::Result<Picture> {
    let check=||crate::publication::replace::check(&target.path,&target.stamp);
    check()?;
    let mut archive=container::Archive::open(&target.path,p)?;
    let data=archive.read(target.index,bitmap::MAX_BYTES)?;
    anyhow::ensure!(!p.stopped());
    let image=bitmap::decode(&data)?;
    check()?;
    Ok(art::texture(image.thumbnail(600,860).into_rgba8()))
}

impl Desk {
    pub(super) fn work_preview(&mut self,slot:usize,next:Option<Target>,w:&mut Window,cx:&mut Context<Self>) {
        let preview=&mut self.work.previews[slot];
        if !preview.assign(next,w,cx) {return;}
        let target=preview.target.clone().unwrap();
        let progress=preview.signal.clone();
        preview.task=Some(cx.spawn(async move |view,cx|{
            cx.background_executor().timer(Duration::from_millis(85)).await;
            if progress.stopped() {return;}
            let request=target.clone();
            let image=cx.background_spawn(async move {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(||read(&request,&progress))).ok()?.ok()
            }).await;
            let _=view.update(cx,|s,cx|{
                let current=&mut s.work.previews[slot];
                if current.target.as_ref()!=Some(&target) {return;}
                current.image=image;
                current.loading=false;
                cx.notify();
            });
        }));
    }

    pub(super) fn clear_previews(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        for v in &mut self.work.previews {v.assign(None,w,cx);}
    }
}
