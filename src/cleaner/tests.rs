use super::*;
use serde_json::{json,Value};

#[test]
#[ignore = "runs the legacy2 policy and review test corpus with Node"]
fn compare_txt_to_frozen_reference()->Result<()> {
    use std::process::Command;
    let output=Command::new("node").arg("scripts/check-text.mjs").output()?;
    ensure!(output.status.success(),"{}",String::from_utf8_lossy(&output.stderr));
    let stdout=String::from_utf8(output.stdout)?;
    let mut errors=Vec::new();
    let mut count=0;
    for (i,line) in stdout.lines().enumerate() {
        let expected:Value=serde_json::from_str(line)?;
        let source=expected["source"].as_str().unwrap();
        let analysis=clean(source,serde_json::from_value(expected["settings"].clone())?,&||false)?;
        let txt=&analysis.text;
        let review=inspect(txt,&||false)?;
        let offsets=|text:&str|{
            let mut map=vec![0;text.len()+1];
            let mut position=0;
            for (i,c) in text.char_indices() {
                map[i]=position;
                position+=c.len_utf16();
            }
            map[text.len()]=position;
            map
        };
        let a=offsets(source);
        let b=offsets(txt);
        let changes=analysis.changes.iter().map(|v|json!([v.kind,v.line,a[v.source.start],a[v.source.end],
            b[v.result.start],b[v.result.end],v.before,v.after])).collect::<Vec<_>>();
        let chr=|c:Option<char>|c.map(|v|v.to_string()).unwrap_or_default();
        let issues=review.issues.iter().map(|q|json!([q.reason,q.line,b[q.range.start],b[q.range.end],
            chr(q.expected),chr(q.actual)])).collect::<Vec<_>>();
        let actual=json!({"text":txt,"count":analysis.count,"protected":analysis.protected,"changes":changes,
            "total":review.total,"issues":issues});
        for key in ["text","count","protected","changes","total","issues"] {
            if actual[key]!=expected[key] {
                if errors.len()<5 {eprintln!("sample {} {key} expected {:.180} got {:.180}",i+1,expected[key].to_string(),actual[key].to_string());}
                errors.push(i+1);
                break;
            }
        }
        count+=1;
    }
    eprintln!("policy and quotes · {} of {count}",count-errors.len());
    ensure!(count>=600 && errors.is_empty(),"다른 결과 {}개. 첫 항목 {:?}",errors.len(),errors.first());
    Ok(())
}

#[test]
fn protected_text_and_quote_context_and_undo_boundaries()->Result<()> {
    let source="  제2장\n  사람을  직접\n만나 보고 싶다.\n\n기준\t항목\n\x60\x60\x60\n  보호  대상\n\n\x60\x60\x60\n  「긴\n\n말이다.」\n";
    let options=Options{remove_blank_lines:true,indent_paragraphs:true,indent_exclude_quotes:true,..Default::default()};
    let result=clean(source,options,&||false)?;
    assert_eq!(result.text,"  제2장\n  사람을 직접 만나 보고 싶다.\n기준\t항목\n\x60\x60\x60\n  보호  대상\n\n\x60\x60\x60\n「긴 말이다.」\n");
    assert_eq!(clean(&result.text,options,&||false)?.text,result.text);
    assert!(inspect(&result.text,&||false)?.issues.is_empty());
    assert!(clean(source,options,&||true).is_err());
    Ok(())
}

#[test]
fn adjustments_have_utf8_byte_boundaries_and_preview_limits()->Result<()> {
    let text="  첫째 줄 노래.\n".repeat(10_005);
    let result=clean(&text,Options::default(),&||false)?;
    assert_eq!((result.count,result.changes.len()),(10_005,10_000));
    let review=inspect(&"‘인용문”\n".repeat(1005),&||false)?;
    assert_eq!((review.total,review.issues.len()),(1005,1000));
    assert_eq!(review.issues[0].preview,"‘인용문”");
    Ok(())
}

#[test]
#[ignore = "exercises the actual 128 MiB input boundary in a temporary directory"]
fn maximum_txt_input_and_single_very_long_line()->Result<()> {
    use std::io::Write;
    let root=tempfile::tempdir()?;
    let path=root.path().join("boundary.txt");
    let mut file=std::fs::File::create(&path)?;
    file.set_len(MAX_INPUT as u64+1)?;
    assert!(Source::open(&path).is_err());
    file.set_len(0)?;
    let block="글".repeat(349_525)+"\n";
    assert_eq!(block.len(),1<<20);
    for _ in 0..128 {file.write_all(block.as_bytes())?;}
    drop(file);
    let (_,source)=Source::open(&path)?;
    assert_eq!(source.len(),MAX_INPUT);
    let result=clean(&source,Options{join_broken_lines:false,..Default::default()},&||false)?;
    assert!(result.text==source);
    drop(source);
    let review=inspect(&result.text,&||false)?;
    assert_eq!(review.total,0);
    let doc=ropey::Rope::from_str(&result.text);
    assert_eq!(doc.len_lines(),129);
    assert_eq!(doc.len_bytes(),MAX_INPUT);
    Ok(())
}
