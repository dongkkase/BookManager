use super::*;

#[derive(Clone,Copy)]
enum Destination {Tab(Tab),Open(Tool),Later}

#[derive(Clone,Copy)]
struct Card {
    title:&'static str,
    icon:&'static str,
    route:Destination,
}

fn cards()->[Vec<Card>;3] {
    let tool=|v:Tool|Card{title:v.title(),icon:v.icon(),route:Destination::Open(v)};
    let link=|t:Tab|Card{title:t.name(),icon:t.icon(),route:Destination::Tab(t)};
    let later=|title,icon|Card{title,icon,route:Destination::Later};
    [
        vec![later("텍본 정리기","FileText"),later("EPUB 제작","BookOpen"),later("파일명 최적화","FilePenLine")],
        vec![link(Tab::Organizer),link(Tab::Renamer),tool(Tool::Cover),later("EPUB 용량 최적화","Package")],
        vec![later("장르·태그 정리","Tags"),later("장르·태그 추가","Plus"),link(Tab::Metadata)],
    ]
}

impl Desk {
    pub(super) fn tool_catalog(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let side=(self.width*0.045).clamp(20.,80.);
        let mut body=col().w_full().gap(px(20.)).px(px(side)).py(px(32.));
        let mut groups=row().items_stretch().w_full().gap(px(16.));
        let mut future=Vec::new();
        for (i,group) in cards().into_iter().enumerate() {
            let tone=[c.accent,c.good,c.gold][i];
            let header=["텍스트와 편집","압축과 이미지","문서 및 메타데이터"][i];
            let mut content=col().flex_1().min_w_0().bg(rgb(c.card)).border_1().border_color(rgb(c.line))
                .rounded(px(13.)).p(px(if self.width>1100. {22.} else {13.})).gap(px(5.))
                .child(label(header,16.,690.,c.ink).mb(px(8.)));
            for (j,card) in group.into_iter().enumerate() {
                if matches!(card.route,Destination::Later) {future.push(card.title);continue;}
                let node=row().w_full().gap(px(10.)).h(px(58.)).px(px(9.)).rounded(px(9.))
                    .child(center().size(px(38.)).flex_none().rounded(px(10.)).bg(rgb(mix(c.card,tone,0.11))).child(icon(card.icon,18.,tone)))
                    .child(line(card.title,13.5,620.,c.ink).flex_1())
                    .child(icon("ChevronRight",15.,c.muted));
                content=content.child(button(node,("tool-entry",i*12+j),c,cx,move |s,w,cx|match card.route {
                    Destination::Tab(t)=>s.select_tab(t,w,cx),
                    Destination::Open(t)=>s.open_tool(t,Vec::new(),w,cx),
                    Destination::Later=>{}
                }));
            }
            if i==0 {
                content=content.child(button(row().w_full().h(px(58.)).px(px(9.)).gap(px(10.)).rounded(px(9.))
                    .child(center().size(px(38.)).rounded(px(10.)).bg(rgb(c.tint)).child(icon("Folders",18.,tone)))
                    .child(label("폴더에서 이름 바꾸기",13.,620.,c.ink)),"tool-folder",c,cx,|s,w,cx|s.return_folder(w,cx)));
            }
            groups=groups.child(content);
        }
        future.extend(["텍스트 인코딩 변환","텍스트 분할·병합","TXT → EPUB","TXT → PDF","이미지 → PDF",
            "이미지 크기 변경","AI 이미지 확대","PDF 분할·병합","PDF OCR"]);
        let mut badges=row().flex_wrap().gap(px(8.)).w_full();
        for name in future {
            badges=badges.child(label(name,12.5,540.,c.muted).py(px(6.)).px(px(10.)).bg(rgb(c.soft)).rounded(px(7.)));
        }
        let upcoming=col().w_full().gap(px(14.)).bg(rgb(c.card)).rounded(px(13.)).border_1().border_color(rgb(c.line))
            .p(px(22.)).child(label("준비 중",16.,680.,c.ink)).child(badges);
        body=body.child(col().gap(px(7.)).child(label("파일 도구",28.,730.,c.ink))
            .child(line("작업할 도구를 선택하세요. 다른 탭을 다녀와도 현재 작업은 유지됩니다.",13.,530.,c.muted)))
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
