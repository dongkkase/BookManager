use super::*;
use ring::signature;
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use std::{io::{Read,Write},time::Duration};

pub(super) const ARCHIVE:&str="update.zip";
const HOSTS:&[&str]=&["github.com","release-assets.githubusercontent.com","objects.githubusercontent.com"];

#[derive(Serialize,Deserialize)]
pub(super) struct Proof {
    version:[u32;3],
    size:u64,
    digest:String,
    signature:Vec<u8>,
}

impl Proof {
    pub fn verify(&self,key:&[u8;32],name:&str)->Result<Version> {
        let version=Version(self.version);
        if version<=Version::current(){return Err(Issue::Stale);}
        if self.size==0 || self.size>format::MAX_ZIP {return Err(Issue::Size);}
        if self.signature.len()!=64 || self.digest.len()!=64 || !self.digest.bytes().all(|b|b.is_ascii_hexdigit()){
            return Err(Issue::Signature);
        }
        let claims=format::message(version,name,self.size,&self.digest);
        signature::UnparsedPublicKey::new(&signature::ED25519,key).verify(claims.as_bytes(),&self.signature)
            .map_err(|_|Issue::Signature)?;
        Ok(version)
    }

    pub fn read(&self,mut input:impl Read,mut output:impl Write,progress:&Progress,report:bool)->Result<()> {
        let mut buf=[0u8;64*1024];
        let mut hash=Sha256::new();
        let mut count=0u64;
        loop {
            checkpoint(progress)?;
            let n=input.read(&mut buf).map_err(|_|Issue::Network)?;
            if n==0 {break;}
            count+=n as u64;
            if count>self.size {return Err(Issue::Size);}
            hash.update(&buf[..n]);
            output.write_all(&buf[..n]).map_err(|_|Issue::Write)?;
            if report {
                progress.download(count as usize,self.size as usize);
            }
        }
        if count!=self.size {return Err(Issue::Size);}
        if format::hex(&hash.finalize())!=self.digest {return Err(Issue::Signature);}
        Ok(())
    }
}

fn download_url(url:&url::Url)->bool{
    crate::net::allowed(url.as_str(),HOSTS) && url.fragment().is_none()
        && (url.host_str()!=Some("github.com") || url.as_str().starts_with(ROOT))
}

pub(super) fn download(package:&Package,version:Version,key:&[u8;32],dir:&Path,progress:&Progress)->Result<Proof>{
    progress.mark("배포 서명 확인",package.name,0,0);
    let signature=crate::net::get(&package.signature,HOSTS,64).map_err(|_|Issue::Network)?;
    let proof=Proof{version:version.0,size:package.size,digest:package.digest.clone(),signature};
    proof.verify(key,package.name)?;
    let agent=ureq::Agent::config_builder().https_only(true).max_redirects(0)
        .timeout_global(Some(Duration::from_secs(1800))).timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(20))).build().new_agent();
    let mut url=url::Url::parse(&package.archive).map_err(|_|Issue::Address)?;
    for _ in 0..=3{
        checkpoint(progress)?;
        if !download_url(&url){return Err(Issue::Address);}
        let mut response=agent.get(url.as_str()).header("Accept-Encoding","identity").call().map_err(|_|Issue::Network)?;
        if response.status().is_redirection(){
            let to=response.headers().get("location").and_then(|s|s.to_str().ok()).ok_or(Issue::Address)?;
            url=url.join(to).map_err(|_|Issue::Address)?;
            continue;
        }
        if response.status()!=200 {return Err(Issue::Network);}
        if let Some(size)=response.headers().get("Content-Length")
            && size.to_str().ok().and_then(|v|v.parse::<u64>().ok())!=Some(package.size){return Err(Issue::Size);}
        let mut file=fs::File::create_new(dir.join(ARCHIVE)).map_err(|_|Issue::Write)?;
        proof.read(response.body_mut().as_reader(),&mut file,progress,true)?;
        file.sync_all().map_err(|_|Issue::Write)?;
        return Ok(proof);
    }
    Err(Issue::Address)
}

#[cfg(test)]
mod tests{
    use super::*;
    use ring::signature::{Ed25519KeyPair,KeyPair};

    #[test]
    fn only_signed_new_version_on_selected_platform_with_exact_content(){
        let payload=b"private test payload";
        let seed=Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        let pair=Ed25519KeyPair::from_pkcs8(seed.as_ref()).unwrap();
        let key=pair.public_key().as_ref().try_into().unwrap();
        let mut proof=Proof{version:[20,10,2],size:payload.len() as u64,digest:format::hex(&Sha256::digest(payload)),signature:vec![]};
        let name="BookManager-native-win-x64.zip";
        let sign=format::message(Version(proof.version),name,proof.size,&proof.digest);
        proof.signature=pair.sign(sign.as_bytes()).as_ref().to_vec();
        assert!(proof.verify(&key,name).is_ok());
        assert!(matches!(proof.verify(&key,"BookManager-mac.zip"),Err(Issue::Signature)));
        assert!(matches!(proof.verify(&[3;32],name),Err(Issue::Signature)));
        proof.version[0]+=1;
        assert_eq!(proof.verify(&key,name),Err(Issue::Signature));
        proof.version=Version::current().0;
        assert_eq!(proof.verify(&key,name),Err(Issue::Stale));
        let progress=Progress::default();
        let mut out=vec![];
        proof.read(&payload[..],&mut out,&progress,true).unwrap();
        assert_eq!(out,payload);
        assert_eq!(proof.read(&payload[1..],std::io::sink(),&progress,false),Err(Issue::Size));
        assert_eq!(proof.read(&[0u8;128][..],std::io::sink(),&progress,false),Err(Issue::Size));
        assert_eq!(proof.read(&[0u8;20][..],std::io::sink(),&progress,false),Err(Issue::Signature));
        progress.cancel();
        assert_eq!(proof.read(&payload[..],std::io::sink(),&progress,false),Err(Issue::Cancelled));
    }

    #[test]
    fn redirects_stay_on_asset_hosts(){
        for text in ["http://github.com/a","https://github.com/login","https://example.org/account",
            "https://127.0.0.1/","https://a@release-assets.githubusercontent.com/test",
            "https://release-assets.githubusercontent.com:81/file","https://github.com.example.org/a"]{
            assert!(!download_url(&url::Url::parse(text).unwrap()));
        }
        assert!(download_url(&url::Url::parse("https://release-assets.githubusercontent.com/github-production-release-asset/a?x=1").unwrap()));
    }
}
