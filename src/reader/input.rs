use super::*;
use gpui::{Focusable,KeyDownEvent,MouseDownEvent,MouseUpEvent,MouseMoveEvent,ScrollEvent,ClipboardItem,MouseButton};

#[derive(Clone,Copy)]
pub(super) enum Action {
    Move(i32),Page(usize),Boundary(bool),Adjacent(i32),Panel(Panel),CloseSide(Panel),NavTab(Panel),Navigation,Help(usize),Dismiss,Fit(Fit),Zoom(i32),ResetZoom,
    Mode(Flow),ToggleTray,Bookmark,ClearBookmarks,FullScreen,Effect(Effect),Direction,Arrows(bool),Cover,SingleSheet(usize),
    Optimized(bool),PaperList,Paper(usize),Theme(usize),Background(usize),Adjust(typesetting::Range,i32),
    Choose(typesetting::Choice),Fonts,Typeface(usize),Reset,Find,Result(usize),SelectMark(bool,usize),
    RemoveMark(bool,usize),Copy,FindSelected,ReadLookup,OpenLookup,CopyLookup,Highlight(usize),Toolbar,Immersive(bool),
    Voice(voice::Cmd),
    Interact(interactions::Cmd),
    Sound(sound::Cmd),
    ScrollMenu(scroll::Field, bool),EditAmount(bool),ScrollSet(scroll::Field,usize),AutoScroll,
}

#[derive(Default)]
pub(super) struct WheelButtons {
    left: bool,
    right: bool,
    suppress_context: bool,
}

impl WheelButtons {
    pub(super) fn press(&mut self, button: MouseButton) {
        match button {
            MouseButton::Left => self.left = true,
            MouseButton::Right => {
                self.right = true;
                self.suppress_context = false;
            }
            _ => {}
        }
    }

    fn zooming(&mut self) -> bool {
        self.suppress_context |= self.right;
        self.left || self.right
    }

    pub(super) fn release(&mut self, button: MouseButton) -> bool {
        match button {
            MouseButton::Right => std::mem::take(&mut self.right) && !self.suppress_context,
            MouseButton::Left => {
                self.left = false;
                false
            }
            _ => false,
        }
    }
}

impl Selection {
    fn caret(text: &Text, index: usize, x: f32, y: f32) -> usize {
        let letter = &text.letters[index];
        let r = letter.rect;
        let dx = x - (r.x + r.w * 0.5);
        let dy = y - (r.y + r.h * 0.5);
        let progress = match text.orientation(letter.start) {
            leaf::TextOrientation::Horizontal => dx,
            leaf::TextOrientation::Flipped => -dx,
            leaf::TextOrientation::CounterClockwise => -dy,
            leaf::TextOrientation::Vertical | leaf::TextOrientation::Clockwise => dy,
        };
        // A midpoint can move by a fraction of a pixel on a scaled page.
        index + usize::from(progress > 0.001)
    }

    fn byte_range(self, text: &Text) -> Option<std::ops::Range<usize>> {
        if self.anchor == self.focus { return None; }
        let start = text.letters.get(self.anchor.min(self.focus))?.start;
        let end = text.letters.get(self.anchor.max(self.focus) - 1)?.end;
        Some(start..end)
    }
}

fn swipe(dx:f32,dy:f32,elapsed:Duration,rtl:bool)->Option<i32> {
    if elapsed>Duration::from_millis(900) || dx.abs()<64. || dx.abs()<=dy.abs()*1.35 {return None;}
    Some(if (dx<0.)^rtl {1}else{-1})
}

impl Reader {
    pub(super) fn action(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        if self.interaction.modal() && !matches!(action,Action::Interact(_)) {return;}
        let mut changed=false;
        if matches!(action, Action::Fonts | Action::PaperList) {
            let name = if matches!(action, Action::Fonts) { "font-select" } else { "paper-select" };
            let scroll = &self.sides.right;
            self.sides.dropdown_bottom = self.controls.bounds(name)
                .map(|b| f32::from(b.bottom() - scroll.bounds().top() - scroll.offset().y));
            if let Some(bottom) = self.sides.dropdown_bottom {
                let max = f32::from(scroll.bounds().size.height) - bottom - 126.;
                if f32::from(scroll.offset().y) > max {
                    scroll.set_offset(point(px(0.), px(max).max(-scroll.max_offset().y)));
                }
            }
        }
        if !matches!(action,Action::Fonts) {self.typefaces.open=false;}
        if !matches!(action,Action::PaperList) {self.paper_open=false;}
        let scroll_menu = self.scroller.menu;
        if !matches!(action,Action::ScrollMenu(..)) {self.scroller.menu=None;}
        match action {
            Action::Sound(cmd)=>self.sound_cmd(cmd,w,cx),
            Action::Interact(cmd)=>self.interaction_cmd(cmd,w,cx),
            Action::EditAmount(settings) => self.edit_amount(settings, w, cx),
            Action::ScrollMenu(field, settings) => {
                let menu = (field, settings);
                if self.scroller.menu == Some(menu) {
                    self.scroller.menu = None;
                    if w.last_input_was_keyboard() {
                        field.change(self.scroller.cursor, &mut self.prefs);
                        self.save();
                    }
                } else {
                    self.scroller.cursor = field.selected(&self.prefs);
                    self.scroller.menu = Some(menu);
                }
                self.controls.focus_index("scroll-field", field.id(settings), w, cx);
            }
            Action::ScrollSet(field,i)=>{
                field.change(i,&mut self.prefs);
                self.save();
                if let Some((option, settings)) = scroll_menu && option == field {
                    self.controls.focus_index("scroll-field", field.id(settings), w, cx);
                } else if field == scroll::Field::Behavior && self.panel == Panel::Settings {
                    self.controls.focus_index("scroll-method", i, w, cx);
                }
            }
            Action::AutoScroll=>{
                self.auto_scroll(cx);
            }
            Action::Move(n)=>self.navigate(n,w,cx),
            Action::Page(i)=>self.jump(i,w,cx),
            Action::Boundary(end) => {
                let page = if end { self.count().saturating_sub(1) } else { 0 };
                self.jump_at(page, if end { 1. } else { 0. }, w, cx);
            }
            Action::Adjacent(n)=>self.adjacent(n,w,cx),
            Action::Help(i)=>{
                self.help_topic=i.min(4);
                self.panel_scroll=ScrollHandle::new();
            }
            Action::NavTab(panel) => {
                if self.panel != panel { self.action(Action::Panel(panel), w, cx); }
                return;
            }
            Action::Navigation => {
                if self.sides.navigation != Panel::None {
                    self.close_side(self.sides.navigation, w, cx);
                } else {
                    self.action(Action::Panel(self.chrome_motion.last_navigation), w, cx);
                }
                return;
            }
            Action::CloseSide(panel) => {
                self.close_side(panel, w, cx);
                return;
            }
            Action::Panel(panel)=>{
                self.scroller.stop();
                self.lookup.clear();
                if panel==Panel::Help {
                    self.help_topic=0;
                    self.cancel_motion(w,cx);
                    self.peek=false;
                }
                let previous = self.panel;
                if panel.side() && (panel == self.panel || panel == Panel::Settings && self.sides.settings) {
                    self.close_side(panel, w, cx);
                    return;
                }
                self.panel=if panel==self.panel {Panel::None}else{panel};
                self.panel_scroll=ScrollHandle::new();
                let active = self.controls.current(w).map(|b| b.0);
                // Keep a toolbar origin across navigation tabs. A shortcut from
                // the book must return to the book, even after a previous panel.
                self.chrome_motion.panel_trigger = match (self.panel, active) {
                    (Panel::Settings, Some("settings")) => Some("settings"),
                    (Panel::Help, Some("help")) => Some("help"),
                    (to, Some("find")) if to.navigation() => Some("find"),
                    (to, _) if previous.navigation() && to.navigation() => self.chrome_motion.panel_trigger,
                    _ => None,
                };
                match (previous, self.panel) {
                    (_, Panel::BookmarkMenu) if active == Some("bookmark") => {}
                    (_, Panel::Zoom) if active == Some("zoom-menu") => {}
                    (from, to) if from.navigation() && to.navigation() && active == Some("nav-tab") => {}
                    (_, Panel::Find) => w.focus(&self.search.focus_handle(cx), cx),
                    (Panel::Selection(from), Panel::Selection(to)) if !matches!(to, Lookup::Preview(_)) => {
                        if let Some(index) = from.choice_index() {
                            cx.on_next_frame(w, move |s, w, cx| {
                                if s.panel == Panel::Selection(to) { s.controls.focus_index("lookup-choice", index, w, cx); }
                            });
                        } else if active == Some("lookup-choice") {
                            if let Some(index) = from.tool_index() { self.controls.focus_index("selection-action", index, w, cx); }
                        } else if active != Some("selection-action") {
                            w.focus(&self.focus, cx);
                        }
                    }
                    _ => w.focus(&self.focus, cx),
                }
                if self.panel.side() { self.open_side(self.panel, self.chrome_motion.panel_trigger); }
            }
            Action::Dismiss=>{
                self.lookup.clear();
                let origin = self.chrome_motion.panel_trigger.take();
                let keep_toolbar_focus = self.panel.side() && !self.settings_focus.contains_focused(w, cx)
                    && self.controls.current(w).is_some_and(|(name, bounds)| {
                        !matches!(name, "nav-entry" | "remove") && bounds.center().y < px(self.page_top_in_window())
                    });
                let return_to = if matches!(self.panel, Panel::BookmarkMenu | Panel::BookmarkEditor) {
                    Some("bookmark")
                } else if self.panel == Panel::Zoom {
                    Some("zoom-menu")
                } else if self.panel == Panel::Speech {
                    if self.voice.preview.is_some() { self.stop_reading(); }
                    self.voice.dropdown = None;
                    Some(match self.voice.sheet {
                        voice::Sheet::Rate => "tts-rate",
                        voice::Sheet::Style => "tts-styles",
                        voice::Sheet::Voices => "tts-voices",
                    })
                } else if self.panel.navigation() || matches!(self.panel, Panel::Settings | Panel::Help) {
                    origin.filter(|name| self.controls.bounds(name).is_some())
                } else { None };
                if self.panel.side() { self.sides.close(Panel::None); }
                self.panel=Panel::None;
                self.selection=None;
                if !keep_toolbar_focus {
                    if let Some(name) = return_to { self.controls.focus(name, w, cx); }
                    else { w.focus(&self.focus, cx); }
                }
            }
            Action::Voice(cmd)=>self.voice_cmd(cmd,w,cx),
            Action::Immersive(b)=>{self.prefs.immersive=b;self.save();}
            Action::FullScreen=>w.toggle_fullscreen(),
            Action::Mode(m)=>{self.prefs.set_mode(m);changed=true;}
            Action::SingleSheet(i)=>self.toggle_single(i,w,cx),
            Action::Fit(f)=>{
                if f != self.prefs.fit || f == Fit::Actual {
                    self.prefs.zoom = if f == Fit::Actual { 100. } else { self.current_zoom() };
                    self.facing.manual = self.session.kind == "comic";
                    self.facing.leading = 0.;
                }
                self.prefs.fit=f;
                changed=true;
            }
            Action::Zoom(n) => self.step_zoom(n, None, w, cx),
            Action::ResetZoom => self.change_zoom(100, None, w, cx),
            Action::ToggleTray=>{self.prefs.tray = !self.prefs.tray;changed=true;}
            Action::Toolbar => {
                self.chrome_motion.hide_after = None;
                self.peek = false;
                self.toolbar = !self.toolbar;
                changed = true;
            }
            Action::Bookmark => self.add_bookmark(),
            Action::ClearBookmarks => {
                if self.panel == Panel::BookmarkMenu && !self.session.marks.is_empty() {
                    self.session.marks.clear();
                    self.save();
                }
            }
            Action::Effect(e)=>{
                self.prefs.set_effect(e);
                if e == Effect::Page {
                    self.message("책넘김 효과는 두장보기에서 적용되며, 몰입형 배경과 함께 사용할 수 있습니다.", cx);
                }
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
            Action::PaperList => {
                self.paper_open = !self.paper_open;
                self.paper_scroll = ScrollHandle::new();
                self.controls.focus("paper-select", w, cx);
            }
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
                self.controls.focus("font-select", w, cx);
            }
            Action::Typeface(index)=>changed=self.pick_font(index),
            Action::Reset=>{
                self.prefs.reset_reader(self.session.kind);
                changed=true;
            }
            Action::Find=>self.find(w,cx),
            Action::Result(i)=>self.choose_result(i,w,cx),
            Action::SelectMark(highlight,i)=>{
                if self.panel == Panel::BookmarkMenu {
                    self.panel = Panel::None;
                    self.controls.focus("bookmark", w, cx);
                }
                let index = if highlight { self.session.marks.len() + i } else { i };
                if highlight || i < self.session.marks.len() { self.follow_mark(index, w, cx); }
            }
            Action::RemoveMark(highlight,i)=>{
                let list=if highlight {&mut self.session.highlights}else{&mut self.session.marks};
                if i < list.len() {
                    list.remove(i);
                    if highlight { self.notes_version += 1; }
                    if let Some((name @ ("remove" | "remove-bookmark"), _)) = self.controls.current(w) {
                        if list.is_empty() {
                            if name == "remove-bookmark" { self.controls.focus("dismiss", w, cx); }
                            else { self.controls.focus_index("nav-tab", 1, w, cx); }
                        } else {
                            let target = if name == "remove" { "remove" } else { "remove-bookmark" };
                            self.controls.focus_index(target, i.min(list.len() - 1), w, cx);
                        }
                    }
                    self.save();
                }
            }
            Action::FindSelected=>{
                if let Some((_,_,_,value))=self.selected() {
                    let query=lookup::query(&value);
                    if !query.is_empty() {
                        self.selection=None;
                        self.search.update(cx,|s,cx|s.set(&query,w,cx));
                        self.find(w,cx);
                        w.focus(&self.search.focus_handle(cx),cx);
                        self.search.update(cx, |s, cx| s.highlight_all(w, cx));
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
                    if copied {
                        self.notify_message(Tone::Success, "조회 결과를 복사했습니다.", cx);
                    } else {
                        self.notify_message(Tone::Error, "클립보드에 복사하지 못했습니다.", cx);
                    }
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
                if let Some(selection) = self.selection
                    && let Some(page) = self.text_at(selection.page)
                    && let Some(range) = selection.byte_range(&page)
                    && let Some(passage) = page.value.get(range)
                {
                    let text = lookup::plain_text(passage, usize::MAX);
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                    if cx.read_from_clipboard().and_then(|c|c.text()).as_deref()==Some(&text) {
                        self.notify_message(Tone::Success, "텍스트를 복사했습니다.", cx);
                        self.panel=Panel::None;
                        self.selection=None;
                    } else {
                        self.notify_message(Tone::Error, "텍스트를 복사할 수 없습니다.", cx);
                    }
                }
            }
            Action::Highlight(i)=>self.highlight(i,cx),
        }
        match action {
            Action::Paper(_) => self.controls.focus("paper-select", w, cx),
            Action::Typeface(_) => self.controls.focus("font-select", w, cx),
            Action::Toolbar => w.focus(&self.focus, cx),
            _ => {}
        }
        self.restore_side();
        if changed {self.relayout(w,cx);}
        cx.notify();
    }

    pub(super) fn find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.open_side(Panel::Find, None);
        self.submitted = self.search.read(cx).content.trim().to_owned();
        if self.submitted != self.search.read(cx).content {
            self.search.update(cx, |s, cx| s.set(&self.submitted, w, cx));
        }
        self.schedule_find(false);
        cx.notify();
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

    pub(super) fn selection_range(&self, page: usize, text: &Text) -> Option<std::ops::Range<usize>> {
        let s = self.selection.filter(|s| s.page == page)?;
        s.byte_range(text)
    }

    pub(super) fn selected(&self)->Option<(usize,usize,usize,String)> {
        let page = self.selection?.page;
        let text = self.text_at(page)?;
        let range = self.selection_range(page, &text)?;
        let value = text.value.get(range.clone())?.chars().take(8192).collect();
        Some((page, range.start, range.end, value))
    }

    fn highlight(&mut self,color:usize,cx:&mut Context<Self>) {
        let Some((page,start,end,text))=self.selected() else {return;};
        if text.trim().is_empty() {return;}
        let loc=self.loc(page).map(|(a,b)|(a,b+start));
        let snippet = lookup::plain_text(&text, 120);
        let mut extra = serde_json::Map::new();
        if snippet != text { extra.insert("snippet".into(), Value::String(snippet)); }
        annotations::add(&mut self.session.highlights,Mark{page_index:page,loc,start,end,text,color,
            created_at:chrono::Local::now().to_rfc3339(),imported:None,source_id:None,marker_color:None,extra});
        self.notes_version += 1;
        self.selection = None;
        self.open_side(Panel::Highlights, None);
        self.sides.left = ScrollHandle::new();
        self.save();
        cx.notify();
    }

    fn scroll_panel_key(&self, key: &str, shift: bool, cx: &mut Context<Self>) -> bool {
        let scroll = self.scroll_for(self.panel);
        Self::scroll_list_key(scroll, self.panel.navigation() || self.panel == Panel::Settings, key, shift, cx)
    }

    fn scroll_list_key(scroll: &ScrollHandle, browser_step: bool, key: &str, shift: bool, cx: &mut Context<Self>) -> bool {
        let mut offset = scroll.offset();
        let extent = scroll.max_offset().y;
        let height = scroll.bounds().size.height;
        let (line, page) = if browser_step {
            (px(40.), (height - px(40.)).max(height * 0.875))
        } else {
            (px(58.), (height * 0.9).max(px(58.)))
        };
        let delta = match key {
            "home" => -offset.y,
            "end" => -extent - offset.y,
            "up" => line,
            "down" => -line,
            "pageup" => page,
            "pagedown" => -page,
            "space" if shift => page,
            "space" => -page,
            _ => return false,
        };
        offset.y = (offset.y + delta).clamp(-extent, px(0.));
        scroll.set_offset(offset);
        cx.notify();
        true
    }

    pub(super) fn key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        self.focus_target_side(w, cx);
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
            let photo = self.interaction.photo.as_ref();
            let op = match key {
                "escape" if !e.is_held => Cmd::Close,
                "tab" if !cmd && !mods.alt => {
                    let controls: &[&str] = match photo {
                        Some(p) if p.zoom > 1. => &["epub-photo-close", "epub-photo-minus", "epub-photo-fit", "epub-photo-plus"],
                        Some(_) => &["epub-photo-close"],
                        None => &["site-cancel", "site-open"],
                    };
                    let active = self.controls.current(w).map(|(id, _)| id);
                    let next = controls.iter().position(|id| Some(*id) == active)
                        .map(|i| (i + if mods.shift { controls.len() - 1 } else { 1 }) % controls.len())
                        .unwrap_or(if mods.shift { controls.len() - 1 } else { 0 });
                    self.controls.focus(controls[next], w, cx);
                    cx.notify();
                    return;
                }
                "+" | "=" if photo.is_some() => Cmd::Zoom(1),
                "-" if photo.is_some() => Cmd::Zoom(-1),
                "0" if photo.is_some() => Cmd::Zoom(0),
                _ => return,
            };
            self.interaction_cmd(op,w,cx);
            return;
        }
        if self.control_key(e, w, cx) {
            cx.stop_propagation();
            return;
        }
        if matches!(self.panel, Panel::BookmarkEditor | Panel::BookmarkMenu) {
            cx.stop_propagation();
            if key == "escape" && !e.is_held { self.action(Action::Dismiss, w, cx); }
            else if !cmd && !mods.alt { self.scroll_panel_key(key, mods.shift, cx); }
            return;
        }
        if self.panel==Panel::Help {
            cx.stop_propagation();
            match key {
                "escape"|"f1"|"/"|"?" if !e.is_held => {
                    if key == "escape" { self.sides.close(Panel::None); }
                    self.action(Action::Dismiss, w, cx);
                }
                "tab" => {
                    let current = match self.controls.current(w).map(|(id, _)| id) {
                        Some("dismiss") => 0,
                        Some("help-tab") => self.controls.index(w).unwrap_or_default() + 1,
                        _ => if mods.shift { 0 } else { 5 },
                    };
                    let next = (current + if mods.shift { 5 } else { 1 }) % 6;
                    if next == 0 { self.controls.focus("dismiss", w, cx); }
                    else { self.controls.focus_index("help-tab", next - 1, w, cx); }
                    cx.notify();
                }
                "left" | "right" => {
                    let in_tabs = self.controls.current(w).is_some_and(|(id, _)| id == "help-tab");
                    let from = if in_tabs { self.controls.index(w).unwrap_or_default() } else { self.help_topic };
                    let next = (from + if key == "left" { 4 } else { 1 }) % 5;
                    self.action(Action::Help(next), w, cx);
                    if in_tabs { self.controls.focus_index("help-tab", next, w, cx); }
                }
                _ => { self.scroll_panel_key(key, mods.shift, cx); }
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
            if matches!(level, Lookup::Preview(_)) && !cmd && !mods.alt && self.scroll_panel_key(key, mods.shift, cx) {
                cx.stop_propagation();
                return;
            }
            if level!=Lookup::Menu && !(cmd && key=="c") {
                cx.stop_propagation();
                return;
            }
        }
        // A focused dropdown option is a button. Arrow and page keys scroll
        // its list while Tab moves focus and Enter activates the option.
        if !cmd && !mods.alt && self.panel == Panel::Settings && (self.paper_open || self.typefaces.open)
            && let Some((name, _)) = self.controls.current(w)
            && matches!(name, "paper" | "typeface") {
            let scroll = if name == "paper" { &self.paper_scroll } else { &self.typefaces.scroll };
            if Self::scroll_list_key(scroll, true, key, mods.shift, cx) {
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
        if self.scroller.editing.is_some() && self.scroll_input.focus_handle(cx).is_focused(w) {
            if self.scroll_input.read(cx).marked_range.is_some() { return; }
            if matches!(key, "escape" | "enter") {
                if key == "escape" { self.scroller.editing = None; } else { self.commit_amount(cx); }
                w.focus(&self.focus, cx);
                cx.notify();
                cx.stop_propagation();
            }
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
                self.find(w,cx);
            } else if key=="escape" {self.action(Action::Dismiss,w,cx);}
            return;
        }
        if key != "escape" && (self.panel != Panel::None || self.facing.menu.is_some()
            || self.scroller.menu.is_some() || self.soundtrack.menu) {
            if (self.panel.navigation() || self.panel == Panel::Settings && !self.paper_open && !self.typefaces.open)
                && !mods.alt && !cmd {
                self.scroll_panel_key(key, mods.shift, cx);
            }
            if cmd && key == "c" && matches!(self.panel, Panel::Selection(_)) {
                self.action(Action::Copy, w, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.panel==Panel::None && self.interaction.back()
            && (key=="backspace" || mods.alt && key=="left") {
            cx.stop_propagation();
            if !e.is_held {self.interaction_cmd(interactions::Cmd::Back,w,cx);}
            return;
        }
        if (cmd || mods.alt) && matches!(key, "1" | "2" | "3" | "p" | "s" | "h" | "g" | "t" | "?" | "/" | "f1" | "," | "space") {
            return;
        }
        if self.voice.open && (key=="escape" || (key=="space" && !cmd && !mods.alt && !mods.shift)) {
            cx.stop_propagation();
            if e.is_held {return;}
            if key=="escape" {
                let close_sheet = self.panel == Panel::Speech && match self.voice.sheet {
                    voice::Sheet::Style => true,
                    voice::Sheet::Rate => false,
                    voice::Sheet::Voices => self.controls.current(w).is_some_and(|(id, _)| {
                        matches!(id, "tts-voices" | "voice-select" | "voice-preview" | "voice-manage")
                    }),
                };
                if close_sheet || !matches!(self.panel, Panel::None | Panel::Speech) {
                    self.action(Action::Dismiss, w, cx);
                } else { self.voice_cmd(voice::Cmd::Close, w, cx); }
            } else if self.panel==Panel::None {self.voice_cmd(voice::Cmd::Play,w,cx);}
            return;
        }
        if self.scrolling() && (matches!(key,"pageup"|"up"|"pagedown"|"down"|"space"|"g")
            || key=="escape" && (self.scroller.menu.is_some() || self.scroller.auto)) {
            match key {
                "escape" if self.scroller.menu.is_some()=>self.scroller.menu=None,
                "escape" if self.scroller.auto=>self.scroller.stop(),
                "pageup"|"up"=>self.navigate(-1,w,cx),
                "pagedown"|"down"|"space"=>self.page_key(if mods.shift {-1}else{1},e.is_held,w,cx),
                _=>return,
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let dir=if self.reversed_arrows() {-1}else{1};
        let action=match key {
            "escape" if self.facing.menu.is_some() => {
                self.facing.menu = None;
                self.focus.focus(w, cx);
                cx.stop_propagation();
                cx.notify();
                return;
            }
            "escape" if self.drag.is_some()=>{
                self.drag=None;
                self.release_turn(true,cx);
                cx.notify();
                return;
            }
            "escape" if self.panel!=Panel::None || self.selection.is_some()=>Action::Dismiss,
            "escape" if w.is_fullscreen()=>Action::FullScreen,
            "escape"=>{self.finish();w.remove_window();return;}
            "c" if cmd=>Action::Copy,
            "right"=>Action::Move(dir),
            "left"=>Action::Move(-dir),
            "down"|"pagedown"=>Action::Move(1),
            "up"|"pageup"=>Action::Move(-1),
            "home"=>Action::Boundary(false),
            "end"=>Action::Boundary(true),
            "b" if !e.is_held=>Action::Bookmark,
            "l" if self.session.kind != "comic" && !cmd && !mods.alt => Action::Panel(Panel::Contents),
            "h" if self.selection.is_some()=>Action::Highlight(0),
            "h" if self.session.kind != "comic" => Action::Panel(Panel::Highlights),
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
            "enter" if !e.is_held => Action::FullScreen,
            "f11" => Action::FullScreen,
            ","|"s"=>Action::Panel(Panel::Settings),
            "?"|"/"|"f1"=>Action::Panel(Panel::Help),
            "["=>Action::Adjacent(-1),
            "]"=>Action::Adjacent(1),
            "t"=>Action::ToggleTray,
            "g" if self.can_seek()=>{
                if !self.toolbar {self.action(Action::Toolbar,w,cx);}
                w.focus(&self.page_input.focus_handle(cx),cx);
                return;
            }
            _=>return,
        };
        if let Action::Move(n)=action {
            self.page_key(n,e.is_held,w,cx);
        } else {
            self.action(action,w,cx);
        }
        cx.stop_propagation();
    }

    fn page_key(&mut self,delta:i32,held:bool,w:&mut Window,cx:&mut Context<Self>) {
        // Reaching the boundary while holding a key is not a second press.
        if held && delta>0 && self.at_end() {return;}
        self.action(Action::Move(delta),w,cx);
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
        if self.panel!=Panel::None && !self.panel.side() {
            self.action(Action::Dismiss,w,cx);
            return;
        }
        if self.panel.side() {
            self.paper_open = false;
            self.typefaces.open = false;
            cx.notify();
        }
        if self.animation.is_some() || self.reflowing {return;}
        self.selection=None;
        let x=f32::from(e.position.x);
        let y=f32::from(e.position.y)-self.page_top_in_window();
        if self.scrolling() && x>=self.stage().w-10. {
            let (top,height)=self.thumb();
            let grab=if (top..=top+height).contains(&y) {y-top}else{height*0.5};
            self.drag_thumb(y,grab,w,cx);
            return;
        }
        let places=self.places(self.page);
        if !e.modifiers.alt && self.interact(&places,x,y,w,cx) {return;}
        self.wheel_buttons.press(MouseButton::Left);
        if self.voice.state().0 {self.stop_reading();}
        if e.click_count>=2 {self.action(Action::FullScreen,w,cx);return;}
        if !self.panel.side() && self.curl_allowed() && !e.modifiers.alt {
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
                        self.original_selection.take();
                        let anchor = Selection::caret(&text, first, u, v);
                        self.drag = Some(Drag::Select { page: place.index, anchor, x, y });
                        return;
                    }
                }
            }
        }
        // Open side panels permit text selection but block page-turn gestures.
        if self.panel.side() { return; }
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
        self.hover_toolbar(f32::from(e.position.y) - self.titlebar, cx);
        if e.pressed_button.is_none() { self.wheel_buttons = WheelButtons::default(); }
        if e.pressed_button != Some(MouseButton::Left)
            && matches!(self.drag, Some(Drag::Slider(_) | Drag::Zoom | Drag::SpeechRate | Drag::SpeechStyle(..) | Drag::PanelThumb(_) | Drag::OptionThumb(..) | Drag::ScrollAmount(_))) {
            self.drag=None;
            cx.notify();
        }
        if self.drag.is_none() || e.pressed_button!=Some(MouseButton::Left) {return;}
        let x=f32::from(e.position.x);
        let y=f32::from(e.position.y)-self.page_top_in_window();
        match self.drag.take() {
            Some(Drag::SpeechStyle(range, bounds, _)) => {
                self.drag = Some(Drag::SpeechStyle(range, bounds, range.at(x, bounds)));
                cx.notify();
            }
            Some(Drag::SpeechRate) => {
                self.set_speech_rate(self.rate_at(e.position.y.into()), w, cx);
                self.drag = Some(Drag::SpeechRate);
            }
            Some(Drag::Zoom) => {
                self.set_zoom_at(x, w, cx);
                self.drag = Some(Drag::Zoom);
            }
            Some(Drag::OptionThumb(grab, scale)) => {
                if !self.paper_open && !self.typefaces.open { return; }
                let menu = if self.paper_open { &self.paper_scroll } else { &self.typefaces.scroll };
                let position = f32::from(e.position.y - menu.bounds().top());
                menu.set_offset(point(px(0.), px(-((position - grab) * scale).clamp(0., f32::from(menu.max_offset().y)))));
                self.drag = Some(Drag::OptionThumb(grab, scale));
                cx.notify();
            }
            Some(Drag::PanelThumb(grab)) => {
                self.move_panel_thumb(f32::from(e.position.y - self.scroll_for(self.panel).bounds().origin.y), grab);
                self.drag = Some(Drag::PanelThumb(grab));
                cx.notify();
            }
            Some(Drag::ScrollAmount(_)) => {
                self.preview_amount(x, cx);
            }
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
            Some(Drag::Select { page, anchor, x: sx, y: sy }) => {
                if (x - sx).abs().max((y - sy).abs()) >= 4.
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
                    if let Some(last) = nearest {
                        let focus = Selection::caret(&text, last, u, v);
                        self.selection = (anchor != focus).then_some(Selection { page, anchor, focus });
                        self.selection_point = (x, y + self.top());
                        cx.notify();
                    }
                } else if self.selection.take().is_some() {
                    cx.notify();
                }
                self.drag = Some(Drag::Select { page, anchor, x: sx, y: sy });
            }
            Some(Drag::Pan(px,py))=>{
                self.reposition(py-y,x-px,w,cx);
                self.drag=Some(Drag::Pan(x,y));
            }
            Some(Drag::Tap(px,py,began))=>{
                let moved = (px - x).abs() + (py - y).abs() > 6.;
                if moved && (self.scrolling() || {
                    let limit = self.pan_bounds();
                    limit.w > 0. || limit.h > 0.
                }) {
                    self.reposition(py-y,x-px,w,cx);
                    self.drag=Some(Drag::Pan(x,y));
                } else {self.drag=Some(Drag::Tap(px,py,began));}
            }
            None=>{}
        }
    }

    pub(super) fn mouse_up(&mut self,e:&MouseUpEvent,w:&mut Window,cx:&mut Context<Self>) {
        match self.drag.take() {
            Some(Drag::SpeechStyle(range, bounds, _)) => {
                self.voice_cmd(voice::Cmd::Adjust(range, range.at(e.position.x.into(), bounds)), w, cx);
            }
            Some(Drag::SpeechRate) => self.set_speech_rate(self.rate_at(e.position.y.into()), w, cx),
            Some(Drag::Zoom) => self.set_zoom_at(e.position.x.into(), w, cx),
            Some(Drag::ScrollAmount(_)) => {
                self.action(Action::ScrollSet(scroll::Field::Keyboard, self.amount_at(e.position.x.into())), w, cx);
            }
            Some(Drag::Slider(_))=>self.finish_seek(e.position.x.into(),w,cx),
            Some(Drag::Setting(option,left,width,_))=>{
                self.action(Action::Adjust(option,option.at(e.position.x.into(),left,width)),w,cx);
            }
            Some(Drag::Volume(..))=>self.save(),
            Some(Drag::Illustration{page,asset,x,y})=>{
                let dx=f32::from(e.position.x)-x;
                let dy=f32::from(e.position.y)-self.page_top_in_window()-y;
                if dx.abs().max(dy.abs())<8. {self.enlarge(page,asset,cx);}
            }
            Some(Drag::Edge{start,y,left,started:true})=>{
                let point=(f32::from(e.position.x),f32::from(e.position.y)-self.page_top_in_window());
                self.drag_turn((start,y),point,left,w,cx);
                self.release_turn(false,cx);
            }
            Some(Drag::Edge{left,start,..}) if start<self.viewport.w*0.38 || start>self.viewport.w*0.62=>{
                self.navigate(if left^self.prefs.rtl {-1}else{1},w,cx);
            }
            Some(Drag::Select { .. }) if self.selection.is_some() => {
                if self.selected().is_some_and(|s| !s.3.trim().is_empty()) {
                    self.panel = Panel::Selection(Lookup::Menu);
                } else {
                    self.selection = None;
                }
                cx.notify();
            }
            Some(Drag::Tap(x,y,began))=>{
                let dx=f32::from(e.position.x)-x;
                let dy=f32::from(e.position.y)-self.page_top_in_window()-y;
                if !self.scrolling() && let Some(step)=swipe(dx,dy,began.elapsed(),self.prefs.rtl) {
                    self.navigate(step,w,cx);
                } else if dx.abs()+dy.abs()<=6. && (x<self.viewport.w*0.38 || x>self.viewport.w*0.62) {
                    self.navigate(if (x<self.viewport.w*0.5)^self.prefs.rtl {-1}else{1},w,cx);
                }
            }
            _=>{}
        }
    }

    pub(super) fn wheel(&mut self,e:&ScrollEvent,w:&mut Window,cx:&mut Context<Self>) {
        let delta = e.delta.pixel_delta(px(42.));
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        if dx == 0. && dy == 0. { return; }
        if self.wheel_buttons.zooming() || e.modifiers.platform || e.modifiers.control {
            if self.wheel_buttons.left {
                if matches!(self.drag, Some(Drag::Edge { started: true, .. })) { self.cancel_motion(w, cx); }
                self.drag = None;
                self.selection = None;
            }
            if matches!(self.panel, Panel::Help | Panel::Selection(_)) { return; }
            let distance = if dy.abs() >= dx.abs() { dy } else { dx };
            let pointer = (e.position.x.into(), f32::from(e.position.y) - self.page_top_in_window());
            self.step_zoom(if distance > 0. { 10 } else { -10 }, Some(pointer), w, cx);
            cx.stop_propagation();
            return;
        }
        if matches!(self.panel, Panel::Help | Panel::Selection(_)) { return; }
        let end = self.at_end();
        let at_boundary = end && self.animation.is_none() && !self.scrolling();
        let allow_next = self.adjacent.wheel(e, at_boundary);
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
        if end && d<0. && !allow_next {return;}
        if d.abs()>=3. {
            self.last_wheel=Some(Instant::now());
            self.navigate(if d<0. {1}else{-1},w,cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leaf::TextOrientation;

    #[test]
    fn drag_endpoints_select_between_carets_in_both_directions() {
        let mut text = Text::default();
        for (i, letter) in ["아", "직", " ", "가"].iter().enumerate() {
            text.push(letter, Rect { x: i as f32 * 10., y: 0., w: 10., h: 20. });
        }
        let select = |a, x, b, y| {
            let anchor = Selection::caret(&text, a, x, 10.);
            let focus = Selection::caret(&text, b, y, 10.);
            let range = Selection { page: 0, anchor, focus }.byte_range(&text)?;
            text.value.get(range)
        };
        assert_eq!(select(0, 2., 3, 32.), Some("아직 "));
        assert_eq!(select(0, 8., 3, 38.), Some("직 가"));
        assert_eq!(select(0, 2., 3, 38.), Some("아직 가"));
        assert_eq!(select(0, 8., 3, 32.), Some("직 "));
        assert_eq!(select(0, 5., 3, 35.), Some("아직 "));
        assert_eq!(select(3, 38., 0, 8.), Some("직 가"));
        assert_eq!(select(3, 32., 0, 2.), Some("아직 "));
        assert_eq!(select(0, 2., 0, 8.), Some("아"));
        assert_eq!(select(0, 1., 0, 5.), None);
    }

    #[test]
    fn caret_advances_along_the_local_reading_direction() {
        let mut text = Text::default();
        text.push("글", Rect { x: 10., y: 20., w: 20., h: 24. });
        for (direction, after) in [
            (TextOrientation::Horizontal, (24., 32.)),
            (TextOrientation::Vertical, (20., 38.)),
            (TextOrientation::Clockwise, (20., 38.)),
            (TextOrientation::Flipped, (16., 32.)),
            (TextOrientation::CounterClockwise, (20., 26.)),
        ] {
            text.orientations = vec![(0, direction)];
            assert_eq!(Selection::caret(&text, 0, after.0, after.1), 1);
            assert_eq!(Selection::caret(&text, 0, 40. - after.0, 64. - after.1), 0);
        }
    }

    #[test]
    fn right_button_opens_the_menu_only_if_the_wheel_was_not_used() {
        let mut buttons = WheelButtons::default();
        buttons.press(MouseButton::Right);
        buttons.press(MouseButton::Left);
        assert!(buttons.zooming());
        assert!(!buttons.release(MouseButton::Right));
        assert!(buttons.zooming());
        assert!(!buttons.release(MouseButton::Left));
        assert!(!buttons.zooming());
        buttons.press(MouseButton::Right);
        assert!(buttons.release(MouseButton::Right));
        assert!(!buttons.release(MouseButton::Right));
    }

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
