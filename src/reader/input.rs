use super::*;
use gpui::{Focusable,KeyDownEvent,MouseDownEvent,MouseUpEvent,MouseMoveEvent,ScrollEvent,ClipboardItem,MouseButton};

#[derive(Clone,Copy)]
pub(super) enum Action {
    Move(i32),Page(usize),Adjacent(i32),Panel(Panel),Help(usize),Dismiss,Fit(Fit),Zoom(i32),ResetZoom,
    Mode(Flow),ToggleTray,Bookmark,FullScreen,Effect(Effect),Direction,Arrows(bool),Cover,SingleSheet(usize),
    Optimized(bool),PaperList,Paper(usize),Theme(usize),Background(usize),Adjust(typesetting::Range,i32),
    Choose(typesetting::Choice),Fonts,Typeface(usize),Speed(i32),Reset,Find,Result(usize),SelectMark(bool,usize),
    RemoveMark(bool,usize),Copy,FindSelected,ReadLookup,OpenLookup,CopyLookup,Highlight(usize),Toolbar,Immersive(bool),
    Voice(voice::Cmd),
    Interact(interactions::Cmd),
    Sound(sound::Cmd),
    ScrollMenu(scroll::Field),ScrollSet(scroll::Field,usize),AutoScroll,
}

fn swipe(dx:f32,dy:f32,elapsed:Duration,rtl:bool)->Option<i32> {
    if elapsed>Duration::from_millis(900) || dx.abs()<64. || dx.abs()<=dy.abs()*1.35 {return None;}
    Some(if (dx<0.)^rtl {1}else{-1})
}

impl Reader {
    pub(super) fn action(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        if self.interaction.modal() && !matches!(action,Action::Interact(_)) {return;}
        let mut changed=false;
        if !matches!(action,Action::Fonts) {self.typefaces.open=false;}
        if !matches!(action,Action::PaperList) {self.paper_open=false;}
        if !matches!(action,Action::ScrollMenu(_)) {self.scroller.menu=None;}
        match action {
            Action::Sound(cmd)=>self.sound_cmd(cmd,w,cx),
            Action::Interact(cmd)=>self.interaction_cmd(cmd,w,cx),
            Action::ScrollMenu(field)=>{
                self.scroller.menu=(self.scroller.menu!=Some(field)).then_some(field);
                w.focus(&self.focus,cx);
            }
            Action::ScrollSet(field,i)=>{
                field.change(i,&mut self.prefs);
                self.save();
                w.focus(&self.focus,cx);
            }
            Action::AutoScroll=>{
                self.auto_scroll(cx);
                w.focus(&self.focus,cx);
            }
            Action::Move(n)=>self.navigate(n,w,cx),
            Action::Page(i)=>self.jump(i,w,cx),
            Action::Adjacent(n)=>self.adjacent(n,w,cx),
            Action::Help(i)=>{
                self.help_topic=i.min(4);
                self.panel_scroll=ScrollHandle::new();
            }
            Action::Panel(panel)=>{
                self.scroller.stop();
                self.lookup.clear();
                if panel==Panel::Help {
                    self.help_topic=0;
                    self.cancel_motion(w,cx);
                    self.peek=false;
                }
                self.panel=if panel==self.panel {Panel::None}else{panel};
                self.panel_scroll=ScrollHandle::new();
                if self.panel==Panel::Find {w.focus(&self.search.focus_handle(cx),cx);}
                else {w.focus(&self.focus,cx);}
            }
            Action::Dismiss=>{
                self.lookup.clear();
                if self.panel==Panel::Speech && self.voice.preview.is_some() {self.stop_reading();}
                self.panel=Panel::None;
                self.selection=None;
                w.focus(&self.focus,cx);
            }
            Action::Voice(cmd)=>self.voice_cmd(cmd,w,cx),
            Action::Immersive(b)=>{self.prefs.immersive=b;self.save();}
            Action::FullScreen=>w.toggle_fullscreen(),
            Action::Mode(m)=>{self.prefs.set_mode(m);changed=true;}
            Action::SingleSheet(i)=>self.toggle_single(i,w,cx),
            Action::Fit(f)=>{
                self.facing.manual=self.facing.decided==Some(true);
                self.prefs.fit=f;
                if f==Fit::Actual {self.prefs.zoom=100;}
                changed=true;
            }
            Action::Zoom(n)=>{
                let current=self.strip_width().map_or(self.prefs.zoom,|(_,z)|z.round() as i32);
                self.facing.manual=self.facing.decided==Some(true);
                let delta=if self.session.kind=="comic" {n/2}else{n};
                self.prefs.zoom=(current+delta).clamp(10,500);
                changed=true;
            }
            Action::ResetZoom=>{self.facing.manual=self.facing.decided==Some(true);self.prefs.zoom=100;changed=true;}
            Action::ToggleTray=>{self.prefs.tray = !self.prefs.tray;changed=true;}
            Action::Toolbar=>{self.peek=false;self.toolbar = !self.toolbar;changed=true;}
            Action::Bookmark=>self.toggle_bookmark(cx),
            Action::Effect(e)=>{
                self.prefs.set_effect(e);
                changed=true;
            }
            Action::Arrows(ltr)=>{self.prefs.arrows_ltr=ltr;changed=true;}
            Action::Direction=>{self.prefs.rtl = !self.prefs.rtl;changed=true;}
            Action::Cover=>{self.prefs.cover_alone = !self.prefs.cover_alone;changed=true;}
            Action::Optimized(true) if self.original_only=>{
                self.message("이 책은 원본 스타일로만 볼 수 있습니다.",cx);
            }
            Action::Optimized(b)=>{
                self.prefs.style(b);
                changed=true;
            }
            Action::PaperList=>self.paper_open = !self.paper_open,
            Action::Paper(i)=>{
                self.prefs.paper=i.min(layout::PAPER.len()-1);
                changed=true;
            }
            Action::Theme(i)=>{
                self.prefs.theme=i;
                if !self.session.reflowable() {
                    self.prefs.immersive=false;
                    self.prefs.background=layout::BACKGROUNDS.len()+i;
                }
                changed=true;
            }
            Action::Background(i)=>{self.prefs.background=i;changed=true;}
            Action::Adjust(field,value)=>{field.apply(value,&mut self.prefs);changed=true;}
            Action::Choose(option)=>{option.apply(&mut self.prefs);changed=true;}
            Action::Fonts=>{
                self.toggle_fonts(cx);
                w.focus(&self.focus,cx);
            }
            Action::Typeface(index)=>changed=self.pick_font(index),
            Action::Speed(n)=>{self.prefs.speed=(self.prefs.speed+n).clamp(200,1400);changed=true;}
            Action::Reset=>{
                self.facing.manual=false;
                self.prefs=Preferences::for_kind(self.session.kind);
                changed=true;
            }
            Action::Find=>self.find(cx),
            Action::Result(i)=>self.choose_result(i,w,cx),
            Action::SelectMark(highlight,i)=>{
                let list=if highlight {&self.session.highlights}else{&self.session.marks};
                if let Some((page,local))=list.get(i).map(Mark::target) {self.jump_at(page,local,w,cx);}
            }
            Action::RemoveMark(highlight,i)=>{
                let list=if highlight {&mut self.session.highlights}else{&mut self.session.marks};
                if i<list.len() {list.remove(i);self.save();}
            }
            Action::FindSelected=>{
                if let Some((_,_,_,value))=self.selected() {
                    let query=lookup::query(&value);
                    if !query.is_empty() {
                        self.selection=None;
                        self.search.update(cx,|s,cx|s.set(&query,w,cx));
                        self.find(cx);
                        w.focus(&self.search.focus_handle(cx),cx);
                    }
                }
            }
            Action::ReadLookup=>self.lookup_text(cx),
            Action::CopyLookup=>{
                self.sync_lookup();
                if !self.automated && let lookup::State::Ready(lines)=&self.lookup.state {
                    let text=lines.join("\n\n");
                    if text.is_empty() {return;}
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                    let copied=cx.read_from_clipboard().and_then(|c|c.text()).as_deref()==Some(&text);
                    self.message(if copied {"조회 결과를 복사했습니다."} else {"클립보드에 복사하지 못했습니다."},cx);
                }
            }
            Action::OpenLookup=>{
                if self.automated {return;}
                if let Panel::Selection(Lookup::Preview(provider))=self.panel
                    && let Some((_,_,_,text))=self.selected()
                    && let Some(url)=provider.url(&text) {
                    cx.open_url(&url);
                    self.lookup.clear();
                    self.panel=Panel::None;
                }
            }
            Action::Copy=>{
                if let Some((_,_,_,text))=self.selected() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                    if cx.read_from_clipboard().and_then(|c|c.text()).as_deref()==Some(&text) {
                        self.message("선택한 문장을 복사했습니다.",cx);
                        self.panel=Panel::None;
                        self.selection=None;
                    } else {
                        self.message("복사할 수 없습니다. 다시 시도해 주세요.",cx);
                    }
                }
            }
            Action::Highlight(i)=>self.highlight(i,cx),
        }
        if changed {self.relayout(w,cx);}
        cx.notify();
    }

    fn adjacent(&mut self,n:i32,w:&mut Window,cx:&mut Context<Self>) {
        let Some(index)=self.session.index.checked_add_signed(n as isize) else {return;};
        let Some(path)=self.session.paths.get(index).cloned() else {return;};
        let queue=self.session.paths.to_vec();
        let snapshot=self.session.snapshot.clone();
        let shared = self.session.shared.clone();
        let request=self.adjacent_request.begin();
        let background=request.clone();
        let task=cx.background_spawn(async move {super::prepare(path,queue,snapshot,shared,&background)});
        let automated=self.automated;
        cx.spawn_in(w,async move |weak,cx|{
            let result=task.await;
            if request.cancelled() {return;}
            match result {
                Ok(opened)=>{
                    if weak.upgrade().is_some() {
                        let _=cx.update(|_,cx|{let _=super::show(opened,automated,cx);});
                    }
                }
                Err(_)=>{
                    let _=weak.update(cx,|s,cx|s.message("인접한 파일을 열 수 없습니다.",cx));
                }
            }
        }).detach();
    }

    pub(super) fn find(&mut self,cx:&mut Context<Self>) {
        self.panel=Panel::Find;
        self.submitted=self.search.read(cx).content.split_whitespace().collect::<Vec<_>>().join(" ");
        self.schedule_find(false);
        cx.notify();
    }

    fn toggle_bookmark(&mut self,cx:&mut Context<Self>) {
        if self.count()==0 {return;}
        if let Some(i)=self.session.marks.iter().position(|m|m.page_index==self.page){
            self.session.marks.remove(i);
            self.message("북마크를 삭제했습니다.",cx);
        } else {
            let text=self.text_at(self.page).map(|s|s.value.trim().chars().take(42).collect::<String>())
                .filter(|s|!s.is_empty()).unwrap_or_else(||crate::interface::translated!("{}쪽",self.page+1));
            let mut extra=serde_json::Map::new();
            if self.session.kind=="comic" && self.scrolling() {
                extra.insert("comicScrollPosition".into(),json!({"pageIndex":self.page,"offsetRatio":self.scroll_fraction()}));
            }
            self.session.marks.push(Mark{page_index:self.page,loc:self.loc(self.page),start:0,end:0,
                text,color:0,created_at:chrono::Local::now().to_rfc3339(),imported:None,source_id:None,marker_color:None,extra});
            self.session.marks.sort_by_key(|m|m.page_index);
            self.message("북마크를 추가했습니다.",cx);
        }
        self.save();
    }

    pub(super) fn speech_text(&self)->anyhow::Result<String> {
        let mut state=crate::narration::Replacements::default();
        if self.selection.is_some() {
            let Some((index,start,end,_))=self.selected() else {anyhow::bail!("읽을 부분을 다시 선택하세요.");};
            let Some(text)=self.text_at(index) else {anyhow::bail!("선택한 쪽을 준비하고 있습니다.");};
            return state.extract(&text,start..end);
        }
        let mut pages=vec![];
        for p in self.places(self.page) {
            let Some(text)=self.text_at(p.index) else {continue;};
            pages.push(state.extract(&text,0..text.value.len())?);
        }
        Ok(pages.join("\n"))
    }

    pub(super) fn selected(&self)->Option<(usize,usize,usize,String)> {
        let s=self.selection?;
        let text=self.text_at(s.page)?;
        let start=text.letters.get(s.first.min(s.last))?.start;
        let end=text.letters.get(s.first.max(s.last))?.end;
        let value=text.value.get(start..end)?.chars().take(8192).collect();
        Some((s.page,start,end,value))
    }

    fn highlight(&mut self,color:usize,cx:&mut Context<Self>) {
        let Some((page,start,end,text))=self.selected() else {return;};
        if text.trim().is_empty() {return;}
        let loc=self.loc(page).map(|(a,b)|(a,b+start));
        annotations::add(&mut self.session.highlights,Mark{page_index:page,loc,start,end,text,color,
            created_at:chrono::Local::now().to_rfc3339(),imported:None,source_id:None,marker_color:None,extra:Default::default()});
        self.selection=None;
        self.panel=Panel::None;
        self.save();
        self.message(match color {
            crate::notes::UNDERLINE => "밑줄을 저장했습니다.",
            crate::notes::STRIKE => "취소선을 저장했습니다.",
            _ => "하이라이트를 저장했습니다.",
        },cx);
    }

    pub(super) fn key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        let key=e.keystroke.key.as_str();
        let mods=e.keystroke.modifiers;
        let cmd=mods.platform || mods.control;
        if cmd && key=="w" {
            self.finish();
            w.remove_window();
            return;
        }
        if self.interaction.modal() {
            use interactions::Cmd;
            cx.stop_propagation();
            let op=match key {
                "escape"=>Cmd::Close,
                "+"|"="=>Cmd::Zoom(1),
                "-"=>Cmd::Zoom(-1),
                "0"=>Cmd::Zoom(0),
                _=>return,
            };
            self.interaction_cmd(op,w,cx);
            return;
        }
        if self.panel==Panel::Help {
            cx.stop_propagation();
            match key {
                "escape"|"f1"|"/"|"?" if !e.is_held=>self.action(Action::Dismiss,w,cx),
                "left"|"right"|"tab"=>{
                    let back=key=="left" || key=="tab" && mods.shift;
                    self.action(Action::Help((self.help_topic+if back {4}else{1})%5),w,cx);
                }
                "up"|"down"|"pageup"|"pagedown"|"home"|"end"|"space"=>{
                    let mut offset=self.panel_scroll.offset();
                    match key {
                        "home"=>offset.y=px(0.),
                        "end"=>offset.y=px(-10000.),
                        "up"=>offset.y+=px(58.),
                        "down"=>offset.y-=px(58.),
                        "pageup"=>offset.y+=px(300.),
                        _=>offset.y-=px(300.),
                    }
                    self.panel_scroll.set_offset(offset);
                    cx.notify();
                }
                _=>{}
            }
            return;
        }
        if let Panel::Selection(level)=self.panel {
            if key=="escape" {
                cx.stop_propagation();
                if !e.is_held {
                    self.action(level.parent().map_or(Action::Dismiss,|parent|Action::Panel(Panel::Selection(parent))),w,cx);
                }
                return;
            }
            if level!=Lookup::Menu && !(cmd && key=="c") {
                cx.stop_propagation();
                return;
            }
        }
        if self.typefaces.open && self.font_key(key,w,cx) {
            cx.stop_propagation();
            return;
        }
        if self.soundtrack.menu && key=="escape" {
            self.soundtrack.menu=false;
            self.soundtrack.choices=false;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let search=self.search.focus_handle(cx).is_focused(w);
        let jump=self.page_input.focus_handle(cx).is_focused(w);
        if search || jump {
            let field=if search {&self.search}else{&self.page_input};
            if field.read(cx).marked_range.is_some(){return;}
            if jump && matches!(key,"enter"|"escape") {
                if key=="enter" && self.can_seek() && let Some(page)=self.typed_page(cx) {self.jump(page,w,cx);}
                self.reset_position_bar(w,cx);
                w.focus(&self.focus,cx);
                cx.stop_propagation();
                return;
            }
            if key=="enter" {
                self.find(cx);
            } else if key=="escape" {self.action(Action::Dismiss,w,cx);}
            return;
        }
        if self.panel==Panel::None && self.interaction.back()
            && (key=="backspace" || mods.alt && key=="left") {
            cx.stop_propagation();
            if !e.is_held {self.interaction_cmd(interactions::Cmd::Back,w,cx);}
            return;
        }
        if self.voice.open && (key=="escape" || (key=="space" && !cmd && !mods.alt && !mods.shift)) {
            cx.stop_propagation();
            if e.is_held {return;}
            if key=="escape" {
                if self.panel!=Panel::None {self.action(Action::Dismiss,w,cx);}
                else {self.voice_cmd(voice::Cmd::Close,w,cx);}
            } else if self.panel==Panel::None {self.voice_cmd(voice::Cmd::Play,w,cx);}
            return;
        }
        if self.scrolling() && (matches!(key,"end"|"pageup"|"up"|"pagedown"|"down"|"space"|"g")
            || key=="escape" && (self.scroller.menu.is_some() || self.scroller.auto)) {
            match key {
                "escape" if self.scroller.menu.is_some()=>self.scroller.menu=None,
                "escape" if self.scroller.auto=>self.scroller.stop(),
                "end"=>self.jump_at(self.count().saturating_sub(1),1.,w,cx),
                "pageup"|"up"=>self.scroll_key(-1,w,cx),
                "pagedown"|"down"|"space"=>self.scroll_key(if mods.shift {-1}else{1},w,cx),
                _=>return,
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let dir=if self.prefs.rtl && !self.prefs.arrows_ltr {-1}else{1};
        let action=match key {
            "escape" if self.facing.menu.is_some()=>{self.facing.menu=None;cx.notify();return;}
            "escape" if self.drag.is_some()=>{
                self.drag=None;
                self.release_turn(true,cx);
                cx.notify();
                return;
            }
            "escape" if self.paper_open=>Action::PaperList,
            "escape" if self.panel!=Panel::None || self.selection.is_some()=>Action::Dismiss,
            "escape" if w.is_fullscreen()=>Action::FullScreen,
            "escape"=>{self.finish();w.remove_window();return;}
            "f" if cmd=>Action::Panel(Panel::Find),
            "c" if cmd=>Action::Copy,
            "right"=>Action::Move(dir),
            "left"=>Action::Move(-dir),
            "down"|"pagedown"|"space"=>Action::Move(1),
            "up"|"pageup"=>Action::Move(-1),
            "home"=>Action::Page(0),
            "end"=>Action::Page(self.count().saturating_sub(1)),
            "b" if mods.shift=>Action::Panel(Panel::Bookmarks),
            "b"=>Action::Bookmark,
            "l"=>Action::Panel(Panel::Contents),
            "h" if self.selection.is_some()=>Action::Highlight(0),
            "h"=>Action::Panel(Panel::Highlights),
            "+"|"="=>Action::Zoom(10),
            "-"=>Action::Zoom(-10),
            "7" if self.has_fit_choices()=>Action::Fit(Fit::Width),
            "8" if self.has_fit_choices()=>Action::Fit(Fit::Height),
            "9" if self.has_fit_choices()=>Action::Fit(Fit::Full),
            "0"=>Action::Fit(Fit::Actual),
            "1"=>Action::Mode(Flow::Single),
            "2"=>Action::Mode(Flow::Spread),
            "3"=>Action::Mode(Flow::Scroll),
            "p"=>Action::Effect(if self.prefs.effect==Effect::Page {Effect::None}else{Effect::Page}),
            "enter"|"f11"=>Action::FullScreen,
            ","|"s"=>Action::Panel(Panel::Settings),
            "?"|"/"|"f1"=>Action::Panel(Panel::Help),
            "["=>Action::Adjacent(-1),
            "]"=>Action::Adjacent(1),
            "tab"=>Action::Toolbar,
            "t"=>Action::ToggleTray,
            "g" if self.can_seek()=>{
                if !self.toolbar {self.action(Action::Toolbar,w,cx);}
                w.focus(&self.page_input.focus_handle(cx),cx);
                return;
            }
            _=>return,
        };
        self.action(action,w,cx);
        cx.stop_propagation();
    }


    pub(super) fn logical_point(&self,place:Place,x:f32,y:f32)->(f32,f32) {
        let size=self.meta.sizes[place.index];
        let r=place.rect;
        ((x-r.x)*size.w/r.w,(y-r.y)*size.h/r.h)
    }

    pub(super) fn mouse_down(&mut self,e:&MouseDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        w.focus(&self.focus,cx);
        if self.soundtrack.menu {
            self.soundtrack.menu=false;
            self.soundtrack.choices=false;
            cx.notify();
            return;
        }
        if self.scroller.menu.take().is_some() {
            cx.notify();
            return;
        }
        if self.scroller.auto { self.scroller.stop(); cx.notify(); }
        if self.panel!=Panel::None {
            self.action(Action::Dismiss,w,cx);
            return;
        }
        if self.animation.is_some() || self.reflowing {return;}
        self.selection=None;
        let x=f32::from(e.position.x);
        let y=f32::from(e.position.y)-self.top();
        if self.scrolling() && x>=self.stage().w-10. {
            let (top,height)=self.thumb();
            let grab=if (top..=top+height).contains(&y) {y-top}else{height*0.5};
            self.drag_thumb(y,grab,w,cx);
            return;
        }
        let places=self.places(self.page);
        if !e.modifiers.alt && self.interact(&places,x,y,w,cx) {return;}
        if self.voice.state().0 {self.stop_reading();}
        if e.click_count>=2 {self.action(Action::FullScreen,w,cx);return;}
        if self.curl_allowed() && !e.modifiers.alt {
            let left=places[0].rect;
            let right=places.last().unwrap().rect;
            for (is_left,r) in [(true,left),(false,right)] {
                let edge=(r.w*0.12).clamp(24.,48.);
                let distance=if is_left {x-r.x}else{r.x+r.w-x};
                if r.contains(x,y) && distance<=edge
                    && (!self.spread() || places.len()>1 || is_left==(r.x+r.w*0.5<self.stage().w*0.5))
                    && self.neighbor(self.page,if is_left^self.prefs.rtl {-1}else{1}).is_some()
                {
                    self.drag=Some(Drag::Edge{start:x,y,left:is_left,started:false});
                    return;
                }
            }
        }
        if !e.modifiers.alt {
            for place in &places {
                if !place.rect.contains(x,y) {continue;}
                if let Some(text)=self.text_at(place.index) {
                    let (u,v)=self.logical_point(*place,x,y);
                    if let Some(first)=text.hit(u,v) {
                        self.drag=Some(Drag::Select{page:place.index,first,x,y});
                        return;
                    }
                }
            }
        }
        // Interior swipes also work on scanned pages and illustration areas.
        // Keep text selection and panning on an enlarged document above them.
        if self.curl_allowed() && !e.modifiers.alt {
            let area = self.stage();
            let width = places.iter().map(|p| p.rect.w).sum::<f32>();
            if let Some(p) = places.iter().find(|p| p.rect.contains(x, y))
                && p.rect.h <= area.h && width <= area.w
            {
                let left = x < area.w * 0.5;
                let delta = if left ^ self.prefs.rtl {-1} else {1};
                if self.neighbor(self.page, delta).is_some() {
                    self.drag = Some(Drag::Edge {start: x, y, left, started: false});
                    return;
                }
            }
        }
        self.drag=Some(if e.modifiers.alt {Drag::Pan(x,y)}else{Drag::Tap(x,y,Instant::now())});
        cx.notify();
    }

    pub(super) fn mouse_move(&mut self,e:&MouseMoveEvent,w:&mut Window,cx:&mut Context<Self>) {
        let peek= !self.toolbar && self.panel==Panel::None && self.drag.is_none()
            && f32::from(e.position.y)<=if self.peek {52.}else{9.};
        if peek!=self.peek {self.peek=peek;cx.notify();}
        if e.pressed_button!=Some(MouseButton::Left) && matches!(self.drag,Some(Drag::Slider(_))) {
            self.drag=None;
            cx.notify();
        }
        if self.drag.is_none() || e.pressed_button!=Some(MouseButton::Left) {return;}
        let x=f32::from(e.position.x);
        let y=f32::from(e.position.y)-self.top();
        match self.drag.take() {
            Some(Drag::Illustration{page,asset,x:sx,y:sy})=>{
                let dx=(x-sx).abs();
                let dy=(y-sy).abs();
                if dx.max(dy)<8. {self.drag=Some(Drag::Illustration{page,asset,x:sx,y:sy});}
                else if dx>dy && self.curl_allowed() {
                    let left=x>sx;
                    if self.neighbor(self.page,if left^self.prefs.rtl {-1}else{1}).is_some() {
                        self.drag_turn((sx,sy),(x,y),left,w,cx);
                        self.drag=Some(Drag::Edge{start:sx,y:sy,left,started:true});
                    }
                } else if self.scrolling() {
                    self.drag=Some(Drag::Pan(x,y));
                }
            }
            Some(Drag::Setting(option,left,width,_))=>{
                self.drag=Some(Drag::Setting(option,left,width,option.at(x,left,width)));
                cx.notify();
            }
            Some(Drag::Volume(left,width))=>{
                self.drag=Some(Drag::Volume(left,width));
                self.sound_volume(x,left,width,w,cx);
            }
            Some(Drag::Enlarge(px,py))=>{
                if let Some(photo)=&mut self.interaction.photo {
                    photo.shift(self.viewport,x-px,y-py);
                    self.drag=Some(Drag::Enlarge(x,y));
                    cx.notify();
                }
            }
            Some(Drag::Thumb(grab))=>self.drag_thumb(y,grab,w,cx),
            Some(Drag::Edge{start,y:sy,left,mut started})=>{
                let distance=(x-start)*if left {1.}else{-1.};
                let vertical=(y-sy).abs();
                if !started && distance.abs().max(vertical)>=8. {
                    if distance<8. || vertical>distance {return;}
                    started=true;
                }
                if started {self.drag_turn((start,sy),(x,y),left,w,cx);}
                self.drag=Some(Drag::Edge{start,y:sy,left,started});
            }
            Some(Drag::Slider(_))=>self.preview_seek(x,cx),
            Some(Drag::Select{page,first,x:sx,y:sy})=>{
                if (x-sx).abs()+(y-sy).abs()>3.
                    && let Some(place)=self.places(self.page).into_iter().find(|p|p.index==page)
                    && let Some(text)=self.text_at(page)
                {
                    let (u,v)=self.logical_point(place,x,y);
                    let nearest=text.hit(u,v).or_else(||text.letters.iter().enumerate().min_by_key(|(_,l)|{
                        if text.orientation(l.start).vertical() {
                            let dx=((l.rect.x+l.rect.w*0.5-u).abs()-l.rect.w*0.42).max(0.);
                            return ((l.rect.y-v).abs()+dx*40.) as usize;
                        }
                        let dx=(l.rect.x-u).abs();
                        let dy=((l.rect.y+l.rect.h*0.5-v).abs()-l.rect.h*0.42).max(0.);
                        (dx+dy*40.) as usize
                    }).map(|(i,_)|i));
                    if let Some(last)=nearest {
                        self.selection=Some(Selection{page,first,last});
                        self.selection_point=(x,y+self.top());
                        cx.notify();
                    }
                }
                self.drag=Some(Drag::Select{page,first,x:sx,y:sy});
            }
            Some(Drag::Pan(px,py))=>{
                self.reposition(py-y,x-px,w,cx);
                self.drag=Some(Drag::Pan(x,y));
            }
            Some(Drag::Tap(px,py,began))=>{
                let area=self.stage();
                let visible=self.places(self.page);
                let width=visible.iter().map(|p|p.rect.w).sum::<f32>();
                let pan=self.scrolling() || width>area.w-48. || visible.iter().any(|p|p.rect.h>area.h-48.);
                if pan && (px-x).abs()+(py-y).abs()>6. {
                    self.reposition(py-y,x-px,w,cx);
                    self.drag=Some(Drag::Pan(x,y));
                } else {self.drag=Some(Drag::Tap(px,py,began));}
            }
            None=>{}
        }
    }

    pub(super) fn mouse_up(&mut self,e:&MouseUpEvent,w:&mut Window,cx:&mut Context<Self>) {
        match self.drag.take() {
            Some(Drag::Slider(_))=>self.finish_seek(e.position.x.into(),w,cx),
            Some(Drag::Setting(option,left,width,_))=>{
                self.action(Action::Adjust(option,option.at(e.position.x.into(),left,width)),w,cx);
            }
            Some(Drag::Volume(..))=>self.save(),
            Some(Drag::Illustration{page,asset,x,y})=>{
                let dx=f32::from(e.position.x)-x;
                let dy=f32::from(e.position.y)-self.top()-y;
                if dx.abs().max(dy.abs())<8. {self.enlarge(page,asset,cx);}
            }
            Some(Drag::Edge{start,y,left,started:true})=>{
                let point=(f32::from(e.position.x),f32::from(e.position.y)-self.top());
                self.drag_turn((start,y),point,left,w,cx);
                self.release_turn(false,cx);
            }
            Some(Drag::Edge{left,start,..}) if start<self.viewport.w*0.38 || start>self.viewport.w*0.62=>{
                self.navigate(if left^self.prefs.rtl {-1}else{1},w,cx);
            }
            Some(Drag::Select{..}) if self.selection.is_some()=>{
                self.panel=Panel::Selection(Lookup::Menu);
                cx.notify();
            }
            Some(Drag::Tap(x,y,began))=>{
                let dx=f32::from(e.position.x)-x;
                let dy=f32::from(e.position.y)-self.top()-y;
                if !self.scrolling() && let Some(step)=swipe(dx,dy,began.elapsed(),self.prefs.rtl) {
                    self.navigate(step,w,cx);
                } else if dx.abs()+dy.abs()<=6. && (x<self.viewport.w*0.38 || x>self.viewport.w*0.62) {
                    self.navigate(if (x<self.viewport.w*0.5)^self.prefs.rtl {-1}else{1},w,cx);
                }
            }
            _=>{}
        }
    }

    pub(super) fn slider_bounds(&self)->(f32,f32) {
        let (l,r)=self.inset();
        let width=self.viewport.w-l-r;
        let side=((width-320.)*0.105).clamp(8.,101.);
        let (input,total)=self.position_widths();
        (l+side+input+total,(width-2.*side-input-total-119.).max(36.))
    }

    pub(super) fn wheel(&mut self,e:&ScrollEvent,w:&mut Window,cx:&mut Context<Self>) {
        if matches!(self.panel,Panel::Help|Panel::Selection(_)) {return;}
        let delta=e.delta.pixel_delta(px(42.));
        let (dx,dy)=(f32::from(delta.x),f32::from(delta.y));
        if e.modifiers.platform || e.modifiers.control {
            if dy!=0. {
                self.zoom_at(if dy>0. {10}else{-10},e.position.x.into(),f32::from(e.position.y)-self.top(),w,cx);
            }
            return;
        }
        if self.scrolling() {
            self.scroller.menu=None;
            if dx!=0. {self.pan_by(dx,0.);}
            if dy!=0. && dy.abs()>=dx.abs() {self.scroll_wheel(-dy,w,cx);}
            else {self.scroller.stop();cx.notify();}
            return;
        }
        let places=self.places(self.page);
        if places.iter().any(|p|p.rect.h>self.stage().h-24.)
            || (dx.abs()>dy.abs() && places.iter().map(|p|p.rect.w).sum::<f32>()>self.stage().w-24.) {
            self.reposition(-dy,dx,w,cx);
            return;
        }
        if self.animation.is_some() || self.last_wheel.is_some_and(|t|t.elapsed()<Duration::from_millis(260)) {return;}
        let d=if dx.abs()>dy.abs(){if self.prefs.rtl {-dx}else{dx}}else{dy};
        if d.abs()>=3. {
            self.last_wheel=Some(Instant::now());
            self.navigate(if d<0. {1}else{-1},w,cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipe_rejects_short_slow_and_diagonal_motion() {
        let quick=Duration::from_millis(140);
        assert_eq!(swipe(-63.,0.,quick,false),None);
        assert_eq!(swipe(-64.,0.,quick,false),Some(1));
        assert_eq!(swipe(-112.,-95.,quick,false),None);
        assert_eq!(swipe(113.,-80.,quick,false),Some(-1));
        assert_eq!(swipe(113.,0.,quick,true),Some(1));
        assert_eq!(swipe(300.,0.,Duration::from_millis(901),true),None);
    }
}
