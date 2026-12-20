//! Keyboard traversal for the ten active cards. Use their measured positions
//! so stacked and side-by-side layouts follow the same focus rules.
use super::*;

impl Desk {
    pub(super) fn catalog_frame(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if !self.catalog_open() {
            self.keys.groups[Area::Catalog as usize]=Group::default();
            return;
        }
        if self.menu!=Menu::None || self.work_busy() {return;}
        if let Some(id)=self.keys.return_card.take() {
            cx.on_next_frame(w,move|s,w,cx|{
                if !s.catalog_open() || s.menu!=Menu::None || !s.focus.is_focused(w) {return;}
                let area=&s.keys.groups[Area::Catalog as usize];
                if let Some(button)=area.entries.iter().find(|b|b.id==id && b.present()) {
                    button.focus.focus(w,cx);
                    s.reveal_card(w);
                    cx.notify();
                }
            });
        }
    }

    fn reveal_card(&self,w:&Window) {
        if let Some(bounds)=self.keys.groups[Area::Catalog as usize].active(w).and_then(|b|b.bounds.get()) {
            dialog::reveal(&self.keys.catalog_scroll,bounds);
        }
    }

    pub(super) fn catalog_key(&mut self,key:&str,shift:bool,w:&mut Window,cx:&mut Context<Self>)->bool {
        let cards=&self.keys.groups[Area::Catalog as usize];
        let active=cards.active(w);
        if key=="tab" {
            if shift {w.focus_prev(cx);} else {w.focus_next(cx);}
        } else if active.is_none() && !self.focus.is_focused(w) {return false;}
        else if key=="escape" && active.is_some() {
            self.focus.focus(w,cx);
        } else if matches!(key,"up"|"down"|"left"|"right"|"home"|"end") {
            let forward=matches!(key,"right"|"down"|"home");
            let edge=match key {
                "home"=>Edge::First,"end"=>Edge::Last,
                _ if active.is_none()=>if forward {Edge::First} else {Edge::Last},
                _=>if forward {Edge::Next} else {Edge::Previous},
            };
            let horizontal=matches!(key,"left"|"right");
            let nearest=active.and_then(|b|b.bounds.get()).filter(|_|horizontal).and_then(|r|{
                cards.entries.iter().filter(|b|b.present()).filter_map(|b|{
                    let target=b.bounds.get()?.center();
                    let dx=target.x-r.center().x;
                    if (forward && dx<=px(1.)) || (!forward && dx>=px(-1.)) {return None;}
                    let score=f32::from(dx).abs()+f32::from(target.y-r.center().y).abs();
                    Some((score,b))
                }).min_by(|a,b|a.0.total_cmp(&b.0))
            });
            if let Some((_,card))=nearest {card.focus.focus(w,cx);}
            else {cards.focus(edge,w,cx);}
        } else {return false;}
        self.reveal_card(w);
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
        true
    }
}
