use super::*;

#[path="voice_view.rs"]
mod voice_view;

fn title(name:&'static str)->Div {
    label(name,13.,700.,chrome().accent).flex_none().mt(px(5.))
}

fn hint(s:impl crate::interface::Caption)->Div {
    div().text_size(px(crate::interface::size(11.))).line_height(px(crate::interface::size(18.))).text_color(rgb(chrome().muted)).child(s.caption())
}

fn subtitle(name:&'static str)->Div {label(name,12.,600.,chrome().ink).flex_none()}

fn choices(cx:&Context<Reader>,id:&'static str,items:&[(&'static str,&'static str,bool,Action)])->Div {
    choices_except(cx,id,items,None)
}

fn choices_except(cx:&Context<Reader>,id:&'static str,items:&[(&'static str,&'static str,bool,Action)],disabled:Option<usize>)->Div {
    let mut group=row().flex_none().w_full().h(px(if items[0].1.is_empty(){34.}else{46.}))
        .rounded(px(7.)).overflow_hidden().border_1().border_color(rgb(chrome().line)).bg(rgb(chrome().soft));
    for (i,&(text,name,active,action)) in items.iter().enumerate() {
        let color=if active {chrome().accent}else{chrome().ink};
        let node=col().items_center().justify_center().h_full().flex_1().gap(px(2.))
            .when(i>0,|n|n.border_l_1().border_color(rgb(chrome().line)))
            .when(active,|n|n.bg(rgb(chrome().tint)))
            .when(!name.is_empty(),|n|n.child(icon(name,15.,color)))
            .child(label(text,11.,if active {600.}else{500.},color));
        group=if disabled==Some(i) {group.child(node.opacity(0.45))}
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

fn dot(cx:&Context<Reader>,id:impl Into<ElementId>,color:u32,active:bool,action:Action)->Stateful<Div> {
    tap(cx,id,action,center().size(px(31.)).rounded(px(6.)).bg(rgb(color))
        .border_color(rgb(if active {chrome().accent}else{chrome().edge})).border_1()
        .when(active,|n|n.shadow(shadow((chrome().accent << 8) | 0x99,0.,2.)).child(icon("Check",14.,chrome().accent))))
        .hover(|n|n.border_color(rgb(chrome().accent)))
}

impl Reader {
    fn header(&self,cx:&Context<Self>,name:&'static str)->Div {
        row().w_full().flex_none().pb(px(12.)).border_b_1().border_color(rgb(chrome().line))
            .child(label(name,18.,700.,chrome().ink)).child(grow())
            .child(tool(cx,"dismiss","X",Action::Dismiss,false,true))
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
                .bg(rgb(if selected {chrome().tint}else{chrome().soft})).child(disk)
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
        let width=281.;
        let left=self.viewport.w-340.+17.+8.;
        let n=match &self.drag {
            Some(Drag::Setting(field,_,_,value)) if *field==option=>*value,
            _=>option.read(&self.prefs),
        };
        let ratio=(n-min) as f32/(max-min) as f32;
        let track=div().relative().w_full().h(px(21.)).flex_none().cursor_pointer()
            .child(at(8.,9.,width,4.).rounded(px(2.)).bg(rgb(chrome().line)))
            .child(at(8.,9.,width*ratio,4.).rounded(px(2.)).bg(rgb(chrome().accent)))
            .child(at(1.+width*ratio,4.,14.,14.).rounded(px(7.)).bg(rgb(chrome().card))
                .border_2().border_color(rgb(chrome().accent)).shadow(shadow(0x132f4844,1.,3.)))
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&gpui::MouseDownEvent,w,cx|{
                cx.stop_propagation();
                w.focus(&s.focus,cx);
                s.typefaces.open=false;
                s.paper_open=false;
                s.drag=Some(Drag::Setting(option,left,width,option.at(e.position.x.into(),left,width)));
                cx.notify();
            }));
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
        let mut list=col().id("settings-list").flex_1().w_full().overflow_y_scroll().track_scroll(&self.panel_scroll)
            .pl(px(17.)).pr(px(26.)).py(px(16.)).gap(px(10.))
            .child(self.header(cx,"뷰어 설정"))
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
        if epub {
            list=list.child(subtitle("용지 판형")).child(self.paper_choices(cx))
                .child(hint("페이지 보기에서 선택한 책의 비율을 유지하며 창에 맞춥니다. 스크롤 보기에는 적용하지 않습니다."));
        }
        list=list.child(subtitle("슬라이드 탐색 바"))
            .child(choices(cx,"tray-choice",&[("표시","slide_navigation",p.tray,if p.tray {Action::Mode(p.mode)}else{Action::ToggleTray}),
                ("숨기기","EyeOff",!p.tray,if p.tray {Action::ToggleTray}else{Action::Mode(p.mode)})]))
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
        } else if !epub {
            list=list.child(title("표시")).child(subtitle("테마")).child(self.theme_choices(cx));
        }
        list=list.child(subtitle("넘김 효과"))
            .child(choices(cx,"turn",&[
                ("효과 없음","",p.effect==Effect::None,Action::Effect(Effect::None)),
                ("슬라이드","",p.effect==Effect::Slide,Action::Effect(Effect::Slide)),
                ("페이드","",p.effect==Effect::Fade,Action::Effect(Effect::Fade)),
                ("책 넘김","",p.effect==Effect::Page,Action::Effect(Effect::Page)),
            ]));
        if p.effect==Effect::Page {
            list=list.child(stepper(cx,"speed","책 넘김 시간",format!("{} ms",p.speed),Action::Speed(-100),Action::Speed(100)))
                .child(hint(if self.reduce(cx) {"동작 줄이기 설정에 따라 전환을 생략합니다."}
                    else {"두장보기에서 좌우 모서리를 끌거나 방향키를 눌러 보세요."}));
        }
        list=list.child(hairline(chrome().line)).child(title("읽기"))
            .child(subtitle("읽는 방향"))
            .child(choices(cx,"direction",&[
                ("왼쪽에서 오른쪽","",!p.rtl,if p.rtl {Action::Direction}else{Action::Mode(p.mode)}),
                ("오른쪽에서 왼쪽","",p.rtl,if p.rtl {Action::Mode(p.mode)}else{Action::Direction}),
            ])).child(subtitle("방향키 동작"))
            .child(choices(cx,"arrow-keys",&[
                ("읽기 방향에 맞춤","",!p.arrows_ltr,Action::Arrows(false)),
                ("왼쪽에서 오른쪽","",p.arrows_ltr,Action::Arrows(true)),
            ]));
        if self.session.kind=="comic" {
            list=list.child(subtitle("표지 표시"))
                .child(choices(cx,"cover",&[
                    ("두장보기에 포함","",!p.cover_alone,if p.cover_alone {Action::Cover}else{Action::Mode(p.mode)}),
                    ("단독 표시","",p.cover_alone,if p.cover_alone {Action::Mode(p.mode)}else{Action::Cover}),
                ]));
        }
        if epub {
            use typesetting::{Choice,Range};
            let select=Action::Choose;
            list=list.child(subtitle("테마")).child(self.theme_choices(cx));
            if p.optimized {
                list=list.child(subtitle("글꼴")).child(self.font_list(cx))
                    .child(self.reader_range(Range::Scale,cx))
                    .child(self.reader_range(Range::Leading,cx))
                    .child(self.reader_range(Range::Spacing,cx));
            }
            list=list.child(self.reader_range(Range::Vertical,cx))
                .child(self.reader_range(Range::Horizontal,cx));
            if p.optimized {
                let text=&p.text;
                list=list.child(self.reader_range(Range::Paragraph,cx))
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
        }
        list=list.child(hairline(chrome().line))
            .child(tap(cx,"reset-all",Action::Reset,center().w_full().h(px(38.)).flex_none().bg(rgb(chrome().soft))
                .rounded(px(8.)).gap(px(7.)).child(icon("RotateCcw",14.,chrome().muted))
                .child(label("뷰어 설정 초기화",12.,600.,chrome().ink))).hover(|n|n.bg(rgb(chrome().tint))));
        col().size_full().child(list)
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

    fn navigation(&self,cx:&Context<Self>)->Div {
        let mut body=col().size_full().py(px(15.)).gap(px(12.));
        let mut cover=center().w(px(74.)).h(px(96.)).flex_none().rounded(px(6.)).bg(rgb(chrome().tint))
            .border_1().border_color(rgb(chrome().line)).overflow_hidden();
        if self.count()>0 && let Some(t)=self.cache.get(&self.thumbnail(0)) {
            cover=cover.child(img(t.image.clone()).size_full().object_fit(ObjectFit::Contain));
        } else {
            cover=cover.child(icon("BookOpen",34.,chrome().accent));
        }
        body=body.child(row().w_full().px(px(16.)).gap(px(14.)).pb(px(16.)).border_b_1().border_color(rgb(chrome().line))
            .child(cover)
            .child(col().flex_1().gap(px(18.)).child(row().w_full()
                .child(line(self.session.name(),14.,700.,chrome().ink).flex_1())
                .child(tool(cx,"close-panel","X",Action::Dismiss,false,true)))
                .child(row().w_full().h(px(32.)).rounded(px(8.)).border_1().border_color(rgb(chrome().line)).px(px(6.))
                    .child(div().flex_1().min_w_0().child(self.search.clone()))
                    .child(tool(cx,"find-now","Search",Action::Find,false,true)))));
        let tabs=choices(cx,"nav-tab",&[
            ("목차","",self.panel==Panel::Contents,Action::Panel(Panel::Contents)),
            ("북마크","",self.panel==Panel::Bookmarks,Action::Panel(Panel::Bookmarks)),
            ("하이라이트","",self.panel==Panel::Highlights,Action::Panel(Panel::Highlights)),
            ("검색결과","",self.panel==Panel::Find,Action::Panel(Panel::Find)),
        ]);
        body=body.child(div().px(px(14.)).child(tabs));
        let mut list=col().id("nav-list").flex_1().px(px(14.)).gap(px(6.)).overflow_y_scroll().track_scroll(&self.panel_scroll);
        let item=|i:usize,text:&str,page:usize,depth:u8,action:Action,remove:Option<Action>,selected:bool|{
            let mut node=row().w_full().min_h(px(40.)).flex_none().px(px(9.)).py(px(8.)).gap(px(6.)).rounded(px(8.))
                .border_1().border_color(rgb(if selected {chrome().accent}else{chrome().line})).bg(rgb(if selected {chrome().tint}else{chrome().card}))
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
                .child(label(format!("{}p",page+1),11.,500.,chrome().muted));
            if let Some(a)=remove {node=node.child(tap(cx,("remove",i),a,center().size(px(24.)).rounded(px(5.))
                .child(icon("Trash2",13.,chrome().muted))).hover(|s|s.bg(rgb(mix(chrome().card,chrome().danger,0.16)))));}
            tap(cx,("nav-entry",i),action,node).hover(|d|d.bg(rgb(chrome().soft)))
        };
        match self.panel {
            Panel::Contents=>{
                if self.meta.toc.is_empty(){list=list.child(hint("이 책에는 목차가 없습니다."));}
                for (i,c) in self.meta.toc.iter().enumerate().take(1500) {
                    list=list.child(item(i,&c.title,c.page,c.depth,Action::Page(c.page),None,c.page==self.page));
                }
            }
            Panel::Bookmarks|Panel::Highlights=>{
                let highlight=self.panel==Panel::Highlights;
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
        body.child(list)
    }

    pub(super) fn panel_view(&self,cx:&Context<Self>)->Div {
        let top=self.top();
        let side=|x|at(x,top,340.,self.viewport.h-top).bg(rgb(chrome().card)).occlude()
            .shadow(shadow(0x142b3b26,3.,28.)).overflow_hidden();
        let popup=|x,y,w,h|at(x,y,w,h).bg(rgb(chrome().card)).border_1().border_color(rgb(chrome().line)).rounded(px(14.))
            .p(px(14.)).occlude().shadow(shadow(0x142b3b38,4.,22.));
        match self.panel {
            Panel::Settings=>side(self.viewport.w-340.).child(self.settings(cx)),
            Panel::Contents|Panel::Bookmarks|Panel::Highlights|Panel::Find=>side(0.).child(self.navigation(cx)),
            Panel::Zoom=>popup((self.viewport.w-565.).max(15.),top+5.,308.,118.)
                .child(col().gap(px(12.)).child(stepper(cx,"scale","확대 / 축소",format!("{}%",self.prefs.zoom),
                    Action::Zoom(-10),Action::Zoom(10)))
                    .child(tap(cx,"reset-zoom",Action::ResetZoom,center().rounded(px(6.)).bg(rgb(chrome().soft))
                        .h(px(36.)).child(label("100%로 초기화",12.,600.,chrome().accent))))),
            Panel::Speech=>self.voice_panel(cx),
            Panel::Selection(menu)=>{
                use lookup::{Lookup::*,Provider::*};
                let (x,y)=self.selection_point;
                let width=(self.viewport.w-12.).clamp(252.,390.);
                let left=(x-width*0.5).clamp(6.,(self.viewport.w-width-6.).max(6.));
                let height=match menu {Menu=>147.,Preview(_)=>142.,_=>99.};
                let limit=(self.viewport.h-height-6.).max(6.);
                let top=if y>height+18. {y-height-12.} else {y+20.}.clamp(6.,limit);
                let show=|next| Action::Panel(Panel::Selection(next));
                let back=show(menu.parent().unwrap_or(Menu));
                let body=col().w_full().gap(px(8.));
                let body=match menu {
                    Menu=>{
                        let size=((width-59.)/10.).floor();
                        let colors=row().w_full().justify_between().children(MARKS.iter().enumerate().map(|(i,&c)|
                            dot(cx,("mark",i),c,false,Action::Highlight(i)).size(px(size))));
                        body.child(colors).child(choices(cx,"annotation-style",&[
                            ("밑줄","",false,Action::Highlight(crate::notes::UNDERLINE)),
                            ("취소선","",false,Action::Highlight(crate::notes::STRIKE)),
                            ("복사","",false,Action::Copy),
                            #[cfg(any(target_os="macos",windows))]
                            ("읽기","",false,Action::Voice(voice::Cmd::Play)),
                        ])).child(choices(cx,"selection-tools",&[
                            ("책 검색","",false,Action::FindSelected),
                            ("구글 검색","",false,show(Preview(Google))),
                            ("사전","",false,show(Dictionary)),
                            ("번역","",false,show(Translation)),
                        ]))
                    }
                    Dictionary=>body.child(subtitle("사전 찾기")).child(choices(cx,"lookup-dictionary",&[
                        ("이전","",false,back),("Google","",false,show(Preview(Define))),
                        ("Naver","",false,show(Preview(Naver))),("위키백과","",false,show(Preview(Wiki))),
                    ])),
                    Translation=>body.child(subtitle("한국어로 번역")).child(choices(cx,"lookup-translate",&[
                        ("이전","",false,back),("Google 번역","",false,show(Preview(Translate))),
                        ("DeepL","",false,show(Preview(DeepL))),
                    ])),
                    Preview(provider)=>return self.lookup_sheet(provider,cx),
                };
                popup(left,top,width,height).child(body)
            }
            Panel::Help=>self.guide(cx),
            Panel::None=>div(),
        }
    }
}
