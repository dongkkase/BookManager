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

}

impl Desk {
    pub(in super::super) fn scroll_preference(&self,i:usize){
        let p=&self.prefs;
        if matches!(p.page,0|1|3|4|5|6|7) {
            if let Some(bounds)=p.form.bounds(i) {crate::keyboard::reveal(&p.scroll,bounds);}
            return;
        }
        if p.page==2 && p.folders.is_some() {self.scroll_folder_action(i);return;}
        p.scroll.scroll_to_item(i);
    }

    fn association_control(&self,action:Action,index:usize,cx:&Context<Self>)->AnyElement{
        let c=self.c;
        let p=&self.prefs;
        let a=&p.associations;
        let selected=p.keyboard_nav && p.focus==Focus::Body(index);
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
                    if e.default {("BookManager",c.accent)}
                    else if !e.handler.is_empty() {("다른 앱",c.muted)}
                    else {("연결 없음",c.muted)}
                }
                _=>("지원 불가",c.muted),
            };
            let mut check=center().flex_none().size(px(15.)).rounded(px(4.)).border_1()
                .border_color(rgb(if checked{c.accent}else{c.edge}));
            if checked {check=check.bg(rgb(c.accent)).child(icon("Check",12.,0xffffff));}
            let mut node=row().flex_1().gap(px(7.)).p(px(10.)).border_1()
                .rounded(px(6.)).border_color(rgb(focus)).bg(rgb(if checked {c.tint}else{c.card}))
                .child(check).child(label(ext.to_ascii_uppercase(),12.5,660.,c.ink)).child(grow());
            if a.status.windows && entry.is_some_and(|e|e.registered) {
                node=node.child(label("등록됨",10.,590.,c.accent));
            }
            let primary=entry.is_some_and(|e|e.default && e.supported) && a.ready;
            let badge=line(title,10.5,550.,ink).px(px(6.)).py(px(2.))
                .rounded(px(10.)).border_1().border_color(rgb(if primary {c.accent}else{c.line}))
                .bg(rgb(if primary {c.tint}else{c.soft}));
            node=node.child(badge);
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
        let body=p.form.mark(body,index);
        let id=("association",index);
        let mut node=if enabled && available {
            click(body,id,cx,move|s,w,cx|{
                s.prefs.keyboard_nav=false;
                s.preference_action(PrefAction::Association(action),1,w,cx);
            })
                .hover(move|n|n.border_color(rgb(c.accent)).opacity(0.88))
        }else{body.opacity(0.68).id(id)};
        if let Some(name)=tip {
            node=node.tooltip(move|_,cx|cx.new(|_|Hint(name.clone(),c)).into());
        }
        node.into_any_element()
    }

    pub(in super::super) fn association_panel(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let a=&self.prefs.associations;
        let mut panel=form::fieldset(c,14.).gap(px(12.))
            .child(row().gap(px(8.)).child(label("파일 연결",14.,700.,c.ink))
                .child(grow()).child(label(interface::translated!("{}개 선택",a.choices.len()),12.,610.,c.accent)))
            .child(row().gap(px(8.)).child(icon("Info",15.,c.accent))
                .child(help("이 영역의 관리 작업은 하단의 ‘적용’ 버튼과 별개로 실행됩니다.",c).flex_1()))
            .child(form::copy("체크는 연결할 대상이고 배지는 현재 기본 앱입니다. 연결을 실행하면 위 뷰어 경로도 저장됩니다.",c));
        if let Some(text)=a.status.disabled {panel=panel.child(help(text,c).text_color(rgb(c.accent)));}
        let width=self.width.min(1240.)-self.preference_sidebar()-2.*self.preference_inset()-36.;
        let narrow=self.width<=760. || width<440.*interface::scale().max(1.);
        let mut index=BEGIN;
        for (title,group) in GROUPS {
            let mut section=col().w_full().flex_none().gap(px(7.))
                .child(label(title,12.5,620.,c.muted));
            for fields in group.chunks(if narrow {1}else{2}) {
                let mut pair=row().w_full().gap(px(6.));
                for ext in fields {
                    pair=pair.child(self.association_control(Action::Toggle(ext),index,cx));
                    index+=1;
                }
                section=section.child(pair);
            }
            panel=panel.child(section);
        }
        let mut controls=row().w_full().flex_none().flex_wrap().gap(px(7.))
            .when(!narrow,|n|n.justify_end());
        for action in BUTTONS {
            controls=controls.child(self.association_control(action,index,cx));
            index+=1;
        }
        panel=panel.child(controls);
        if a.busy {
            panel=panel.child(help("파일 연결을 확인하고 있습니다.",c));
        } else if let Some((failed,text))=&a.feedback {
            panel=panel.child(help(text.clone(),c).text_color(rgb(if *failed {0xd05045}else{c.good})));
        }
        if a.status.windows {
            let note=help("Windows 설정에서 BookManager Rust를 기본 앱으로 선택하세요.",c);
            let button=self.association_control(Action::System,index,cx);
            panel=panel.child(if narrow {
                col().gap(px(8.)).child(note).child(row().child(button))
            } else {
                row().gap(px(10.)).child(note.flex_1()).child(button)
            });
        }
        panel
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
