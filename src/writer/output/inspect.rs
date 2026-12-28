use super::*;
use crate::writer::css::Code;

#[derive(Clone,Debug,PartialEq)]
pub(crate) enum Spot {
    Book,
    Cover,
    Assets,
    Style,
    Toc,
    Css(Option<usize>,usize),
    Title(usize),
    Body(usize, Box<[usize]>),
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
    pub message: std::borrow::Cow<'static, str>,
}

#[derive(Default)]
pub(crate) struct Report {
    pub issues:Vec<Issue>,
    pub errors:usize,
    pub warnings:usize,
}

impl Report {
    fn add(&mut self,error:bool,code:&'static str,spot:Spot,message:impl Into<std::borrow::Cow<'static, str>>) {
        if error {self.errors+=1;} else {self.warnings+=1;}
        self.issues.push(Issue { error, code, spot, message: message.into() });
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
            self.add(true,"LANGUAGE_REQUIRED",Spot::Book,"언어 코드를 확인하세요.");
        }
        if project.meta("identifier").trim().is_empty() {self.add(true,"IDENTIFIER_REQUIRED",Spot::Book,"출판물 식별자가 없습니다.");}
        if project.meta("author").trim().is_empty() {self.add(false,"AUTHOR_MISSING",Spot::Book,"저자를 입력하지 않았습니다.");}
        let cover=&project.cover;
        if cover["mode"]=="none" {self.add(false,"COVER_MISSING",Spot::Cover,"표지가 없습니다.");}
        if !project.chapters.iter().any(|c| c.in_toc) { self.add(true, "TOC_EMPTY", Spot::Toc, "목차에 한 개 이상의 장을 포함하세요."); }
        if cover["mode"]=="image" && project.asset(string(cover,"assetId")).is_none_or(|a|a.kind!="image") {
            self.add(true,"COVER_ASSET_MISSING",Spot::Cover,"표지 이미지를 선택하세요.");
        }
        if let Some(font)=string(&project.style,"font").strip_prefix("font-")
            && project.asset(font).is_none_or(|a|a.kind!="font") {
            self.add(true,"FONT_MISSING",Spot::Style,"사용한 폰트가 없습니다.");
        }
    }
}

struct Checker<'a> {
    report:Report,
    assets:HashMap<&'a str,&'a str>,
    anchors:HashMap<&'a str,HashSet<String>>,
}

impl Checker<'_> {
    fn node(&mut self, i: usize, path: &mut Vec<usize>, n: &Node, targets: &mut HashSet<String>) -> bool {
        let at = || Spot::Body(i, path.as_slice().into());
        let id = n.attr("id");
        if !id.is_empty() {
            if !targets.insert(id.to_owned()) { self.report.add(true, "DUPLICATE_ID", at(), "중복된 요소 ID가 있습니다."); }
            if n.kind == "footnote" && !targets.insert(format!("note-{id}")) {
                self.report.add(true, "DUPLICATE_ID", at(), "중복된 요소 ID가 있습니다.");
            }
        }
        let mut content = matches!(n.kind.as_str(), "image" | "media" | "audio") || !n.text.trim().is_empty();
        let has=|a:&Value,k|self.assets.get(string(a,"assetId")).copied()==Some(k);
        let a=&n.attrs;
        match n.kind.as_str() {
            "image"=>{
                if !has(a,"image") {self.report.add(true,"IMAGE_MISSING",at(),"본문 이미지가 없습니다.");}
                if a["decorative"]!=true && n.attr("alt").trim().is_empty() {
                    self.report.add(false,"ALT_MISSING",at(),"이미지 대체 텍스트를 입력하세요.");
                }
            }
            "audio" if !has(a,"audio")=>self.report.add(true,"AUDIO_MISSING",at(),"본문 오디오 파일이 없습니다."),
            "footnote" if n.attr("text").trim().is_empty()=>self.report.add(false,"FOOTNOTE_EMPTY",at(),"각주 내용이 비어 있습니다."),
            _=>{}
        }
        for m in &n.marks {
            let a=&m.attrs;
            match m.kind.as_str() {
                "audioRange" if !has(a,"audio")=>self.report.add(true,"AUDIO_MISSING",at(),"본문 오디오 파일이 없습니다."),
                "textStyle"=>{
                    if let Some(font)=string(a,"fontFamily").strip_prefix("font-") && self.assets.get(font)!=Some(&"font") {
                        self.report.add(true,"FONT_MISSING",at(),"사용한 폰트가 없습니다.");
                    }
                }
                _=>{}
            }
        }
        for (j,child) in n.content.iter().enumerate() {
            path.push(j);
            content |= self.node(i, path, child, targets);
            path.pop();
        }
        content
    }

    // Cross-chapter links can point forward, so check them after all anchors are known.
    fn links(&mut self, i: usize, path: &mut Vec<usize>, n: &Node) {
        for mark in n.marks.iter().filter(|m| m.kind == "link") {
            let href = string(&mark.attrs, "href");
            if !href.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("epub:")) { continue; }
            let link = &href[5..];
            let (id, fragment) = link.split_once('#').unwrap_or((link, ""));
            if self.anchors.get(id).is_none_or(|ids| !fragment.is_empty() && !ids.contains(fragment)) {
                self.report.add(true, "BROKEN_LINK", Spot::Body(i, path.as_slice().into()), "내부 링크의 목적지를 찾을 수 없습니다.");
            }
        }
        for (j, child) in n.content.iter().enumerate() {
            path.push(j);
            self.links(i, path, child);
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
            let mut targets = HashSet::new();
            let start = out.report.issues.len();
            if !out.node(i, &mut Vec::new(), &ch.content, &mut targets) {
                out.report.add(false, "CHAPTER_EMPTY", Spot::Body(i, Box::default()), "본문이 비어 있습니다.");
                out.report.issues[start..].rotate_right(1);
            }
            out.anchors.insert(&ch.id,targets);
        }
        for (i,ch) in book.chapters.iter().enumerate() {
            check(&||p.stopped())?;
            out.links(i, &mut Vec::new(), &ch.content);
        }
        Ok(out.report)
    }
}
