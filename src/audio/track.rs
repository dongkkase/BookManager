use super::*;
use crate::publication::info::Fields;

pub(super) fn name(path:&Path)->String {
    path.file_name().unwrap_or_default().to_string_lossy().nfc().collect()
}

pub(super) fn directory(current:&Path)->Result<Vec<PathBuf>> {
    let (actual,_)=leaf::book_file::locate(current)?;
    let parent=actual.parent().context("트랙 폴더가 없습니다.")?;
    let mut files=vec![current.to_owned()];
    for entry in std::fs::read_dir(parent)? {
        let Ok(item)=entry else {continue;};
        let file=item.path();
        if file!=actual && supports(&file) && item.file_type().is_ok_and(|f|f.is_file())
            && !item.file_name().to_string_lossy().starts_with('.') {
            files.push(file);
        }
    }
    files.sort_by(|a,b|leaf::comic::natural(&a.file_name().unwrap_or_default().to_string_lossy(),
        &b.file_name().unwrap_or_default().to_string_lossy()).then_with(||a.cmp(b)));
    Ok(files)
}

fn codec(path:&Path)->Option<String> {
    use symphonia::{default::{get_codecs,get_probe},core::{io::MediaSourceStream,probe::Hint}};
    if matches!(crate::publication::extension(path).as_str(),"amr"|"3gp")
        && let Some(codec)=leaf::audiobook::amr_codec(path){return Some(codec.into());}
    let file=leaf::book_file::open(path).ok()?;
    let stream=MediaSourceStream::new(Box::new(file),Default::default());
    let mut hint=Hint::new();
    if let Some(ext)=path.extension().and_then(|v|v.to_str()) {hint.with_extension(ext);}
    let detected=get_probe().format(&hint,stream,&Default::default(),&Default::default()).ok()?;
    detected.format.tracks().iter().find_map(|t|{
        let codec=t.codec_params.codec;
        if codec==symphonia::core::codecs::CODEC_TYPE_OPUS {return Some("OPUS".into());}
        get_codecs().get_codec(codec).map(|c|c.short_name.to_ascii_uppercase())
    })
}

fn artwork(path:&Path)->Option<(Picture,Picture)> {
    let data=crate::publication::artwork::embedded_audio(path).ok()?;
    let bitmap=crate::work::bitmap::decode(&data).ok()?;
    let preview=bitmap.thumbnail(bitmap.width().min(800),bitmap.height().min(1000)).into_rgba8();
    let mut background=bitmap.thumbnail(96,96).blur(9.).into_rgba8();
    let width=background.width().max(1) as f32;
    for (x,_,pixel) in background.enumerate_pixels_mut() {
        pixel[3]=(f32::from(pixel[3])*0.25*(1.-x as f32/width)) as u8;
    }
    Some((art::texture(preview),art::texture(background)))
}

#[derive(Default)]
pub(super) struct Details {
    pub title:String,
    pub artist:String,
    pub fields:Fields,
    pub cover:Option<Picture>,
    pub backdrop:Option<Picture>,
    pub version:Option<import::Identity>,
}

impl Details {
    pub(super) fn fallback(path:&Path)->Self {
        Self{title:path.file_stem().unwrap_or_default().to_string_lossy().nfc().collect(),
            artist:"아티스트 정보 없음".into(),..Default::default()}
    }

    pub(super) fn read(path:&Path)->Result<Self> {
        let (path,_)=leaf::book_file::locate(path)?;
        let version=import::identity(&path)?.context("오디오 파일을 찾을 수 없습니다.")?;
        let mut result=Self::fallback(&path);
        let fields=&mut result.fields;
        let _=crate::publication::info::supplement(&path,fields);
        if let Some(name)=codec(&path) {fields.insert("codec",name);}
        fields.insert("size",bytes(version.size));
        if let Some(name)=fields.get("title") {result.title.clone_from(name);}
        if let Some(artist)=fields.get("writer").or_else(||fields.get("album_artist")) {
            result.artist.clone_from(artist);
        }
        if let Some((cover,backdrop))=artwork(&path) {
            result.cover=Some(cover);
            result.backdrop=Some(backdrop);
        }
        ensure!(import::identity(&path)?.as_ref()==Some(&version),"오디오 파일이 변경되었습니다.");
        result.version=Some(version);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::{Result,directory,name};
    #[test]
    fn queue_only_regular_audio_files_in_the_same_directory()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let base=tmp.path();
        for n in ["2.wav","11.wav","another.epub","other.png",".hidden.wav","1.MP3"] {
            std::fs::write(base.join(n),[])?;
        }
        std::fs::create_dir(base.join("fake.wav"))?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(base.join("11.wav"),base.join("link.wav"))?;
        let found=directory(&base.join("2.wav"))?;
        assert_eq!(found.iter().map(|p|name(p)).collect::<Vec<_>>(),["1.MP3","2.wav","11.wav"]);
        Ok(())
    }
}
