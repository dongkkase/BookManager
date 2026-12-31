use super::*;
use crate::style::Visibility;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Card {
    hovered:bool,
    highlight:Visibility,
    inactive:Visibility,
    border:f32,
    panel:f32,
}

pub(super) type Cards=HashMap<Option<Provider>,Card>;

fn owns(source:Option<Provider>,action:PrefAction)->bool {
    match action {
        PrefAction::Service(Action::Help(target))=>source==target,
        PrefAction::Service(Action::Switch(target))=>source==Some(target),
        PrefAction::Show(List::Search(Choice::Region(i)))=>source.is_some_and(|p|regions(p).contains(&i)),
        PrefAction::Credential(key)|PrefAction::Reveal(key)|PrefAction::Erase(key)=>{
            let Secret::Search(i)=key else {return false;};
            source.map_or(matches!(i,4|5),|p|p.key()==Some(api::API_FIELDS[i].0))
        }
        _=>false,
    }
}

impl State {
    pub(in crate::preferences) fn animate_cards(&mut self,visible:bool,focus:Focus,w:&mut Window,cx:&App) {
        if !visible {
            self.cards.clear();
            return;
        }
        let focused=if let Focus::Body(i)=focus {self.actions(1).get(i).copied()}else{None};
        let reduced=cx.global::<settings::Motion>().reduced(cx);
        for source in std::iter::once(None).chain(api::ALL.into_iter().map(Some)) {
            let disabled=source.is_some_and(|p|self.draft.current.disabled.contains(&p));
            let card=self.cards.entry(source).or_insert_with(||Card {
                inactive:Visibility::new(disabled),..Default::default()
            });
            let highlight=card.hovered || focused.is_some_and(|a|owns(source,a));
            card.border=card.highlight.frame(highlight,150.,reduced,w);
            card.panel=card.inactive.frame(disabled,150.,reduced,w);
        }
    }
}

impl Desk {
    pub(super) fn service_card(&self,state:&State,source:Option<Provider>,cx:&Context<Self>)->Stateful<Div> {
        let c=self.c;
        let (edge,bg)=state.cards.get(&source).map_or((0.,0.),|v|(v.border,v.panel));
        col().gap(px(8.)).w_full().px(px(16.)).py(px(14.)).flex_none().rounded(px(8.))
            .border_1().border_color(rgb(mix(c.line,c.edge,edge))).bg(rgb(mix(c.card,c.panel,bg)))
            .opacity(1.-bg*0.1).id(("provider-card",source.map_or(0,|p|p as usize+1)))
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(move|s,over:&bool,_,cx|{
                if let Some(state)=&mut s.prefs.search && let Some(card)=state.cards.get_mut(&source) {
                    card.hovered = *over;
                    cx.notify();
                }
            }))
    }

    pub(super) fn service_help(&self,source:Option<Provider>,cx:&Context<Self>)->Stateful<Div> {
        let c=self.c;
        let p=&self.prefs;
        let action=PrefAction::Service(Action::Help(source));
        let i=p.form.slot(action).expect("provider help action");
        let target=shell::BarButton::Preference("provider-help",i);
        let (ink,bg)=self.bar_colors(target,false);
        let node=center().relative().w(px(32.)).h(px(interface::size(24.).max(32.))).rounded(px(6.)).bg(bg)
            .when(p.keyboard_nav && p.focus==Focus::Body(i),|n|n.child(visible_ring(c.accent,11.,5.)))
            .child(icon("CircleHelp",16.,ink));
        let button=click(p.form.mark(node,i),("pref-provider-help",i),cx,move|s,w,cx|{
            s.prefs.keyboard_nav=false;
            s.preference_action(action,1,w,cx);
        });
        let name=interface::tr(source.map_or("네이버 이미지 검색",Provider::display_name));
        let tip=format!("{name} · {}",interface::tr("검색 소스 설정 안내"));
        title_hint(self.bar_button(button,target,cx),tip,c)
    }
}
