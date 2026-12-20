use super::*;

const FAQ:[(&str,&str,&str);7]=[
    ("새 서재는 어디에서 연결하나요?","라이브러리 설정에서 책이 들어 있는 폴더를 추가하고 적용하세요. 파일은 원래 위치에 두고 목록을 갱신합니다.","라이브러리 관리"),
    ("파일 형식과 장르를 함께 찾으려면요?","폴더의 태그 검색에서 형식과 장르를 고르고 모두 일치하는 조건으로 검색하세요.","폴더"),
    ("읽던 위치에서 다시 시작하려면요?","대시보드에서 읽던 책과 진행률을 확인하세요. 최근 읽은 책 목록에서도 다시 열 수 있습니다.","대시보드"),
    ("여러 파일의 이름을 함께 바꾸려면요?","폴더에서 대상 파일을 선택하고 Shift+R을 누르세요. 기존 이름과 바뀔 이름을 확인한 뒤 적용하세요.","폴더"),
    ("다른 폴더의 중복 파일을 찾으려면요?","폴더에서 중복 검사를 실행하고 후보의 경로와 용량을 비교하세요. 같은 이름만으로 삭제 대상을 정하지 마세요.","폴더"),
    ("여러 권이 한 압축 파일에 들어 있습니다.","압축 파일 구조 정리에서 트리를 펼쳐 각 권의 내부 폴더와 출력 경로를 확인하세요. 일괄 규칙을 적용한 뒤 개별 이름을 조정할 수 있습니다.","압축 평탄화"),
    ("만화 페이지 순서가 섞여 있으면요?","내부 파일명 변경에서 이미지를 확인하며 이동 버튼이나 드래그로 순서를 바꾸세요. 실행 전에 새 파일명 순서를 검토하세요.","내부 파일명 변경"),
];

const EXAMPLES:[(&str,&str);2]=[
    ("버그 신고 예시","표지 격자에서 책 세 권을 선택한 뒤 목록 보기로 바꾸면 첫 번째 책만 선택됩니다. 세 권 모두 선택된 상태를 기대했습니다."),
    ("기능 제안 예시","최근에 자주 쓰는 검색 조건을 한 번에 불러오고 싶습니다. 매번 같은 장르와 형식을 지정하는 시간을 줄일 수 있습니다."),
];

impl Desk{
    fn support_link(&self,i:usize,cx:&Context<Self>)->Stateful<Div>{
        let c=self.c;
        let (title,site,url)=LINKS[i];
        let caption=if title==site {site.to_owned()}else{format!("{} · {site}",interface::tr(title))};
        let item=row().rounded(px(6.)).gap(px(6.)).px(px(5.)).py(px(6.)).flex_none()
            .child(paragraph(caption,12.5,c.accent).flex_1().min_w_0()).child(icon("ArrowUpRight",14.,c.accent));
        explain(self.guide_button(Action::Link(i),70+i,item.w_full(),cx),url.to_owned(),c)
    }

    fn faq(&self,i:usize,title:&'static str,detail:&'static str,destination:Option<&'static str>,cx:&Context<Self>)->Div{
        let c=self.c;
        let open=self.work.guide.expanded[i];
        let item=row().w_full().py(px(9.)).px(px(5.)).rounded(px(7.)).gap(px(7.))
            .child(paragraph(interface::tr(title).to_owned(),13.,c.ink).flex_1().min_w_0().font_weight(FontWeight(620.)))
            .child(icon(if open {"ChevronUp"}else{"ChevronDown"},14.,c.muted));
        let mut block=col().w_full().flex_none().gap(px(5.)).border_t_1().border_color(rgb(c.line)).py(px(4.))
            .child(self.guide_button(Action::Question(i),50+i,item,cx));
        if open{
            block=block.child(paragraph(interface::tr(detail).to_owned(),12.5,c.muted).w_full().px(px(5.)).pb(px(6.)));
            if let Some(title)=destination{
                let item=row().gap(px(7.)).rounded(px(6.)).py(px(5.)).px(px(6.))
                    .child(label(title,12.,630.,c.accent)).child(icon("ArrowRight",14.,c.accent));
                block=block.child(row().w_full().child(self.guide_button(Action::Follow(i),60+i,item,cx)));
            }
        }
        block
    }

    pub(super) fn help_view(&self,width:f32,cx:&Context<Self>)->Stateful<Div>{
        let c=self.c;
        let small=width<750.*interface::scale().max(1.);
        let mut shortcuts=if small{col()}else{row()}.w_full().flex_none().gap(px(10.));
        for (i,(name,title,action)) in [("Folders","서재 시작하기",Action::Manage),
            ("Keyboard","키보드로 작업하기",Action::Shortcut),("History","새 소식 살펴보기",Action::History)].into_iter().enumerate(){
            let icon_panel=center().size(px(32.)).flex_none().rounded(px(8.)).bg(rgb(c.tint)).child(icon(name,17.,c.accent));
            let node=row().rounded(px(10.)).gap(px(9.)).p(px(if small {8.}else{13.})).bg(rgb(c.card))
                .when(!small,|n|n.flex_1().min_w_0()).when(small,|n|n.w_full().flex_none())
                .child(icon_panel).child(line(title,13.,650.,c.ink).flex_1().min_w_0()).child(icon("ChevronRight",14.,c.muted));
            shortcuts=shortcuts.child(self.guide_button(action,10+i,node,cx));
        }
        let mut questions=card(c).rounded(px(11.)).p(px(15.)).min_w_0()
            .child(label("자주 묻는 질문",15.,710.,c.ink).px(px(4.)).pb(px(13.)));
        for (i,(title,text,button)) in FAQ.into_iter().enumerate(){
            questions=questions.child(self.faq(i,title,text,Some(button),cx));
        }
        let mut contact=card(c).rounded(px(11.)).min_w_0().p(px(15.)).gap(px(7.))
            .child(row().gap(px(7.)).px(px(4.)).child(icon("BookOpen",16.,c.accent)).child(label("지원 및 문의",15.,710.,c.ink)))
            .child(self.support_link(0,cx)).child(self.support_link(1,cx));
        for text in ["사용 중인 버전과 재현 순서를 적어 주세요. 공개 채널에 보낼 때는 경로·계정·인증 정보를 지워 주세요.","아래 문구는 작성 예시입니다. 여기서 전송되지 않습니다."]{
            contact=contact.child(paragraph(interface::tr(text).to_owned(),12.5,c.muted).px(px(5.)).w_full());
        }
        for (i,(title,detail)) in EXAMPLES.into_iter().enumerate(){
            contact=contact.child(self.faq(i+7,title,detail,None,cx));
        }
        contact=contact.child(hairline(c.line));
        for i in 2..LINKS.len(){contact=contact.child(self.support_link(i,cx));}
        contact=contact.child(row().gap(px(7.)).mt(px(4.)).child(icon("Brand",16.,c.accent))
            .child(label(concat!("BookManager ",env!("CARGO_PKG_VERSION")," · Rust + GPUI"),11.5,590.,c.muted)))
            .child(self.guide_button(Action::Library,80,row().rounded(px(6.)).gap(px(7.)).px(px(6.)).py(px(7.))
                .child(icon("LibraryBig",14.,c.accent)).child(label("전체 도서 보기",12.,630.,c.accent)),cx));
        let grid=if small{col().child(questions.w_full()).child(contact.w_full())}else{
            row().items_start().child(questions.w(relative(0.607))).child(contact.flex_1())
        };
        col().id("guide-help").size_full().min_h_0().overflow_y_scroll()
            .gap(px(13.)).pr(px(12.)).pb(px(15.)).child(shortcuts).child(grid.w_full().flex_none().gap(px(14.)))
    }
}
