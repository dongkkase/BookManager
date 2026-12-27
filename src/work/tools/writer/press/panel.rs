use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn publication_dialog(&self,cx:&Context<Self>)->Div {
        let t=self.studio();
        let Some(s)=&t.session else {return div();};
        let c=self.c;
        let mut body=col().w_full().gap(px(11.)).p(px(14.));
        let mut footer=row().w_full().gap(px(7.)).child(grow())
            .child(button(toggle(false,"닫기",c),"writer-export-close",c,cx,Self::close_writer_prompt));
        if t.dialog==Dialog::OverwriteEpub {
            if let Some(target)=&t.target {
                body=body.child(label("같은 이름의 EPUB이 있습니다. 교체할까요?",14.,630.,c.ink))
                    .child(muted(target.path.to_string_lossy().to_string(),c))
                    .child(muted("교체하면 원래 파일의 내용이 사라집니다. 편집 중인 프로젝트는 그대로 유지됩니다.",c));
                footer=footer.child(button(toggle(true,"교체",c),"writer-export-replace",c,cx,Self::apply_writer_prompt));
            }
            return body.child(footer);
        }
        let check=&t.press.report;
        let p=s.project();
        let filename=persistence::safe_name(p.meta("title"));
        let count=p.chapters.len();
        let assets=p.assets.len();
        let issues=check.issues.len();
        body=body.child(row().w_full().gap(px(7.))
                .child(line(format!("{filename}.epub"),15.,640.,c.ink).min_w_0().flex_1())
                .child(muted(crate::interface::translated!("{}장  ·  자료 {}개", count, assets),c)))
            .child(row().w_full().gap(px(15.))
                .child(label(crate::interface::translated!("오류 {}",check.errors),13.,630.,if check.errors==0 {c.good} else {0xc45641}))
                .child(label(crate::interface::translated!("경고 {}",check.warnings),13.,630.,if check.warnings==0 {c.good} else {0xb77a24}))
                .child(grow()).child(muted("기본 검사  ·  EPUBCheck 미실행",c)));
        if issues==0 {
            body=body.child(card(c).w_full().h(px(135.)).items_center().justify_center()
                .child(label("내보낼 준비가 됐습니다.",14.,620.,c.good)));
        } else {
            let list=uniform_list("writer-issues",issues,cx.processor(|s,range:Range<usize>,_,cx|{
                let c=s.c;
                let t=s.studio();
                let Some(session)=&t.session else {return vec![];};
                range.filter_map(|i|t.press.report.issues.get(i).map(|item|{
                    let chapter=item.spot.chapter().and_then(|k|session.project().chapters.get(k).map(|ch|crate::interface::translated!("{}장  ·  {}",k+1,ch.name())))
                        .unwrap_or_else(||match item.spot {Spot::Css(..)=>"공통 CSS",Spot::Style=>"책 스타일",Spot::Assets=>"자료",Spot::Cover=>"표지",_=>"책 정보"}.into());
                    let entry=row().w_full().h(px(54.)).px(px(8.)).gap(px(9.)).rounded(px(6.))
                        .child(label(if item.error {"오류"} else {"경고"},12.,650.,if item.error {0xc45641} else {0xb77a24}))
                        .child(col().gap(px(3.)).flex_1().min_w_0()
                            .child(line(format!("{chapter}  ·  {}",item.code),11.,510.,c.muted).w_full())
                            .child(line(item.message.clone(),13.,590.,c.ink).w_full()))
                        .child(icon("ChevronRight",15.,c.muted));
                    button(entry,("publication-issue",i),c,cx,move|d,w,cx|d.visit_issue(i,w,cx))
                })).collect::<Vec<_>>()
            })).size_full();
            body=body.child(card(c).w_full().h(px((54.*issues as f32+10.).clamp(126.,296.))).overflow_hidden().child(list));
            body=body.child(muted(if issues<check.errors+check.warnings {"앞 1,000건을 표시합니다. 항목을 누르면 편집 위치로 이동합니다."}
                else {"항목을 눌러 편집 위치로 이동할 수 있습니다."},c));
        }
        if t.press.ready(s) {
            footer=footer.child(button(toggle(true,"EPUB 내보내기",c),"writer-publish-next",c,cx,Self::pick_publication));
            body=body.child(muted("EPUB 3  ·  가변 레이아웃  ·  현재 원고의 사본으로 내보냅니다.",c));
        } else {body=body.child(muted("오류를 모두 고친 다음 다시 검사하세요.",c));}
        body.child(footer)
    }

    pub(in crate::work::tools::writer) fn source_area(&self,s:&Session,cx:&Context<Self>)->Div {
        let c=self.c;
        let t = self.studio();
        let compare = t.press.compare;
        let mut header = row().w_full().gap(px(6.)).flex_wrap().flex_none();
        for (i, (glyph, title)) in [
            (Some("ToolFileCode"), "소스"), (Some("ToolPalette"), "공통 CSS"), (Some("ToolFileCode"), "현재 장 CSS"),
            (None, if compare { "코드만 보기" } else { "나란히 보기" }),
            (Some("ToolEye"), "미리보기"), (Some("ToolBookOpen"), "북매니저 뷰어"),
        ].into_iter().enumerate() {
            let color = if i == 0 { c.accent } else { c.ink };
            let tab = center().flex_none().gap(px(6.)).px(px(11.)).h(px(interface::row_height(30.)))
                .border_1().border_color(rgb(if i == 0 { c.accent } else { c.line })).rounded(px(6.))
                .when(i == 0, |n| n.bg(rgb(c.tint)))
                .children(glyph.map(|g| icon(g, 14., color))).child(label(title, 11., 500., color));
            header = header.child(button(tab, ("writer-source", i), c, cx, move |d, w, cx| match i {
                1 | 2 => d.writer_prompt(Dialog::Css(i == 2), w, cx),
                3 => d.studio_mut().press.compare = !compare,
                4 => d.writer_device(w, cx),
                5 => d.proof_reader(w, cx),
                _ => d.studio().press.pane.focus_handle(cx).focus(w, cx),
            }));
        }
        let narrow = t.compact || self.width < 1110.;
        let code = col().min_w_0().flex_1().min_h_0().h_full().gap(px(11.)).child(header)
            .child(label("생성되는 XHTML을 확인하는 화면입니다. 본문은 편집 탭에서 수정하세요.", 11., 450., c.muted).w_full().whitespace_normal().flex_none())
            .child(div().w_full().flex_1().min_h_0().bg(rgb(c.card)).border_1().border_color(rgb(c.edge))
                .rounded(px(7.)).overflow_hidden().child(t.press.pane.clone()));
        let mut stage = row().w_full().flex_1().min_h_0().items_stretch().gap(px(14.)).p(px(18.)).bg(rgb(c.soft));
        if compare && narrow {
            let body = col().w_full().gap(px(14.)).child(div().h(px(495.)).w_full().child(code))
                .child(div().h(px(550.)).w_full().child(self.source_proof(s)));
            let scroller = div().id("write-source-stack").size_full().overflow_y_scroll().child(body);
            return stage.child(scroller);
        }
        stage = stage.child(code);
        if compare { stage = stage.child(self.source_proof(s)); }
        stage
    }

    fn source_proof(&self, s: &Session) -> Div {
        let c = self.c;
        let color = |name: &str, fallback| s.project().style[name].as_str()
            .and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok()).unwrap_or(fallback);
        let accent = color("accent", c.accent);
        col().min_w_0().flex_1().h_full().bg(rgb(color("background", c.card))).border_1().border_color(rgb(c.line))
            .rounded(px(7.)).p(px(28.)).gap(px(20.)).when(crate::writer::output::body_title(s.current()).is_none(), |n| {
                let size = s.project().style["fontSize"].as_f64().unwrap_or(18.)
                    * s.project().style["headingScale"].as_f64().unwrap_or(1.7);
                n.child(line(s.current().name().to_owned(), size as f32, 650., accent)
                    .font_family(if cfg!(windows) { "Batang" } else { "AppleMyungjo" }))
                    .child(hairline(accent))
            }).child(div().w_full().flex_1().min_h_0().child(self.studio().press.proof.clone()))
    }
}
