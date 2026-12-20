use super::*;

#[derive(Clone,Copy)]
enum Destination {Tab(Tab),Open(Tool)}

#[derive(Clone,Copy)]
struct Card {
    title:&'static str,
    icon:&'static str,
    route:Destination,
}

fn cards()->[Vec<Card>;3] {
    let tool=|v:Tool|Card{title:v.title(),icon:v.icon(),route:Destination::Open(v)};
    let link=|t:Tab|Card{title:t.name(),icon:t.icon(),route:Destination::Tab(t)};
    [
        vec![tool(Tool::Cleaner),tool(Tool::Writer),tool(Tool::Names)],
        vec![link(Tab::Organizer),link(Tab::Renamer),tool(Tool::Cover),tool(Tool::Epub)],
        vec![tool(Tool::RemoveTags),tool(Tool::AddTags),link(Tab::Metadata)],
    ]
}

impl Desk {
    pub(super) fn tool_catalog(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let usable=self.width/crate::interface::scale().max(1.);
        let stacked=usable<=760.;
        let compact=usable<=1030.;
        let side=if compact {16.}else{(self.width*0.045).clamp(20.,80.)};
        let mut body=col().w_full().gap(px(20.)).px(px(side)).py(px(if compact {18.} else {32.}));
        let mut groups=if stacked {col().gap(px(24.))}else{row().items_stretch().gap(px(16.))}.w_full().flex_none();
        for (i,group) in cards().into_iter().enumerate() {
            let tone=[c.accent,c.good,c.gold][i];
            let header=["텍스트와 편집","압축과 이미지","문서 및 메타데이터"][i];
            let mut content=col().when_else(stacked,|v|v.w_full().flex_none(),|v|v.flex_1()).min_w_0().bg(rgb(c.card)).border_1().border_color(rgb(c.line))
                .rounded(px(13.)).p(px(if compact {13.} else {22.})).gap(px(5.))
                .child(label(header,16.,690.,c.ink).whitespace_normal().mb(px(8.)));
            for (j,card) in group.into_iter().enumerate() {
                let node=row().w_full().gap(px(10.)).min_h(px(58.)).flex_none().px(px(if compact {2.}else{9.})).rounded(px(9.))
                    .child(center().size(px(if compact {34.}else{38.})).flex_none().rounded(px(10.)).bg(rgb(mix(c.card,tone,0.11))).child(icon(card.icon,18.,tone)))
                    .child(label(card.title,13.5,620.,c.ink).whitespace_normal().min_w_0().flex_1())
                    .when(!compact || stacked,|n|n.child(icon("ChevronRight",15.,c.muted)));
                content=content.child(button(node,("tool-entry",i*12+j),c,cx,move |s,w,cx|match card.route {
                    Destination::Tab(t)=>s.select_tab(t,w,cx),
                    Destination::Open(t)=>s.open_tool(t,Vec::new(),w,cx),
                }));
            }
            groups=groups.child(content);
        }
        let future=["텍스트 인코딩 변환","텍스트 분할·병합","TXT → EPUB","TXT → PDF","이미지 → PDF",
            "이미지 크기 변경","AI 이미지 확대","PDF 분할·병합","PDF OCR"];
        let mut badges=row().flex_wrap().gap(px(8.)).w_full();
        for name in future {
            badges=badges.child(label(name,12.5,540.,c.muted).py(px(6.)).px(px(10.)).bg(rgb(c.soft)).rounded(px(7.)));
        }
        let upcoming=col().w_full().gap(px(14.)).bg(rgb(c.card)).rounded(px(13.)).border_1().border_color(rgb(c.line))
            .p(px(22.)).child(label("준비 중",16.,680.,c.ink)).child(badges);
        body=body.child(col().gap(px(7.)).child(label("파일 도구",28.,730.,c.ink))
            .child(label("작업할 도구를 선택하세요. 다른 탭을 다녀와도 현재 작업은 유지됩니다.",13.,530.,c.muted).whitespace_normal()))
            .child(groups).child(upcoming);
        col().size_full().min_h_0().bg(rgb(c.bg))
            .child(div().id("tool-catalog").size_full().overflow_y_scroll().child(body))
    }

    pub(in crate::work) fn folder_tools(&self,mut body:Div,target:Entry,cx:&Context<Self>)->Div {
        let c=self.c;
        for (i,tool) in ACTIVE.into_iter().enumerate() {
            if !tool.accepts_files() {continue;}
            let item=row().h(px(34.)).w_full().rounded(px(7.)).px(px(9.)).gap(px(8.))
                .child(icon(tool.icon(),15.,c.muted)).child(label(tool.title(),12.5,580.,c.ink));
            body=body.child(button(item,("folder-tool",i),c,cx,move |s,w,cx|{
                let paths=s.work_target_paths(target);
                s.open_tool(tool,paths,w,cx);
            }));
        }
        body
    }
}
