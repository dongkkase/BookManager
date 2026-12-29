//! QA drives the regular panel and worker lock using packaged sample covers.
use super::*;
use serde_json::Value;

impl Desk{
    pub(crate) fn job_probe(&self,cx:&App)->Value{
        let Some(job)=&self.work.job else{return Value::Null;};
        let mut report = job.panel.read(cx).report();
        report["versionLabel"] = Value::String(self.footer_version_label(cx));
        report
    }

    pub(crate) fn exercise_lock(&mut self,action:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated);
        match action{
            "reduced"|"full"=>{
                assert!(self.work.job.is_none());
                cx.set_global(if action=="reduced"{settings::Motion::Reduced}else{settings::Motion::Full});
            }
            "focus"=>{
                let prior=self.search.focus_handle(cx);
                assert!(prior.is_rendered(w));
                prior.focus(w,cx);
            }
            "restored"=>assert!(self.search.focus_handle(cx).is_focused(w)),
            "blocked"=>{
                let tab=self.work.tab;
                self.pop(Menu::Help,w,cx);
                self.select_tab(Tab::Organizer,w,cx);
                self.navigate_mouse(false,w,cx);
                self.external_drop(&[profile::root().join("sample.cbz")],w,cx);
                assert!(self.menu==Menu::None && self.work.tab==tab && self.transfer_locked());
            }
            "index"|"indexed"|"metadata"|"placeholder"|"card"|"broken"|"wait"|"empty"|"download"=>{
                let job=self.work.job.as_ref().unwrap();
                let p=job.signal.clone();
                match action{
                    "download" => p.download(4 * 1048576, 10 * 1048576),
                    "index"=>{
                        p.library_stage(false);
                        p.searching(Path::new("Books/Sample.pdf"), 245, 234);
                    }
                    "indexed" => p.indexing("Books/Sample.pdf", 40, 234),
                    "placeholder" => {
                        for i in 1..=5 {
                            p.preview(Path::new(&format!("Sample-{i:02}.epub")), None);
                        }
                    }
                    "metadata"=>{
                        p.library_stage(true);
                        p.optimizing("Books/Sample.pdf", 12, 80);
                    }
                    "empty"=>p.mark("서재에 저장 중","",0,0),
                    "card"=>{
                        for (i,cover) in self.art.covers.iter().take(12).enumerate(){
                            let size=cover.size(0);
                            let mut pixels=cover.as_bytes(0).unwrap().to_vec();
                            for pixel in pixels.as_chunks_mut::<4>().0{pixel.swap(0,2);}
                            let mut data=Vec::new();
                            let image=image::RgbaImage::from_raw(size.width.0 as u32,size.height.0 as u32,pixels).unwrap();
                            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data,80).encode_image(&image::DynamicImage::ImageRgba8(image)).unwrap();
                            p.preview(Path::new(&format!("Sample-{:02}.epub",i+1)),Some(data));
                        }
                    }
                    "broken"=>p.preview(Path::new("Sample-01.epub"),Some(vec![1,2,3])),
                    _=>{}
                }
                job.panel.update(cx,|panel,cx|panel.sync_probe(w,cx));
            }
            _=>panic!("invalid lock action")
        }
    }
}
