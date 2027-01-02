use super::auth::{self,Google,TOKEN};
use anyhow::{Context,Result,ensure};
use base64::{Engine as _,engine::general_purpose::STANDARD};
use serde_json::{Value,json};
use std::time::{Duration,Instant};

const GOOGLE_URL:&str="https://texttospeech.googleapis.com/v1/text:synthesize";
const OPENAI_URL:&str="https://api.openai.com/v1/audio/speech";

pub(super) struct Transport(ureq::Agent);
impl Default for Transport {
    fn default()->Self {
        Self(ureq::Agent::config_builder().https_only(true).max_redirects(0).http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(45))).build().new_agent())
    }
}

pub(super) trait Client {
    fn post(&self,url:&'static str,token:Option<&str>,body:&[u8])->Result<(u16,Vec<u8>)>;
}

impl Client for Transport {
    fn post(&self,url:&'static str,token:Option<&str>,body:&[u8])->Result<(u16,Vec<u8>)> {
        ensure!(matches!(url,TOKEN|GOOGLE_URL|OPENAI_URL),"음성 서비스 주소가 올바르지 않습니다.");
        let mut request=self.0.post(url).header("Content-Type",if url==TOKEN {"application/x-www-form-urlencoded"}else{"application/json"});
        if let Some(t)=token {
            ensure!(t.len()<=16384 && t.bytes().all(|b|b.is_ascii_graphic()),"인증 정보를 확인하세요.");
            request=request.header("Authorization",format!("Bearer {t}"));
        }
        let mut response=request.send(body).map_err(|_|anyhow::anyhow!("클라우드 음성 서비스에 연결할 수 없습니다."))?;
        let status=response.status().as_u16();
        let limit=if status==200 && url!=TOKEN {24<<20}else{128<<10};
        let bytes=response.body_mut().with_config().limit(limit).read_to_vec()
            .map_err(|_|anyhow::anyhow!("음성 응답을 읽지 못했습니다."))?;
        Ok((status,bytes))
    }
}

fn success(endpoint: &str, status: u16) -> Result<()> {
    // Never forward provider response bodies to the reader.
    match (endpoint, status) {
        (_, 200) => Ok(()),
        (OPENAI_URL, 401 | 403) => anyhow::bail!("OpenAI TTS API Key가 올바르지 않습니다."),
        (TOKEN, 400 | 401 | 403) | (GOOGLE_URL, 401 | 403) =>
            anyhow::bail!("Google TTS 서비스 계정 인증에 실패했습니다. 서비스 계정 JSON과 Cloud Text-to-Speech 권한을 확인하세요."),
        (OPENAI_URL, 429) => anyhow::bail!("OpenAI TTS 사용량 한도에 도달했습니다. 결제 또는 사용량 제한을 확인하세요."),
        (GOOGLE_URL | TOKEN, 429) => anyhow::bail!("Google TTS 사용량 한도에 도달했습니다. 결제 또는 사용량 제한을 확인하세요."),
        (_, 400 | 404) => anyhow::bail!("지원되는 음성, 입력 길이와 언어를 확인하세요."),
        _ => anyhow::bail!("음성 서비스가 응답하지 않았습니다. 잠시 후 다시 시도하세요."),
    }
}

pub(super) struct Service {
    google:Option<Google>,
    token:String,
    refresh:Option<Instant>,
    voice:String,
    pub(super) fallback:bool,
}

impl Service {
    pub fn init(google:bool,credential:&str,voice:&str)->Result<Self> {
        use crate::narration::options::{GOOGLE,OPENAI};
        if google {
            ensure!(GOOGLE.contains(&voice),"Google 낭독 언어를 선택하세요.");
            Ok(Self{fallback:false,google:Some(Google::parse(credential)?),token:String::new(),refresh:None,voice:voice.into()})
        } else {
            ensure!(OPENAI.contains(&voice),"OpenAI 음성을 선택하세요.");
            auth::openai(credential)?;
            Ok(Self{fallback:false,google:None,token:credential.into(),refresh:None,voice:voice.into()})
        }
    }

    fn open_ai(&mut self,text:&str,client:&impl Client)->Result<Vec<u8>> {
        ensure!(text.encode_utf16().count()<=4096,"낭독할 문장이 너무 깁니다.");
        let mut body=json!({"input":text,"model":"gpt-4o-mini-tts","voice":self.voice,"response_format":"mp3","speed":1});
        let send=|payload:&Value|client.post(OPENAI_URL,Some(&self.token),&serde_json::to_vec(payload)?);
        let (mut status,mut data)=send(&body)?;
        if matches!(status,400|404) {
            let invalid=serde_json::from_slice::<Value>(&data).ok()
                .and_then(|v|v["error"]["message"].as_str().map(str::to_ascii_lowercase)).unwrap_or_default();
            if ["model","voice","unsupported","not found","invalid"].iter().any(|s|invalid.contains(s)) {
                self.fallback=true;
                body["model"]=json!("tts-1");
                if !matches!(self.voice.as_str(),"alloy"|"ash"|"coral"|"echo"|"fable"|"onyx"|"nova"|"sage"|"shimmer") {
                    body["voice"]=json!("alloy");
                }
                (status,data)=send(&body)?;
            }
        }
        success(OPENAI_URL, status)?;
        ensure!(!data.is_empty() && data.len()<=super::MAX_MP3,"오디오를 받지 못했습니다.");
        Ok(data)
    }

    pub fn synthesize(&mut self,text:&str,client:&impl Client)->Result<Vec<u8>> {
        self.fallback=false;
        ensure!(!text.trim().is_empty(),"읽을 문장이 없습니다.");
        let Some(google)=&self.google else {return self.open_ai(text,client);};
        ensure!(text.len()<=5000,"낭독할 문장이 너무 깁니다.");
        if self.refresh.is_none_or(|at|Instant::now()>=at) {
            let (status,body)=client.post(TOKEN,None,google.form()?.as_bytes())?;
            success(TOKEN, status)?;
            let val=serde_json::from_slice::<Value>(&body).context("Google 인증 응답이 올바르지 않습니다.")?;
            self.token=val["access_token"].as_str().filter(|s|!s.is_empty()).context("Google 인증 토큰을 확인하세요.")?.into();
            self.refresh=Some(Instant::now()+Duration::from_secs(val["expires_in"].as_u64().unwrap_or(3600).min(3600).saturating_sub(60)));
        }
        let payload=json!({"input":{"text":text},"voice":{"languageCode":self.voice},
            "audioConfig":{"audioEncoding":"MP3","speakingRate":1}});
        let (status,data)=client.post(GOOGLE_URL,Some(&self.token),&serde_json::to_vec(&payload)?)?;
        success(GOOGLE_URL, status)?;
        let raw=serde_json::from_slice::<Value>(&data).context("Google 음성 응답을 확인하세요.")?;
        let data=STANDARD.decode(raw["audioContent"].as_str().context("Google 오디오가 없습니다.")?)
            .context("Google 오디오가 올바르지 않습니다.")?;
        ensure!(!data.is_empty() && data.len()<=super::MAX_MP3,"Google 오디오 크기를 확인하세요.");
        Ok(data)
    }
}

#[test]
fn google_speech_distinguishes_token_errors_from_invalid_voice_and_quota() {
    let error = |endpoint, status| success(endpoint, status).unwrap_err().to_string();
    let auth = error(TOKEN, 400);
    assert!(auth.starts_with("Google TTS 서비스 계정 인증에 실패했습니다."));
    for endpoint in [TOKEN, GOOGLE_URL] {
        for status in [401, 403] {
            assert_eq!(error(endpoint, status), auth);
        }
        assert!(error(endpoint, 429).starts_with("Google TTS 사용량 한도에 도달했습니다."));
    }
    assert_eq!(error(GOOGLE_URL, 400), "지원되는 음성, 입력 길이와 언어를 확인하세요.");
}
