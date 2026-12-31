use super::*;
use serde_json::json;

#[test]
fn voice_style_import_preserves_the_filename_and_checks_json_before_use() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("voice-example.json");
    let style = json!({
        "style_ttl": {"dims": [1, 50, 256], "data": vec![vec![0.; 256]; 50]},
        "style_dp": {"dims": [1, 8, 16], "data": vec![0.; 128]},
    });
    let mut bytes = vec![0xef, 0xbb, 0xbf];
    serde_json::to_writer(&mut bytes, &style).unwrap();
    bytes.resize(1_048_576, b' ');
    std::fs::write(&path, &bytes).unwrap();
    let custom = Custom::read(&path).unwrap();
    assert_eq!(custom.name, "voice-example.json");
    let settings = Settings::read(&json!({"dialogue": {"voice": "F2", "customStyle": custom}}));
    assert_eq!(settings.dialogue.custom_style.as_ref().unwrap().name, custom.name);
    assert_eq!(settings.dialogue.preset(), None);
    assert!(settings.narration.custom_style.is_none());
    bytes.push(b' ');
    std::fs::write(&path, &bytes).unwrap();
    assert!(Custom::read(&path).is_err());
    std::fs::write(&path, "{}").unwrap();
    assert!(Custom::read(&path).is_err());
}

#[test]
fn leading_quotes_and_tail_pause_follow_turns_across_pages() {
    let s=Settings::read(&json!({"dialogue":{"voice":"F1"}}));
    let mut q=Quotes::default();
    let a=s.plan("Don't stop. “여기 ‘계속’ 읽기","M1",&mut q);
    assert_eq!(a.len(),2);
    assert_eq!((&*a[1].text,&*a[1].voice,a[1].pause_after),("여기 계속 읽기","F1",None));
    let b=s.plan("다음 장.”“두 번째.” ‘혼자’ 끝.","M1",&mut q);
    assert_eq!(b.iter().map(|p|p.pause_after).collect::<Vec<_>>(),[Some(0.45),Some(0.45),Some(0.4),None]);
    let c=s.requests("아아아악! 아아아래. aaaah! 보통 말.","M1","",&mut q);
    assert_eq!(c.iter().map(|r|r.part.effect).collect::<Vec<_>>(),[true,false,true,false]);
    assert_eq!(c[0].part.text,"아악.");
    assert_eq!(c[2].part.text,"ah.");
}

#[test]
fn test_limits_and_effects() {
    let v=Settings::read(&json!({"effectsMode":"skip","totalStep":30,"dialogue":{"speed":0}}));
    let mut q=Quotes::default();
    assert!(v.requests("으으으악!","M1","",&mut q).is_empty());
    let mut items=v.requests(&format!("“{}”","그대로".repeat(110)),"M1","",&mut q);
    assert_eq!(items.len(),3);
    assert!(items.iter().all(Request::valid));
    let mut r=items.pop().unwrap();
    assert_eq!((r.steps,r.part.speed,r.trailing),(12,0.5,0.45));
    let mut a=vec![3.;4096];
    a[30]=f32::NAN;
    inference::finish(&mut a,&r);
    assert_eq!(a.len(),4096+19845);
    assert_eq!((a[0],a[4095]),(0.,0.));
    assert!(a.iter().all(|v|v.abs()<=0.98));
    r.part.voice="../voice".into();
    assert!(!r.valid());
}

#[test]
#[ignore="Uses the explicitly selected installed model and an optional legacy PCM oracle"]
fn real() -> anyhow::Result<()> {
    use std::{path::PathBuf,time::Instant};
    let model=PathBuf::from(std::env::var("BM_AUDIT_MODEL")?);
    let reference=tempfile::tempdir()?;
    if std::env::var_os("BM_COMPARE_WAVE").is_some() {
        let status=std::process::Command::new("node").args(["scripts/check-speech.mjs","--wave"])
            .arg(reference.path()).status()?;
        anyhow::ensure!(status.success(),"기존 음성 엔진을 실행하지 못했습니다.");
    }
    let clock=Instant::now();
    let mut backend=inference::Synth::open(&model)?;
    eprintln!("worker ready {:?}",clock.elapsed());
    let mut seed=7u32;
    let mut rand=||{
        seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(seed)/4294967296.
    };
    let settings=Settings::read(&json!({}));
    for (voice,txt) in [("M1","안녕하세요."),("F1","다음 문장도 함께 읽습니다."),("M4","We read the same book.")] {
        let r=settings.requests(txt,voice,"",&mut Quotes::default()).remove(0);
        let clock=Instant::now();
        let data=backend.render(&r,&mut rand)?;
        let peak=data.iter().fold(0.0f32,|n,v|n.max(v.abs()));
        eprintln!("{voice} {} samples, {:.4} peak in {:?}",data.len(),peak,clock.elapsed());
        assert!((0.001..=1.).contains(&peak));
        assert!(data.iter().all(|v|v.is_finite()));
        if std::env::var_os("BM_COMPARE_WAVE").is_some() {
            let wav=std::fs::read(reference.path().join(format!("verified-{voice}.wav")))?;
            let reference=wav[44..].as_chunks::<2>().0.iter().map(|&b|f64::from(i16::from_le_bytes(b))/32768.);
            assert!(reference.len().abs_diff(data.len())<=2);
            let (mut cross,mut left,mut right)=(0.,0.,0.);
            for (x,y) in data.into_iter().map(f64::from).zip(reference) {
                cross+=x*y;
                left+=x*x;
                right+=y*y;
            }
            let similarity=cross/(left*right).sqrt();
            eprintln!("{voice} cosine {similarity:.6}");
            assert!(similarity>0.97);
        }
    }
    Ok(())
}

#[test]
#[ignore="Compare with the frozen reading tests using Node"]
fn reference_plans()->anyhow::Result<()> {
    let output=std::process::Command::new("node").arg("scripts/check-speech.mjs").output()?;
    anyhow::ensure!(output.status.success(),"{}",String::from_utf8_lossy(&output.stderr));
    let data=String::from_utf8(output.stdout)?;
    let mut count=0;
    for line in data.lines() {
        let j:serde_json::Value=serde_json::from_str(line)?;
        let result=Settings::read(&j["options"]).plan(j["text"].as_str().unwrap(),j["voice"].as_str().unwrap(),&mut Quotes::default());
        let expected:Vec<Part>=serde_json::from_value(j["plan"].clone())?;
        assert_eq!(serde_json::to_value(result)?,serde_json::to_value(expected)?,"case {count}");
        count+=1;
    }
    eprintln!("matched {count} frozen speech plans");
    assert!(count>=227);
    Ok(())
}
