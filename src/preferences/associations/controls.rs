use super::*;
use super::super::view::help;

const BEGIN:usize=launch::viewer::TYPES.len()+1;
const BUTTONS:[Action;4]=[Action::Refresh,Action::All,Action::None,Action::Apply];

struct Hint(String,Colors);
impl Render for Hint {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        label(self.0.clone(),12.,550.,self.1.ink).max_w(px(440.)).whitespace_normal()
            .px(px(10.)).py(px(6.)).rounded(px(7.)).bg(rgb(self.1.card)).border_1().border_color(rgb(self.1.line))
    }
}

impl State {
    pub(in super::super) fn actions(&self)->impl Iterator<Item=Action> {
        policy().map(Action::Toggle).chain(BUTTONS).chain(self.status.windows.then_some(Action::System))
    }

    fn groups(&self,width:f32)->Vec<(Option<&'static str>,Vec<Action>)>{
        let scale=interface::scale().max(1.);
        let side=if width<820. {0.}else{(213.*scale+20.).min(340.)};
        let available=(width-40.).clamp(300.,990.)-side-62.;
        let cols=((available/(162.*scale)).floor() as usize).clamp(1,4);
        let mut rows=Vec::new();
        for (title,group) in GROUPS {
            for (i,chunk) in group.chunks(cols).enumerate(){
                rows.push(((i==0).then_some(title),chunk.iter().map(|e|Action::Toggle(e)).collect()));
            }
        }
        rows.push((None,BUTTONS.to_vec()));
        if self.status.windows {rows.push((None,vec![Action::System]));}
        rows
    }
}

impl Desk {
    pub(in super::super) fn scroll_preference(&self,i:usize){
        let p=&self.prefs;
        if p.page<=1 {
            if let Some(bounds)=p.form.bounds(i) {crate::keyboard::reveal(&p.scroll,bounds);}
            return;
        }
        if p.page==2 && p.folders.is_some() {self.scroll_folder_action(i);return;}
        if p.page!=3 || i<BEGIN {p.scroll.scroll_to_item(i);return;}
        let mut index=BEGIN;
        for (r,(_,actions)) in p.associations.groups(self.width).into_iter().enumerate() {
            index+=actions.len();
            if i<index {p.scroll.scroll_to_item(BEGIN+1+r);return;}
        }
    }

    fn association_control(&self,action:Action,index:usize,cx:&Context<Self>)->AnyElement{
        let c=self.c;
        let p=&self.prefs;
        let a=&p.associations;
        let selected=p.focus==Focus::Body(index);
        let enabled=!p.saving && !p.choosing_viewer && !a.busy;
        let focus=if selected {c.accent}else{c.line};
        let mut tip=None;
        let (body,available)=if let Action::Toggle(ext)=action {
            let entry=a.status.entries.iter().find(|e|e.ext==ext);
            let checked=a.choices.contains(ext);
            let (title,ink)=match entry {
                _ if !a.ready=>("확인 중",c.muted),
                Some(e) if e.supported=>{
                    if !e.handler.is_empty(){tip=Some(e.handler.clone());}
                    if e.default {("BookManager",c.good)}
                    else if !e.handler.is_empty() {("다른 앱",c.muted)}
                    else {("연결 없음",c.muted)}
                }
                _=>("지원 불가",c.muted),
            };
            let mut check=center().flex_none().size(px(15.)).rounded(px(4.)).border_1()
                .border_color(rgb(if checked{c.accent}else{c.edge}));
            if checked {check=check.bg(rgb(c.accent)).child(icon("Check",12.,0xffffff));}
            let mut node=row().flex_1().gap(px(7.)).p(px(9.)).border_1()
                .rounded(px(8.)).border_color(rgb(focus)).bg(rgb(if checked {c.tint}else{c.card}))
                .child(check).child(label(ext.to_ascii_uppercase(),12.5,660.,c.ink)).child(grow());
            if a.status.windows && entry.is_some_and(|e|e.registered) {
                node=node.child(label("등록됨",10.,590.,c.accent));
            }
            node=node.child(line(title,10.5,580.,ink).px(px(6.)).py(px(3.)).rounded(px(8.)).bg(rgb(c.soft)));
            (node,a.editable() && entry.is_some_and(|e|e.supported))
        }else{
            let (title,ok)=match action {
                Action::Refresh=>("상태 새로고침",true),
                Action::None=>("전체 해제",a.editable() && !a.choices.is_empty()),
                Action::All=>("전체 선택",a.editable() && !a.status.available().is_empty()),
                Action::Apply=>("BookManager로 연결",a.editable() && !a.choices.is_empty()),
                Action::System=>("Windows 기본 앱 설정 열기",a.editable()),
                _=>unreachable!(),
            };
            let primary=action==Action::Apply;
            let body=outline(c).border_color(rgb(focus)).h(px(36.*interface::scale().max(1.)))
                .when(primary,|n|n.bg(rgb(c.accent))).when(selected,|n|n.border_2().border_color(rgb(c.ink)))
                .child(label(title,12.,640.,if primary {0xffffff}else{c.ink}));
            (body,ok)
        };
        let id=("association",index);
        let mut node=if enabled && available {
            click(body,id,cx,move|s,w,cx|s.preference_action(PrefAction::Association(action),1,w,cx))
                .hover(move|n|n.border_color(rgb(c.accent)).opacity(0.88))
        }else{body.opacity(0.68).id(id)};
        if let Some(name)=tip {
            node=node.tooltip(move|_,cx|cx.new(|_|Hint(name.clone(),c)).into());
        }
        node.into_any_element()
    }

    pub(in super::super) fn association_rows(&self,cx:&Context<Self>)->Vec<Div>{
        let c=self.c;
        let a=&self.prefs.associations;
        let mut head=col().w_full().flex_none().pt(px(14.)).gap(px(5.))
            .child(row().gap(px(8.)).child(icon("FileCheck",16.,c.accent)).child(label("파일 연결",15.,680.,c.ink))
                .child(grow()).child(label(interface::translated!("{}개 선택",a.choices.len()),12.,610.,c.accent)))
            .child(help("체크는 연결할 대상이고 배지는 현재 기본 앱입니다. 연결을 실행하면 위 뷰어 경로도 저장됩니다.",c));
        if let Some(text)=a.status.disabled {head=head.child(help(text,c).text_color(rgb(c.accent)));}
        let mut result=vec![head];
        let mut index=BEGIN;
        for (title,actions) in a.groups(self.width){
            let controls=actions[0]==Action::Refresh;
            let system=actions[0]==Action::System;
            let mut block=col().w_full().gap(px(7.)).flex_none();
            if let Some(name)=title {block=block.child(label(name,12.5,670.,c.muted).pt(px(4.)));}
            if system {block=block.child(help("Windows 설정에서 BookManager Rust를 기본 앱으로 선택하세요.",c));}
            let mut strip=row().w_full().gap(px(7.)).when(controls || system,|n|n.flex_wrap());
            for action in actions {
                strip=strip.child(self.association_control(action,index,cx));
                index+=1;
            }
            block=block.child(strip);
            if controls {
                if a.busy {block=block.child(help("파일 연결을 확인하고 있습니다.",c));}
                else if let Some((failed,text))=&a.feedback {
                    block=block.child(help(text.clone(),c).text_color(rgb(if *failed{0xd05045}else{c.good})));
                }
            }
            result.push(block);
        }
        result
    }

    pub(in super::super) fn association_question(&self,apply:bool,cx:&Context<Self>)->Div{
        let a=&self.prefs.associations;
        let c=self.c;
        let mut body=card(c).w(px((self.width-48.).clamp(280.,520.))).max_h(px((self.height-38.).max(270.)))
            .p(px(20.)).gap(px(12.))
            .child(label("파일 연결을 적용할까요?",17.,680.,c.ink));
        let mut details=col().gap(px(10.)).id("association-review").overflow_y_scroll()
            .child(help(policy().filter(|ext|a.choices.contains(ext)).map(|e|e.to_ascii_uppercase()).collect::<Vec<_>>().join(", "),c)
                .text_color(rgb(c.accent)))
            .child(help(if a.status.windows {"선택한 형식을 기본 앱 후보로 등록합니다. 해제한 후보 중 현재 기본 앱은 유지됩니다."}
                else{"선택한 형식의 기본 앱을 BookManager로 바꿉니다. 같은 파일 유형으로 분류되는 확장자도 함께 바뀔 수 있습니다."},c));
        let retained=a.status.retained(&a.choices);
        if !retained.is_empty(){
            details=details.child(help(interface::translated!("현재 기본 앱 유지 · {}",retained.into_iter().collect::<Vec<_>>().join(", ")),c));
        }
        details=details.child(help("뷰어 경로를 먼저 저장합니다. 이후 환경 설정을 취소해도 저장한 경로와 파일 연결은 유지됩니다.",c));
        let no=outline(c).h(px(36.)).child(label("취소",13.,610.,c.ink)).when(!apply,|n|n.border_color(rgb(c.accent)));
        let yes=outline(c).h(px(36.)).bg(rgb(c.accent)).child(label("연결 적용",13.,630.,0xffffff))
            .when(apply,|n|n.border_2().border_color(rgb(c.ink)));
        let buttons=row().flex_none().gap(px(8.)).child(grow())
            .child(button(no,"association-cancel",c,cx,|s,_,_|s.prefs.associations.confirm=None))
            .child(click(yes,"association-apply",cx,Self::confirm_associations));
        body=body.child(details).child(buttons);
        center().absolute().inset_0().occlude().bg(rgba(0x13223a70)).child(body)
    }
}
