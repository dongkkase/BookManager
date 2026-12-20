//! Maintainer-only packager. Read a PKCS#8 DER Ed25519 key from stdin.
//! No secret key or executable is included in the source distribution.
#[path="../src/work/update/format.rs"]
mod format;

use anyhow::{Result,ensure,Context};
use format::{Platform,Version};
use ring::signature::{Ed25519KeyPair,KeyPair};
use sha2::{Digest,Sha256};
use std::{fs,io::{self,Read,Seek,Write},path::Path};
use zip::{ZipWriter,write::SimpleFileOptions};

fn collect(platform:Platform,source:&Path,writer:&mut ZipWriter<&mut fs::File>,name:&str,total:&mut u64,count:&mut usize)->Result<()> {
    let attr=source.symlink_metadata()?;
    ensure!(name.len()<256 && !attr.is_symlink(),"링크나 긴 경로입니다.");
    if attr.is_dir(){
        ensure!(name.matches('/').count()<5,"지원하지 않는 디렉터리입니다.");
        let mut entries=fs::read_dir(source)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry|entry.file_name());
        for e in entries{
            let part=e.file_name().into_string().map_err(|_|anyhow::anyhow!("파일명 오류"))?;
            collect(platform,&e.path(),writer,&format!("{name}/{part}"),total,count)?;
        }
    }else{
        ensure!(attr.is_file() && platform.accepts(name),"배포에 포함할 수 없는 파일입니다.");
        ensure!(attr.len()>0 && attr.len()<=format::MAX_SIZE-*total && *count<127,"패키지 크기나 파일 수를 확인하세요.");
        *total+=attr.len();
        *count+=1;
        let mode=if name.ends_with(format::BINARY){0o755}else{0o644};
        writer.start_file(name,SimpleFileOptions::default().unix_permissions(mode))?;
        let copied=io::copy(&mut fs::File::open(source)?.take(attr.len()+1),writer)?;
        ensure!(copied==attr.len(),"패키지 생성 중 파일이 변경되었습니다.");
    }
    Ok(())
}

fn sign(platform:Platform,source:&Path,directory:&Path,pair:&Ed25519KeyPair)->Result<()> {
    ensure!(source.file_name()==Some(platform.entry().as_ref()),"앱 이름을 확인하세요.");
    ensure!(format::public_key().as_ref().map(|k|&k[..])==Some(pair.public_key().as_ref()),
        "빌드할 때 지정한 BOOKMANAGER_UPDATE_PUBLIC_KEY와 배포 키가 일치해야 합니다.");
    let name=platform.name().context("지원하지 않는 CPU입니다.")?;
    let version=Version::current();
    let executable=if platform==Platform::Mac{
        ensure!(fs::read(source.join(format::MARKER))?==format!("{}\n",format::ID).as_bytes(),"앱 식별자가 다릅니다.");
        source.join(format::BINARY)
    }else{source.to_path_buf()};
    ensure!(executable.symlink_metadata()?.is_file(),"실행 파일이 없습니다.");
    // Only run on a trusted build from the current release pipeline. A build
    // missing the matching platform, version or signing key must never ship.
    let identity=std::process::Command::new(executable.canonicalize()?).args(["--version","--update-format"])
        .stdin(std::process::Stdio::null()).output()?;
    let claim=format!("{}{}\n",format::manifest(version,name),format::hex(pair.public_key().as_ref()));
    ensure!(identity.status.success() && identity.stdout==claim.as_bytes(),"앱 버전과 배포 키를 확인하세요.");
    let mut file=tempfile::NamedTempFile::new_in(directory)?;
    let mut writer=ZipWriter::new(file.as_file_mut());
    writer.start_file(format::MANIFEST,SimpleFileOptions::default())?;
    writer.write_all(format::manifest(version,name).as_bytes())?;
    collect(platform,source,&mut writer,platform.entry(),&mut 0,&mut 0)?;
    let zip=writer.finish()?;
    let size=zip.metadata()?.len();
    ensure!(size<=format::MAX_ZIP,"패키지 용량 제한을 초과했습니다.");
    zip.sync_all()?;
    zip.rewind()?;
    let mut hash=Sha256::new();
    let mut buffer=[0;65536];
    loop{
        let n=zip.read(&mut buffer)?;
        if n==0{break;}
        hash.update(&buffer[..n]);
    }
    let digest=format::hex(&hash.finalize());
    let proof=pair.sign(format::message(version,name,size,&digest).as_bytes());
    let mut sig=tempfile::NamedTempFile::new_in(directory)?;
    sig.write_all(proof.as_ref())?;
    sig.as_file().sync_all()?;
    let target=directory.join(name);
    let signature=directory.join(format!("{name}.sig"));
    ensure!(!target.try_exists()? && !signature.try_exists()?,"기존 파일을 덮어쓰지 않습니다.");
    file.persist_noclobber(target)?;
    sig.persist_noclobber(signature)?;
    println!("{name}  {size} B  sha256:{digest}");
    Ok(())
}

fn main()->Result<()>{
    let args=std::env::args_os().skip(1).collect::<Vec<_>>();
    let public=args.len()==1 && args[0]=="--public-key";
    ensure!(public || args.len()==2,"사용법  package_update --public-key 또는 package_update APP OUTPUT_DIR");
    let mut bytes=Vec::new();
    io::stdin().lock().take(4097).read_to_end(&mut bytes)?;
    ensure!(bytes.len()<=4096,"키 파일이 너무 큽니다.");
    let parsed=Ed25519KeyPair::from_pkcs8_maybe_unchecked(&bytes);
    bytes.fill(0);
    let pair=parsed.map_err(|_|anyhow::anyhow!("Ed25519 PKCS#8 DER 키를 읽을 수 없습니다."))?;
    if public {println!("{}",format::hex(pair.public_key().as_ref()));return Ok(());}
    let platform=Platform::current().context("지원하지 않는 OS입니다.")?;
    sign(platform,Path::new(&args[0]),Path::new(&args[1]),&pair)
}
