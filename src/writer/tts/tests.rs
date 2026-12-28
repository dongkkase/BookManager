use super::*;

fn lexicon()->Vec<Word> {
    [("GP","지피"),("GPUI","지피유아이"),("지피유아이","재치환"),("섬","섬!"),("돌","stone")].into_iter()
        .map(|(s,d)|Word{id:uid("word"),source:s.into(),replacement:d.into()}).collect()
}

#[test]
fn validate_pronunciations_before_committing_the_dictionary_or_annotation() {
    let mut words = lexicon();
    assert_eq!(draft_error(&words, Some("하늘")), None);
    assert_eq!(draft_error(&words, Some("  ")), Some("대체할 낭독 문장을 입력하세요. 생략하려면 읽지 않기를 선택하세요."));
    assert_eq!(draft_error(&words, Some(&"𠮷".repeat(1001))), Some("대체할 낭독 문장은 2,000자까지 입력할 수 있습니다."));
    assert_eq!(draft_error(&words, Some("a\u{001f}b")), Some("지원하지 않는 제어 문자가 있습니다. 입력한 문장을 확인하세요."));
    words[0].source = "𠮷".repeat(100);
    words[0].replacement = "𠮷".repeat(1000);
    assert!(draft_error(&words, None).is_none());
    words[0].source.push('A');
    assert_eq!(draft_error(&words, None), Some("사전의 원문은 200자, 읽을 발음은 2,000자까지 입력할 수 있습니다."));
    words[0].source = words[1].source.clone();
    assert_eq!(draft_error(&words, None), Some("발음 사전에 같은 원문이 중복되어 있습니다. 하나만 남겨주세요."));
    words[0].source.clear();
    assert_eq!(draft_error(&words, None), Some("발음 사전의 원문과 읽을 발음을 모두 입력하거나 빈 항목을 삭제하세요."));
}

fn fixture()->Arc<Node> {
    let tts=Mark::new("tts",json!({"id":"t1","mode":"replace","text":"[직접]"}));
    Node::doc(vec![
        Node::group("paragraph",Value::Null,vec![
            Node::run("GP",vec![Mark::new("bold",Value::Null)]),
            Node::run("UI gpui (설명 ",vec![]),
            Node::run("G",vec![tts.clone()]),
            Node::run("PUI",vec![tts,Mark::new("italic",Value::Null)]),
            Node::run(") 섬",vec![]),
            Node::leaf("footnote",json!({"id":"n_1","text":"GPUI 각주"}))]),
        Node::paragraph("【보충】 GP [도움]"),
        Node::leaf("image",json!({"caption":"그림 (부연) 돌","width":40,"assetId":"a_1","align":"left"})),
    ])
}

#[test]
fn annotations_cross_format_runs_and_override_the_longest_match()->Result<()> {
    let root=fixture();
    let dictionary=Dictionary::new(lexicon())?;
    let mut tags=Tags::default();
    tags.reserve(&root);
    let copy=dictionary.annotate(&root,&mut tags)?;
    let content=&copy.content[0].content;
    assert_eq!(content[0].marks[0].kind,"bold");
    assert_eq!(content[0].marks[1],content[1].marks[0]);
    assert_eq!(content[0].marks[1].attrs["text"],"지피유아이");
    assert_eq!(root.flatten(),copy.flatten());
    let spoken=preview(&root,lexicon(),&[])?;
    assert_eq!(spoken.spoken,"지피유아이 gpui [직접] 섬!1\n\n지피\n\n그림 stone\n\n1 지피유아이 각주");
    assert!(spoken.original.contains("GPUI gpui (설명 GPUI)"));
    let flow=Flow::new(&root);
    let offset="GPUI gpui (설명 ".len();
    let span=flow.narration(offset+1..offset+2);
    assert!(span.allowed && span.expanded && !span.mixed);
    assert_eq!(span.range,offset..offset+4);
    let mut changed=root.clone();
    span.change(&flow,&mut changed,"read","")?;
    // The archived normalizer separates protected fragments inside brackets.
    assert!(preview(&changed,lexicon(),&[])?.spoken.contains("gpui G PUI 섬!"));
    span.change(&Flow::new(&changed),&mut changed,"skip","")?;
    assert!(!preview(&changed,lexicon(),&[])?.spoken.contains("GPUI"));
    assert!(span.change(&flow,&mut changed,"replace"," ").is_err());
    assert!(!flow.narration(1..flow.text.len_bytes()).allowed);
    Ok(())
}

#[test]
fn dictionary_rejects_duplicate_and_invalid_entries_and_limit_overruns() {
    let mut entries=lexicon();
    entries.push(Word{id:uid("w"),..entries[0].clone()});
    assert!(settings(&entries).is_err());
    entries.pop();
    entries[0].source="가".repeat(201);
    assert!(settings(&entries).is_err());
    entries[0].source="GP".into();
    entries[0].replacement="가".repeat(2001);
    assert!(settings(&entries).is_err());
    entries[0].replacement="\0".into();
    assert!(settings(&entries).is_err());
    let mut full=(0..500).map(|i|Word{id:uid("w"),source:i.to_string(),replacement:"이름".into()}).collect::<Vec<_>>();
    assert!(settings(&full).is_ok());
    full.push(Word{id:uid("w"),source:"x".into(),replacement:"name".into()});
    assert!(settings(&full).is_err());
}

#[test]
#[ignore="requires the archived JavaScript implementation and Node"]
fn legacy_pronunciation_fixtures_match()->Result<()> {
    use std::{io::Write,process::{Command,Stdio}};
    let mut samples=vec![fixture()];
    let mut read=fixture();
    let f=Flow::new(&read);
    let at="GPUI gpui (설명 ".len()+2;
    f.narration(at..at).change(&f,&mut read,"read","")?;
    samples.push(read);
    for start in ["","(설명)","【문장】","[(참고) 사람]","（【括弧】）","「안녕」","… ‘말’ (첫째)","“a+b” #12"] {
        for value in ["  한글  \t", "GPUI GP GPUI", "돌 🌲 섬", "［보조 (GPUI) 문장］", "GPUI\n\n\n한글", "  =   ", "(a·b [숨김])"] {
            samples.push(Node::doc(vec![Node::paragraph(&format!("{start} {value}."))]));
        }
    }
    let mut child=Command::new("node").args(["--input-type=module","-e",r#"
        import {documentTtsPreview} from './backup/legacy2/electron/epubEditor/tts.js';
        let body = '';
        process.stdin.setEncoding('utf8');
        for await (const data of process.stdin) body += data;
        const { samples, words } = JSON.parse(body);
        process.stdout.write(JSON.stringify(samples.map(doc => documentTtsPreview(doc, words))));
    "#]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    child.stdin.take().unwrap().write_all(&serde_json::to_vec(&json!({"samples":samples,"words":lexicon()}))?)?;
    let data=child.wait_with_output()?;
    ensure!(data.status.success(),"기존 낭독 변환 실패");
    let values:Vec<Value>=serde_json::from_slice(&data.stdout)?;
    assert_eq!(values.len(),samples.len());
    for (i,(sample,item)) in samples.iter().zip(values).enumerate() {
        let out=preview(sample,lexicon(),&[])?;
        assert_eq!(item["original"],out.original,"sample {i}");
        assert_eq!(item["text"],out.spoken,"sample {i}");
    }
    eprintln!("matched {} pronunciation examples",samples.len());
    Ok(())
}
