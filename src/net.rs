//! Bounded HTTPS requests to the providers selected in the UI. Never follow an
//! unverified redirect or propagate the user's query in a failure message.
use anyhow::{Result,ensure};
use std::{sync::OnceLock,time::Duration};
use url::Url;

pub(crate) fn agent()->&'static ureq::Agent {
    static AGENT:OnceLock<ureq::Agent>=OnceLock::new();
    AGENT.get_or_init(||ureq::Agent::config_builder()
        .https_only(true).max_redirects(0).timeout_global(Some(Duration::from_secs(9)))
        .user_agent("BookManager/0.4 (https://github.com/dongkkase/BookManager)")
        .build().new_agent())
}

pub fn allowed(value:&str,hosts:&[&str])->bool {
    if value.len()>8192 || value.chars().any(|c|c.is_control() || c.is_whitespace() || c=='\\') {return false;}
    Url::parse(value).is_ok_and(|url|url.scheme()=="https" && url.port().is_none()
        && url.username().is_empty() && url.password().is_none()
        && url.host_str().is_some_and(|host|hosts.contains(&host)))
}

pub fn get(value:&str,hosts:&[&str],max:u64)->Result<Vec<u8>> {
    let mut next=Url::parse(value)?;
    for _ in 0..=3 {
        ensure!(allowed(next.as_str(),hosts),"지원하지 않는 출처입니다.");
        let mut response=agent().get(next.as_str()).call().map_err(|_|anyhow::anyhow!("검색 서비스에 연결하지 못했습니다."))?;
        if response.status().is_redirection() {
            let route=response.headers().get("location").and_then(|v|v.to_str().ok())
                .ok_or_else(||anyhow::anyhow!("이동 경로를 확인할 수 없습니다."))?;
            next=next.join(route)?;
            continue;
        }
        ensure!(response.status().is_success(),"서비스에서 요청을 처리하지 못했습니다.");
        return response.body_mut().with_config().limit(max).read_to_vec()
            .map_err(|_|anyhow::anyhow!("응답을 읽지 못했거나 허용 크기를 넘었습니다."));
    }
    anyhow::bail!("검색 서비스의 이동 경로가 너무 많습니다.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_secure_provider_origins_and_no_credentials() {
        let hosts=&["example.org"];
        assert!(allowed("https://example.org/path?q=foo",hosts));
        for text in ["http://example.org","https://a.example.org","https://example.org:8888/",
            "https://example.org@localhost","https://a:b@example.org","https://example.org\n","file:///temp"] {
            assert!(!allowed(text,hosts));
        }
    }
}
