use super::*;

#[path="voice_view.rs"]
mod voice_view;

#[path = "selection.rs"]
mod selection;

fn title(name:&'static str)->Div {
    label(name,13.,700.,chrome().accent).flex_none().mt(px(5.))
}

fn hint(s:impl crate::interface::Caption)->Div {
    div().text_size(px(crate::interface::size(11.))).line_height(px(crate::interface::size(18.))).text_color(rgb(chrome().muted)).child(s.caption())
}

fn subtitle(name:&'static str)->Div {label(name,12.,600.,chrome().ink).flex_none().mb(px(-5.))}

fn choices(cx:&Context<Reader>,id:&'static str,items:&[(&'static str,&'static str,bool,Action)])->Div {
    choices_except(cx,id,items,None)
}

fn choices_except(cx:&Context<Reader>,id:&'static str,items:&[(&'static str,&'static str,bool,Action)],disabled:Option<usize>)->Div {
    let mut group=row().flex_none().w_full().h(px(if items[0].1.is_empty(){34.}else{46.}))
        .rounded(px(8.)).overflow_hidden().border_1().border_color(rgb(chrome().line)).bg(rgb(chrome().panel));
    for (i,&(text,name,active,action)) in items.iter().enumerate() {
        let color=if active {chrome().accent}else{chrome().ink};
        let node=col().items_center().justify_center().h_full().flex_1().gap(px(2.))
            .when(i>0,|n|n.border_l_1().border_color(rgb(chrome().line)))
            .when(active,|n|n.bg(rgb(chrome().tint)))
            .when(!name.is_empty(), |n| n.child(icon(name, 15., color)
                .when(name == "left_read" && i == 0, |svg| svg.with_transformation(
                    gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI))))))
            .child(label(text,11.,if active {600.}else{500.},color));
        group=if disabled==Some(i) {group.child(node.opacity(0.45))}
            else if active {group.child(node)}
            else {group.child(tap(cx,(id,i),action,node).hover(|n|n.bg(rgb(chrome().tint))))};
    }
    group
}

fn stepper(cx:&Context<Reader>,id:&'static str,name:&'static str,value:String,less:Action,more:Action)->Div {
    row().h(px(34.)).w_full().flex_none().gap(px(6.)).child(subtitle(name)).child(grow())
        .child(tap(cx,(id,0usize),less,center().size(px(28.)).bg(rgb(chrome().soft)).rounded(px(6.)).child(icon("Minus",14.,chrome().muted)))
            .hover(|n|n.bg(rgb(chrome().tint))))
        .child(center().w(px(76.)).child(label(value,12.,600.,chrome().ink)))
        .child(tap(cx,(id,1usize),more,center().size(px(28.)).bg(rgb(chrome().soft)).rounded(px(6.)).child(icon("Plus",14.,chrome().muted)))
            .hover(|n|n.bg(rgb(chrome().tint))))
}

impl Reader {
    fn header(&self,cx:&Context<Self>,name:&'static str)->Div {
        row().w_full().flex_none().pt(px(16.)).pb(px(12.)).border_b_1().border_color(rgb(chrome().line))
            .child(label(name,18.,700.,chrome().ink)).child(grow())
            .child(tap(cx, "dismiss", Action::Dismiss, center().size(px(30.)).bg(rgb(chrome().soft)).rounded(px(9.))
                .child(icon("ReaderXmark", 15., chrome().muted))).hover(|n| n.bg(rgb(chrome().hover))))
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
            let disk=div().size(px(17.)).rounded_full().border_1().border_color(rgb(chrome().edge))
                .bg(gpui::linear_gradient(135.,gpui::linear_color_stop(rgb(bg),0.49),
                    gpui::linear_color_stop(rgb(ink),0.51)));
            let cell=row().flex_1().px(px(10.)).h(px(35.)).gap(px(10.)).rounded(px(8.))
                .border_1().border_color(rgb(if selected {chrome().accent}else{chrome().edge}))
                .bg(rgb(if selected {chrome().tint}else{chrome().panel})).child(disk)
                .child(label(name,12.,500.,if selected {chrome().accent}else{chrome().ink}));
            pair=pair.child(tap(cx,("theme",i),Action::Theme(i),cell).hover(|d|d.bg(rgb(chrome().tint))));
        }
        if first==0 {pair=pair.child(div().flex_1());}
        let (_,paper,ink)=layout::THEMES[p.theme.clamp(first,layout::THEMES.len()-1)];
        themes.child(pair).when(!epub || p.optimized,|d|d.child(
            center().w_full().h(px(56.)).rounded(px(5.)).bg(rgb(paper))
                .child(label("Aa 가나다",18.,500.,ink))))
    }

    fn reader_range(&self,option:typesetting::Range,cx:&Context<Reader>)->Div {
        let (name,min,max,_,unit)=option.spec();
        let width = 281. - 26.;
        let left = self.viewport.w - 340. + 17. + 13. + 8.;
        let n=match &self.drag {
            Some(Drag::Setting(field,_,_,value)) if *field==option=>*value,
            _=>option.read(&self.prefs),
        };
        let ratio=(n-min) as f32/(max-min) as f32;
        let track=div().relative().w_full().h(px(21.)).flex_none()
            .child(at(8.,9.,width,4.).rounded(px(2.)).bg(rgb(chrome().line)))
            .child(at(8.,9.,width*ratio,4.).rounded(px(2.)).bg(rgb(chrome().accent)))
            .child(at(1.+width*ratio,4.,14.,14.).rounded(px(7.)).bg(rgb(chrome().card))
                .border_2().border_color(rgb(chrome().accent)).shadow(shadow(0x132f4844,1.,3.)))
            .when(!crate::keyboard::is_passive(), |n| n.cursor_pointer().on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&gpui::MouseDownEvent,w,cx|{
                cx.stop_propagation();
                w.focus(&s.focus,cx);
                s.typefaces.open=false;
                s.paper_open=false;
                s.drag=Some(Drag::Setting(option,left,width,option.at(e.position.x.into(),left,width)));
                cx.notify();
            })));
        col().w_full().flex_none().gap(px(1.)).child(row().w_full().child(subtitle(name)).child(grow())
            .child(label(format!("{n}{unit}"),12.,600.,chrome().accent))).child(track)
    }

    fn font_list(&self,cx:&Context<Self>)->Div {
        let menu=&self.typefaces;
        let head=row().w_full().h(px(35.)).px(px(10.)).gap(px(8.)).flex_none()
            .rounded(px(7.)).border_1().border_color(rgb(if menu.open {chrome().accent}else{chrome().line}))
            .child(label(self.active_font().to_owned(),12.,500.,chrome().ink).truncate().flex_1())
            .child(icon(if menu.open {"ChevronUp"}else{"ChevronDown"},13.,chrome().ink));
        let mut chooser=col().w_full().flex_none().gap(px(4.))
            .child(tap(cx,"font-select",Action::Fonts,head).hover(|n|n.border_color(rgb(chrome().accent))));
        if menu.open {
            let names=gpui::uniform_list("font-options",menu.items.len(),cx.processor(
                |s,range:std::ops::Range<usize>,_,cx|{
                    let menu=&s.typefaces;
                    let active=s.active_font();
                    range.filter_map(|index|{
                        let (name,header)=menu.items.get(index)?;
                        let selected=!header && name.eq_ignore_ascii_case(active);
                        let line=row().w_full().h(px(29.)).px(px(10.)).gap(px(5.)).flex_none()
                            .when(*header,|n|n.bg(rgb(chrome().soft)))
                            .when(index==menu.cursor,|n|n.bg(rgb(chrome().tint)))
                            .child(label(name.clone(),if *header {11.}else{12.},if selected || *header {600.}else{500.},
                                if *header {chrome().muted}else if selected {chrome().accent}else{chrome().ink}).truncate().flex_1())
                            .when(selected,|n|n.child(icon("Check",13.,chrome().accent)));
                        Some(if *header {line.into_any_element()}else{
                            tap(cx,("typeface",index),Action::Typeface(index),line)
                                .hover(|n|n.bg(rgb(chrome().tint))).into_any_element()
                        })
                    }).collect::<Vec<_>>()
                }
            )).track_scroll(&menu.scroll).size_full();
            chooser=chooser.child(div().w_full().h(px((menu.items.len() as f32*29.+2.).min(204.)))
                .flex_none().rounded(px(7.)).overflow_hidden().border_1().border_color(rgb(chrome().line)).child(names));
            if menu.loading {chooser=chooser.child(hint("시스템 폰트 불러오는 중…"));}
        }
        chooser
    }

    fn paper_choices(&self,cx:&Context<Self>)->Div {
        let i=self.prefs.paper.min(layout::PAPER_LABELS.len()-1);
        let paper=|index:usize|{
            let ratio=layout::PAPER[index].1;
            row().w_full().h(px(39.)).px(px(10.)).gap(px(12.)).flex_none()
                .child(center().w(px(24.)).child(div().h(px(25.)).w(px(if ratio>0. {25.*ratio}else{21.}))
                    .rounded(px(1.5)).bg(rgb(0xf2ead9)).border_1().border_color(rgb(0xd9ceba))))
                .child(label(layout::PAPER_LABELS[index],12.,500.,chrome().ink))
        };
        let head=paper(i).rounded(px(7.)).border_1().border_color(rgb(chrome().line)).child(grow())
            .child(icon(if self.paper_open {"ChevronUp"}else{"ChevronDown"},13.,chrome().ink));
        let mut chooser=col().w_full().flex_none().gap(px(4.))
            .child(tap(cx,"paper-select",Action::PaperList,head).hover(|n|n.border_color(rgb(chrome().accent))));
        if self.paper_open {
            let mut choices=col().w_full().flex_none().border_1().border_color(rgb(chrome().line)).rounded(px(7.));
            for index in 0..layout::PAPER.len() {
                let entry=paper(index).when(index==i,|n|n.bg(rgb(chrome().tint)));
                choices=choices.child(tap(cx,("paper",index),Action::Paper(index),entry).hover(|n|n.bg(rgb(chrome().soft))));
            }
            chooser=chooser.child(choices);
        }
        chooser
    }

    fn settings(&self,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let epub=self.session.reflowable();
        let comic = self.session.kind == "comic";
        let mut list=col().id("settings-list").flex_1().w_full().overflow_y_scroll().track_scroll(&self.panel_scroll)
            .pl(px(17.)).pr(px(26.)).pt(px(12.)).pb(px(16.)).gap(px(11.))
            .child(title("기본 보기"));
        if self.has_fit_choices() {
            list=list.child(subtitle("페이지 맞춤"))
                .child(choices(cx,"fit-mode",&[
                    ("가로 맞춤","fit_width_or_height",p.fit==Fit::Width,Action::Fit(Fit::Width)),
                    ("높이 맞춤","fit_height",p.fit==Fit::Height,Action::Fit(Fit::Height)),
                    ("전체 맞춤","show_full_size",p.fit==Fit::Full,Action::Fit(Fit::Full)),
                    ("원본 크기","fit_to_page",p.fit==Fit::Actual,Action::Fit(Fit::Actual)),
                ]));
        }
        list=list.child(subtitle("보기 모드"))
            .child(choices(cx,"setting-mode",&[
                ("자동 보기","read_mode_auto_page",p.mode==Flow::Auto,Action::Mode(Flow::Auto)),
                ("한장보기","read_mode_one_page",p.mode==Flow::Single,Action::Mode(Flow::Single)),
                ("두장보기","read_mode_double_page",p.mode==Flow::Spread,Action::Mode(Flow::Spread)),
                ("스크롤","read_mode_scroll",p.mode==Flow::Scroll,Action::Mode(Flow::Scroll)),
            ]));
        if comic && (p.mode == Flow::Auto || self.spread()) {
            list = list.child(subtitle("커버 표시")).child(choices(cx, "cover", &[
                ("두장보기에 포함", "read_mode_double_page", !p.cover_alone, Action::Cover),
                ("단독 표시", "read_mode_one_page", p.cover_alone, Action::Cover),
            ]));
        }
        if epub {
            list=list.child(subtitle("용지 판형")).child(self.paper_choices(cx))
                .child(hint("페이지 보기에서 선택한 책의 비율을 유지하며 창에 맞춥니다. 스크롤 보기에는 적용하지 않습니다."));
        }
        if self.scrolling() { list = list.child(self.scroll_preferences(cx)); }
        if comic {
            list = list.child(subtitle("읽기방향")).child(choices(cx, "direction", &[
                ("왼쪽에서 오른쪽", "left_read", !p.rtl, Action::Direction),
                ("오른쪽에서 왼쪽", "left_read", p.rtl, Action::Direction),
            ]));
        }
        list=list.child(subtitle("슬라이드 탐색 바"))
            .child(choices(cx,"tray-choice",&[("표시","slide_navigation",p.tray,Action::ToggleTray),
                ("숨기기","EyeOff",!p.tray,Action::ToggleTray)]))
            .child(hairline(chrome().line).mt(px(9.))).child(title("배경"))
            .child(choices(cx,"background-kind",&[
                ("단색","",!p.immersive,Action::Immersive(false)),
                ("몰입형","",p.immersive,Action::Immersive(true)),
            ]))
            .when(!p.immersive,|d|d.child(row().flex_none().w_full().justify_between()
                .children(layout::BACKGROUNDS.iter().enumerate().map(|(i,&(_,c))|{
                    tap(cx,("background",i),Action::Background(i),div().size(px(31.)).rounded(px(5.)).bg(rgb(c))
                        .border_1().border_color(rgb(if p.backdrop()==c {chrome().accent}else{chrome().edge})))
                        .hover(|n|n.border_color(rgb(chrome().accent)))
                }))))
            .child(hairline(chrome().line).mt(px(3.)));
        if self.session.kind == "epub" {
            list=list.child(subtitle("EPUB 표시 방식")).child(choices_except(cx,"epub-style",&[
                ("원본 스타일","BookOpen",!p.optimized,Action::Optimized(false)),
                ("읽기 최적화","SlidersHorizontal",p.optimized,Action::Optimized(true)),
            ],self.original_only.then_some(1))).child(hint(if self.original_only {"이 책은 원본 스타일로만 볼 수 있습니다."}
                else if p.optimized {"글자 크기, 글꼴과 줄 간격을 조절할 수 있습니다."}
                else {"책의 글꼴과 배치를 유지하며 테마와 바깥 여백을 조절할 수 있습니다. 원본 테마를 선택하면 책의 색상을 사용합니다."}))
                .child(hairline(chrome().line).mt(px(4.)));
        } else if comic {
            list = list.child(title("표시")).child(subtitle("좌/우 방향키"))
                .child(choices(cx, "arrow-keys", &[
                    ("읽기방향에 자연스럽게", "", !p.arrows_ltr, Action::Arrows(false)),
                    ("왼쪽에서 오른쪽", "", p.arrows_ltr, Action::Arrows(true)),
                ]));
        } else if !epub {
            list=list.child(title("표시")).child(subtitle("테마")).child(self.theme_choices(cx));
        }
        list=list.child(subtitle("넘김효과"))
            .child(choices(cx,"turn",&[
                ("효과없음","",p.effect==Effect::None,Action::Effect(Effect::None)),
                ("슬라이드","",p.effect==Effect::Slide,Action::Effect(Effect::Slide)),
                ("페이드","",p.effect==Effect::Fade,Action::Effect(Effect::Fade)),
                ("책 넘김","",p.effect==Effect::Page,Action::Effect(Effect::Page)),
            ]));
        if p.effect==Effect::Page {
            list=list.child(stepper(cx,"speed","책 넘김 시간",format!("{} ms",p.speed),Action::Speed(-100),Action::Speed(100)))
                .child(hint(if self.reduce(cx) {"동작 줄이기 설정에 따라 전환을 생략합니다."}
                    else {"두장보기에서 좌우 모서리를 끌거나 방향키를 눌러 보세요."}));
        }
        if epub {
            use typesetting::{Choice,Range};
            let select=Action::Choose;
            let mut reading = col().relative().w_full().flex_none().gap(px(11.)).mt(px(25.)).pt(px(23.)).pb(px(16.)).px(px(12.))
                .border_1().border_color(rgb(chrome().line)).rounded(px(10.))
                .child(div().absolute().top(px(-12.)).left(px(10.)).px(px(5.)).bg(rgb(chrome().card))
                    .child(label("읽기",13.,700.,chrome().accent)))
                .child(subtitle("테마")).child(self.theme_choices(cx));
            if p.optimized {
                reading=reading.child(subtitle("글꼴")).child(self.font_list(cx))
                    .child(self.reader_range(Range::Scale,cx))
                    .child(self.reader_range(Range::Leading,cx))
                    .child(self.reader_range(Range::Spacing,cx));
            }
            reading=reading.child(self.reader_range(Range::Vertical,cx))
                .child(self.reader_range(Range::Horizontal,cx));
            if p.optimized {
                let text=&p.text;
                reading=reading.child(self.reader_range(Range::Paragraph,cx))
                    .child(subtitle("글 정렬"))
                    .child(choices(cx,"alignment",&[
                        ("왼쪽 맞춤","",text.align==0,select(Choice::Align(0))),
                        ("양쪽 맞춤","",text.align==1,select(Choice::Align(1))),
                        ("오른쪽 맞춤","",text.align==2,select(Choice::Align(2))),
                    ]))
                    .child(subtitle("텍스트 방향"))
                    .child(choices(cx,"writing-mode",&[
                        ("수평","",!text.vertical,select(Choice::Vertical(false))),
                        ("수직","",text.vertical,select(Choice::Vertical(true))),
                    ]))
                    .child(subtitle("머릿글 숨기기"))
                    .child(choices(cx,"running-header",&[
                        ("표시","",text.header,select(Choice::Header(true))),
                        ("숨기기","",!text.header,select(Choice::Header(false))),
                    ]))
                    .child(subtitle("바닥글 숨기기"))
                    .child(choices(cx,"running-footer",&[
                        ("표시","",text.footer,select(Choice::Footer(true))),
                        ("숨기기","",!text.footer,select(Choice::Footer(false))),
                    ]))
                    .child(subtitle("줄바꿈"))
                    .child(choices(cx,"line-wrap",&[
                        ("단어","",!text.character_wrap,select(Choice::Characters(false))),
                        ("글자","",text.character_wrap,select(Choice::Characters(true))),
                    ]));
            }
            list = list.child(reading);
        }
        list=list.child(hairline(chrome().line))
            .child(tap(cx,"reset-all",Action::Reset,center().w_full().h(px(38.)).flex_none().bg(rgb(chrome().soft))
                .rounded(px(8.)).gap(px(7.)).child(icon("RotateCcw",14.,chrome().muted))
                .child(label("뷰어 설정 초기화",12.,600.,chrome().ink))).hover(|n|n.bg(rgb(chrome().tint))));
        col().size_full()
            .child(div().w_full().flex_none().pl(px(17.)).pr(px(26.)).child(self.header(cx, "뷰어 설정")))
            .child(self.scrolling_panel(list, cx))
    }

    pub(super) fn scrolling_panel(&self, list: Stateful<Div>, cx: &Context<Self>) -> Div {
        let scroll = self.panel_scroll.clone();
        let before = (scroll.bounds().size, scroll.max_offset(), scroll.offset());
        let entity = cx.entity_id();
        col().flex_1().w_full().relative()
            .child(list.on_scroll(cx.listener(|_, _, _, cx| cx.notify())))
            .child(self.panel_thumb(cx))
            .on_children_prepainted(move |_, w, _| {
                if before != (scroll.bounds().size, scroll.max_offset(), scroll.offset()) {
                    w.on_next_frame(move |_, cx| cx.notify(entity));
                }
            })
    }

    fn panel_thumb(&self, cx: &Context<Self>) -> Div {
        let (top, h, _) = self.panel_thumb_bounds();
        let mut track = div().absolute().right_0().top_0().h_full().w(px(9.));
        if h > 0. && !crate::keyboard::is_passive() {
            track = track.child(div().id("panel-scroll-thumb").absolute().top(px(top)).right(px(2.))
                .w(px(6.)).h(px(h)).rounded_full().bg(rgb(chrome().edge))
                .hover(|n| n.bg(rgb(chrome().muted)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
                    s.drag = Some(Drag::PanelThumb(f32::from(e.position.y - s.panel_scroll.bounds().origin.y) - top));
                    cx.stop_propagation();
                })));
        }
        track
    }


    fn lookup_sheet(&self,provider:lookup::Provider,cx:&Context<Self>)->Div {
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
                    .child(choices(cx,"lookup-copy",&[("결과 복사","",false,Action::CopyLookup)])));
                for line in lines {
                    body=body.child(div().w_full().flex_none().pb(px(12.)).border_b_1().border_color(rgb(chrome().line))
                        .text_size(px(14.)).line_height(px(23.)).text_color(rgb(chrome().ink)).child(line.clone()));
                }
                "서비스에서 제공하는 텍스트만 표시합니다. 전체 내용은 브라우저에서 확인하세요."
            }
        };
        let back=Action::Panel(Panel::Selection(previous));
        let controls=if provider==Provider::DeepL || matches!(self.lookup.state,State::Pending) {
            choices(cx,"lookup-go",&[("이전","",false,back),("브라우저에서 열기","",true,Action::OpenLookup)])
        }else{
            let label=if matches!(self.lookup.state,State::Preview) {"조회"}else{"다시 조회"};
            choices(cx,"lookup-go",&[("이전","",false,back),(label,"",true,Action::ReadLookup),
                ("브라우저에서 열기","",false,Action::OpenLookup)])
        };
        at(self.viewport.w-width,top,width,self.viewport.h-top).bg(rgb(chrome().card)).occlude().shadow(shadow(0x142b3b26,3.,28.))
            .flex().flex_col().overflow_hidden()
            .child(row().w_full().h(px(48.)).flex_none().border_b_1().border_color(rgb(chrome().line)).px(px(16.))
                .child(label(provider.title(),15.,700.,chrome().ink)).child(grow()).child(tool(cx,"dismiss","X",Action::Dismiss,false,true)))
            .child(body).child(col().w_full().flex_none().gap(px(9.)).p(px(14.)).border_t_1().border_color(rgb(chrome().line))
                .child(hint(status)).child(controls))
    }

    fn navigation(&self, panel: Panel, cx:&Context<Self>)->Div {
        let c = chrome();
        let mut body = col().size_full().gap(px(12.)).border_r_1().border_color(rgb(c.line));
        let mut cover = center().w(px(74.)).h(px(96.)).flex_none().rounded(c.round(6.)).bg(rgb(c.tint))
            .border_1().border_color(rgb(c.line)).overflow_hidden();
        if let Some(art) = &self.navigation_art {
            cover = cover.child(img(art.clone()).size_full().object_fit(ObjectFit::Cover));
        } else if self.count() > 0 && self.session.kind == "comic" && let Some(t) = self.cache.get(&self.thumbnail(0)) {
            cover = cover.child(img(t.image.clone()).size_full().object_fit(ObjectFit::Cover));
        } else {
            cover = cover.child(icon("BookOpenFill", 36., c.accent));
        }
        let head = row().w_full().relative().flex_none().min_h(px(135.)).pl(px(18.)).pr(px(48.)).gap(px(16.))
            .border_b_1().border_color(rgb(c.line)).child(cover)
            .child(col().flex_1().h(px(96.)).gap(px(7.))
                .child(line(self.session.name(), 14., 700., c.ink).flex_none())
                .when(!self.author.is_empty(), |n| n.child(line(self.author.clone(), 12., 400., c.muted).flex_none()))
                .child(row().w_full().h(px(30.)).flex_none().mt(px(2.)).rounded(c.round(7.))
                    .border_1().border_color(rgb(c.line)).px(px(9.)).child(self.search.clone())))
            .child(at(299., 12., 28., 28.).child(tap(cx, "close-panel", Action::Dismiss,
                center().size_full().rounded(c.round(8.)).bg(rgb(c.soft)).child(icon("ReaderXmark", 15., c.muted)))
                .hover(move |n| n.bg(rgb(c.hover))).tooltip(|_, cx| cx.new(|_| guide::Hint("닫기")).into())));
        let mut tabs = row().w_full().flex_none().h(px(36.)).bg(rgb(c.soft)).rounded(c.round(8.)).p(px(3.));
        for (i, (tab, name)) in [(Panel::Contents, "목차"), (Panel::Highlights, "하이라이트"), (Panel::Find, "검색결과")]
            .into_iter().enumerate() {
            let active = panel == tab;
            let tab_view = center().h_full().flex_1().rounded(c.round(6.))
                .when(active, |n| n.bg(rgb(c.card)).shadow(shadow(0x142b3b0e, 2., 6.)))
                .child(line(name, 12., if active { 650. } else { 520. }, if active { c.accent } else { c.muted }));
            tabs = tabs.child(tap(cx, ("nav-tab", i), Action::NavTab(tab), tab_view).hover(move |n| n.bg(rgb(c.card))));
        }
        body = body.child(head).child(div().w_full().flex_none().px(px(14.)).child(tabs));
        let mut list = col().id("nav-list").flex_1().px(px(14.)).pb(px(12.)).overflow_y_scroll().track_scroll(&self.panel_scroll);
        let item=|i:usize,text:&str,page:usize,depth:u8,action:Action,remove:Option<Action>,selected:bool|{
            let mut node=row().w_full().min_h(px(40.)).flex_none().px(px(9.)).py(px(8.)).gap(px(6.)).rounded(px(8.))
                .bg(rgb(if selected {c.tint}else{c.card})).text_color(rgb(if selected {c.accent}else{c.ink}))
                .font(crate::interface::ui_font(if selected { 650. } else { 400. }))
                .when_some(self.session.highlights.get(i).filter(|_|matches!(action,Action::SelectMark(true,_))),|n,m|{
                    let color=MARKS.get(m.marker_color.unwrap_or(m.color)).copied().unwrap_or(0x4d80d7);
                    let line=matches!(m.color,crate::notes::UNDERLINE|crate::notes::STRIKE);
                    n.child(center().w(px(15.)).h(px(20.)).flex_none()
                        .when(line,|n|n.child(label("가",12.,600.,chrome().ink))
                            .child(at(0.,if m.color==crate::notes::UNDERLINE {17.}else{10.},15.,2.).bg(rgb(color))))
                        .when(!line,|n|n.child(div().size(px(11.)).rounded_full().bg(rgb(color)))))
                })
                .child(div().pl(px((depth.min(5)*10) as f32)).flex_1().max_h(px(40.)).overflow_hidden()
                    .text_size(px(13.)).line_height(px(19.)).child(text.replace('\n'," ")))
                .child(label(format!("{}p",page+1),11.,500.,if selected { c.accent } else { c.muted }));
            if let Some(a)=remove {node=node.child(tap(cx,("remove",i),a,center().size(px(24.)).rounded(px(5.))
                .child(icon("Trash2",13.,chrome().muted))).hover(|s|s.bg(rgb(mix(chrome().card,chrome().danger,0.16)))));}
            tap(cx,("nav-entry",i),action,node).hover(|d|d.bg(rgb(chrome().soft)))
        };
        match panel {
            Panel::Contents=>{
                if self.meta.toc.is_empty(){list=list.child(hint("이 책에는 목차가 없습니다."));}
                let current = self.meta.toc.iter().rposition(|c| c.page <= self.page).unwrap_or(0);
                for (i, chapter) in self.meta.toc.iter().enumerate().take(1500) {
                    list = list.child(item(i, &chapter.title, chapter.page, chapter.depth, Action::Page(chapter.page), None, i == current));
                }
            }
            Panel::Bookmarks|Panel::Highlights=>{
                let highlight=panel==Panel::Highlights;
                let marks=if highlight {&self.session.highlights}else{&self.session.marks};
                if marks.is_empty(){list=list.child(hint("아직 저장된 항목이 없습니다."));}
                for (i,m) in marks.iter().enumerate() {
                    list=list.child(item(i,&m.text,m.page_index,0,Action::SelectMark(highlight,i),
                        Some(Action::RemoveMark(highlight,i)),m.page_index==self.page));
                }
            }
            Panel::Find=>{
                if self.finding {list=list.child(hint("본문을 검색하고 있습니다…"));}
                else if !self.results.is_empty() {
                    let mut count=crate::interface::translated!("검색 결과 {}건",self.results.len());
                    if self.results.len()==search::LIMIT {count.push(' ');count.push_str(crate::interface::tr("· 최대 200건"));}
                    list=list.child(hint(count));
                }
                if self.results.is_empty() && !self.finding {
                    list=list.child(hint(if self.search.read(cx).content.is_empty() {"검색어를 입력하고 Enter를 누르세요."}
                        else {"일치하는 문장이 없습니다. 스캔 PDF는 텍스트가 없을 수 있습니다."}));
                }
                for (i,h) in self.results.iter().enumerate() {
                    list=list.child(item(i,&h.summary,h.page,0,Action::Result(i),None,Some(i)==self.found));
                }
            }
            _=>{}
        }
        body.child(self.scrolling_panel(list, cx))
    }

    fn bookmark_menu(&self, cx: &Context<Self>) -> Div {
        let c = chrome();
        let slot = self.tool_layout().slots[toolbar::MARKS];
        let x = (slot.x + slot.w - 319.).clamp(8., (self.viewport.w - 326.).max(8.));
        let y = slot.y + 37.;
        let button = |text: String, id: usize, action| {
            let node = row().w_full().h(px(crate::interface::row_height(34.))).px(px(9.)).flex_none()
                .rounded(c.round(7.)).bg(rgb(if id == 0 { c.tint } else { c.panel }))
                .child(line(text, 12., if id == 0 { 670. } else { 500. }, if id == 0 { c.accent } else { c.ink }).flex_1());
            tap(cx, ("bookmark-menu", id), action, node).hover(move |n| n.bg(rgb(c.line)))
        };
        let frame = self.chrome_motion.menus.frame();
        let open = !crate::keyboard::is_passive();
        let mut menu = col().absolute().left(px(x + (1. - frame.scale) * 318.)).top(px(y + frame.y))
            .opacity(frame.alpha).w(px(318. * frame.scale)).p(px(10.)).gap(px(4.))
            .rounded(px(6.)).border_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .when(open, |n| n.occlude()).shadow(c.floating_shadow());
        for (id, (name, action)) in [("책갈피 추가 (B)", Action::Bookmark), ("책갈피 모두 삭제", Action::ClearBookmarks),
            ("책갈피 편집", Action::Panel(Panel::BookmarkEditor))].into_iter().enumerate() {
            menu = menu.child(button(crate::interface::tr(name).to_owned(), id, action));
        }
        let mut list = col().w_full().mt(px(6.)).pt(px(6.)).gap(px(4.)).border_t_1().border_color(rgb(c.line))
            .max_h(px((self.viewport.h - y - 148.).clamp(28., 240.))).id("bookmark-list")
            .when_else(open, |n| n.overflow_y_scroll().track_scroll(&self.panel_scroll), |n| n.overflow_hidden());
        // Limit the quick list without dropping any previously imported marks.
        for (i, mark) in self.session.marks.iter().take(30).enumerate() {
            list = list.child(button(mark.text.clone(), i + 3, Action::SelectMark(false, i)));
        }
        menu.child(list)
    }

    fn bookmark_editor(&self, cx: &Context<Self>) -> Div {
        let c = chrome();
        let mut list = col().w_full().min_h(px(180.)).max_h(px((self.viewport.h * 0.78 - 60.).max(180.)))
            .px(px(16.)).pb(px(16.)).id("bookmark-editor").overflow_y_scroll().track_scroll(&self.panel_scroll);
        if self.session.marks.is_empty() {
            list = list.child(center().w_full().h(px(150.)).child(label("저장된 책갈피가 없습니다.", 13., 400., c.muted)));
        }
        for (i, mark) in self.session.marks.iter().enumerate() {
            let date = chrono::DateTime::parse_from_rfc3339(&mark.created_at).map(|time|
                time.with_timezone(&chrono::Local).format("%Y. %m. %d. %H:%M:%S").to_string()).unwrap_or_else(|_| mark.created_at.clone());
            list = list.child(row().w_full().py(px(10.)).flex_none().gap(px(10.)).border_b_1().border_color(rgb(c.line))
                .child(col().flex_1().gap(px(3.)).child(line(mark.text.clone(), 13., 700., c.ink))
                    .child(line(date, 11., 400., c.muted)))
                .child(tap(cx, ("remove-bookmark", i), Action::RemoveMark(false, i),
                    center().px(px(10.)).h(px(28.)).rounded(px(4.)).bg(rgb(c.panel)).border_1().border_color(rgb(c.line))
                        .child(label("삭제", 12., 500., c.ink))).hover(move |n| n.bg(rgb(c.line)))));
        }
        let panel = col().w(px((self.viewport.w * 0.92).min(560.))).bg(rgb(c.card)).border_1().border_color(rgb(c.line))
            .rounded(px(6.)).occlude().shadow(c.floating_shadow())
            .child(row().w_full().px(px(22.)).pt(px(20.)).pb(px(8.)).child(label("책갈피 편집", 18., 700., c.ink))
                .child(grow()).child(tool(cx, "dismiss", "X", Action::Dismiss, false, true))).child(list);
        center().absolute().size_full().top_0().left_0()
            .child(at(0., 0., self.viewport.w, self.viewport.h).child(crate::style::backdrop(c.scrim(), 5.)).occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    s.action(Action::Dismiss, w, cx);
                    cx.stop_propagation();
                }))).child(panel)
    }

    pub(super) fn panel_view(&self, progress: f32, cx: &Context<Self>)->Div {
        let top=self.top();
        let side=|x|at(x,top,340.,self.viewport.h-top).bg(rgb(chrome().card))
            .when(!crate::keyboard::is_passive(), |n| n.occlude())
            .shadow(shadow(0x142b3b26,3.,28.)).overflow_hidden();
        let panel = if self.panel == Panel::None {
            self.chrome_motion.menus.closing().unwrap_or(self.chrome_motion.last_side)
        } else { self.panel };
        match panel {
            Panel::Settings => side(self.viewport.w - 340. * progress).child(self.settings(cx)),
            Panel::Contents | Panel::Bookmarks | Panel::Highlights | Panel::Find =>
                side(340. * (progress - 1.)).child(self.navigation(panel, cx)),
            Panel::BookmarkMenu => self.bookmark_menu(cx),
            Panel::BookmarkEditor => self.bookmark_editor(cx),
            Panel::Zoom => {
                let (x, y) = self.zoom_origin();
                let c = chrome();
                let zoom = self.strip_width().map_or(self.prefs.zoom as f32, |(_, z)| z);
                let ratio = ((zoom - 10.) / 490.).clamp(0., 1.);
                let filled = 186. * ratio;
                let frame = self.chrome_motion.menus.frame();
                let open = !crate::keyboard::is_passive();
                let slider = div().relative().w(px(202.)).h(px(34.)).flex_none()
                    .child(at(8., 14., 186., 6.).rounded_full().border_1().border_color(rgb(c.edge)).bg(rgb(c.soft)))
                    .child(at(8., 14., filled, 6.).rounded_full().bg(rgb(c.accent)))
                    .child(at(filled, 9., 16., 16.).rounded_full().bg(rgb(c.accent)))
                    .when(open, |n| n.cursor_pointer().on_mouse_down(MouseButton::Left, cx.listener(|s, e: &gpui::MouseDownEvent, w, cx| {
                        s.set_zoom_at(e.position.x.into(), w, cx);
                        s.drag = Some(Drag::Zoom);
                        cx.stop_propagation();
                    })));
                at(x, y + frame.y, 320., 36.).opacity(frame.alpha).flex().items_center().px(px(6.)).gap(px(8.))
                    .rounded(c.round(8.)).border_1().border_color(rgb(c.line)).bg(rgb(c.card))
                    .shadow(c.floating_shadow()).when(open, |n| n.occlude().on_scroll(cx.listener(Self::zoom_wheel)))
                    .child(center().w(px(48.)).flex_none().child(label(self.zoom_label(), 12., 400., c.ink)))
                    .child(slider)
                    .child(tap(cx, "reset-zoom", Action::ResetZoom,
                        center().w(px(40.)).h(px(24.)).rounded(c.round(5.)).bg(rgb(c.panel))
                            .child(line("리셋", 12., 400., c.ink))).hover(move |n| n.bg(rgb(c.hover))))
            }
            Panel::Speech=>self.voice_panel(cx),
            Panel::Selection(Lookup::Preview(provider)) => self.lookup_sheet(provider, cx),
            Panel::Selection(menu) => self.selection_bar(menu, cx),
            Panel::Help=>self.guide(cx),
            Panel::None=>div(),
        }
    }
}
