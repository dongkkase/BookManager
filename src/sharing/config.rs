//! Only sharing settings cross the profile boundary. Credentials never enter a snapshot or log.
use anyhow::{Result,ensure};
use serde_json::{Value,json};
use std::net::Ipv4Addr;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Protocol {
    Opds, Web, Dav,
}

impl Protocol {
    pub const ALL:[Self;3]=[Self::Opds,Self::Web,Self::Dav];

    pub fn title(self)->&'static str {
        match self {Self::Opds=>"OPDS",Self::Web=>"Web",Self::Dav=>"WebDAV"}
    }

    fn key(self)->&'static str {
        match self {Self::Opds=>"opds_port",Self::Web=>"web_port",Self::Dav=>"webdav_port"}
    }

    pub fn port(self,value:&str)->u16 {
        let default=match self {Self::Opds=>8080,Self::Web=>8082,Self::Dav=>8081};
        value.trim().parse::<i64>().map(|v|v.clamp(1024,65_535) as u16).unwrap_or(default)
    }

    pub fn url(self,address:Ipv4Addr,port:impl std::fmt::Display,secure:bool)->String {
        let scheme=if secure {"https"}else{"http"};
        let suffix=if self==Self::Opds {"opds"}else{""};
        format!("{scheme}://{address}:{port}/{suffix}")
    }
}

#[derive(Clone,PartialEq,Eq)]
pub(crate) struct Options {
    pub address:Ipv4Addr,
    pub ports:[u16;3],
    pub tls:bool,
    pub username:String,
    pub password:String,
}

impl Options {
    pub fn read(source:&Value)->Self {
        let ports=Protocol::ALL.map(|kind|{
            let value=&source[kind.key()];
            kind.port(&value.as_str().map(str::to_owned).unwrap_or_else(||value.to_string()))
        });
        let address=source["sharing_server_address"].as_str().and_then(|s|s.parse::<Ipv4Addr>().ok())
            .filter(|ip|!ip.is_unspecified() && !ip.is_broadcast() && !ip.is_multicast()).unwrap_or(Ipv4Addr::LOCALHOST);
        Self{address,ports,tls:source["sharing_https_enabled"]==true,
            username:source["webdav_username"].as_str().unwrap_or("user").trim().to_owned(),
            password:source["webdav_password"].as_str().unwrap_or_default().trim().to_owned()}
    }

    pub fn check(&self,protocol:Protocol)->Result<()> {
        ensure!(self.ports[protocol as usize]>=1024,"포트 번호는 1024~65535 사이여야 합니다.");
        if protocol==Protocol::Dav {
            ensure!(!self.username.trim().is_empty() && !self.password.trim().is_empty(),"WebDAV 아이디와 비밀번호를 입력하세요.");
            ensure!(self.username.len()<=256 && !self.username.contains(':') && self.password.len()<=1024
                && !self.username.chars().chain(self.password.chars()).any(char::is_control),
                "WebDAV 계정에 사용할 수 없는 문자이거나 입력이 너무 깁니다.");
        }
        Ok(())
    }

    pub fn merge(&self,old:&Self,config:&mut Value)->Result<Self> {
        let current=Self::read(config);
        let mut updates=Vec::new();
        let mut change=|key,base:Value,actual:Value,next:Value|->Result<()>{
            if base!=next {
                ensure!(base==actual || actual==next,"다른 창에서 공유 설정을 변경했습니다. 설정을 다시 불러오세요.");
                updates.push((key,next));
            }
            Ok(())
        };
        for protocol in Protocol::ALL {
            let slot=protocol as usize;
            change(protocol.key(),json!(old.ports[slot]),json!(current.ports[slot]),json!(self.ports[slot]))?;
        }
        change("sharing_server_address",json!(old.address),json!(current.address),json!(self.address))?;
        change("sharing_https_enabled",json!(old.tls),json!(current.tls),json!(self.tls))?;
        change("webdav_username",json!(old.username),json!(current.username),json!(self.username))?;
        change("webdav_password",json!(old.password),json!(current.password),json!(self.password))?;
        for (key,value) in updates {config[key]=value;}
        Ok(Self::read(config))
    }
}

#[derive(Clone)]
pub(crate) struct Interface {
    pub ip:Ipv4Addr,
    pub name:String,
}

fn address_order(ip: Ipv4Addr) -> (bool, bool, Ipv4Addr) {
    (ip.is_link_local(), ip.is_loopback(), ip)
}

pub(crate) fn interfaces()->Vec<Interface> {
    let mut interfaces=vec![Interface{ip:Ipv4Addr::LOCALHOST,name:"Loopback".into()}];
    let Ok(available)=if_addrs::get_if_addrs() else {return interfaces;};
    for device in available {
        let std::net::IpAddr::V4(ip)=device.ip() else {continue;};
        if ip.is_loopback() || ip.is_multicast() || ip.is_unspecified() || ip.is_broadcast()
            || interfaces.iter().any(|other|other.ip==ip) {continue;}
        let mut name=device.name;
        if ip.octets()[0]==100 && (64..=127).contains(&ip.octets()[1]) && !name.to_lowercase().contains("tailscale") {
            name.push_str(" (Tailscale)");
        }
        interfaces.push(Interface{ip,name});
    }
    interfaces.sort_by_key(|device| address_order(device.ip));
    interfaces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sharing_choices_sort_numeric_lan_then_loopback_then_link_local() {
        let lan = Ipv4Addr::new(192, 168, 0, 2);
        let next = Ipv4Addr::new(192, 168, 0, 10);
        let link = Ipv4Addr::new(169, 254, 1, 2);
        let mut addresses = [link, Ipv4Addr::LOCALHOST, next, lan];
        addresses.sort_by_key(|ip| address_order(*ip));
        assert_eq!(addresses, [lan, next, Ipv4Addr::LOCALHOST, link]);
        assert_eq!(Options::read(&json!({})).address, Ipv4Addr::LOCALHOST);
    }

    #[test]
    fn ports_urls_and_credential_changes_never_overwrite_an_unrelated_setting() {
        let mut source=json!({"unknown":{"v":11},"sharing_server_address":"0.0.0.0","web_port":"8123","opds_port":0});
        let old=Options::read(&source);
        assert_eq!(old.ports,[1024,8123,8081]);
        assert_eq!(old.address,Ipv4Addr::LOCALHOST);
        assert_eq!(Protocol::Opds.url(old.address,8080,true),"https://127.0.0.1:8080/opds");
        assert_eq!(Protocol::Dav.url(old.address,8081,false),"http://127.0.0.1:8081/");
        assert!(old.check(Protocol::Dav).is_err());
        assert_eq!(Protocol::Web.port(""),8082);
        assert_eq!(Protocol::Web.port("99999"),65535);
        assert_eq!(Protocol::Web.port("7777.5"),8082);
        let mut draft=old.clone();
        draft.password="temporary".to_owned();
        draft.tls=true;
        draft.check(Protocol::Dav).unwrap();
        source["web_port"]=json!(8199);
        source["webdav_password"]=json!("changed");
        let initial=source.clone();
        assert!(draft.merge(&old,&mut source).is_err());
        assert!(initial==source);
        source["webdav_password"]=Value::Null;
        let saved=draft.merge(&old,&mut source).unwrap();
        assert!(saved.password==draft.password && saved.tls);
        assert_eq!(saved.ports[1],8199);
        assert_eq!(source["unknown"],json!({"v":11}));
    }
}
