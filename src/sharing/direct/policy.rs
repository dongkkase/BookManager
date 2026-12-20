use std::net::{IpAddr,Ipv4Addr};
use if_addrs::{IfAddr,get_if_addrs};

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct Network {
    pub name:String,
    pub ip:Ipv4Addr,
    mask:Ipv4Addr,
    tailscale:bool,
}

fn tail(ip:Ipv4Addr)->bool {u32::from(ip)>>22==u32::from(Ipv4Addr::new(100,64,0,0))>>22}

fn overlay(name:&str)->bool {
    ["utun","tun","tap","wg","ppp","tailscale","zerotier","docker","veth","virbr"].iter()
        .any(|prefix|name.to_ascii_lowercase().starts_with(prefix))
}

fn named_tunnel(name:&str)->bool {
    let Some(rest)=name.strip_prefix("tailscale") else{return false;};
    if rest.is_empty() {return true;}
    let numbers=|s:&str|!s.is_empty() && s.bytes().all(|n|n.is_ascii_digit());
    if let Some(s)=rest.strip_prefix(['-',' ']) {s=="tunnel" || numbers(s)} else {numbers(rest)}
}

pub(crate) fn networks()->Vec<Network> {
    let Ok(mut interfaces)=get_if_addrs() else{return Vec::new();};
    interfaces.sort_by_key(|i|overlay(&i.name));
    let mut list=Vec::new();
    for interface in &interfaces {
        let IfAddr::V4(v4)=&interface.addr else{continue;};
        if interface.is_loopback() || list.iter().any(|n:&Network|n.ip==v4.ip) {continue;}
        let lower=interface.name.to_ascii_lowercase();
        let tunnel=tail(v4.ip) && (named_tunnel(&lower) ||
            (lower.strip_prefix("utun").is_some_and(|s|!s.is_empty() && s.bytes().all(|b|b.is_ascii_digit())) &&
            interfaces.iter().any(|i|i.name==interface.name && matches!(i.ip(),IpAddr::V6(ip) if ip.segments()[..3]==[0xfd7a,0x115c,0xa1e0]))));
        let entry=Network{name:interface.name.clone(),ip:v4.ip,mask:v4.netmask,tailscale:tunnel};
        if entry.permits(v4.ip) {list.push(entry);}
    }
    list
}

impl Network {
    #[cfg(any(test,feature="visual-checks"))]
    pub(crate) fn isolated()->Self {
        Self{name:"격리 검사".into(),ip:Ipv4Addr::LOCALHOST,mask:Ipv4Addr::new(255,0,0,0),tailscale:false}
    }

    pub fn active(&self)->bool {
        #[cfg(any(test,feature="visual-checks"))]
        if *self==Self::isolated(){return true;}
        networks().contains(self)
    }

    pub fn permits(&self,ip:Ipv4Addr)->bool {
        #[cfg(any(test,feature="visual-checks"))]
        if *self==Self::isolated(){return ip==self.ip;}
        if self.tailscale {return tail(self.ip) && tail(ip);}
        if !ip.is_private() || !self.ip.is_private() {return false;}
        let mask=u32::from(self.mask);
        if mask==0 || mask==u32::MAX || (!mask&(!mask+1))!=0 {return false;}
        let (source,network)=(u32::from(ip),u32::from(self.ip)&mask);
        source&mask==network && source!=network && source!=network|!mask
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_network_requires_live_local_subnet_or_identified_tailnet() {
        let mut local=Network{name:"en0".into(),ip:Ipv4Addr::new(192,168,1,12),mask:Ipv4Addr::new(255,255,255,0),tailscale:false};
        assert!(local.permits(Ipv4Addr::new(192,168,1,8)));
        for ip in ["192.168.0.8","192.168.1.0","192.168.1.255","127.0.0.1","10.0.0.1","1.1.1.1"] {
            assert!(!local.permits(ip.parse().unwrap()));
        }
        for mask in ["255.0.255.0","0.0.0.0","255.255.255.255"] {
            local.mask=mask.parse().unwrap();
            assert!(!local.permits(local.ip));
        }
        local.ip=Ipv4Addr::new(100,65,0,2);
        assert!(!local.permits(local.ip));
        local.tailscale=true;
        assert!(local.permits(Ipv4Addr::new(100,127,0,5)));
        assert!(!local.permits(Ipv4Addr::new(100,128,0,5)));
        assert!(!named_tunnel("tailscale-other"));
        assert!(named_tunnel("tailscale tunnel"));
    }
}
