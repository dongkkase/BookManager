use super::*;
use std::collections::VecDeque;

#[derive(Clone,PartialEq,Eq)]
pub(crate) struct Prompt {
    pub id:String,
    pub name:String,
    pub code:String,
    pub expires:i64,
}

struct Request {
    id:String,
    device:String,
    name:String,
    nonce:String,
    code:String,
    deadline:i64,
    status:Decision,
}

enum Decision {Pending, Approved(Value,i64), Denied, Cancelled}

#[derive(Default)]
struct Limit { count:u8,until:i64 }
impl Limit {
    fn admit(&mut self,now:i64)->bool {
        if now>=self.until {self.count=0; self.until=now+600000;}
        if self.count>=10 {return false;}
        self.count+=1;
        true
    }
}

pub(super) struct Pairing {
    context:Value,
    qr_hash:String,
    requests:Vec<Request>,
    attempts:VecDeque<(Ipv4Addr,Limit)>,
    manual:Limit,
}

pub(super) fn device_id(s:&str)->bool {
    (8..=100).contains(&s.len()) && token_chars(s)
}

pub(super) fn uuid4(s:&str)->bool {
    uuid::Uuid::parse_str(s).is_ok_and(|u|u.get_version_num()==4 && u.get_variant()==uuid::Variant::RFC4122 && u.to_string()==s)
}

fn name(s:&str)->bool {
    !s.trim().is_empty() && s.encode_utf16().count()<=100 &&
        !s.chars().any(|c|c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

fn code(cert:&str,nonce:&str,id:&str)->String {
    let digest=hash(format!("readive-manual-pair-v1\n{cert}\n{nonce}\n{id}")).to_ascii_uppercase();
    format!("{} {} {} {}",&digest[..4],&digest[4..8],&digest[8..12],&digest[12..16])
}

fn validate(body:&Value,begin:bool)->Result<()> {
    let nonce=string(body,"nonce");
    let fields=if begin {&["nonce","deviceId","requestId","deviceName"][..]}else{&["nonce","deviceId"][..]};
    guard!(only(body,fields) && nonce.len()==64 && nonce.bytes().all(|b|b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && device_id(string(body,"deviceId")) && (!begin ||
            (uuid4(string(body,"requestId")) && name(string(body,"deviceName")))),400,"manual_pairing_invalid");
    Ok(())
}

impl Request {
    fn same(&self,body:&Value)->bool {
        self.device==string(body,"deviceId") && equal(&self.nonce,string(body,"nonce"))
    }
    fn expires(&self,now:i64)->bool {
        now>=self.deadline || matches!(self.status,Decision::Approved(_,until) if now>=until)
    }
}

impl Pairing {
    pub fn new(context:Value,secret:&str)->Self {
        Self{context,qr_hash:hash(secret),requests:vec![],attempts:VecDeque::new(),manual:Limit::default()}
    }

    fn prune(&mut self,now:i64) {
        self.requests.retain(|r|!r.expires(now));
    }

    fn admit(&mut self,now:i64)->Result<()> {
        guard!(self.requests.len()<16 && self.manual.admit(now),429,"manual_pairing_busy");
        Ok(())
    }

    pub fn begin(&mut self,body:&Value,now:i64)->Result<Value> {
        validate(body,true)?;
        self.prune(now);
        let (id,nonce,device,device_name)=(string(body,"requestId"),string(body,"nonce"),
            string(body,"deviceId"),string(body,"deviceName").trim());
        let deadline=if let Some(r)=self.requests.iter().find(|r|r.id==id) {
            guard!(r.same(body),401,"manual_pairing_invalid");
            guard!(!matches!(r.status,Decision::Cancelled),410,"manual_pairing_expired");
            guard!(r.name==device_name,401,"manual_pairing_invalid");
            r.deadline
        } else {
            guard!(!self.requests.iter().any(|r|matches!(r.status,Decision::Pending|Decision::Approved(..))),429,"manual_pairing_busy");
            self.admit(now)?;
            let deadline=now+120000;
            let code=code(string(&self.context,"certificateSha256"),nonce,device);
            self.requests.push(Request{id:id.into(),device:device.into(),name:device_name.into(),nonce:nonce.into(),
                code,deadline,status:Decision::Pending});
            deadline
        };
        Ok(json!({"version":1,"requestId":id,"serverId":self.context["serverId"],
            "serverName":self.context["serverName"],"expiresAt":iso(deadline)}))
    }

    pub fn prompt(&mut self,now:i64)->Option<Prompt> {
        self.prune(now);
        self.requests.iter().find(|r|matches!(r.status,Decision::Pending)).map(|r|Prompt{
            id:r.id.clone(),name:r.name.clone(),code:r.code.clone(),expires:r.deadline})
    }

    pub fn decide(&mut self,prompt:&Prompt,approve:bool,now:i64)->Result<()> {
        self.prune(now);
        guard!(self.prompt(now).as_ref()==Some(prompt),410,"manual_pairing_expired");
        let r=self.requests.iter_mut().find(|r|r.id==prompt.id).context("만료된 등록 요청입니다.")?;
        r.status=if approve {
            let until=(now+60000).min(r.deadline);
            let mut ticket=self.context.clone();
            ticket["secret"]=token()?.into();
            ticket["expiresAt"]=iso(until).into();
            Decision::Approved(ticket,until)
        } else {Decision::Denied};
        Ok(())
    }

    pub fn check(&mut self,id:&str,body:&Value,cancel:bool,now:i64)->Result<Value> {
        validate(body,false)?;
        guard!(uuid4(id),400,"manual_pairing_invalid");
        self.prune(now);
        if let Some(r)=self.requests.iter_mut().find(|r|r.id==id) {
            guard!(r.same(body),401,"manual_pairing_invalid");
            if !cancel {
                return Ok(match &r.status {
                    Decision::Pending=>json!({"status":"pending"}),
                    Decision::Approved(ticket,_)=>json!({"status":"approved","ticket":ticket}),
                    _=>json!({"status":"denied"}),
                });
            }
            r.status=Decision::Cancelled;
        } else {
            guard!(cancel,410,"manual_pairing_expired");
            self.admit(now)?;
            self.requests.push(Request{id:id.into(),nonce:string(body,"nonce").into(),device:string(body,"deviceId").into(),
                name:String::new(),code:String::new(),deadline:now+120000,status:Decision::Cancelled});
        }
        Ok(json!({"status":"cancelled"}))
    }

    pub fn consume(&mut self,body:&Value,source:Ipv4Addr,now:i64)->Result<()> {
        self.attempts.retain(|(_,limit)|limit.until>now);
        if !self.attempts.iter().any(|(ip,_)|*ip==source) {
            if self.attempts.len()>=256 {self.attempts.pop_front();}
            self.attempts.push_back((source,Limit::default()));
        }
        guard!(self.attempts.iter_mut().find(|(ip,_)|*ip==source).is_some_and(|(_,limit)|limit.admit(now)),429,"pair_rate_limited");
        let (secret,id,device)=(string(body,"secret"),string(body,"deviceId"),string(body,"deviceName"));
        guard!(device_id(id) && name(device),400,"invalid_device");
        guard!(token_format(secret),401,"invalid_pairing_ticket");
        if equal(&self.qr_hash,&hash(secret)){return Ok(());}
        self.prune(now);
        for r in &mut self.requests {
            if let Decision::Approved(ticket,_)=&r.status && equal(string(ticket,"secret"),secret) &&
                r.device==id && r.name==device.trim() {
                r.status=Decision::Denied;
                return Ok(());
            }
        }
        Err(Fault(401,"invalid_pairing_ticket").into())
    }

    pub fn forget(&mut self,id:&str) {
        for r in &mut self.requests {
            if r.device==id {r.status=Decision::Cancelled;}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup()->(Pairing,Value,Value) {
        let pair=Pairing::new(json!({"version":1,"certificateSha256":"f".repeat(64),"serverId":"test","serverName":"PC"}),&"1".repeat(43));
        let body=json!({"deviceId":"device-123","nonce":"4".repeat(64)});
        let mut begin=body.clone();
        begin["requestId"]=uuid::Uuid::new_v4().to_string().into();
        begin["deviceName"]="독서 기기".into();
        (pair,begin,body)
    }

    #[test]
    fn legacy_code_requires_explicit_approval_and_the_same_device_once()->Result<()> {
        let (mut p,mut input,credentials)=setup();
        let result=p.begin(&input,1)?;
        assert_eq!(result,p.begin(&input,12)?);
        let id=string(&result,"requestId");
        let prompt=p.prompt(2).unwrap();
        assert_eq!(prompt.code,"7FEA 0820 6931 510D");
        assert_eq!(p.check(id,&credentials,false,2)?,json!({"status":"pending"}));
        let other=setup().1;
        assert!(p.begin(&other,3).is_err());
        p.decide(&prompt,true,5)?;
        assert!(p.prompt(7).is_none());
        let granted=p.check(id,&credentials,false,9)?;
        assert_eq!(granted["status"],"approved");
        input["secret"]=granted["ticket"]["secret"].clone();
        let ip=Ipv4Addr::LOCALHOST;
        let mut wrong=input.clone();
        wrong["deviceId"]="device-124".into();
        assert!(p.consume(&wrong,ip,10).is_err());
        p.consume(&input,ip,11)?;
        assert!(p.consume(&input,ip,12).is_err());
        assert_eq!(p.check(id,&credentials,false,15)?["status"],"denied");
        Ok(())
    }

    #[test]
    fn cancellation_denial_timeout_late_approval_and_rate_limit_fail_closed()->Result<()> {
        let (mut p,mut input,credentials)=setup();
        let first=p.begin(&input,0)?;
        let id=string(&first,"requestId");
        let prompt=p.prompt(1).unwrap();
        assert!(p.check(id,&json!({"deviceId":"device-123","nonce":"0".repeat(64)}),true,1).is_err());
        p.check(id,&credentials,true,2)?;
        assert!(p.decide(&prompt,true,2).is_err());
        assert!(p.begin(&input,3).is_err());
        assert!(p.prompt(4).is_none());
        input["requestId"]=uuid::Uuid::new_v4().to_string().into();
        p.begin(&input,12)?;
        let prompt=p.prompt(13).unwrap();
        assert!(p.decide(&prompt,true,120012).is_err());
        p.begin(&input,130000)?;
        let prompt=p.prompt(130000).unwrap();
        p.decide(&prompt,false,130001)?;
        assert!(p.decide(&prompt,true,130002).is_err());
        let qr=json!({"deviceId":"device-123","deviceName":"태블릿","secret":"1".repeat(43)});
        for _ in 0..10 {p.consume(&qr,Ipv4Addr::LOCALHOST,150000)?;}
        assert!(p.consume(&qr,Ipv4Addr::LOCALHOST,151000).is_err());
        p.consume(&qr,Ipv4Addr::LOCALHOST,750000)?;
        Ok(())
    }
}
