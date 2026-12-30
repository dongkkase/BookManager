use super::*;

#[path="voice_view.rs"]
mod voice_view;

#[path = "dropdown.rs"]
mod dropdown;

#[path = "navigation.rs"]
mod navigation;

#[path = "selection.rs"]
mod selection;

// Several labels have a different meaning in the viewer and the library.
// The selection toolbar also uses "하이라이트" for an action, not a list.
pub(super) fn panel_text(key: &str) -> &str {
    let variants = match key {
        "삭제" => ["Delete", "削除"],
        "하이라이트" => ["Highlights", "ハイライト"],
        "검색 중..." => ["Searching...", "検索中..."],
        "검색 결과가 없습니다." => ["No search results.", "検索結果がありません。"],
        "표시" => ["Display", "表示"],
        "읽기" => ["Reading", "読書"],
        "시스템 폰트" => ["System fonts", "システムフォント"],
        "초기화" => ["Reset", "初期化"],
        "원본" => ["Original", "原本"],
        _ => return crate::interface::tr(key),
    };
    [key, variants[0], variants[1]][crate::interface::current()]
}

fn title(name:&'static str)->Div {
    label(name,13.,800.,chrome().accent).flex_none().mt(px(6.))
}

fn hint(s:impl crate::interface::Caption)->Div {
    div().text_size(px(crate::interface::size(11.))).line_height(px(crate::interface::size(18.))).text_color(rgb(chrome().muted)).child(s.caption())
}

fn subtitle(name:&'static str)->Div {label(name,12.,600.,chrome().ink).flex_none().mb(px(-5.))}

fn field_title(name: &'static str) -> Div {
    label(name, 12., 400., chrome().ink).flex_none().mb(px(-3.))
}

fn selected_ring() -> Vec<gpui::BoxShadow> {
    let mut ring = shadow((chrome().tint << 8) | 255, 0., 0.);
    ring[0].spread_radius = px(2.);
    ring
}

fn choices(reader: &Reader, cx:&Context<Reader>,id:&'static str,items:&[(&'static str,&'static str,bool,Action)])->Div {
    choices_except(reader,cx,id,items,None)
}

fn choices_except(reader: &Reader, cx:&Context<Reader>,id:&'static str,items:&[(&'static str,&'static str,bool,Action)],disabled:Option<usize>)->Div {
    let icons = !items[0].1.is_empty();
    let background = id == "background-kind";
    let size = if icons { 11. } else if background { 13.33 } else { 12. };
    let height = if icons { 46. } else if background { 32. } else { 34. };
    let mut group=row().items_stretch().flex_none().w_full().min_h(px(height))
        .when(!icons, |n| n.h(px(height)))
        .rounded(px(8.)).overflow_hidden().border_1().border_color(rgb(chrome().line))
        .gap(px(1.)).bg(rgb(chrome().line));
    for (i,&(text,name,active,action)) in items.iter().enumerate() {
        let key = Button::Panel(id, i);
        let command = matches!(action, Action::ReadLookup | Action::OpenLookup);
        let color=if active {chrome().accent}else{chrome().ink};
        let bg = if active { chrome().tint } else { chrome().panel };
        let hover = if active && !command { 0. } else { key.amount(reader) };
        let node=col().items_center().justify_center().flex_1().min_w_0().gap(px(3.))
            .when_else(icons, |n| n.p(px(4.)), |n| n.px(px(8.)).overflow_hidden())
            .bg(rgb(mix(bg, chrome().hover, hover)))
            .when(icons, |n| n.child(icon(name, 16., if name == "left_read" || name.starts_with("read_mode_")
                || matches!(name, "slide_navigation" | "fit_width_or_height" | "fit_height" | "show_full_size" | "fit_to_page") {
                    if chrome().dark { chrome().ink } else { 0x474747 }
                } else { color })
                .when(name == "left_read" && i == 0, |svg| svg.with_transformation(
                    gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI))))))
            .child(label(text, size, 400., color).text_center()
                .when_else(icons, |n| n.whitespace_normal().line_height(px(size * 1.2)),
                    |n| n.w_full().truncate()));
        // A highlighted lookup command is still actionable. Clicking a selected
        // toggle, on the other hand, must not invert the current setting.
        group = if disabled == Some(i) {
            group.child(node.opacity(0.45))
        } else {
            let button = if icons { Controls::inset_target(node, (id, i), cx) }
                else { Controls::target(node, (id, i), cx) };
            let button = if active && !command { button.cursor_pointer() }
                else { activate(button, action, cx) };
            group.child(key.watch(button, cx))
        };
    }
    group
}

impl Reader {
    fn header(&self,cx:&Context<Self>,name:&'static str)->Div {
        let c = chrome();
        let key = Button::Panel("dismiss", 0);
        let t = key.amount(self);
        let close = center().size(px(30.)).rounded(px(8.)).bg(rgb(mix(c.soft, c.hover, t)))
            .child(icon("ReaderXmark", 15., mix(c.muted, c.ink, t)));
        row().w_full().flex_none().pt(px(16.)).pb(px(12.)).border_b_1().border_color(rgb(c.line))
            .child(label(name,18.,830.,c.ink)).child(grow())
            .child(key.watch(tap(cx, "dismiss", Action::CloseSide(Panel::Settings), close), cx))
    }

    fn theme_choices(&self,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let epub=self.session.reflowable();
        let mut themes=col().flex_none().w_full().gap(px(7.));
        let first=if epub && !p.optimized {0}else{1};
        let mut pair=row().w_full().flex_none().gap(px(7.));
        for (i,&(name,bg,ink)) in layout::THEMES.iter().enumerate().skip(first) {
            if i>first && (i-first)%2==0 {
                themes=themes.child(pair);
                pair=row().w_full().flex_none().gap(px(7.));
            }
            let selected=p.theme==i && (epub || !p.immersive && p.backdrop()==bg);
            let disk=div().size(px(18.)).flex_none().rounded_full().border_1().border_color(rgb(chrome().edge))
                .bg(gpui::linear_gradient(135.,gpui::linear_color_stop(rgb(bg),0.49),
                    gpui::linear_color_stop(rgb(ink),0.51)));
            let cell=row().flex_1().px(px(9.)).h(px(34.)).gap(px(9.)).rounded(px(8.))
                .border_1().border_color(rgb(if selected {chrome().accent}else{chrome().edge}))
                .bg(rgb(if selected {chrome().tint}else{chrome().panel})).when(selected, |n| n.shadow(selected_ring()))
                .child(disk).child(line(panel_text(name),13.33,400.,chrome().ink));
            let key = Button::Panel("theme", i);
            let cell = cell.when(!selected, |n| n.bg(rgb(mix(chrome().panel, chrome().hover, key.amount(self)))));
            pair = pair.child(key.watch(tap(cx, ("theme", i), Action::Theme(i), cell), cx));
        }
        if first==0 {pair=pair.child(div().flex_1());}
        let (_,paper,ink)=layout::THEMES[p.theme.clamp(first,layout::THEMES.len()-1)];
        themes.child(pair).when(!epub || p.optimized,|d|d.child(
            center().w_full().h(px(56.)).mt(px(3.)).rounded(px(4.)).border_1().border_color(rgb(chrome().line)).bg(rgb(paper))
                .child(label("Aa 가나다",18.,400.,ink))))
    }

    fn reader_range(&self,option:typesetting::Range,cx:&Context<Reader>)->Div {
        let (name,min,max,_,unit)=option.spec();
        // Match the input border, horizontal padding and the center of the 15px thumb.
        let inset = 1. + 12. + 7.5;
        let width = 340. - 17. - self.settings_end() - 26. - 2. * inset;
        let left = self.viewport.w - 340. + 17. + 13. + inset;
        let n=match &self.drag {
            Some(Drag::Setting(field,_,_,value)) if *field==option=>*value,
            _=>option.read(&self.prefs),
        };
        let ratio=(n-min) as f32/(max-min) as f32;
        let (track, edge) = if chrome().dark { (chrome().line, chrome().edge) } else { (0xefefef, 0xb1b1b1) };
        let track=div().relative().w_full().h(px(34.)).flex_none()
            .child(at(1.,13.,width + 2. * inset - 2.,8.).rounded(px(4.)).bg(rgb(track)).border_1().border_color(rgb(edge)))
            .child(at(1.,13.,inset - 1. + width * ratio,8.).rounded(px(4.)).bg(rgb(chrome().accent)))
            .child(at(inset - 7.5+width*ratio,9.5,15.,15.).rounded_full().bg(rgb(chrome().accent)))
            .when(!crate::keyboard::is_passive(), |n| n.cursor_pointer().on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&gpui::MouseDownEvent,w,cx|{
                cx.stop_propagation();
                w.focus(&s.focus,cx);
                s.typefaces.open=false;
                s.paper_open=false;
                s.drag=Some(Drag::Setting(option,left,width,option.at(e.position.x.into(),left,width)));
                cx.notify();
            })));
        col().w_full().flex_none().gap(px(6.)).child(row().w_full().child(label(name,12.,400.,chrome().ink)).child(grow())
            .child(label(format!("{n}{unit}"),12.,800.,chrome().accent)))
            .child(Controls::target(track, ("type-range", option as usize), cx)
                .on_key_down(cx.listener(move |s, e: &gpui::KeyDownEvent, w, cx| {
                    if let Some(value) = option.key(&s.prefs, e.keystroke.key.as_str()) {
                        cx.stop_propagation();
                        s.action(Action::Adjust(option, value), w, cx);
                    }
                })))
    }

    pub(super) fn settings_end(&self) -> f32 {
        if self.sides.right.max_offset().y > px(0.) { 26. } else { 16. }
    }

    fn settings(&self, w: &Window, cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let epub=self.session.reflowable();
        let comic = self.session.kind == "comic";
        let display = panel_text("표시");
        let description = |key| {
            let width = 340. - 17. - self.settings_end();
            let lines = chrome_type(11., 400., chrome().muted).normal_lines(crate::interface::tr(key), px(width), None, w);
            shaped_paragraph(lines, width, 17.6)
        };
        // Reader reset is outside the last section. Comics keep the reset
        // inside it, and PDF ends with a field that also has a bottom margin.
        let bottom = if epub { 16. } else if comic { 46. } else { 60. };
        let mut list=col().id("settings-list").flex_1().w_full().overflow_y_scroll().track_scroll(&self.sides.right)
            .pl(px(17.)).pr(px(self.settings_end())).pt(px(16.)).pb(px(bottom)).gap(px(10.))
            .child(title("기본 보기").mt_0());
        if self.has_fit_choices() {
            list=list.child(subtitle("페이지 맞춤"))
                .child(choices(self,cx,"fit-mode",&[
                    ("가로 맞춤","fit_width_or_height",p.fit==Fit::Width,Action::Fit(Fit::Width)),
                    ("높이 맞춤","fit_height",p.fit==Fit::Height,Action::Fit(Fit::Height)),
                    ("전체 맞춤","show_full_size",p.fit==Fit::Full,Action::Fit(Fit::Full)),
                    ("원본 크기","fit_to_page",p.fit==Fit::Actual,Action::Fit(Fit::Actual)),
                ]));
        }
        list=list.child(subtitle("보기 모드"))
            .child(choices(self,cx,"setting-mode",&[
                ("자동 보기","read_mode_auto_page",p.mode==Flow::Auto,Action::Mode(Flow::Auto)),
                ("한장보기","read_mode_one_page",p.mode==Flow::Single,Action::Mode(Flow::Single)),
                ("두장보기","read_mode_double_page",p.mode==Flow::Spread,Action::Mode(Flow::Spread)),
                ("스크롤","read_mode_scroll",p.mode==Flow::Scroll,Action::Mode(Flow::Scroll)),
            ]));
        if comic && (p.mode == Flow::Auto || self.spread()) {
            list = list.child(subtitle("커버 표시")).child(choices(self,cx, "cover", &[
                ("두장보기에 포함", "read_mode_double_page", !p.cover_alone, Action::Cover),
                ("단독 표시", "read_mode_one_page", p.cover_alone, Action::Cover),
            ]));
        }
        if epub {
            list=list.child(subtitle("용지 판형")).child(self.paper_choices(cx))
                .child(description("페이지 보기에서 선택한 책의 비율을 유지하며 창 안에 맞춥니다. 스크롤 보기에는 적용하지 않습니다.")
                    .mt(px(3.)));
        }
        if self.scrolling() { list = list.child(self.scroll_preferences(cx)); }
        if comic {
            list = list.child(subtitle("읽기방향")).child(choices(self,cx, "direction", &[
                ("왼쪽에서 오른쪽", "left_read", !p.rtl, Action::Direction),
                ("오른쪽에서 왼쪽", "left_read", p.rtl, Action::Direction),
            ]));
        }
        list=list.child(subtitle("슬라이드 탐색 바"))
            .child(choices(self,cx,"tray-choice",&[("표시","slide_navigation",p.tray,Action::ToggleTray),
                ("숨기기","ReaderEyeSlash",!p.tray,Action::ToggleTray)]))
            .child(hairline(chrome().line).mt(px(14.))).child(title("배경"))
            .child(choices(self,cx,"background-kind",&[
                ("단색","",!p.immersive,Action::Immersive(false)),
                ("몰입형","",p.immersive,Action::Immersive(true)),
            ]))
            .when(!p.immersive,|d|d.child(row().flex_none().mt(px(2.)).w_full().justify_between()
                .children(layout::BACKGROUNDS.iter().enumerate().map(|(i,&(_,c))|{
                    let key = Button::Panel("background", i);
                    let t = if p.backdrop() == c { 1. } else { key.amount(self) };
                    let cell = div().size(px(31.)).rounded(px(5.)).bg(rgb(c))
                        .border_1().border_color(rgb(mix(chrome().edge, chrome().accent, t)))
                        .when(p.backdrop() == c, |n| n.shadow(selected_ring()));
                    key.watch(tap(cx, ("background", i), Action::Background(i), cell), cx)
                }))))
            .child(hairline(chrome().line).mt(px(if p.immersive { 16. } else { 4. })));
        if self.session.kind == "epub" {
            list=list.child(field_title("EPUB 표시 방식").mt(px(6.))).child(choices_except(self,cx,"epub-style",&[
                ("원본 스타일","ReaderBookOpen",!p.optimized,Action::Optimized(false)),
                ("읽기 최적화","ToolSliders",p.optimized,Action::Optimized(true)),
            ],self.original_only.then_some(1))).child(description(if self.original_only {"이 책은 원본 스타일로만 볼 수 있습니다."}
                else if p.optimized {"본문을 읽기 편하게 정리하고 원하는 글꼴과 여백으로 조절합니다."}
                else {"책의 글꼴과 배치를 유지하며 테마와 바깥 여백을 조절할 수 있습니다. 원본 테마를 선택하면 책의 색상을 사용합니다."})
                    .mt(px(4.)))
                .child(hairline(chrome().line).mt(px(4.)));
        } else if comic {
            list = list.child(title(display)).child(field_title("좌/우 방향키"))
                .child(choices(self,cx, "arrow-keys", &[
                    ("읽기방향에 자연스럽게", "", !p.arrows_ltr, Action::Arrows(false)),
                    ("왼쪽에서 오른쪽", "", p.arrows_ltr, Action::Arrows(true)),
                ]));
        } else if !epub {
            list=list.child(title(display)).child(field_title("테마")).child(self.theme_choices(cx));
        }
        list=list.child(field_title("넘김효과").mt(px(if epub { 6. } else { 4. })))
            .child(choices(self,cx,"turn",&[
                ("효과없음","",p.effect==Effect::None,Action::Effect(Effect::None)),
                ("슬라이드","",p.effect==Effect::Slide,Action::Effect(Effect::Slide)),
                ("페이드","",p.effect==Effect::Fade,Action::Effect(Effect::Fade)),
                ("책 넘김","",p.effect==Effect::Page,Action::Effect(Effect::Page)),
            ]));
        if epub {
            use typesetting::{Choice,Range};
            let select=Action::Choose;
            list = list.child(hairline(chrome().line).mt(px(4.)));
            let mut reading = col().w_full().flex_none().gap(px(14.)).pt(px(21.)).pb(px(26.)).px(px(12.))
                .border_1().border_color(rgb(chrome().line)).rounded(px(8.))
                .child(field_title("테마").mb(px(-7.))).child(self.theme_choices(cx));
            if p.optimized {
                reading=reading.child(field_title("글꼴").mb(px(-7.))).child(self.font_list(cx))
                    .child(self.reader_range(Range::Scale,cx))
                    .child(self.reader_range(Range::Leading,cx))
                    .child(self.reader_range(Range::Spacing,cx));
            }
            reading=reading.child(self.reader_range(Range::Vertical,cx))
                .child(self.reader_range(Range::Horizontal,cx));
            if p.optimized {
                let text=&p.text;
                reading=reading.child(self.reader_range(Range::Paragraph,cx))
                    .child(field_title("글 정렬").mb(px(-7.)))
                    .child(choices(self,cx,"alignment",&[
                        ("왼쪽 맞춤","",text.align==0,select(Choice::Align(0))),
                        ("양쪽 맞춤","",text.align==1,select(Choice::Align(1))),
                        ("오른쪽 맞춤","",text.align==2,select(Choice::Align(2))),
                    ]))
                    .child(field_title("텍스트 방향").mb(px(-7.)))
                    .child(choices(self,cx,"writing-mode",&[
                        ("수평","",!text.vertical,select(Choice::Vertical(false))),
                        ("수직","",text.vertical,select(Choice::Vertical(true))),
                    ]))
                    .child(field_title("머릿글 숨기기").mb(px(-7.)))
                    .child(choices(self,cx,"running-header",&[
                        ("표시","",text.header,select(Choice::Header(true))),
                        ("숨기기","",!text.header,select(Choice::Header(false))),
                    ]))
                    .child(field_title("바닥글 숨기기").mb(px(-7.)))
                    .child(choices(self,cx,"running-footer",&[
                        ("표시","",text.footer,select(Choice::Footer(true))),
                        ("숨기기","",!text.footer,select(Choice::Footer(false))),
                    ]))
                    .child(field_title("줄바꿈").mb(px(-7.)))
                    .child(choices(self,cx,"line-wrap",&[
                        ("단어단위","",!text.character_wrap,select(Choice::Characters(false))),
                        ("글자단위","",text.character_wrap,select(Choice::Characters(true))),
                    ]));
            }
            let legend = div().absolute().top(px(-9.)).left(px(13.)).px(px(6.)).bg(rgb(chrome().card))
                .child(label(panel_text("읽기"), 13., 800., chrome().accent));
            list = list.child(div().relative().w_full().flex_none().mt(px(15.)).child(reading).child(legend));
        }
        if epub || comic {
            let key = Button::Panel("reset-all", 0);
            let bg = mix(chrome().panel, chrome().hover, key.amount(self));
            let reset = center().w_full().h(px(32.)).mt(px(if epub { 6. } else { 4. }))
                .flex_none().bg(rgb(bg)).border_1().border_color(rgb(chrome().line)).rounded(px(8.))
                .child(label(panel_text("초기화"),13.33,400.,chrome().ink));
            list = list.child(key.watch(tap(cx, "reset-all", Action::Reset, reset), cx));
        }
        col().size_full().track_focus(&self.settings_focus)
            .child(div().w_full().flex_none().pl(px(17.)).pr(px(self.settings_end())).child(self.header(cx, "뷰어 설정")))
            .child(self.scrolling_section(list, Panel::Settings, cx))
    }

    pub(super) fn scrolling_panel(&self, list: Stateful<Div>, cx: &Context<Self>) -> Div {
        self.scrolling_section(list, self.panel, cx)
    }

    fn scrolling_section(&self, list: Stateful<Div>, panel: Panel, cx: &Context<Self>) -> Div {
        let scroll = self.scroll_for(panel).clone();
        let before = (scroll.bounds().size, scroll.max_offset(), scroll.offset());
        let entity = cx.entity_id();
        col().flex_1().w_full().relative()
            .child(list.on_scroll(cx.listener(|_, _, _, cx| cx.notify())))
            .child(self.panel_thumb(panel, cx))
            .on_children_prepainted(move |_, w, _| {
                if before != (scroll.bounds().size, scroll.max_offset(), scroll.offset()) {
                    w.on_next_frame(move |_, cx| cx.notify(entity));
                }
            })
    }

    fn panel_thumb(&self, panel: Panel, cx: &Context<Self>) -> Div {
        let (top, h, _) = self.panel_thumb_bounds(panel);
        let mut track = div().absolute().right_0().top_0().h_full().w(px(9.));
        if h > 0. && !crate::keyboard::is_passive() {
            track = track.child(div().id(("panel-scroll-thumb", if panel.navigation() { 0usize } else if panel == Panel::Settings { 1 } else { 2 })).absolute().top(px(top)).right(px(2.))
                .w(px(6.)).h(px(h)).rounded_full().bg(rgb(chrome().edge))
                .hover(|n| n.bg(rgb(chrome().muted)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
                    if panel.side() { s.focus_side(panel); }
                    s.drag = Some(Drag::PanelThumb(f32::from(e.position.y - s.scroll_for(panel).bounds().origin.y) - top));
                    cx.stop_propagation();
                })));
        }
        track
    }


    fn lookup_sheet(&self, provider: lookup::Provider, progress: f32, cx: &Context<Self>) -> Div {
        use lookup::{Provider,State};
        let top=self.top();
        let width=(self.viewport.w*0.92).min(560.);
        let selected=self.selected().map(|s|lookup::query(&s.3)).unwrap_or_default();
        let previous=Lookup::Preview(provider).parent().unwrap_or(Lookup::Menu);
        let host=if provider==Provider::Translate {"translate.googleapis.com"} else {provider.host()};
        let mut body=col().id("lookup-result").flex_1().min_h_0().w_full().gap(px(14.)).p(px(18.))
            .overflow_y_scroll().track_scroll(&self.panel_scroll)
            .child(hint(crate::interface::translated!("선택한 글 · {}",host)))
            .child(div().rounded(px(9.)).p(px(14.)).w_full().flex_none().bg(rgb(chrome().soft))
                .text_size(px(14.)).line_height(px(23.)).text_color(rgb(chrome().ink)).child(selected));
        let status=match &self.lookup.state {
            State::Preview if provider==Provider::DeepL=>"DeepL은 브라우저에서 번역합니다. 열면 위 문장이 번역 서비스에 전달됩니다.",
            State::Preview=>"조회하거나 브라우저에서 열면 위 문장이 선택한 서비스에 전달됩니다.",
            State::Pending=>"검색 결과를 불러오는 중입니다.",
            State::Failed=>"이 창에 결과를 표시할 수 없습니다. 다시 시도하거나 브라우저에서 열어 보세요.",
            State::Ready(lines)=>{
                body=body.child(row().w_full().gap(px(8.)).child(subtitle("조회 결과")).child(grow())
                    .child(choices(self,cx,"lookup-copy",&[("결과 복사","",false,Action::CopyLookup)])));
                for line in lines {
                    body=body.child(div().w_full().flex_none().pb(px(12.)).border_b_1().border_color(rgb(chrome().line))
                        .text_size(px(14.)).line_height(px(23.)).text_color(rgb(chrome().ink)).child(line.clone()));
                }
                "서비스에서 제공하는 텍스트만 표시합니다. 전체 내용은 브라우저에서 확인하세요."
            }
        };
        let back=Action::Panel(Panel::Selection(previous));
        let controls=if provider==Provider::DeepL || matches!(self.lookup.state,State::Pending) {
            choices(self,cx,"lookup-go",&[("이전","",false,back),("브라우저에서 열기","",true,Action::OpenLookup)])
        }else{
            let label=if matches!(self.lookup.state,State::Preview) {"조회"}else{"다시 조회"};
            choices(self,cx,"lookup-go",&[("이전","",false,back),(label,"",true,Action::ReadLookup),
                ("브라우저에서 열기","",false,Action::OpenLookup)])
        };
        let c = chrome();
        let exit = center().size(px(32.)).flex_none().rounded(px(5.)).bg(rgb(c.hover)).border_1().border_color(rgb(c.line))
            .group("lookup-close").child(icon("X", 14., c.ink).group_hover("lookup-close", |n| n.text_color(rgb(WHITE))));
        let exit = Controls::focus_target(exit, "dismiss", false, cx).cursor_pointer()
            .hover(move |n| n.bg(rgb(c.line)).border_color(rgb(c.edge)).text_color(rgb(WHITE)))
            .focus_visible(move |n| n.bg(rgb(c.line)).border_color(rgb(c.edge)).text_color(rgb(WHITE)))
            .on_click(cx.listener(|s, _, w, cx| {
                cx.stop_propagation();
                s.action(Action::Dismiss, w, cx);
            }));
        at(self.viewport.w - width * progress, top, width, self.viewport.h - top)
            .bg(rgb(c.card)).occlude().border_l_1().border_color(rgb(c.line))
            .shadow(c.floating_shadow()).flex().flex_col().overflow_hidden()
            .child(row().w_full().min_h(px(46.)).flex_none().gap(px(10.)).border_b_1().border_color(rgb(c.line))
                .px(px(12.)).py(px(10.)).child(line(provider.title(), 14., 700., c.ink).flex_1())
                .child(explain(exit, "닫기", c)))
            .child(self.scrolling_panel(body, cx).min_h_0()).child(col().w_full().flex_none().gap(px(9.)).p(px(14.)).border_t_1().border_color(rgb(chrome().line))
                .child(hint(status)).child(controls))
    }

    fn bookmark_menu(&self, cx: &Context<Self>) -> Div {
        let c = chrome();
        let slot = self.tool_layout().slots[toolbar::MARKS];
        let x = (slot.x + slot.w - 319.).clamp(8., (self.viewport.w - 326.).max(8.));
        let y = slot.y + 37.;
        let button = |text: String, id: usize, action| {
            let saved = id >= 3;
            let height = if saved { 22. + crate::interface::size(12. * 1.55) } else { crate::interface::row_height(32.) };
            let key = Button::Panel("bookmark-menu", id);
            let t = if id == 0 { 1. } else { key.amount(self) };
            let bg = mix(if saved { c.bg } else { c.panel }, c.tint, t);
            let node = row().w_full().h(px(height)).flex_none().rounded(c.round(7.)).bg(rgb(bg))
                .when_else(saved, |n| n.px(px(10.)).border_1().border_color(rgb(c.line)), |n| n.px(px(8.)))
                .child(line(text, 12., if id == 0 { 650. } else { 400. }, mix(c.ink, c.accent, t)).flex_1());
            let target = if saved {
                Controls::bordered_target(node, ("bookmark-menu", id), 7., cx)
            } else {
                Controls::rounded_target(node, ("bookmark-menu", id), 10., cx)
            };
            key.watch(activate(target, action, cx), cx)
        };
        let frame = self.chrome_motion.menus.frame();
        let open = !crate::keyboard::is_passive();
        let mut menu = col().absolute().left(px(x + (1. - frame.scale) * 318.)).top(px(y + frame.y))
            .opacity(frame.alpha).w(px(318. * frame.scale)).p(px(10.)).gap(px(4.))
            .rounded(c.round(8.)).border_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .when(open, |n| n.occlude()).shadow(c.floating_shadow());
        for (id, (name, action)) in [("책갈피 추가 (B)", Action::Bookmark), ("책갈피 모두 삭제", Action::ClearBookmarks),
            ("책갈피 편집", Action::Panel(Panel::BookmarkEditor))].into_iter().enumerate() {
            menu = menu.child(button(crate::interface::tr(name).to_owned(), id, action));
        }
        let available = (self.viewport.h * 0.68).min(self.viewport.h - y - 8.).min(420.)
            - 40. - crate::interface::row_height(32.) * 3.;
        let mut list = col().w_full().mt(px(6.)).pt(px(6.)).gap(px(4.)).border_t_1().border_color(rgb(c.line))
            .when(!self.session.marks.is_empty(), |n| n.pb(px(4.)))
            .max_h(px(available.clamp(28., 240.))).id("bookmark-list")
            .when_else(open, |n| n.overflow_y_scroll().track_scroll(&self.panel_scroll), |n| n.overflow_hidden());
        for (i, mark) in self.session.marks.iter().enumerate() {
            list = list.child(button(mark.text.clone(), i + 3, Action::SelectMark(false, i)));
        }
        menu.child(list)
    }

    fn bookmark_editor(&self, cx: &Context<Self>) -> Div {
        let c = chrome();
        let header = 36. + crate::interface::size(26.);
        let mut list = col().w_full().min_h(px(180.)).max_h(px((self.viewport.h * 0.78 - header - 2.).max(180.)))
            .px(px(16.)).pb(px(16.)).id("bookmark-editor").overflow_y_scroll().track_scroll(&self.panel_scroll);
        if self.session.marks.is_empty() {
            list = list.child(center().w_full().child(label("저장된 책갈피가 없습니다.", 14., 400., 0xbdbdbd)));
        }
        for (i, mark) in self.session.marks.iter().enumerate() {
            let date = crate::interface::system_timestamp(&mark.created_at).unwrap_or_else(|| mark.created_at.clone());
            let key = Button::Panel("remove-bookmark", i);
            let delete = center().min_h(px(24.)).flex_none().rounded(c.round(4.))
                .bg(rgb(mix(c.panel, c.line, key.amount(self)))).border_1().border_color(rgb(c.line))
                .child(label(panel_text("삭제"), 13.3, 400., c.ink));
            let delete = Controls::bordered_target(delete, ("remove-bookmark", i), 4., cx);
            list = list.child(row().w_full().py(px(10.)).flex_none().gap(px(10.)).border_b_1().border_color(rgb(c.line))
                .child(col().flex_1().gap(px(3.)).child(line(mark.text.clone(), 13., 800., c.ink))
                    .child(line(date, 11., 400., c.muted)))
                .child(key.watch(activate(delete, Action::RemoveMark(false, i), cx), cx)));
        }
        let key = Button::Panel("dismiss", 0);
        let t = key.amount(self);
        let close = center().w(px(14.)).h(px(24.)).rounded(c.round(8.)).bg(rgb(mix(c.soft, c.hover, t)))
            .child(icon("ReaderXmark", 14., mix(c.muted, c.ink, t)));
        let panel = col().w(px((self.viewport.w * 0.92).min(560.))).bg(rgb(c.card)).border_1().border_color(rgb(c.line))
            .rounded(c.round(14.)).occlude().shadow(c.floating_shadow())
            .child(row().w_full().px(px(22.)).pt(px(20.)).pb(px(16.)).flex_none()
                .child(c.heading("책갈피 편집", 18., 830.)).child(grow())
                .child(key.watch(tap(cx, "dismiss", Action::Dismiss, close), cx))).child(list);
        center().absolute().size_full().top_0().left_0()
            .child(at(0., 0., self.viewport.w, self.viewport.h).child(crate::style::backdrop(c.scrim(), 5.)).occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    s.action(Action::Dismiss, w, cx);
                    cx.stop_propagation();
                }))).child(panel)
    }

    pub(super) fn panel_view(&self, panel: Panel, progress: f32, w: &Window, cx: &Context<Self>)->Div {
        let top=self.top();
        let side=|x|at(x,top,340.,self.viewport.h-top).bg(rgb(chrome().card))
            .when(!crate::keyboard::is_passive(), |n| n.occlude())
            .shadow(chrome().floating_shadow()).overflow_hidden();
        match panel {
            Panel::Settings => side(self.viewport.w - 340. * progress).child(self.settings(w, cx)),
            Panel::Contents | Panel::Bookmarks | Panel::Highlights | Panel::Find =>
                side(340. * (progress - 1.)).child(self.navigation(panel, w, cx)),
            Panel::BookmarkMenu => self.bookmark_menu(cx),
            Panel::BookmarkEditor => self.bookmark_editor(cx),
            Panel::Zoom => {
                let (x, y) = self.zoom_origin();
                let c = chrome();
                let zoom = self.current_zoom() as f32;
                let ratio = ((zoom - 10.) / 490.).clamp(0., 1.);
                let rail = div().absolute().left(px(8.)).right(px(8.)).top(px(14.)).h(px(6.))
                    .child(div().absolute().size_full().rounded_full().border_1().border_color(rgb(c.edge)).bg(rgb(c.soft)))
                    .child(div().absolute().w(gpui::relative(ratio)).h_full().rounded_full().bg(rgb(c.accent)))
                    .child(div().absolute().left(gpui::relative(ratio)).child(at(-8., -5., 16., 16.).rounded_full().bg(rgb(c.accent))));
                let frame = self.chrome_motion.menus.frame();
                let open = !crate::keyboard::is_passive();
                let slider = div().relative().flex_1().min_w(px(150.)).h(px(34.)).child(rail)
                    .when(open, |n| n.cursor_pointer().on_mouse_down(MouseButton::Left, cx.listener(|s, e: &gpui::MouseDownEvent, w, cx| {
                        s.set_zoom_at(e.position.x.into(), w, cx);
                        s.drag = Some(Drag::Zoom);
                        cx.stop_propagation();
                    })));
                at(x, y + frame.y, 320., 36.).opacity(frame.alpha).flex().items_center().px(px(6.)).gap(px(8.))
                    .rounded(c.round(8.)).border_1().border_color(rgb(c.hover)).bg(rgb(c.card))
                    .shadow(c.floating_shadow()).when(open, |n| n.occlude().on_scroll(cx.listener(Self::zoom_wheel)))
                    .child(center().w(px(48.)).flex_none().child(label(self.zoom_label(), 12., 400., c.ink)))
                    .child(explain(Controls::target(slider.rounded(c.round(4.)), "zoom-range", cx), "확대/축소 배율", c))
                    .child(tap(cx, "reset-zoom", Action::ResetZoom,
                        center().min_w(px(40.)).flex_none().px(px(8.)).h(px(24.)).rounded(c.round(4.)).bg(rgb(c.panel))
                            .border_1().border_color(rgb(c.line)).child(line("리셋", 12., 400., c.ink)))
                        .hover(move |n| n.bg(rgb(c.line))).map(|n| explain(n, "확대/축소 리셋", c)))
            }
            Panel::Speech=>self.voice_panel(cx),
            Panel::Selection(Lookup::Preview(provider)) => self.lookup_sheet(provider, progress, cx),
            Panel::Selection(menu) => self.selection_bar(menu, cx),
            Panel::Help=>self.guide(w, cx),
            Panel::None=>div(),
        }
    }
}
