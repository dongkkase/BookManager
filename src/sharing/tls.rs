use anyhow::{Result,ensure};
use std::{fs,io::Write,net::Ipv4Addr,path::Path,sync::Arc};
use tokio_rustls::{TlsAcceptor,rustls::{self,pki_types::{CertificateDer,PrivateKeyDer,pem::PemObject}}};

pub(super) fn from_pem(certificate:&[u8],key:&[u8])->Result<TlsAcceptor> {
    let cert=CertificateDer::from_pem_slice(certificate)?;
    let key=PrivateKeyDer::from_pem_slice(key)?;
    let provider=rustls::crypto::aws_lc_rs::default_provider();
    let mut config=rustls::ServerConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()?.with_no_client_auth().with_single_cert(vec![cert],key)?;
    config.alpn_protocols=vec![b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(config)))
}

pub(super) fn acceptor(root:&Path,address:Ipv4Addr)->Result<TlsAcceptor> {
    crate::profile::ensure_private(root)?;
    let path=root.join(format!("server-{address}.pem"));
    if !path.try_exists()? {
        let generated=rcgen::generate_simple_self_signed(vec![address.to_string(),"localhost".into(),"127.0.0.1".into()])?;
        let mut stage=tempfile::NamedTempFile::new_in(root)?;
        stage.write_all(generated.cert.pem().as_bytes())?;
        stage.write_all(generated.signing_key.serialize_pem().as_bytes())?;
        stage.as_file().sync_all()?;
        if let Err(e)=stage.persist_noclobber(&path) && e.error.kind()!=std::io::ErrorKind::AlreadyExists {
            return Err(e.error.into());
        }
    }
    let attrs=path.symlink_metadata()?;
    ensure!(attrs.is_file() && attrs.len()<64*1024,"공유 인증서가 올바르지 않습니다.");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(attrs.mode()&0o077==0 && attrs.nlink()==1,"공유 인증서의 접근 권한을 확인하세요.");
    }
    let pem=fs::read(&path)?;
    from_pem(&pem,&pem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sharing::{net::Listener,wire::text};
    use std::{io::Read,net::TcpStream,time::Duration};

    #[test]
    #[ignore="binds an isolated loopback port"]
    fn https_reuses_the_private_certificate_for_the_selected_address()->Result<()> {
        let dir=tempfile::tempdir()?;
        let ip=Ipv4Addr::LOCALHOST;
        let private=dir.path().join("sharing");
        let server=acceptor(&private,ip)?;
        let pem=private.join("server-127.0.0.1.pem");
        let mut trusted=rustls::RootCertStore::empty();
        trusted.add(CertificateDer::from_pem_file(&pem)?)?;
        let config=rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()?.with_root_certificates(trusted).with_no_client_auth();
        let config=Arc::new(config);
        for layer in [server,acceptor(&private,ip)?] {
            let listener=Listener::start(ip,0,Some(layer),Arc::new(|_,_|text(200,"ready")))?;
            let mut socket=TcpStream::connect(listener.address)?;
            socket.set_read_timeout(Some(Duration::from_secs(4)))?;
            let mut conn=rustls::ClientConnection::new(config.clone(),ip.into())?;
            let mut stream=rustls::Stream::new(&mut conn,&mut socket);
            write!(stream,"GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",listener.address)?;
            stream.flush()?;
            let mut data=String::new();
            stream.read_to_string(&mut data)?;
            ensure!(data.starts_with("HTTP/1.1 200") && data.ends_with("ready"));
            listener.stop()?;
        }
        Ok(())
    }
}
