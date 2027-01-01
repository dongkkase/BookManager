use super::*;
use serde_json::{Value,json};

impl Desk{
    pub(crate) fn guide_padding_position(&self, cx: &App) -> Point<Pixels> {
        let input = self.active_guide().search.read(cx).rendered_bounds().unwrap();
        point(input.left() + px(1.), input.top() - px(2.))
    }

    pub(crate) fn guide_clear_position(&self, cx: &App) -> Point<Pixels> {
        let search = self.active_guide().search.read(cx);
        assert!(!search.content.is_empty());
        let input = search.rendered_bounds().unwrap();
        point(input.right() + px(9. + interface::size(12.) * 0.5), input.center().y)
    }

    pub(in crate::work) fn guide_report(&self,cx:&App)->Value{
        let g=self.active_guide();
        json!({
            "page":format!("{:?}",self.guide_page()),"hub":format!("{:?}",self.work.guide.page),
            "selectedChars":self.passages.count(),
            "searchSelection":g.search.read(cx).selection_offsets(),
            "section":g.section,"mac":g.mac,"expanded":g.expanded,
            "rows":if self.guide_page()==Page::Keys{self.shortcut_count(cx)}else{0},
            "highlight":g.highlight.map(|a|format!("{a:?}")),
            "blocked":self.status.as_deref()==Some("편집 중인 내용을 먼저 저장하거나 정리한 뒤 이동하세요."),
            "dialog":matches!(self.menu,Menu::Help|Menu::About),
            "scroll":f32::from(-self.guide_scroll().offset().y),
            "limit":f32::from(self.guide_scroll().max_offset().y),
            "height":f32::from(self.guide_scroll().bounds().size.height),
            "topics":f32::from(-g.topics.offset().x),
            "supportLeft":f32::from(-g.support.offset().x),
            "supportWidth":f32::from(g.support.max_offset().x),
        })
    }

    pub(in crate::work) fn exercise_guide(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated);
        let action=match op {
            "open"|"about"=>{
                self.pop(if op=="open"{Menu::Help}else{Menu::About},w,cx);
                return;
            }
            "cmd"|"ctrl"|"empty"|"missing"=>{
                let text=match op{"cmd"=>"command + S","ctrl"=>"control + S","missing"=>"zz_no_action",_=>""};
                self.active_guide().search.update(cx,|q,cx|q.set(text,w,cx));
                return;
            }
            "mac"=>Action::Platform(true),
            "windows"=>Action::Platform(false),
            "all"=>Action::Topic(0),
            "reader"=>Action::Topic(7),
            "editor"=>Action::Topic(keys::SECTIONS.iter().position(|s| s.id=="editor").unwrap()+1),
            "shortcuts"=>Action::Shortcut,
            "keys"=>Action::Page(Page::Keys),
            "support"=>Action::Page(Page::Support),
            "news"=>Action::Page(Page::News),
            "history"=>Action::History,
            "pages"=>Action::Question(6),
            "rename"=>Action::Follow(6),
            "example"=>Action::Question(7),
            "resume"=>Action::Follow(2),
            "external"=>Action::Link(1),
            "close"=>Action::Close,
            _=>panic!("unknown guide action"),
        };
        self.activate_guide(action,w,cx);
    }
}
