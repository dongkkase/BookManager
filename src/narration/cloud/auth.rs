//! OAuth service account flow. Never use an endpoint from the credentials.
//! The only values returned to a settings view are presence and revision.
use anyhow::{Context,Result,ensure};
use base64::{Engine as _,engine::general_purpose::{STANDARD,URL_SAFE_NO_PAD}};
use ring::{rand::SystemRandom,signature::{RsaKeyPair,RSA_PKCS1_SHA256}};
use serde_json::{Value,json};
use std::{io::Read,path::Path};

pub(super) const TOKEN:&str="https://oauth2.googleapis.com/token";
const MAX:usize=128*1024;

pub(crate) fn openai(raw:&str)->Result<()> {
    ensure!(!raw.is_empty() && raw.len()<=8192 && raw.bytes().all(|b|b.is_ascii_graphic()),
        "OpenAI 낭독용 API 키를 확인하세요.");
    Ok(())
}

pub(crate) struct Google {
    issuer:String,
    kid:String,
    key:RsaKeyPair,
}

fn json_file(path:&Path)->Result<Vec<u8>> {
    ensure!(path.is_absolute() && path.extension().is_some_and(|v|v.eq_ignore_ascii_case("json"))
        && path.is_file(),"Google 서비스 계정 JSON 또는 JSON 파일의 전체 경로를 사용하세요.");
    let mut raw=vec![];
    std::fs::File::open(path)?.take(MAX as u64+1).read_to_end(&mut raw)?;
    ensure!(raw.len()<=MAX,"서비스 계정 JSON이 너무 큽니다.");
    Ok(raw)
}

impl Google {
    pub(crate) fn parse(credential:&str)->Result<Self> {
        let s=credential.trim();
        ensure!(!s.is_empty() && s.len()<=MAX,"Google 서비스 계정 JSON 또는 파일 경로를 확인하세요.");
        let raw=if s.starts_with('{') {s.as_bytes().to_vec()}
            else if let Ok(data)=STANDARD.decode(s) && data.iter().find(|c|!c.is_ascii_whitespace())==Some(&b'{') {data}
            else {json_file(Path::new(s)).map_err(|_|anyhow::anyhow!("Google 서비스 계정 JSON 또는 JSON 파일의 전체 경로를 확인하세요."))?};
        let v:Value=serde_json::from_slice(&raw).context("서비스 계정 JSON을 읽지 못했습니다.")?;
        let field=|key:&str|v[key].as_str().unwrap_or("").trim();
        ensure!(matches!(field("token_uri"),""|TOKEN),"Google OAuth 토큰 주소가 일치하지 않습니다.");
        let issuer=field("client_email");
        ensure!(issuer.contains('@') && !issuer.contains(char::is_whitespace) && issuer.len()<=512,"서비스 계정의 client_email을 확인하세요.");
        let pem=field("private_key").replace("\\n","\n");
        let der=pem.trim().strip_prefix("-----BEGIN PRIVATE KEY-----").and_then(|s|s.strip_suffix("-----END PRIVATE KEY-----"))
            .context("서비스 계정에 PKCS#8 형식의 private_key가 필요합니다.")?;
        let key=STANDARD.decode(der.split_whitespace().collect::<String>()).context("비공개 키의 형식을 확인하세요.")?;
        let key=RsaKeyPair::from_pkcs8(&key).map_err(|_|anyhow::anyhow!("서비스 계정의 비공개 키를 읽지 못했습니다."))?;
        Ok(Self{issuer:issuer.into(),kid:field("private_key_id").to_owned(),key})
    }

    pub(super) fn form(&self)->Result<String> {
        let mut header=json!({"alg":"RS256","typ":"JWT"});
        if !self.kid.is_empty() {header["kid"]=json!(self.kid);}
        let now=chrono::Utc::now().timestamp();
        let claim=json!({"iss":self.issuer,"scope":"https://www.googleapis.com/auth/cloud-platform",
            "aud":TOKEN,"iat":now,"exp":now+3600});
        let signed=format!("{}.{}",URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header)?),URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claim)?));
        let mut sig=vec![0;self.key.public().modulus_len()];
        self.key.sign(&RSA_PKCS1_SHA256,&SystemRandom::new(),signed.as_bytes(),&mut sig)
            .map_err(|_|anyhow::anyhow!("서비스 계정 서명 실패"))?;
        Ok(url::form_urlencoded::Serializer::new(String::new())
            .append_pair("grant_type","urn:ietf:params:oauth:grant-type:jwt-bearer")
            .append_pair("assertion",&format!("{signed}.{}",URL_SAFE_NO_PAD.encode(sig))).finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_credentials_and_redirects_never_return_their_contents() {
        for input in ["key","/tmp/missing-example.json","{","{\"token_uri\":\"https://example.com\"}",
            "{\"client_email\":\"test@example.com\",\"private_key\":\"wrong\"}"] {
            let error=Google::parse(input).err().unwrap().to_string();
            assert!(!error.contains("example") && !error.contains("wrong"));
        }
        assert!(openai("key\r\nHeader").is_err());
        assert!(openai("").is_err());
    }
}
