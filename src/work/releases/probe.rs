//! Only reachable via the private visual-checks fixture. No network, update
//! downloads, or changes to the user's data are allowed in this driver.
use super::*;
use serde_json::{Value,json};

fn list()->feed::Page {
    let now=Utc::now();
    let body="# 폴더\n\n- **선택한 도서**와 상세 패널을 확인합니다.\n    - 책 제목, 저자와 출판사\n    - `EPUB`, PDF, TXT\n\n## 메타데이터 관리\n\n[GitHub](https://github.com/dongkkase/BookManager)\n\n![화면 예시](https://user-images.githubusercontent.com/fixture/screen.png)\n\n```\nBookManager\n```";
    let entries=(0..6).map(|i|json!({
        "id":100+i,"tag_name":format!("v0.{}.0",10-i),"name":format!("BookManager 0.{}.0",10-i),
        "published_at":(now-chrono::Duration::days(i*4)).to_rfc3339(),
        "body":if i==0{body.to_string()}else if i==1{"## 공유 서버\n\n- OPDS\n- WebDAV\n\n".repeat(8)}else{"## 내부 파일명 변경\n\n- 파일을 고른 뒤 이름을 검토합니다.\n\n".to_owned()},
        "html_url":"https://github.com/dongkkase/BookManager/releases"
    })).collect::<Vec<_>>();
    feed::parse(&serde_json::to_vec(&entries).unwrap())
}

impl Desk {
    pub(crate) fn stage_missing_update_worker(&mut self){
        assert!(self.automated && self.exit.active());
        let pending=&mut self.work.releases.approval.pending;
        assert!(pending.is_none());
        *pending=Some(update::Pending::missing_worker());
    }

    pub(in crate::work) fn release_report(&self)->Value{
        let r=&self.work.releases;
        let scroll=&r.scroll;
        let now=&r.feed;
        json!({"update":self.update_report(),"count":now.notes.len(),"read":now.seen.len(),"unread":now.unread.len(),"fresh":now.highlight.len(),
            "versionHeight":f32::from(scroll.index.bounds().size.height),
            "versionTop":scroll.nav_top(self.width<740.),
            "active":scroll.selected,"position":f32::from(-scroll.body.offset().y),"limit":f32::from(scroll.body.max_offset().y),
            "busy":now.busy,"cached":now.cached,"error":now.error.is_some(),
            "sections":now.notes.first().map(|n|n.article.destinations.iter().map(|t|t.id()).collect::<Vec<_>>()),
            "blocks":now.notes.first().map(|n|n.article.blocks.len())})
    }

    pub(in crate::work) fn exercise_releases(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated && !self.work.releases.enabled);
        match op{
            "seed"=>{
                self.return_folder(w,cx);
                let mut initial=Releases{initialized:true,..Default::default()};
                initial.visibility=Some((false,false));
                let ticket=initial.feed.begin(Request::Start,Instant::now()).unwrap();
                self.work.releases=initial;
                self.receive_releases(ticket,list(),cx);
            }
            "background"|"hidden"|"focus"=>{
                self.work.releases.visibility=Some((op!="background",op!="hidden"));
                self.select_tab(Tab::Releases,w,cx);
            }
            "last"|"second"|"first"=>{
                let scroll=&mut self.work.releases.scroll;
                scroll.jump(match op{"last"=>5,"second"=>1,_=>0},w,cx);
            }
            "version"=>self.ask_update(w,cx),
            "waiting"=>{
                assert!(self.menu==Menu::None && self.work.releases.approval.pending.is_none());
                let offer=self.work.releases.feed.current_offer().unwrap().clone();
                self.show_update_notice(offer,w.focused(cx),w,cx);
            }
            "pending"=>{
                assert!(self.work.releases.can_refresh());
                self.refresh_releases(cx);
            }
            "offline"|"empty"|"restore"=>{
                let feed=&mut self.work.releases.feed;
                let token=feed.manual_fixture();
                let result=match op{"offline"=>Err(Problem::Offline),"empty"=>Ok(vec![]),_=>list()};
                self.receive_releases(token,result,cx);
            }
            "image"=>{
                self.work.releases.scroll.pin();
                self.work.releases.pictures.fixture();
            }
            "folder"=>self.return_folder(w,cx),
            "goto"=>{
                let target=self.work.releases.feed.notes[0].article.destinations[1];
                self.select_tab(target,w,cx);
            }
            _=>panic!("unknown release fixture"),
        }
        cx.notify();
    }
}
