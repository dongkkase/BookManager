use super::*;
use sha2::{Digest,Sha256};

impl Desk {
    pub(in crate::work::tools::writer) fn press_report(&self,cx:&App)->serde_json::Value {
        let t=self.studio();
        let p=&t.press;
        let code=p.source.is_some().then(||p.pane.read(cx).text().to_string());
        let hash=code.as_ref().map(|v|crate::shared::metadata::hex_digest(&Sha256::digest(v.as_bytes())));
        json!({"auth":crate::narration::manage::state(cx),"viewer":crate::reader::preview::report(cx),"source":hash,"published":p.published,"warnings":p.report.warnings,"errors":p.report.errors,
            "ready":t.session.as_ref().is_some_and(|s|p.ready(s)),"position":t.css.read(cx).head()})
    }

    pub(in crate::work::tools::writer) fn exercise_press(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "press-viewer"=>self.key(&KeyDownEvent{keystroke:Keystroke::parse("ctrl-alt-shift-w").unwrap(),
                is_held:false,prefer_character_input:false},w,cx),
            op if op.starts_with("press-auth-")=>crate::narration::manage::exercise(&op[11..],self.lib.shared.clone(),self.c,cx),
            op if op.starts_with("press-voice-")=>crate::reader::preview::voice_probe(&op[12..],cx),
            "press-sample"=>{
                let data=std::fs::read(folder.join("Actions.epub")).expect("isolated page fixture");
                crate::reader::preview::show(data.into(),"동작 확인","reduced".into(),true,cx).unwrap();
            }
            op if op.starts_with("press-page-")=>crate::reader::preview::page_probe(&op[11..],cx),
            "press-last"=>crate::reader::preview::last(cx),
            "press-return"=>crate::reader::preview::close(cx),
            "press-source"|"press-body"=>self.writer_source(w,cx),
            "press-inspect"=>self.check_publication(false,w,cx),
            "press-dialog"=>self.check_publication(true,w,cx),
            "press-jump"=>self.visit_issue(0,w,cx),
            "press-write"=>self.publication_target(folder.join("Writer edition.epub"),w,cx),
            "press-audio"=>self.active_tool_files(vec![folder.join("Soundtrack.bmepub")],true,w,cx),
            "press-picture"=>self.active_tool_files(vec![folder.join("Cover.bmepub")],true,w,cx),
            "press-tts"=>self.active_tool_files(vec![folder.join("Voice.bmepub")],true,w,cx),
            _=>panic!("unknown publication test"),
        }
    }
}
