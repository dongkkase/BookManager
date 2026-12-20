use super::*;
use crate::writer::css::Code;

#[derive(Clone,Debug,PartialEq)]
pub(crate) enum Spot {
    Book,
    Cover,
    Assets,
    Style,
    Css(Option<usize>,usize),
    Title(usize),
    Body(usize,Vec<usize>),
}

impl Spot {
    pub fn chapter(&self)->Option<usize> {
        match self {
            Self::Body(i,_)|Self::Title(i)|Self::Css(Some(i),_)=>Some(*i),
            _=>None,
        }
    }
}

pub(crate) struct Issue {
    pub error:bool,
    pub code:&'static str,
    pub spot:Spot,
    pub message:String,
}

#[derive(Default)]
pub(crate) struct Report {
    pub issues:Vec<Issue>,
    pub errors:usize,
    pub warnings:usize,
}

impl Report {
    fn add(&mut self,error:bool,code:&'static str,spot:Spot,message:impl Into<String>) {
        if error {self.errors+=1;} else {self.warnings+=1;}
        let item=Issue{error,code,spot,message:message.into()};
        if self.issues.len()<1000 {self.issues.push(item);}
        else if error && self.errors<=1000 && let Some(last)=self.issues.iter_mut().rev().find(|i|!i.error) {*last=item;}
    }

    fn check_css(&mut self,chapter:Option<usize>,source:&str) {
        if let Some(problem)=Code::inspect(source).error {
            self.add(true,if problem.resource {"CSS_RESOURCE"} else {"CSS_INVALID"},
                Spot::Css(chapter,problem.offset),problem.message(source));
        }
    }

    fn header(&mut self,project:&Project) {
        self.check_css(None,&project.common_css);
        if project.meta("title").trim().is_empty() {self.add(true,"TITLE_REQUIRED",Spot::Book,"책 제목을 입력하세요.");}
        if project.meta("language").contains('_') || project.meta("language").parse::<icu_locale_core::Locale>().is_err() {
            self.add(true,"LANGUAGE_REQUIRED",Spot::Book,"책 언어를 ko, en-US 같은 형식으로 입력하세요.");
        }
        if project.meta("identifier").trim().is_empty() {self.add(true,"IDENTIFIER_REQUIRED",Spot::Book,"발행 식별자가 비어 있습니다.");}
        if project.meta("author").trim().is_empty() {self.add(false,"AUTHOR_MISSING",Spot::Book,"저자 이름이 없습니다.");}
        let cover=&project.cover;
        if cover["mode"]=="none" {self.add(false,"COVER_MISSING",Spot::Cover,"등록된 표지가 없습니다.");}
        if cover["mode"]=="image" && project.asset(string(cover,"assetId")).is_none_or(|a|a.kind!="image") {
            self.add(true,"COVER_ASSET_MISSING",Spot::Cover,"표지로 사용할 이미지가 없습니다.");
        }
        if !project.chapters.iter().any(|c|c.in_toc) {self.add(true,"TOC_EMPTY",Spot::Title(0),"목차에 포함할 장을 선택하세요.");}
        if let Some(font)=string(&project.style,"font").strip_prefix("font-")
            && project.asset(font).is_none_or(|a|a.kind!="font") {
            self.add(true,"FONT_MISSING",Spot::Style,"책에 지정한 글꼴을 찾지 못했습니다.");
        }
    }
}

struct Checker<'a> {
    report:Report,
    assets:HashMap<&'a str,&'a str>,
    anchors:HashMap<&'a str,HashSet<String>>,
}

impl Checker<'_> {
    fn node(&mut self,i:usize,path:&mut Vec<usize>,n:&Node) {
        let at=||Spot::Body(i,path.clone());
        let has=|a:&Value,k|self.assets.get(string(a,"assetId")).copied()==Some(k);
        let a=&n.attrs;
        match n.kind.as_str() {
            "image"=>{
                if !has(a,"image") {self.report.add(true,"IMAGE_MISSING",at(),"그림 파일을 찾지 못했습니다.");}
                if a["decorative"]!=true && n.attr("alt").trim().is_empty() {
                    self.report.add(false,"ALT_MISSING",at(),"이미지에 대체 텍스트가 없습니다.");
                }
            }
            "audio" if !has(a,"audio")=>self.report.add(true,"AUDIO_MISSING",at(),"오디오 자료가 없습니다."),
            "footnote" if n.attr("text").trim().is_empty()=>self.report.add(false,"FOOTNOTE_EMPTY",at(),"각주 내용이 없습니다."),
            _=>{}
        }
        for m in &n.marks {
            let a=&m.attrs;
            match m.kind.as_str() {
                "audioRange" if !has(a,"audio")=>self.report.add(true,"AUDIO_MISSING",at(),"본문에 연결한 오디오가 없습니다."),
                "textStyle"=>{
                    if let Some(font)=string(a,"fontFamily").strip_prefix("font-") && self.assets.get(font)!=Some(&"font") {
                        self.report.add(true,"FONT_MISSING",at(),"선택한 서체 자료가 없습니다.");
                    }
                }
                "link"=>{
                    let href=string(a,"href");
                    if href.get(..5).is_some_and(|s|s.eq_ignore_ascii_case("epub:")) {
                        let link=&href[5..];
                        let (id,fragment)=link.split_once('#').unwrap_or((link,""));
                        if self.anchors.get(id).is_none_or(|ids|!fragment.is_empty() && !ids.contains(fragment)) {
                            self.report.add(true,"BROKEN_LINK",at(),"연결한 장이나 본문 위치가 없습니다.");
                        }
                    }
                }
                _=>{}
            }
        }
        for (j,child) in n.content.iter().enumerate() {
            path.push(j);
            self.node(i,path,child);
            path.pop();
        }
    }
}

impl Book {
    pub fn inspect(&self,p:&Progress)->Result<Report> {
        let book=&self.project;
        let mut out=Checker{report:Report::default(),assets:HashMap::new(),anchors:HashMap::new()};
        if let Err(error)=book.validate() {
            out.report.add(true,"PROJECT_INVALID",Spot::Book,error.to_string());
            return Ok(out.report);
        }
        out.report.header(book);
        let total=book.chapters.len()+book.assets.len();
        for (i,a) in book.assets.iter().enumerate() {
            check(&||p.stopped())?;
            p.mark("자료 확인",&a.name,i,total);
            out.assets.insert(&a.id,&a.kind);
            if self.resources.get(&a.id).is_none_or(|b|a.verify(b).is_err()) {
                out.report.add(true,"ASSET_INVALID",Spot::Assets,format!("자료를 읽지 못했습니다. {}",a.name));
            }
        }
        for (i,ch) in book.chapters.iter().enumerate() {
            check(&||p.stopped())?;
            p.mark("장과 목차 검사",ch.name(),book.assets.len()+i,total);
            out.report.check_css(Some(i),&ch.css);
            if ch.title.trim().is_empty() {out.report.add(true,"CHAPTER_TITLE_REQUIRED",Spot::Title(i),"장 제목을 입력하세요.");}
            let mut content=false;
            let mut targets=HashSet::new();
            ch.content.visit(&mut |n|{
                content|=matches!(n.kind.as_str(),"image"|"media"|"audio") || !n.text.trim().is_empty();
                let id=n.attr("id");
                if !id.is_empty() && (!targets.insert(id.to_string()) ||
                    n.kind=="footnote" && !targets.insert(format!("note-{id}"))) {
                    out.report.add(true,"DUPLICATE_ID",Spot::Body(i,vec![]),"같은 장에 중복된 본문 ID가 있습니다.");
                }
            });
            if !content {out.report.add(false,"CHAPTER_EMPTY",Spot::Body(i,vec![]),"내용이 비어 있는 장입니다.");}
            out.anchors.insert(&ch.id,targets);
        }
        for (i,ch) in book.chapters.iter().enumerate() {
            check(&||p.stopped())?;
            out.node(i,&mut vec![],&ch.content);
        }
        out.report.issues.sort_by_key(|n|!n.error);
        Ok(out.report)
    }
}
