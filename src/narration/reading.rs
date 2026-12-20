use super::Words;
use anyhow::{Context,Result,ensure};
use leaf::{Text,epub::Reading};
use std::{collections::HashSet,ops::Range,sync::Arc};

/// State spans a continuous reading pass. An explicit selection begins a new
/// pass, even when the selection starts inside the second half of a phrase.
#[derive(Clone,Default)]
pub(crate) struct Replacements(HashSet<Arc<str>>);

impl Replacements {
    pub fn extract(&mut self,page:&Text,span:Range<usize>)->Result<String> {
        ensure!(page.value.get(span.clone()).is_some(),"선택 위치를 다시 확인해 주세요.");
        let mut words=Words::default();
        let mut pos=span.start;
        let mut bytes=span.len();
        ensure!(bytes<=2*1024*1024,"한 번에 읽을 문장이 너무 깁니다.");
        let start=page.voice.partition_point(|m|m.range.end<=pos);
        for mark in &page.voice[start..] {
            if mark.range.start>=span.end {break;}
            let a=mark.range.start.max(pos);
            let b=mark.range.end.min(span.end);
            if a>=b {continue;}
            words.auto(page.value.get(pos..a).context("원문 위치를 확인해 주세요.")?);
            match &mark.reading {
                Reading::Read=>words.literal(page.value.get(a..b).context("낭독 범위를 확인해 주세요.")?),
                Reading::Skip=>words.literal(""),
                Reading::Replace{key,text}=>{
                    if self.0.insert(key.clone()) {
                        bytes+=text.len();
                        ensure!(bytes<=2*1024*1024 && self.0.len()<=250_000,"교정문이 너무 깁니다.");
                        words.literal(text);
                    } else {words.literal("");}
                }
            }
            pos=b;
        }
        words.auto(page.value.get(pos..span.end).context("문장 끝을 확인해 주세요.")?);
        Ok(words.finish(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leaf::{Source,epub::Screen};

    fn document(body:&str,width:u16,height:u16)->leaf::epub::Document {
        Screen{path:"EPUB/text/one.xhtml".into(),html:format!("<html><body>{body}</body></html>"),
            styles:vec![],resources:vec![]}.open(width,height,false).unwrap()
    }

    #[test]
    fn selection_preserves_original_offsets_and_corrects_only_the_spoken_words() {
        let mut doc=document(r#"<p>시작 (숨김) <span data-bm-tts="replace" data-bm-tts-id="a" data-bm-tts-text="(에이)">A<b>B</b></span><span data-bm-tts="replace" data-bm-tts-id="a" data-bm-tts-text="(에이)">C</span>
            <span data-bm-tts="skip">생략</span> (<em data-bm-tts="read">보이는 [괄호]</em>) 끝</p>"#,700,480);
        let t=doc.text(0).unwrap();
        assert!(t.value.contains("ABC") && t.value.contains("생략") && t.value.contains("(숨김)"));
        let mut state=Replacements::default();
        assert_eq!(state.extract(&t,0..t.value.len()).unwrap(),"시작 (에이) 보이는 [괄호] 끝");
        let from=t.value.find('B').unwrap();
        assert_eq!(Replacements::default().extract(&t,from..from+2).unwrap(),"(에이)");
        assert_eq!(&t.value[from..from+2],"BC");
        let from=t.value.find("생략").unwrap();
        assert_eq!(Replacements::default().extract(&t,from..from+"생략".len()).unwrap(),"");
    }

    #[test]
    fn same_pronunciation_crossing_columns_is_spoken_once_but_a_fresh_selection_can_replay_it() {
        let source="가나다 라마바사 ".repeat(65);
        let body=format!(r#"<p><span data-bm-tts="replace" data-bm-tts-text="한 번">{source}</span></p>"#);
        let mut doc=document(&body,240,240);
        let mut voice=Replacements::default();
        assert!(doc.meta().sizes.len()>1);
        for i in 0..doc.meta().sizes.len() {
            let page=doc.text(i).unwrap();
            let output=voice.extract(&page,0..page.value.len()).unwrap();
            assert_eq!(output,if i==0 {"한 번"} else {""});
            assert_eq!(Replacements::default().extract(&page,0..page.value.len()).unwrap(),"한 번");
        }
    }

    #[test]
    fn block_sidecar_counts_utf16_without_spaces_and_ignores_invalid_json() {
        let mut doc=document(r#"<p data-bm-tts-edits='[{"mode":"replace","start":1,"end":5,"text":"별"},{"mode":"skip","start":5,"end":6}]'>첫 🌟 <b>가 나</b>다 끝</p><p data-bm-tts-edits='invalid'>유지</p>"#,650,300);
        let page=doc.text(0).unwrap();
        assert!(page.voice.iter().all(|v|page.value.get(v.range.clone()).is_some() && v.range.end<=page.value.find('끝').unwrap()));
        let text=Replacements::default().extract(&page,0..page.value.len()).unwrap();
        assert_eq!(text.split_whitespace().collect::<String>(),"첫별끝유지");
    }
}
