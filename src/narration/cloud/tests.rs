use super::*;
use std::cell::RefCell;
use service::{Client,Service};

struct Mock {
    calls:RefCell<Vec<Value>>,
    status:u16,
}

impl Client for Mock {
    fn post(&self,url:&'static str,token:Option<&str>,body:&[u8])->Result<(u16,Vec<u8>)> {
        assert_eq!(url,"https://api.openai.com/v1/audio/speech");
        assert_eq!(token,Some("voice-test"));
        let mut calls=self.calls.borrow_mut();
        calls.push(serde_json::from_slice(body)?);
        if calls.len()==1 {return Ok((self.status,br#"{"error":{"message":"invalid voice private test input"}}"#.to_vec()));}
        Ok((200,vec![1,2,3]))
    }
}

#[test]
fn service_limits_are_utf16_for_openai_and_bytes_for_google() {
    let input="하늘🪐朝 ".repeat(2020);
    for google in [true,false] {
        let chunks=pieces(&input,google);
        assert!(chunks.len()>1);
        assert!(chunks.iter().all(|s|if google {s.len()<=5000}else{s.encode_utf16().count()<=4096}));
        assert_eq!(chunks.join("").replace(' ',""),input.replace(' ',""));
    }
}

#[test]
fn retry_only_unsupported_model_or_voice_and_preserve_the_selected_key()->Result<()> {
    let fake=Mock{calls:Default::default(),status:400};
    let mut service=Service::init(false,"voice-test","marin")?;
    assert_eq!(service.synthesize("첫 문장",&fake)?,[1,2,3]);
    assert!(service.fallback);
    let calls=fake.calls.borrow();
    assert_eq!(calls[0],json!({"input":"첫 문장","model":"gpt-4o-mini-tts","voice":"marin","response_format":"mp3","speed":1}));
    assert_eq!(calls[1]["voice"],"alloy");
    assert_eq!(calls[1]["model"],"tts-1");
    for status in [301,401,403,429,500] {
        let fake=Mock{calls:Default::default(),status};
        let err=service.synthesize("본문",&fake).unwrap_err().to_string();
        assert!(!err.contains("private") && !err.contains("voice-test") && !err.contains("본문"));
        match status {
            401 | 403 => assert_eq!(err, "OpenAI TTS API Key가 올바르지 않습니다."),
            429 => assert_eq!(err, "OpenAI TTS 사용량 한도에 도달했습니다. 결제 또는 사용량 제한을 확인하세요."),
            _ => (),
        }
        assert_eq!(fake.calls.borrow().len(),1);
    }
    Ok(())
}

#[test]
#[ignore="Generate a one-time key with OpenSSL for a local OAuth protocol fixture"]
fn google_auth_and_token_reuse_without_network()->Result<()> {
    use base64::{engine::general_purpose::STANDARD,Engine as _};
    struct GoogleStub(RefCell<usize>);
    impl Client for GoogleStub {
        fn post(&self,url:&'static str,token:Option<&str>,body:&[u8])->Result<(u16,Vec<u8>)> {
            if url==auth::TOKEN {
                assert!(token.is_none());
                *self.0.borrow_mut()+=1;
                let assertion=url::form_urlencoded::parse(body).find(|(k,_)|k=="assertion").unwrap().1;
                assert_eq!(assertion.split('.').count(),3);
                Ok((200,serde_json::to_vec(&json!({"access_token":"temporary","expires_in":3600}))?))
            } else {
                assert_eq!(url,"https://texttospeech.googleapis.com/v1/text:synthesize");
                assert_eq!(token,Some("temporary"));
                let value:Value=serde_json::from_slice(body)?;
                assert_eq!(value["voice"]["languageCode"],"ko-KR");
                assert_eq!(value["audioConfig"]["audioEncoding"],"MP3");
                Ok((200,serde_json::to_vec(&json!({"audioContent":STANDARD.encode(b"sample")}))?))
            }
        }
    }
    let pem=std::process::Command::new("openssl").args(["genpkey","-algorithm","RSA","-pkeyopt","rsa_keygen_bits:2048"]).output()?;
    assert!(pem.status.success());
    let data=json!({"private_key":String::from_utf8(pem.stdout)?,"client_email":"test@example.com",
        "private_key_id":"sample","token_uri":auth::TOKEN}).to_string();
    let temp=tempfile::tempdir()?;
    let path=temp.path().join("service.json");
    std::fs::write(&path,&data)?;
    for key in [STANDARD.encode(&data),path.to_string_lossy().into_owned(),data] {
        let mut service=Service::init(true,&key,"ko-KR")?;
        let stub=GoogleStub(RefCell::new(0));
        for text in ["한 문장","다음 문장"] {assert_eq!(service.synthesize(text,&stub)?,b"sample");}
        assert_eq!(*stub.0.borrow(),1);
    }
    Ok(())
}
