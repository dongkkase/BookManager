//! Stream an audiobook without opening an output device or buffering its PCM.
use anyhow::{Context,Result,ensure};
use rodio::{Decoder,Source};
use std::{path::Path,time::Duration};

#[path = "aiff.rs"]
mod aiff;
#[path="amr.rs"]
mod amr;
#[path="opus.rs"]
mod opus;

pub type Stream=Box<dyn Source+Send>;

pub fn amr_codec(path:&Path)->Option<&'static str>{
    use std::io::Read;
    let mut file=crate::book_file::open(path).ok()?;
    if path.extension()?.eq_ignore_ascii_case("3gp") {
        return Some(match amr::three_gp::track(&mut file).ok()?.1 {
            amr::three_gp::Band::Narrow=>"AMR-NB",amr::three_gp::Band::Wide=>"AMR-WB"
        });
    }
    let mut header=[0;9];
    let count=file.read(&mut header).ok()?;
    let bytes=&header[..count];
    if bytes.starts_with(amr_wb::rfc4867::STORAGE_MAGIC){return Some("AMR-WB");}
    if bytes.starts_with(amr_nb::rfc4867::STORAGE_MAGIC){return Some("AMR-NB");}
    None
}

pub fn open(path:&Path,seconds:f64)->Result<Stream> {
    let file=crate::book_file::open(path).context("오디오 파일을 찾을 수 없습니다.")?;
    ensure!(file.metadata()?.is_file(),"오디오 파일을 선택해 주세요.");
    let ext=path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    let mut source:Stream=if ext=="amr" {amr::open(file)?}
    else if matches!(ext.as_str(), "aif" | "aiff" | "aifc") {
        aiff::open(file).context("지원하지 않거나 손상된 오디오입니다.")?
    }
    else {
        match Decoder::try_from(file) {
            Ok(decoder)=>Box::new(decoder),
            Err(_) if matches!(ext.as_str(),"opus"|"ogg"|"oga"|"webm")=>
                opus::open(path).context("지원하지 않거나 손상된 오디오입니다.")?,
            Err(_) if ext=="3gp"=>amr::three_gp::open(crate::book_file::open(path)?)
                .context("지원하지 않거나 손상된 3GP 오디오입니다.")?,
            Err(error)=>return Err(error).context("지원하지 않거나 손상된 오디오입니다."),
        }
    };
    if seconds>0. {
        source.try_seek(Duration::try_from_secs_f64(seconds)?).context("이 파일은 해당 위치로 이동할 수 없습니다.")?;
    }
    Ok(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generate(dir:&Path)->Result<()> {
        for (name,codec,channels) in [
            ("book.aac","aac","2"),("book.3gp","aac","2"),("book.caf","pcm_s16le","2"),
            ("book.webm","libopus","2"),("book.opus","libopus","2"),("mono.ogg","libopus","1"),
            ("book.oga","libopus","2"),("vorbis.webm","vorbis","2"),
        ]{
            let status=std::process::Command::new("ffmpeg").args(["-nostdin","-loglevel","error","-f","lavfi",
                "-i","sine=frequency=523:sample_rate=48000:duration=4","-vn","-ac",channels,"-c:a",codec,
                "-strict","experimental"]).arg(dir.join(name)).status()?;
            ensure!(status.success(),"검사용 {name} 음원을 만들 수 없습니다.");
        }
        Ok(())
    }

    #[test]
    #[ignore="requires ffmpeg or BM_AUDIO_FIXTURES, never uses an output device"]
    fn extended_formats_decode_and_seek()->Result<()> {
        let temp=tempfile::tempdir()?;
        let dir=if let Some(existing)=std::env::var_os("BM_AUDIO_FIXTURES"){existing.into()}else{
            generate(temp.path())?;
            temp.path().to_path_buf()
        };
        let mut failed=Vec::new();
        for name in ["book.aac","book.3gp","book.caf","book.webm","book.opus","mono.ogg","book.oga","vorbis.webm"] {
            let path=dir.join(name);
            let result=(||->Result<()>{
                let mut source=open(&path,0.)?;
                let rate=source.sample_rate().get() as f64;
                let channels=source.channels().get() as f64;
                let duration=source.total_duration().map(|d|d.as_secs_f64());
                let first=source.by_ref().take((0.2*rate*channels) as usize).collect::<Vec<_>>();
                ensure!(first.iter().all(|x|x.is_finite()) && first.iter().any(|x|x.abs()>0.001),"빈 소리");
                source.try_seek(Duration::from_millis(1500))?;
                let mut peak=0f32;
                let mut samples=0;
                for x in source.by_ref().take((5.*rate*channels) as usize) {
                    ensure!(x.is_finite());
                    peak=peak.max(x.abs());
                    samples+=1;
                }
                let remaining=samples as f64/rate/channels;
                println!("{name} · {rate} Hz · {channels} ch · {duration:?} · {remaining:.3} s");
                ensure!(peak>0.001 && (2.35..2.65).contains(&remaining),"탐색 이후 길이");
                ensure!(duration.is_some_and(|d|(3.85..4.15).contains(&d)),"전체 길이");
                source.try_seek(Duration::from_millis(350))?;
                ensure!(source.take(6000).any(|x|x.abs()>0.001),"다시 듣기 실패");
                Ok(())
            })();
            if let Err(e)=result {println!("{name} · {e:#}");failed.push(name);}
        }
        ensure!(failed.is_empty(),"열기·탐색 실패 {failed:?}");
        Ok(())
    }
}
