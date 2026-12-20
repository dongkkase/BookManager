use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD,Engine as _};
use qrcode::{QrCode,Color,EcLevel};
use tokio_rustls::{TlsAcceptor,rustls::pki_types::{CertificateDer,pem::PemObject}};

pub(super) fn server(database:&Store,ip:Ipv4Addr)->Result<(TlsAcceptor,String)> {
    let cert=database.home.join("certificate.pem");
    let key=database.home.join("private-key.pem");
    let message="기존 Readive 인증서와 키를 확인하세요. 등록 정보는 그대로 두었습니다.";
    if !cert.try_exists()? && !key.try_exists()? {
        ensure!(array(&database.snapshot()?["devices"]).is_empty(),message);
        let mut params=rcgen::CertificateParams::new(vec![ip.to_string(),"localhost".into()])?;
        params.distinguished_name.push(rcgen::DnType::CommonName,"BookManager Local Sharing");
        params.not_before=time::OffsetDateTime::now_utc()-time::Duration::minutes(5);
        params.not_after=params.not_before+time::Duration::days(825);
        let signing=rcgen::KeyPair::generate()?;
        let certificate=params.self_signed(&signing)?;
        store::create(&key,signing.serialize_pem().as_bytes())?;
        store::create(&cert,certificate.pem().as_bytes())?;
    }
    let (public,private)=(store::read(&cert,65536).context(message)?,store::read(&key,65536).context(message)?);
    let der=CertificateDer::from_pem_slice(&public).context(message)?;
    let (_,parsed)=x509_parser::parse_x509_certificate(&der).map_err(|_|anyhow::anyhow!(message))?;
    ensure!(parsed.validity().is_valid(),"기존 Readive 인증서의 유효 기간을 확인하세요. 등록 정보는 그대로 두었습니다.");
    Ok((tls::from_pem(&public,&private).context(message)?,hash(&*der)))
}

pub(super) fn qr(context:&Value,secret:&str)->Result<(image::RgbaImage,bool)> {
    let mut ticket=context.clone();
    ticket["secret"]=secret.into();
    ticket["expiresAt"]="9999-12-31T23:59:59.999Z".into();
    let payload=format!("readive://bookmanager?ticket={}",URL_SAFE_NO_PAD.encode(serde_json::to_vec(&ticket)?));
    let code=QrCode::with_error_correction_level(payload.as_bytes(),EcLevel::H)
        .or_else(|_|QrCode::with_error_correction_level(payload.as_bytes(),EcLevel::M))?;
    let width=code.width();
    let pixels=(width+8)*4;
    let mut raw=vec![255;pixels*pixels];
    for y in 0..width {
        for x in 0..width {
            if code[(x,y)]==Color::Dark {
                for dy in 0..4 {
                    let start=((y+4)*4+dy)*pixels+(x+4)*4;
                    raw[start..start+4].fill(0);
                }
            }
        }
    }
    let map=image::RgbaImage::from_fn(pixels as u32,pixels as u32,|x,y|{
        let v=raw[y as usize*pixels+x as usize];
        image::Rgba([v,v,v,255])
    });
    Ok((map,code.error_correction_level()==EcLevel::H))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_identity_across_restarts_and_never_reset_an_existing_registration()->Result<()> {
        let dir=tempfile::tempdir()?;
        let root=dir.path().join("link");
        let db=Store::open(root.clone(),true)?.unwrap();
        let ip=Ipv4Addr::LOCALHOST;
        let (_,first)=server(&db,ip)?;
        let (_,second)=server(&db,ip)?;
        assert_eq!(first,second);
        assert_eq!(first.len(),64);
        db.edit(|s|{s["devices"]=json!([{"id":"device-01"}]);Ok(())})?;
        let snapshot=db.snapshot()?;
        std::fs::rename(root.join("certificate.pem"),root.join("missing-cert.pem"))?;
        assert!(server(&db,ip).is_err());
        std::fs::rename(root.join("private-key.pem"),root.join("missing-key.pem"))?;
        assert!(server(&db,ip).is_err());
        assert!(!root.join("certificate.pem").exists());
        assert_eq!(db.snapshot()?,snapshot);
        Ok(())
    }
}
