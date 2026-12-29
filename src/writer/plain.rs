//! TXT input to the book editor has smaller limits than text cleanup. Preview
//! retains the original bytes so changing encodings does not re-open the path.
use super::*;
use encoding_rs::{Encoding,DecoderResult,UTF_8,UTF_16LE,UTF_16BE,EUC_KR,SHIFT_JIS};
use std::ops::Range;

const MAX_BYTES:usize=50<<20;
const MAX_CHARS:usize=50_000_000;
const MAX_PARAGRAPHS:usize=1_000_000;
const SINGLE_LINE:usize=2_000_000;
const SECTION:usize=100_000;
const COUNT:usize=1000;

pub(crate) const ENCODINGS:[&str;6]=["자동 감지","UTF-8","UTF-16LE","UTF-16BE","EUC-KR / CP949","SHIFT_JIS"];

#[derive(Clone)]
pub(crate) struct Input {
    pub path:PathBuf,
    pub encoding:usize,
    raw:Arc<[u8]>,
    pub preview:Result<Arc<Preview>,String>,
}

pub(crate) struct Preview {
    pub first:String,
    pub charset:&'static str,
    pub characters:usize,
    pub paragraphs:usize,
    text:String,
    ranges:Vec<Range<usize>>,
}

fn detect(data:&[u8])->&'static Encoding {
    if let Some((enc,_))=Encoding::for_bom(data) {return enc;}
    if std::str::from_utf8(data).is_ok() {return UTF_8;}
    let sample=&data[..data.len().min(512<<10)];
    let score=|enc:&'static Encoding| {
        let mut decoder=enc.new_decoder_without_bom_handling();
        let mut temp=String::with_capacity(sample.len()*3+8);
        let _=decoder.decode_to_string(sample,&mut temp,sample.len()==data.len());
        let (mut errors,mut visible,mut hangul)=(0,0,0);
        for u in temp.encode_utf16() {
            match u {
                0xfffd=>errors+=120,
                0..=8|11|12|14..=31=>errors+=80,
                0xac00..=0xd7a3=>hangul+=1,
                _=>{}
            }
            visible+=i32::from(!matches!(u,9..=13|32|160|0xfeff));
        }
        f64::from(errors)-f64::from(hangul)/f64::from(visible.max(1))*30.
    };
    if score(EUC_KR)<=score(SHIFT_JIS) {EUC_KR} else {SHIFT_JIS}
}

fn strict(data:&[u8],enc:&'static Encoding,stop:&impl Fn()->bool)->Result<String> {
    let mut decoder=enc.new_decoder_with_bom_removal();
    let mut text=String::with_capacity(data.len()+4);
    let mut chunks=data.chunks(64<<10).peekable();
    while let Some(input)=chunks.next() {
        check(stop)?;
        let last=chunks.peek().is_none();
        let mut data=input;
        loop {
            text.reserve(data.len().saturating_mul(2).max(8));
            let (state,read)=decoder.decode_to_string_without_replacement(data,&mut text,last);
            match state {
                DecoderResult::InputEmpty=>break,
                DecoderResult::OutputFull=>{data=&data[read..];text.reserve(data.len()*3+16);}
                DecoderResult::Malformed(_,_)=>bail!("선택한 인코딩으로 읽을 수 없습니다. 다른 인코딩을 선택하세요."),
            }
        }
    }
    if text.starts_with('\u{feff}') {text.drain(..3);}
    if text.contains('\r') {text=text.replace("\r\n","\n").replace('\r',"\n");}
    if text.contains('\u{c}') {text=text.replace('\u{c}',"\n\n");}
    Ok(text)
}

impl Input {
    pub fn read(path: PathBuf, encoding: usize, stop: &impl Fn() -> bool) -> Result<Self> {
        ensure!(path.extension().is_some_and(|s|s.eq_ignore_ascii_case("txt")),"TXT 파일 한 개를 선택하세요.");
        let file=path.symlink_metadata()?;
        ensure!(file.is_file(),"일반 TXT 파일을 선택하세요.");
        ensure!(file.len()<=MAX_BYTES as u64,"TXT 원고는 50 MiB까지 불러올 수 있습니다.");
        let (raw,_)=recovery::read(&path,MAX_BYTES)?;
        Self{path,encoding:0,raw:raw.into(),preview:Err(String::new())}.decode(encoding,stop)
    }

    pub fn decode(mut self,mode:usize,stop:&impl Fn()->bool)->Result<Self> {
        check(stop)?;
        let enc=match mode {
            0=>detect(&self.raw),1=>UTF_8,2=>UTF_16LE,3=>UTF_16BE,4=>EUC_KR,5=>SHIFT_JIS,
            _=>bail!("인코딩을 다시 선택하세요."),
        };
        let label=if enc==UTF_8 && self.raw.starts_with(b"\xef\xbb\xbf") {"UTF-8 BOM"} else {enc.name()};
        self.preview=strict(&self.raw,enc,stop).and_then(|s|Preview::analyze(s,label,stop))
            .map(Arc::new).map_err(|e|e.to_string());
        self.encoding=mode;
        check(stop)?;
        Ok(self)
    }
}

impl Preview {
    fn analyze(text:String,charset:&'static str,stop:&impl Fn()->bool)->Result<Self> {
        ensure!(!text.trim().is_empty(),"내용이 비어 있습니다.");
        let mut ranges=vec![];
        let (mut start,mut offset,mut count,mut total,mut units,mut paragraphs)=(0,0,0,0,0,0);
        for line in text.split('\n') {
            if paragraphs%1000==0 {check(stop)?;}
            ensure!(paragraphs<MAX_PARAGRAPHS,"빈 줄을 포함해 100만 문단까지 지원합니다.");
            ensure!(!line.chars().any(|ch|matches!(ch,'\0'..='\x08'|'\x0b'|'\x0e'..='\x1f'|'\u{fffe}'|'\u{ffff}')),
                "일반 텍스트로 처리할 수 없는 제어 문자가 있습니다.");
            let n=line.encode_utf16().count();
            ensure!(n<=SINGLE_LINE,"한 문단이 200만 자를 넘습니다.");
            total+=n+usize::from(paragraphs!=0);
            ensure!(total<=MAX_CHARS,"전체 원고가 5천만 자를 넘습니다.");
            if count>0 && (count>=COUNT || units+n+1>SECTION) {
                ranges.push(start..offset-1);
                start=offset;
                count=0;
                units=0;
            }
            units+=n+usize::from(count!=0);
            count+=1;
            offset+=line.len()+1;
            paragraphs+=1;
        }
        ranges.push(start..text.len());
        let first=text.chars().scan(0,|n,ch|{*n+=ch.len_utf16();(*n<=4000).then_some(ch)}).collect();
        Ok(Self{first,charset,characters:total,paragraphs,text,ranges})
    }

    pub fn count(&self)->usize {self.ranges.len()}

    pub fn title_fits(&self, title: &str) -> bool {
        let title = title.trim();
        let suffix = if self.count() > 1 { format!(" ({})", self.count()).len() } else { 0 };
        !title.is_empty() && title.encode_utf16().count() + suffix <= 2000
    }

    pub fn apply(&self,p:&mut Project,i:usize,title:&str,cursor:Option<usize>,stop:&impl Fn()->bool)->Result<usize> {
        let current=p.chapters.get(i).context("삽입할 장을 확인하세요.")?;
        ensure!(cursor.is_none() || self.count()==1,"여러 장으로 나눈 원고는 새 장으로 추가하세요.");
        let fill=p.chapters.len()==1 && !current.content.has_content();
        let first=if fill {0} else {i+1};
        ensure!(cursor.is_some() || p.chapters.len()-usize::from(fill)+self.count()<=CHAPTERS,"이 책은 2,000장까지 추가할 수 있습니다.");
        let title=title.trim();
        ensure!(cursor.is_some() || self.title_fits(title), "장 제목을 확인하세요. 장 번호를 포함해 2,000자까지 입력할 수 있습니다.");
        let mut chapters=vec![];
        for (j,range) in self.ranges.iter().enumerate() {
            check(stop)?;
            let parts=self.text[range.clone()].split('\n').map(|line|{
                let mut n=Node::paragraph(line);
                Arc::make_mut(&mut n).attrs=json!({"id":uid("n")});
                n
            }).collect();
            if let Some(at)=cursor {
                let mut body=current.content.clone();
                Flow::new(&body).insert_paragraphs(&mut body, at, parts)?;
                let mut next=current.clone();
                Arc::make_mut(&mut next).content=body;
                next.validate()?;
                p.chapters[i]=next;
                return Ok(i);
            }
            let mut chapter=if fill && j==0 {current.as_ref().clone()} else {Chapter::new(title)};
            chapter.title=if self.count()==1 {title.into()} else {format!("{title} ({})",j+1)};
            chapter.content=Node::doc(parts);
            chapter.validate()?;
            chapters.push(Arc::new(chapter));
        }
        p.chapters.splice(first..first+usize::from(fill),chapters);
        Ok(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(s:&str)->Result<Preview> {Preview::analyze(s.into(),"UTF-8",&||false)}
    #[test]
    fn encoding_boundaries_and_invalid_sources_require_review()->Result<()> {
        let dir=tempfile::tempdir()?;
        let path=dir.path().join("text.TXT");
        let text=format!("{}한글\r\n\u{c}<p>원문</p>","a".repeat(65535));
        let bytes=EUC_KR.encode(&text).0.into_owned();
        std::fs::write(&path,&bytes)?;
        let input=Input::read(path.clone(), 0, &||false)?;
        let a=input.preview.as_ref().unwrap();
        assert_eq!(a.paragraphs,4);
        assert!(a.text.ends_with("한글\n\n\n<p>원문</p>"));
        assert_eq!(a.first.len(),4000);
        assert!(input.clone().decode(1,&||false)?.preview.is_err());
        std::fs::write(&path,b"new")?;
        assert!(input.decode(4,&||false)?.preview.unwrap().text.contains("한글"));
        let broken=[&bytes[..],&[0x81]].concat();
        assert!(strict(&broken,EUC_KR,&||false).is_err());
        assert!(source("").is_err() && source("a\0b").is_err());
        assert!(source(&"가".repeat(SINGLE_LINE+1)).is_err());
        assert!(source(&format!("1{}","\n".repeat(MAX_PARAGRAPHS))).is_err());
        Ok(())
    }

    #[test]
    fn title_length_includes_the_number_only_for_split_imports() -> Result<()> {
        let single = source("시작")?;
        let split = source(&"내용\n".repeat(COUNT))?;
        assert_eq!(split.count(), 2);
        assert!(!single.title_fits("  "));
        assert!(single.title_fits(&"글".repeat(2000)));
        assert!(!single.title_fits(&"글".repeat(2001)));
        assert!(split.title_fits(&"글".repeat(1996)));
        assert!(!split.title_fits(&"글".repeat(1997)));
        Ok(())
    }

    #[test]
    fn cursor_import_preserves_block_style_and_exact_empty_lines() -> Result<()> {
        let mut book = Project::new("blank", "ko");
        let input = source("가져온 글\n")?;
        for (text, at, expected) in [
            ("", 0, "가져온 글\n"),
            ("문단", 0, "가져온 글\n\n문단"),
            ("문단", 3, "문\n가져온 글\n\n단"),
            ("문단", 6, "문단\n가져온 글\n"),
        ] {
            let mut para = Node::paragraph(text);
            Arc::make_mut(&mut para).attrs = json!({"id":"p_before","textAlign":"right"});
            Arc::make_mut(&mut book.chapters[0]).content = Node::doc(vec![para]);
            input.apply(&mut book, 0, "", Some(at), &|| false)?;
            assert_eq!(Flow::new(&book.chapters[0].content).text, expected);
            book.validate()?;
        }

        for at in [0, 3] {
            let heading = Node::group("heading", json!({"id":"n_origin","level":2}), vec![Node::run("제목", vec![])]);
            Arc::make_mut(&mut book.chapters[0]).content = Node::doc(vec![heading]);
            input.apply(&mut book, 0, "", Some(at), &|| false)?;
            let blocks = &book.chapters[0].content.content;
            assert_eq!(blocks.len(), 4);
            assert_eq!(blocks[0].attr("id"), "n_origin");
            assert_ne!(blocks[3].attr("id"), blocks[0].attr("id"));
            assert_eq!(blocks[3].kind, "heading");
            assert_eq!(blocks[3].attrs["level"], 2);
            assert_eq!(blocks[0].flatten() + &blocks[3].flatten(), "제목");
            book.validate()?;
        }
        Ok(())
    }

    #[test]
    fn split_preserves_exact_lines_cursor_and_empty_first_id()->Result<()> {
        let mut p=Project::new("blank","ko");
        let id=p.chapters[0].id.clone();
        let text=format!("{}😀\n{}","a".repeat(SECTION-2),"가\n".repeat(1000));
        let input=source(&text)?;
        assert_eq!(input.count(),3);
        assert!(input.apply(&mut p,0,"새 장",Some(0),&||false).is_err());
        assert_eq!(input.apply(&mut p,0,"새 장",None,&||false)?,0);
        assert_eq!(p.chapters[0].id,id);
        assert_eq!(p.chapters[1].title,"새 장 (2)");
        assert_eq!(p.chapters.iter().map(|ch|Flow::new(&ch.content).text.to_string()).collect::<Vec<_>>().join("\n"),text);
        assert_eq!(source(&"b".repeat(SECTION+1))?.count(),1);
        let mut q=Project::new("blank","ko");
        Arc::make_mut(&mut q.chapters[0]).content=Node::doc(vec![Node::paragraph("한글")]);
        source("삽입\n\n본문")?.apply(&mut q,0,"",Some(3),&||false)?;
        assert_eq!(Flow::new(&q.chapters[0].content).text,"한\n삽입\n\n본문\n글");
        q.validate()
    }
}
